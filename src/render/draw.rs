//! Drawing laid-out pages: the neutral page description turned into a PDF page and rasterised by
//! the same renderer the reading uses.
//!
//! The pages are built in memory and never written: one PDF holds every page, each page's content
//! draws its rules, paths, pictures and text in the document's own order, and the file's bytes go
//! straight to the PDF renderer. Text is drawn as the shaper placed it: every face a page's runs
//! drew in is subset to the glyphs that page names and embedded under its own name, and a run is
//! emitted as the glyphs of its segments — one `Tm` per glyph whose position differs from the
//! running pen and one `Tj` of the glyphs that continue it — so a shaped run is never measured a
//! second time and a joined or reordered run is drawn exactly as its face placed it.
//!
//! A face's glyphs are embedded as the program its outlines call for: a `glyf` face's as an sfnt
//! under `/FontFile2`, a CFF face's as a bare CFF program under `/FontFile3`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::Arc;

use crate::font::set::{Event, Faces, Segment};
use crate::operation::Failure;
use crate::unshown::UnshownKind;
use crate::writing::pdf::{
    draw,
    font::{Face, Subset},
    page,
};

use super::finish::{Drawn, PagePicture, Unsupported};
use super::page::{FillSpace, Path, PathSegment, Shape as PageShape, ShapePath, matrix};
use super::picture::Embedded;
use super::shape::{
    Arrow, ArrowSize, ArrowType, Compound, Effect, Fill, Gradient, GradientKind, Ink, LineCap,
    LineJoin, PictureFit, Stroke,
};
use super::{Item, Page, Rule, Text};
use crate::vocabulary::vocabulary;
use crate::writing::pdf::graph::Document as PdfDocument;

/// How thick a bold run's stroke is, as a fraction of its size: a face that states no bold member is
/// stroked rather than selected.
const BOLD_STROKE: f64 = 0.04;

/// How far a simulated italic leans: the tangent of about twelve degrees.
const ITALIC_SHEAR: f64 = 0.21;

/// The cubic Bézier control coefficient.
const BEZIER: f64 = 3.0;
/// The divisors of a line width into thirds and into sixths.
const THIRDS: f64 = 3.0;
const SIXTHS: f64 = 6.0;

/// What a page states about a face it could not embed: the face could not be parsed, or its glyphs
/// do not fit a subset's own ids. The mark around each names the face itself.
const UNSUBSETTABLE: &str = "its glyphs do not fit a subset's own glyph ids";

/// One face as one page draws it: the name the page's `/Font` entry carries, the face itself, and
/// the subset of its glyphs this page draws.
struct Font {
    /// The resource name, made unique on the page.
    key: String,
    /// The face, parsed: the advances a glyph's position is continued by, and its em.
    face: Arc<Face>,
    /// The subset of the face's glyphs this page names.
    subset: Subset,
}

/// Draw the first `pictures_for` pages and rasterise them, and read every page's text.
///
/// The pages past the picture budget are still read for the characters no face could draw: a
/// character is a property of the text, not of whether the budget reached the page it stands on.
///
/// # Errors
///
/// The document could not be built (the engine's own failure), or the rasteriser refused the bytes.
pub(crate) fn draw_pages(
    pages: &mut [Page],
    pictures_for: usize,
    long_side: u32,
    max_scale: f32,
    faces: &Faces,
) -> Result<Drawn, Failure> {
    // Every page's text is read for the characters no face could draw, including the pages the
    // picture budget does not reach. The choice already found them, so nothing is scanned twice: one
    // bounded, distinct collection, so a page in a script no face draws costs one bit per character
    // rather than a search of a list that grows with the document.
    let mut unsupported = crate::font::unicode::Undrawn::default();
    for page in &*pages {
        for item in &page.items {
            let Item::Text(text) = item else { continue };
            for character in text.drawn().into_iter().flat_map(|drawn| &drawn.undrawn) {
                unsupported.insert(*character);
            }
        }
    }
    let bytes = build(pages, pictures_for, faces)?;
    let opened = super::pdf::open(bytes).map_err(|_| Failure::engine())?;
    // The pages this pass built are the file's own pages, in order: the first `pictures_for` of them
    // are the ones to draw.
    let indices: Vec<usize> = (0..pictures_for).collect();
    // Every face these pages draw in is embedded in the file just written, so the resolver is
    // consulted for nothing: it is built from the same set so a page that somehow states a face and
    // embeds none is drawn in a face that set holds rather than in boxes.
    let fonts = crate::font::pdf::page_resolver(faces);
    let (listed, beyond) = unsupported.take();
    Ok(Drawn {
        pictures: opened
            .draw(&indices, long_side, max_scale, &fonts)
            .into_iter()
            .map(|picture| match picture {
                Some(picture) => PagePicture::Drawn(picture),
                None => PagePicture::Failed,
            })
            .collect(),
        unsupported: Unsupported { listed, beyond },
        notes: Vec::new(),
    })
}

/// The first `pictures_for` pages as one PDF: each page's content stream, its fonts and its
/// pictures, and the report each page owes for what it could not draw.
///
/// # Errors
///
/// The document could not be built: the engine's own failure.
fn build(pages: &mut [Page], pictures_for: usize, faces: &Faces) -> Result<Vec<u8>, Failure> {
    let mut document = page::fresh();
    let mut pictures = super::picture::Cache::default();
    for page in pages.iter_mut().take(pictures_for) {
        let geometry = page.geometry;
        let id = page::blank_page_sized(&mut document, geometry.width_pt, geometry.height_pt);
        page::add_page(&mut document, id)?;
        let mut states: BTreeMap<(u32, u32), String> = BTreeMap::new();
        let mut shape_preps: Vec<Option<ShapePrep>> = Vec::with_capacity(page.items.len());
        let mut missing_fills = 0_usize;
        for item in &page.items {
            match item {
                Item::Shape(shape) => {
                    let prep = prepare_shape(&mut document, id, shape, &mut states, &mut pictures)?;
                    missing_fills += prep.missing;
                    shape_preps.push(Some(prep));
                }
                _ => shape_preps.push(None),
            }
        }
        // One subset and one font resource per face the page draws in, keyed by the face's id: the
        // glyphs its own segments name, so a page embeds nothing it does not draw.
        let mut fonts: BTreeMap<usize, Font> = BTreeMap::new();
        let ids: Vec<usize> = page.face_ids().to_vec();
        let mut drawn_glyphs = glyphs_by_face(page);
        for face in ids {
            let Some(glyphs) = drawn_glyphs.remove(&face) else {
                continue;
            };
            // A face that cannot be read draws nothing, and the choice has already named it: the
            // characters it would have drawn are among the page's undrawn.
            let Ok(parsed) = faces.face(face) else {
                continue;
            };
            let name = parsed.postscript();
            let name = if name.is_empty() { "Font" } else { name };
            // A face the page's text was drawn in and the page cannot embed is the page's own gap:
            // its text is not drawn, and the page names the face rather than dropping it in silence.
            let Ok(subset) = parsed.subset_glyphs(&glyphs) else {
                // A face whose glyphs do not fit a subset's own ids is embedded by nothing: no CID
                // can address it.
                page.event(Event::Unembedded {
                    face: faces.name(face).to_owned(),
                    reason: UNSUBSETTABLE.to_string(),
                });
                continue;
            };
            let object = draw::embed_font(&mut document, &subset, &parsed, name);
            // The key is the face's own name as a resource dictionary states one: `add_resource`
            // sanitises it, and `/BaseFont` keeps the raw name.
            let key = draw::add_resource(&mut document, id, "Font", object, name)?;
            fonts.insert(
                face,
                Font {
                    key,
                    face: parsed,
                    subset,
                },
            );
        }
        let mut content = String::new();
        let mut boxed = 0_usize;
        for (at, item) in page.items.iter().enumerate() {
            match item {
                Item::Text(text) => boxed += draw_text(&mut content, &fonts, page, text),
                Item::Rule(rule) => draw_rule(&mut content, page, rule),
                Item::Path(path) => draw_path(&mut content, page, path),
                Item::Shape(shape) => {
                    if let Some(prep) = shape_preps[at].as_ref() {
                        draw_page_shape(&mut content, page, shape, prep);
                    }
                }
            }
        }
        page.add_unshown(UnshownKind::ShapeFill, missing_fills);
        page.report.boxed = boxed;
        draw::push_content(&mut document, id, content.as_bytes())?;
    }
    page::save(document, true)
}

/// The glyphs the page's text draws in one face, with the characters each one stands for.
///
/// [`Drawn::glyphs`](crate::font::set::Drawn::glyphs) is the one statement of which characters a
/// glyph stands for — a unit's, not a character's — so the page's own embedding and the writer's
/// `/ToUnicode` map cannot disagree. It answers every face's glyphs at once, so the table is built
/// once per page rather than once per face the page drew in.
fn glyphs_by_face(page: &Page) -> BTreeMap<usize, Vec<(u16, Option<String>)>> {
    let mut faces: BTreeMap<usize, Vec<(u16, Option<String>)>> = BTreeMap::new();
    for item in &page.items {
        let Item::Text(text) = item else { continue };
        let Some(drawn) = text.drawn() else { continue };
        for (face, id, cluster) in drawn.glyphs(&text.text) {
            faces.entry(face).or_default().push((id, cluster));
        }
    }
    faces
}

/// Draw one run of text: the glyphs of every stretch the shaper placed, in the face that drew it,
/// and then what a character no face holds puts on the page — answering how many of the page's
/// missing-glyph boxes it drew.
#[expect(
    clippy::many_single_char_names,
    reason = "PDF's six matrix entries are named a to f, as the cm operator states them"
)]
fn draw_text(
    content: &mut String,
    fonts: &BTreeMap<usize, Font>,
    page: &Page,
    text: &Text,
) -> usize {
    if !Page::drawable(text) {
        return 0;
    }
    let Some(drawn) = text.drawn() else {
        return 0;
    };
    if let Some(transform) = text.geometry.transform {
        let (a, b, c, d, e, f) = text_matrix(&transform, page.geometry.height_pt);
        let _ = write!(
            content,
            "q {} {} {} {} {} {} cm ",
            draw::number(a),
            draw::number(b),
            draw::number(c),
            draw::number(d),
            draw::number(e),
            draw::number(f)
        );
    }
    let clipped = if let Some((left, right)) = text.clip_x {
        let top = text.geometry.baseline_pt - text.ascent().max(text.geometry.size_pt);
        let bottom = text.geometry.baseline_pt + text.descent().max(text.geometry.size_pt * 0.3);
        let width = (right - left).max(0.0);
        if width <= 0.0 {
            if text.geometry.transform.is_some() {
                let _ = writeln!(content, "Q");
            }
            return 0;
        }
        let _ = write!(
            content,
            "q {} {} {} {} re W n ",
            draw::number(left),
            draw::number(page.geometry.height_pt - bottom),
            draw::number(width),
            draw::number((bottom - top).max(0.0))
        );
        true
    } else {
        false
    };
    let characters: Vec<char> = text.text.chars().collect();
    for segment in &drawn.segments {
        let Some(font) = fonts.get(&segment.face) else {
            continue;
        };
        draw_segment(content, font, page, text, &characters, segment);
    }
    let boxes = draw_page_ink(content, fonts, page, text, &characters);
    if clipped {
        let _ = writeln!(content, "Q");
    }
    if text.geometry.transform.is_some() {
        let _ = writeln!(content, "Q");
    }
    boxes
}

/// The PDF matrix that applies a page-space transform about its centre, in PDF's y-up user space.
#[expect(
    clippy::many_single_char_names,
    reason = "PDF's six matrix entries are named a to f, as the cm operator states them"
)]
fn text_matrix(
    transform: &super::shape::Transform,
    page_height: f64,
) -> (f64, f64, f64, f64, f64, f64) {
    let fh = if transform.flip_h { -1.0 } else { 1.0 };
    let fv = if transform.flip_v { -1.0 } else { 1.0 };
    let (sin, cos) = transform.rotation_deg.to_radians().sin_cos();
    let cx = transform.centre_x;
    let cy = page_height - transform.centre_y;
    let a = fh * cos;
    let b = -fh * sin;
    let c = fv * sin;
    let d = fv * cos;
    let e = cx - a * cx - c * cy + transform.offset_x_pt;
    let f = cy - b * cx - d * cy - transform.offset_y_pt;
    (a, b, c, d, e, f)
}

/// Draw one stretch of a run in the face that shaped it, one `Tm` per glyph whose position differs
/// from the running pen and one `Tj` of the glyphs that continue it.
///
/// The pen is where the next glyph's own left edge stands if the glyphs continue each other: a
/// left-to-right stretch advances to the right of the glyph just drawn, and a right-to-left one to
/// its left, because the shaper answers a right-to-left run's glyphs in logical order and places
/// each one before the last. A glyph the shaper offset — a mark over its base — is one the pen does
/// not reach, so it is drawn at the face's own anchor rather than at the pen.
fn draw_segment(
    content: &mut String,
    font: &Font,
    page: &Page,
    text: &Text,
    characters: &[char],
    segment: &Segment,
) {
    let [red, green, blue] = text.style.colour;
    let colour = format!(
        "{} {} {}",
        draw::number(red),
        draw::number(green),
        draw::number(blue)
    );
    let _ = write!(
        content,
        "q {colour} rg BT /{} {} Tf ",
        font.key,
        draw::number(text.geometry.size_pt)
    );
    // The weight and the lean are the segment's own: a face that states bold is drawn with its own
    // bold member, and one that does not is stroked.
    if segment.synthetic_bold {
        let _ = write!(
            content,
            "{colour} RG 2 Tr {} w ",
            draw::number(text.geometry.size_pt * BOLD_STROKE)
        );
    }
    let shear = if segment.synthetic_italic {
        ITALIC_SHEAR
    } else {
        0.0
    };
    let units = f64::from(font.face.units_per_em());
    let right_to_left = !segment.level.is_multiple_of(2);
    let mut expected: Option<(f64, f64)> = None;
    let mut placed = (0.0, 0.0);
    let mut run: Vec<u16> = Vec::new();
    for glyph in &segment.glyphs {
        // A character no face holds is drawn by the page where it names a shape, and as nothing
        // where it is a blank: the page's own ink, not the font's. Every other glyph is the face's
        // own — its missing glyph, or the engine's box where the face states no missing glyph of its
        // own — and the font draws it at the missing glyph's advance.
        if characters
            .get(glyph.cluster)
            .is_some_and(|character| page_drawn(glyph.id, *character))
        {
            continue;
        }
        let x = text.geometry.x_pt + glyph.x_pt;
        let y = page.geometry.height_pt - (text.geometry.baseline_pt - glyph.y_pt);
        let advance = f64::from(font.face.advance(glyph.id)) * text.geometry.size_pt / units;
        // A `Tj` advances the pen to the right, so only a left-to-right stretch of glyphs that stand
        // exactly where the pen left them can be one run; a right-to-left glyph stands to the left of
        // the one before it and gets its own matrix.
        let continues = continues(right_to_left, expected, x, y);
        if !continues {
            if !run.is_empty() {
                write_run(content, &run, placed, shear);
                run.clear();
            }
            placed = (x, y);
        }
        run.push(
            font.subset
                .code_for(glyph.id, characters.get(glyph.cluster).copied()),
        );
        expected = Some(if right_to_left {
            (x - advance, y)
        } else {
            (x + advance, y)
        });
    }
    if !run.is_empty() {
        write_run(content, &run, placed, shear);
    }
    let _ = writeln!(content, "ET Q");
}

/// Whether the page draws the glyph itself rather than the font: a blank no face maps draws
/// nothing, and a character that names a shape is the shape that character names.
fn page_drawn(glyph: u16, character: char) -> bool {
    crate::font::blank(glyph, character) || (glyph == 0 && Shape::of(character).is_some())
}

/// Whether the glyph at `x`, `y` continues the run the pen left: a `Tj` advances the pen to the
/// right, so a right-to-left glyph never does, and a left-to-right one does exactly when it stands
/// where the pen left it.
fn continues(right_to_left: bool, expected: Option<(f64, f64)>, x: f64, y: f64) -> bool {
    !right_to_left
        && expected.is_some_and(|(at, down)| {
            (at - x).abs() <= super::page::FIT && (down - y).abs() <= super::page::FIT
        })
}

/// One `Tm` and one `Tj`: the glyphs that continue each other, drawn from where the first of them
/// stands.
fn write_run(content: &mut String, codes: &[u16], placed: (f64, f64), shear: f64) {
    let (x, y) = placed;
    let _ = writeln!(
        content,
        "1 0 {} 1 {} {} Tm <{}> Tj",
        draw::number(shear),
        draw::number(x),
        draw::number(y),
        draw::encode_codes(codes),
    );
}

/// Draw the page's own ink for a character no face holds — the shape the character names — and
/// answer how many of the page's characters the font draws as a missing-glyph box.
///
/// The box itself is the font's: the missing glyph of the face, or the engine's box that stands in
/// the subset's glyph 0 where the face states no missing glyph with an outline. Either takes the
/// missing glyph's advance, so nothing else on the line moves: the character after it stands where
/// the editor puts it. A blank no face maps draws nothing and is counted for nothing, and a shape
/// the page draws is not a missing-glyph box.
fn draw_page_ink(
    content: &mut String,
    fonts: &BTreeMap<usize, Font>,
    page: &Page,
    text: &Text,
    characters: &[char],
) -> usize {
    let Some(drawn) = text.drawn() else { return 0 };
    let mut boxes = 0;
    for segment in &drawn.segments {
        let Some(font) = fonts.get(&segment.face) else {
            continue;
        };
        let units = f64::from(font.face.units_per_em());
        for glyph in &segment.glyphs {
            if glyph.id != 0 {
                continue;
            }
            let Some(character) = characters.get(glyph.cluster) else {
                continue;
            };
            if crate::font::blank(glyph.id, *character) {
                continue;
            }
            if let Some(shape) = Shape::of(*character) {
                let advance =
                    f64::from(font.face.advance(glyph.id)) * text.geometry.size_pt / units;
                draw_shape(
                    content,
                    page,
                    text,
                    text.geometry.x_pt + glyph.x_pt + advance / 2.0,
                    shape,
                );
                continue;
            }
            if !text.missing {
                boxes += 1;
            }
        }
    }
    boxes
}

/// A character no face the set holds has a glyph for and that names a shape a page can draw: the
/// bullets and marks a document uses and a text face need not carry.
#[derive(Clone, Copy)]
enum Shape {
    /// A filled or hollow circle: `●`, `○`, `◦`.
    Circle,
    /// A filled square: `■`, `▪`.
    Square,
    /// A filled triangle: `▶`, `►`.
    Triangle,
}

impl Shape {
    /// The shape `character` names, or `None` when it names no shape this renderer draws.
    fn of(character: char) -> Option<Self> {
        match character {
            '\u{25CF}' | '\u{25CB}' | '\u{25E6}' | '\u{26AB}' => Some(Self::Circle),
            '\u{25A0}' | '\u{25AA}' | '\u{25FE}' | '\u{2B1B}' => Some(Self::Square),
            '\u{25B6}' | '\u{25BA}' | '\u{25B8}' => Some(Self::Triangle),
            _ => None,
        }
    }
}

/// How large a bullet or a mark is drawn, as a fraction of its run's size: a circle's radius, a
/// square's half side and a triangle's half width, which is what the same character occupies in a
/// face that carries it.
const MARK_FRACTION: f64 = 0.18;

/// How far above the baseline a bullet's centre sits, as a fraction of the run's size.
const MARK_RISE: f64 = 0.3;

/// Draw one mark as the shape it names, in the run's own colour.
fn draw_shape(content: &mut String, page: &Page, text: &Text, x: f64, shape: Shape) {
    let [red, green, blue] = text.style.colour;
    let colour = format!(
        "{} {} {}",
        draw::number(red),
        draw::number(green),
        draw::number(blue)
    );
    let radius = text.geometry.size_pt * MARK_FRACTION;
    let centre = x;
    let y =
        page.geometry.height_pt - (text.geometry.baseline_pt - text.geometry.size_pt * MARK_RISE);
    let _ = write!(content, "q {colour} rg ");
    match shape {
        Shape::Circle => {
            // Four cubic Béziers, with the control points a quarter circle's own curvature states.
            let control = radius * 0.552_284_8;
            let at = |x: f64, y: f64| format!("{} {}", draw::number(x), draw::number(y));
            let (right, left) = (centre + radius, centre - radius);
            let (top, bottom) = (y + radius, y - radius);
            let _ = write!(
                content,
                "{} m {} {} {} c {} {} {} c {} {} {} c {} {} {} c f",
                at(right, y),
                at(right, y + control),
                at(centre + control, top),
                at(centre, top),
                at(centre - control, top),
                at(left, y + control),
                at(left, y),
                at(left, y - control),
                at(centre - control, bottom),
                at(centre, bottom),
                at(centre + control, bottom),
                at(right, y - control),
                at(right, y),
            );
        }
        Shape::Square => {
            let _ = write!(
                content,
                "{} {} {} {} re f",
                draw::number(centre - radius),
                draw::number(y - radius),
                draw::number(radius * 2.0),
                draw::number(radius * 2.0),
            );
        }
        Shape::Triangle => {
            let _ = write!(
                content,
                "{} {} m {} {} l {} {} l h f",
                draw::number(centre - radius),
                draw::number(y - radius),
                draw::number(centre + radius),
                draw::number(y - radius),
                draw::number(centre),
                draw::number(y + radius),
            );
        }
    }
    let _ = writeln!(content, " Q");
}

/// Draw one stroked path: the geometry an equation's radicals, growing delimiters and group characters
/// are drawn as.
fn draw_path(content: &mut String, page: &Page, path: &Path) {
    let [red, green, blue] = path.colour;
    let at = |x: f64, y: f64| {
        format!(
            "{} {}",
            draw::number(path.x_pt + x),
            draw::number(page.geometry.height_pt - path.y_pt - y)
        )
    };
    let _ = write!(
        content,
        "q {} {} {} RG {} w 1 J 1 j ",
        draw::number(red),
        draw::number(green),
        draw::number(blue),
        draw::number(path.width_pt),
    );
    for segment in &path.segments {
        match *segment {
            PathSegment::Move(x, y) => {
                let _ = write!(content, "{} m ", at(x, y));
            }
            PathSegment::Line(x, y) => {
                let _ = write!(content, "{} l ", at(x, y));
            }
            PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                let _ = write!(content, "{} {} {} c ", at(x1, y1), at(x2, y2), at(x, y));
            }
        }
    }
    let _ = writeln!(content, "S Q");
}

/// Draw one filled rectangle.
fn draw_rule(content: &mut String, page: &Page, rule: &Rule) {
    let [red, green, blue] = rule.colour;
    let transform = rule
        .transform
        .as_ref()
        .map_or_else(String::new, |transform| {
            let (xx, xy, yx, yy, tx, ty) = text_matrix(transform, page.geometry.height_pt);
            format!(
                " {} {} {} {} {} {} cm",
                draw::number(xx),
                draw::number(xy),
                draw::number(yx),
                draw::number(yy),
                draw::number(tx),
                draw::number(ty)
            )
        });
    let _ = writeln!(
        content,
        "q{} {} {} {} rg {} {} {} {} re f Q",
        transform,
        draw::number(red),
        draw::number(green),
        draw::number(blue),
        draw::number(rule.x_pt),
        draw::number(page.geometry.height_pt - rule.y_pt - rule.height_pt),
        draw::number(rule.width_pt),
        draw::number(rule.height_pt),
    );
}

// ── shapes ─────────────────────────────────────────────────────────────────────────────────────

/// The resources one shape item needs on a page, prepared before the content stream is written.
struct ShapePrep {
    paths: Vec<PathPrep>,
    shadows: Vec<String>,
    reflections: Vec<ReflectionPrep>,
    missing: usize,
}

/// One reflection effect's alpha states: per path, one state per strip with the path's own fill
/// and stroke alpha composed with the strip's fade.
struct ReflectionPrep {
    strips: usize,
    paths: Vec<Vec<String>>,
}

/// The resources one sub-path needs.
struct PathPrep {
    fill: FillPrep,
    stroke: Option<String>,
}

/// The resource one fill needs.
enum FillPrep {
    None,
    Solid(String),
    Gradient(String, String),
    Picture(String, String),
}

/// The vocabulary's alpha quantisation levels, as a factor.
#[expect(
    clippy::cast_precision_loss,
    reason = "the vocabulary's alpha-step bound fits f64 exactly"
)]
fn alpha_steps() -> f64 {
    vocabulary().render.shape_alpha_steps_max as f64
}

/// Quantise an alpha share to its state level.
fn alpha_level(alpha: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=1 and scaled to a bounded integer"
    )]
    {
        (alpha.clamp(0.0, 1.0) * alpha_steps()).round() as u32
    }
}

/// The page resource name for the ExtGState `(fill alpha, stroke alpha)` states, adding it when it
/// is new.
fn state_key(
    document: &mut PdfDocument,
    page_id: lopdf::ObjectId,
    states: &mut BTreeMap<(u32, u32), String>,
    fill: f64,
    stroke: f64,
) -> Result<String, Failure> {
    let key = (alpha_level(fill), alpha_level(stroke));
    if let Some(existing) = states.get(&key) {
        return Ok(existing.clone());
    }
    let fill = f64::from(key.0) / alpha_steps();
    let stroke = f64::from(key.1) / alpha_steps();
    let object = draw::graphics_state(document, fill, Some(stroke));
    let name = draw::add_resource(document, page_id, "ExtGState", object, "GS")?;
    states.insert(key, name.clone());
    Ok(name)
}

/// One PDF real object.
#[expect(
    clippy::cast_possible_truncation,
    reason = "PDF reals are single precision"
)]
fn pdf_real(value: f64) -> lopdf::Object {
    lopdf::Object::Real(value as f32)
}

/// A PDF array of reals.
fn pdf_reals(values: &[f64]) -> lopdf::Object {
    lopdf::Object::Array(values.iter().copied().map(pdf_real).collect())
}

/// The PDF function type code for a stitching function.
const PDF_STITCHING_FUNCTION: i64 = 3;
/// The PDF shading type code for an axial shading.
const PDF_AXIAL_SHADING: i64 = 2;
/// The PDF shading type code for a radial shading.
const PDF_RADIAL_SHADING: i64 = 3;
/// The page resource name for a shading that paints `gradient` across `bbox` (page points, top-left
/// origin), adding the function and shading objects to `document`.
fn shading_key(
    document: &mut PdfDocument,
    page_id: lopdf::ObjectId,
    gradient: &Gradient,
    bbox: (f64, f64, f64, f64),
    page_height: f64,
) -> Result<Option<String>, Failure> {
    let mut stops: Vec<(f64, Ink)> = gradient.stops.clone();
    stops.sort_by(|one, other| one.0.total_cmp(&other.0));
    stops.dedup_by(|one, other| (one.0 - other.0).abs() < f64::EPSILON);
    if stops.len() < 2 {
        return Ok(None);
    }
    if stops[0].0 > 0.0 {
        let first = stops[0].1;
        stops.insert(0, (0.0, first));
    }
    if stops[stops.len() - 1].0 < 1.0 {
        let last = stops[stops.len() - 1].1;
        stops.push((1.0, last));
    }
    let mut functions = Vec::new();
    for pair in stops.windows(2) {
        let [red0, green0, blue0] = pair[0].1.colour;
        let [red1, green1, blue1] = pair[1].1.colour;
        let function =
            document.add_object(lopdf::Object::Dictionary(lopdf::Dictionary::from_iter([
                ("FunctionType", lopdf::Object::Integer(2)),
                ("Domain", pdf_reals(&[0.0, 1.0])),
                ("C0", pdf_reals(&[red0, green0, blue0])),
                ("C1", pdf_reals(&[red1, green1, blue1])),
                ("N", lopdf::Object::Integer(1)),
            ])));
        functions.push(lopdf::Object::Reference(function));
    }
    let bounds: Vec<f64> = stops[1..stops.len() - 1]
        .iter()
        .map(|(position, _)| *position)
        .collect();
    let mut encode = Vec::new();
    for _ in &functions {
        encode.push(0.0);
        encode.push(1.0);
    }
    let stitching = document.add_object(lopdf::Object::Dictionary(lopdf::Dictionary::from_iter([
        (
            "FunctionType",
            lopdf::Object::Integer(PDF_STITCHING_FUNCTION),
        ),
        ("Domain", pdf_reals(&[0.0, 1.0])),
        ("Functions", lopdf::Object::Array(functions)),
        ("Bounds", pdf_reals(&bounds)),
        ("Encode", pdf_reals(&encode)),
    ])));
    let (x, y, width, height) = bbox;
    let coords = match gradient.kind {
        GradientKind::Linear { angle_deg } => {
            let (sin, cos) = angle_deg.to_radians().sin_cos();
            let cx = x + width / 2.0;
            let cy = y + height / 2.0;
            let half = f64::midpoint(cos.abs() * width, sin.abs() * height);
            vec![
                cx - cos * half,
                page_height - (cy - sin * half),
                cx + cos * half,
                page_height - (cy + sin * half),
            ]
        }
        GradientKind::Path { cx, cy } => {
            let px = x + cx * width;
            let py = y + cy * height;
            let r = (0.5 * width.max(height)).max(0.001);
            vec![px, page_height - py, 0.0, px, page_height - py, r]
        }
    };
    let shading_type: i64 = match gradient.kind {
        GradientKind::Linear { .. } => PDF_AXIAL_SHADING,
        GradientKind::Path { .. } => PDF_RADIAL_SHADING,
    };
    let shading = document.add_object(lopdf::Object::Dictionary(lopdf::Dictionary::from_iter([
        ("ShadingType", lopdf::Object::Integer(shading_type)),
        ("ColorSpace", lopdf::Object::Name(b"DeviceRGB".to_vec())),
        ("Coords", pdf_reals(&coords)),
        ("Domain", pdf_reals(&[0.0, 1.0])),
        ("Function", lopdf::Object::Reference(stitching)),
        (
            "Extend",
            lopdf::Object::Array(vec![
                lopdf::Object::Boolean(true),
                lopdf::Object::Boolean(true),
            ]),
        ),
    ])));
    let key = draw::add_resource(document, page_id, "Shading", shading, "Shading")?;
    Ok(Some(key))
}

/// The bounding box of a path's flattened points, as left, top, width and height.
fn path_bounds(segments: &[PathSegment]) -> Option<(f64, f64, f64, f64)> {
    let paths = flatten(segments);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for path in &paths {
        for &(x, y) in path {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    (min_x.is_finite() && max_x > min_x && max_y > min_y).then_some((
        min_x,
        min_y,
        max_x - min_x,
        max_y - min_y,
    ))
}

/// Flatten a path into polylines of points, sampling every cubic curve.
#[expect(
    clippy::cast_precision_loss,
    reason = "a curve is sampled at a step count far below 2^53"
)]
fn flatten(segments: &[PathSegment]) -> Vec<Vec<(f64, f64)>> {
    let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    let mut at = (0.0, 0.0);
    for segment in segments {
        match *segment {
            PathSegment::Move(x, y) => {
                if !current.is_empty() {
                    paths.push(std::mem::take(&mut current));
                }
                current.push((x, y));
                at = (x, y);
            }
            PathSegment::Line(x, y) => {
                if current.is_empty() {
                    current.push(at);
                }
                current.push((x, y));
                at = (x, y);
            }
            PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                if current.is_empty() {
                    current.push(at);
                }
                let (x0, y0) = at;
                let curve_steps = vocabulary().render.shape_curve_steps_max;
                for step in 1..=curve_steps {
                    let t = step as f64 / curve_steps as f64;
                    let u = 1.0 - t;
                    let px = u * u * u * x0
                        + BEZIER * u * u * t * x1
                        + BEZIER * u * t * t * x2
                        + t * t * t * x;
                    let py = u * u * u * y0
                        + BEZIER * u * u * t * y1
                        + BEZIER * u * t * t * y2
                        + t * t * t * y;
                    current.push((px, py));
                }
                at = (x, y);
            }
        }
    }
    if !current.is_empty() {
        paths.push(current);
    }
    paths
}

/// The bounding box of every path of a shape, padded by `pad`.
fn shape_bounds(shape: &PageShape, pad: f64) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for path in &shape.paths {
        if let Some((x, y, width, height)) = path_bounds(&path.segments) {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + width);
            max_y = max_y.max(y + height);
        }
    }
    (min_x.is_finite() && max_x > min_x && max_y > min_y).then_some((
        min_x - pad,
        min_y - pad,
        max_x - min_x + pad * 2.0,
        max_y - min_y + pad * 2.0,
    ))
}

/// Prepare one shape item's resources on a page.
#[expect(
    clippy::cast_precision_loss,
    reason = "a reflection's strip index and count are bounded by the vocabulary's strip bound"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each fill kind and its page resources"
)]
fn prepare_shape(
    document: &mut PdfDocument,
    page_id: lopdf::ObjectId,
    shape: &PageShape,
    states: &mut BTreeMap<(u32, u32), String>,
    pictures: &mut super::picture::Cache,
) -> Result<ShapePrep, Failure> {
    let mut missing = 0_usize;
    let mut keys: Vec<(&Rc<Embedded>, super::page::PictureTreatment, String)> = Vec::new();
    let mut paths = Vec::with_capacity(shape.paths.len());
    for path in &shape.paths {
        let fill = match &path.fill {
            Fill::None => FillPrep::None,
            Fill::Solid(ink) => {
                let state = state_key(document, page_id, states, ink.alpha, ink.alpha)?;
                FillPrep::Solid(state)
            }
            Fill::Gradient(gradient) => {
                let alpha = gradient
                    .stops
                    .iter()
                    .map(|(_, ink)| ink.alpha)
                    .fold(1.0_f64, f64::min);
                let state = state_key(document, page_id, states, alpha, alpha)?;
                let bbox = (0.0, 0.0, path.space.frame.width, path.space.frame.height);
                if let Some(key) =
                    shading_key(document, page_id, gradient, bbox, path.space.frame.height)?
                {
                    FillPrep::Gradient(key, state)
                } else {
                    missing += 1;
                    FillPrep::None
                }
            }
            Fill::Picture {
                picture,
                alpha,
                fit,
                treatment,
                ..
            } => {
                let (width, height) = (path.space.frame.width, path.space.frame.height);
                if matches!(fit, PictureFit::Tile) && {
                    let (_, _, _, _, clipped) = tile_grid(picture, width, height);
                    clipped
                } {
                    missing += 1;
                }
                let key = if let Some((_, _, key)) =
                    keys.iter().find(|(held, held_treatment, _)| {
                        Rc::ptr_eq(held, picture) && held_treatment == treatment.as_ref()
                    }) {
                    key.clone()
                } else {
                    let object = pictures.embed(document, picture, treatment);
                    let key =
                        draw::add_resource(document, page_id, "XObject", object, "ShapeImage")?;
                    keys.push((picture, treatment.as_ref().clone(), key.clone()));
                    key
                };
                let state = state_key(document, page_id, states, *alpha, *alpha)?;
                FillPrep::Picture(key, state)
            }
        };
        let stroke = match &path.stroke {
            Some(stroke) => Some(state_key(
                document,
                page_id,
                states,
                stroke.ink.alpha,
                stroke.ink.alpha,
            )?),
            None => None,
        };
        paths.push(PathPrep { fill, stroke });
    }
    let mut shadows = Vec::new();
    let mut reflections = Vec::new();
    for effect in &shape.effects {
        match effect {
            Effect::Shadow { ink, .. } => {
                shadows.push(state_key(document, page_id, states, ink.alpha, ink.alpha)?);
            }
            Effect::Reflection {
                start_alpha,
                end_alpha,
                start_pos,
                end_pos,
                ..
            } => {
                let strip_count = vocabulary().render.shape_reflection_strips_max;
                let mut paths = Vec::with_capacity(shape.paths.len());
                for path in &shape.paths {
                    let fill_alpha = match &path.fill {
                        Fill::Solid(ink) => Some(ink.alpha),
                        Fill::Picture { alpha, .. } => Some(*alpha),
                        _ => None,
                    };
                    let stroke_alpha = path.stroke.as_ref().map(|stroke| stroke.ink.alpha);
                    if fill_alpha.is_none() && stroke_alpha.is_none() {
                        paths.push(Vec::new());
                        continue;
                    }
                    let mut states_for_path = Vec::with_capacity(strip_count);
                    for strip in 0..strip_count {
                        let t = (strip as f64 + 0.5) / strip_count as f64;
                        let fade =
                            reflection_alpha(*start_alpha, *end_alpha, *start_pos, *end_pos, t);
                        let fill = fill_alpha.map_or(fade, |alpha| fade * alpha);
                        let stroke = stroke_alpha.map_or(fill, |alpha| fade * alpha);
                        states_for_path.push(state_key(document, page_id, states, fill, stroke)?);
                    }
                    paths.push(states_for_path);
                }
                reflections.push(ReflectionPrep {
                    strips: strip_count,
                    paths,
                });
            }
        }
    }
    Ok(ShapePrep {
        paths,
        shadows,
        reflections,
        missing,
    })
}

/// A reflection's alpha at position `t` through its height.
fn reflection_alpha(start: f64, end: f64, start_pos: f64, end_pos: f64, t: f64) -> f64 {
    if t <= start_pos {
        return start;
    }
    if t >= end_pos || end_pos <= start_pos {
        return end;
    }
    start + (end - start) * ((t - start_pos) / (end_pos - start_pos))
}

/// Draw one shape item: its shadows, its body and its reflections.
fn draw_page_shape(content: &mut String, page: &Page, shape: &PageShape, prep: &ShapePrep) {
    let pad = shape
        .paths
        .iter()
        .filter_map(|path| path.stroke.as_ref().map(|stroke| stroke.width_pt))
        .fold(0.0_f64, f64::max)
        / 2.0;
    let mut shadow_at = 0_usize;
    for effect in &shape.effects {
        if let Effect::Shadow {
            ink,
            offset_x_pt,
            offset_y_pt,
        } = effect
        {
            let state = prep.shadows.get(shadow_at);
            shadow_at += 1;
            if let Some(state) = state {
                let moved: Vec<Vec<PathSegment>> = shape
                    .paths
                    .iter()
                    .map(|path| translated(&path.segments, *offset_x_pt, *offset_y_pt))
                    .collect();
                for (path, segments) in shape.paths.iter().zip(&moved) {
                    draw_silhouette(content, page, path, segments, *ink, state);
                }
            }
        }
    }
    for (path, path_prep) in shape.paths.iter().zip(&prep.paths) {
        draw_body_path(content, page, path, path_prep);
    }
    let mut reflection_at = 0_usize;
    for effect in &shape.effects {
        if let Effect::Reflection {
            offset_x_pt,
            offset_y_pt,
            ..
        } = effect
        {
            let states = prep.reflections.get(reflection_at);
            reflection_at += 1;
            if let (Some(states), Some(bbox)) = (states, shape_bounds(shape, pad)) {
                draw_reflection(
                    content,
                    page,
                    shape,
                    prep,
                    bbox,
                    *offset_x_pt,
                    *offset_y_pt,
                    states,
                );
            }
        }
    }
}

/// A copy of `segments` moved by `(dx, dy)`.
fn translated(segments: &[PathSegment], dx: f64, dy: f64) -> Vec<PathSegment> {
    segments
        .iter()
        .map(|segment| {
            let mut moved = *segment;
            moved.map(|x, y| (x + dx, y + dy));
            moved
        })
        .collect()
}

/// Draw a shadow silhouette: the path filled in the shadow's ink, or stroked when it has no fill.
fn draw_silhouette(
    content: &mut String,
    page: &Page,
    path: &ShapePath,
    segments: &[PathSegment],
    ink: Ink,
    state: &str,
) {
    let [red, green, blue] = ink.colour;
    let colour = format!(
        "{} {} {}",
        draw::number(red),
        draw::number(green),
        draw::number(blue)
    );
    if !matches!(path.fill, Fill::None) {
        let _ = write!(content, "q /{state} gs {colour} rg ");
        emit_segments(content, page.geometry.height_pt, segments);
        let _ = writeln!(content, "f Q");
    } else if let Some(stroke) = &path.stroke {
        let _ = write!(
            content,
            "q /{state} gs {colour} RG {} w ",
            draw::number(stroke.width_pt)
        );
        emit_segments(content, page.geometry.height_pt, segments);
        let _ = writeln!(content, "S Q");
    }
}

/// Draw one sub-path's fill and outline.
fn draw_body_path(content: &mut String, page: &Page, path: &ShapePath, prep: &PathPrep) {
    draw_fill(content, page, path, prep);
    if let Some(stroke) = &path.stroke
        && let Some(state) = &prep.stroke
    {
        draw_stroke(content, page, &path.segments, stroke, state);
    }
}

/// The tile count, natural tile size and whether the tile bound clipped a tiled picture fill.
#[expect(
    clippy::cast_precision_loss,
    reason = "a picture's pixel size is far below the range where f64 loses a whole number"
)]
fn tile_grid(picture: &Embedded, width: f64, height: f64) -> (f64, f64, f64, f64, bool) {
    let natural_w = (f64::from(picture.width()) * super::page::POINTS_PER_PIXEL).max(1.0);
    let natural_h = (f64::from(picture.height()) * super::page::POINTS_PER_PIXEL).max(1.0);
    let tile_limit = vocabulary().render.shape_tile_max as f64;
    let want_x = (width / natural_w).ceil().max(1.0);
    let want_y = (height / natural_h).ceil().max(1.0);
    let tiles_x = want_x.min(tile_limit);
    let tiles_y = want_y.min(tile_limit);
    (
        tiles_x,
        tiles_y,
        natural_w,
        natural_h,
        want_x > tile_limit || want_y > tile_limit,
    )
}

/// The affine PDF matrix mapping a rotated or flipped shape's local frame coordinates onto the page.
fn fill_space_matrix(space: FillSpace, page_height: f64) -> (f64, f64, f64, f64, f64, f64) {
    let frame = space.frame;
    let transform = space.transform;
    let [xx, xy, yx, yy] = matrix(transform.rotation_deg, transform.flip_h, transform.flip_v);
    let e = transform.centre_x
        + xx * (frame.x - transform.centre_x)
        + xy * (frame.y + frame.height - transform.centre_y)
        + transform.offset_x_pt;
    let f = page_height
        - transform.centre_y
        - yx * (frame.x - transform.centre_x)
        - yy * (frame.y + frame.height - transform.centre_y)
        - transform.offset_y_pt;
    (xx, -yx, -xy, yy, e, f)
}

/// Write the local-to-page transform for a rotated or flipped fill, when it has one. A reflection
/// mirrors that page transform about `bottom` and moves it by `(dx, dy)`.
#[expect(
    clippy::many_single_char_names,
    reason = "the six values are the PDF affine matrix's own names"
)]
fn write_fill_space(
    content: &mut String,
    space: FillSpace,
    page_height: f64,
    reflect: Option<(f64, f64, f64)>,
) {
    let (a, b, c, d, e, f) = fill_space_matrix(space, page_height);
    let (a, b, c, d, e, f) = match reflect {
        Some((dx, dy, bottom)) => {
            let mirror = 2.0 * (page_height - bottom) - dy;
            (a, -b, c, -d, e + dx, mirror - f)
        }
        None => (a, b, c, d, e, f),
    };
    let _ = write!(
        content,
        "{} {} {} {} {} {} cm ",
        draw::number(a),
        draw::number(b),
        draw::number(c),
        draw::number(d),
        draw::number(e),
        draw::number(f)
    );
}

/// Draw one sub-path's fill.
fn draw_fill(content: &mut String, page: &Page, path: &ShapePath, prep: &PathPrep) {
    if matches!(path.fill, Fill::None) || matches!(prep.fill, FillPrep::None) {
        return;
    }
    match (&path.fill, &prep.fill) {
        (Fill::Solid(ink), FillPrep::Solid(state)) => {
            let [r, g, b] = ink.colour;
            let _ = write!(
                content,
                "q /{state} gs {} {} {} rg ",
                draw::number(r),
                draw::number(g),
                draw::number(b)
            );
            emit_segments(content, page.geometry.height_pt, &path.segments);
            let _ = writeln!(content, "f Q");
        }
        (Fill::Gradient(_), FillPrep::Gradient(key, state)) => {
            let _ = write!(content, "q /{state} gs ");
            emit_segments(content, page.geometry.height_pt, &path.segments);
            let _ = write!(content, "W n ");
            write_fill_space(content, path.space, page.geometry.height_pt, None);
            let _ = writeln!(content, "/{key} sh Q");
        }
        (Fill::Picture { .. }, FillPrep::Picture(key, state)) => {
            let _ = write!(content, "q /{state} gs ");
            emit_segments(content, page.geometry.height_pt, &path.segments);
            let _ = write!(content, "W n ");
            draw_picture_fill(content, page, path, key, None);
            let _ = writeln!(content, "Q");
        }
        _ => {}
    }
}

/// Draw one picture fill inside the current clip: `place` maps the unit image square onto the
/// path's local frame, and a reflection mirrors that frame about `bottom` on the page and moves it
/// by `(dx, dy)`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "tile counts are clamped between one and the vocabulary's tile bound"
)]
fn draw_picture_fill(
    content: &mut String,
    page: &Page,
    path: &ShapePath,
    key: &str,
    reflect: Option<(f64, f64, f64)>,
) {
    let Fill::Picture {
        picture, crop, fit, ..
    } = &path.fill
    else {
        return;
    };
    let width = path.space.frame.width;
    let height = path.space.frame.height;
    let [left, top, right, below] = crop.unwrap_or([0.0; 4]);
    let across = (1.0 - left - right).max(0.001);
    let down = (1.0 - top - below).max(0.001);
    let mut place = |matrix: [f64; 6]| {
        let _ = write!(content, "q ");
        write_fill_space(content, path.space, page.geometry.height_pt, reflect);
        let [m00, m01, m10, m11, m20, m21] = matrix;
        let _ = writeln!(
            content,
            "{} {} {} {} {} {} cm /{} Do Q",
            draw::number(m00),
            draw::number(m01),
            draw::number(m10),
            draw::number(m11),
            draw::number(m20),
            draw::number(m21),
            key
        );
    };
    match fit {
        PictureFit::Stretch => {
            let sx = width / across;
            let sy = height / down;
            place([sx, 0.0, 0.0, sy, -left * sx, -below * sy]);
        }
        PictureFit::Tile => {
            let (tiles_x, tiles_y, tile_w, tile_h, _) = tile_grid(picture, width, height);
            for row in 0..tiles_y as usize {
                for column in 0..tiles_x as usize {
                    let tx = column as f64 * tile_w;
                    let ty = height - (row as f64 + 1.0) * tile_h;
                    place([tile_w, 0.0, 0.0, tile_h, tx, ty]);
                }
            }
        }
    }
}

/// Write a stroke's dash, cap, join and miter state, after the colour and width.
fn write_stroke_state(content: &mut String, stroke: &Stroke) {
    let cap = match stroke.cap {
        LineCap::Flat => 0,
        LineCap::Round => 1,
        LineCap::Square => 2,
    };
    let join = match stroke.join {
        LineJoin::Miter => 0,
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
    };
    let _ = write!(
        content,
        "{} J {} j {} M ",
        cap,
        join,
        draw::number(stroke.miter)
    );
    match &stroke.dash {
        Some(pairs) if !pairs.is_empty() => {
            let mut values = String::new();
            for (on, off) in pairs {
                values.push_str(&draw::number(*on));
                values.push(' ');
                values.push_str(&draw::number(*off));
                values.push(' ');
            }
            let _ = write!(content, "[{values}] 0 d ");
        }
        _ => {
            let _ = write!(content, "[] 0 d ");
        }
    }
}

/// Draw a path's outline: its compound parts and its arrowheads.
fn draw_stroke(
    content: &mut String,
    page: &Page,
    segments: &[PathSegment],
    stroke: &Stroke,
    state: &str,
) {
    let [r, g, b] = stroke.ink.colour;
    let color = format!(
        "{} {} {}",
        draw::number(r),
        draw::number(g),
        draw::number(b)
    );
    let _ = write!(
        content,
        "q /{state} gs {color} RG {} w ",
        draw::number(stroke.width_pt)
    );
    write_stroke_state(content, stroke);
    match stroke.compound {
        Compound::Single => {
            emit_segments(content, page.geometry.height_pt, segments);
            let _ = writeln!(content, "S Q");
        }
        compound => {
            let flattened = flatten(segments);
            for (offset, width) in compound_parts(compound, stroke.width_pt) {
                let _ = write!(content, "{} w ", draw::number(width));
                let offset_paths = offset_paths(&flattened, offset);
                for path in &offset_paths {
                    emit_polyline(content, page.geometry.height_pt, path);
                }
                let _ = writeln!(content, "S");
            }
            let _ = writeln!(content, "Q");
        }
    }
    draw_arrows(content, page, segments, stroke, state);
}

/// The parallel strokes a compound line form states: each offset from the centre line, and its
/// width.
fn compound_parts(compound: Compound, width: f64) -> Vec<(f64, f64)> {
    match compound {
        Compound::Single => vec![(0.0, width)],
        Compound::Double => vec![
            (-width / THIRDS, width / THIRDS),
            (width / THIRDS, width / THIRDS),
        ],
        Compound::ThickThin => vec![
            (-width / SIXTHS, width * 2.0 / THIRDS),
            (width / THIRDS, width / THIRDS),
        ],
        Compound::ThinThick => vec![
            (width / SIXTHS, width * 2.0 / THIRDS),
            (-width / THIRDS, width / THIRDS),
        ],
        Compound::Triple => vec![
            (-width * 2.0 / 5.0, width / 5.0),
            (0.0, width / 5.0),
            (width * 2.0 / 5.0, width / 5.0),
        ],
    }
}

/// Offset each flattened polyline sideways by `distance`, joining at the vertices.
fn offset_paths(paths: &[Vec<(f64, f64)>], distance: f64) -> Vec<Vec<(f64, f64)>> {
    if distance == 0.0 {
        return paths.to_vec();
    }
    let mut out = Vec::new();
    for points in paths {
        let mut clean: Vec<(f64, f64)> = Vec::new();
        for &point in points {
            if clean.last().is_none_or(|last| {
                (last.0 - point.0).abs() > f64::EPSILON || (last.1 - point.1).abs() > f64::EPSILON
            }) {
                clean.push(point);
            }
        }
        if clean.len() < 2 {
            continue;
        }
        let closed = clean.len() > 2
            && (clean[0].0 - clean[clean.len() - 1].0).abs() <= f64::EPSILON
            && (clean[0].1 - clean[clean.len() - 1].1).abs() <= f64::EPSILON;
        let count = if closed { clean.len() - 1 } else { clean.len() };
        let mut offset = Vec::with_capacity(count + 1);
        let normal = |dx: f64, dy: f64| (-dy, dx);
        for index in 0..count {
            let current = clean[index];
            let before = if closed || index > 0 {
                let previous = if index == 0 { count - 1 } else { index - 1 };
                normalize(clean[index], clean[previous])
            } else {
                normalize(clean[1], current)
            };
            let next = if !closed && index + 1 == count {
                before
            } else {
                normalize(clean[(index + 1) % count], current)
            };
            let before = normal(before.0, before.1);
            let next = normal(next.0, next.1);
            let nx = before.0 + next.0;
            let ny = before.1 + next.1;
            let length = (nx * nx + ny * ny).sqrt();
            let (nx, ny) = if length <= f64::EPSILON {
                next
            } else {
                (nx / length, ny / length)
            };
            let scale = distance / (nx * next.0 + ny * next.1).max(0.25);
            offset.push((current.0 + nx * scale, current.1 + ny * scale));
        }
        if closed {
            let first = offset[0];
            offset.push(first);
        }
        out.push(offset);
    }
    out
}

/// One point minus another, normalised.
fn normalize(from: (f64, f64), origin: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (from.0 - origin.0, from.1 - origin.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length <= f64::EPSILON {
        (0.0, 0.0)
    } else {
        (dx / length, dy / length)
    }
}

/// Draw a line's or connector's arrowheads at the ends of its sub-paths.
fn draw_arrows(
    content: &mut String,
    page: &Page,
    segments: &[PathSegment],
    stroke: &Stroke,
    state: &str,
) {
    if stroke.head.kind == ArrowType::None && stroke.tail.kind == ArrowType::None {
        return;
    }
    let paths = flatten(segments);
    let Some(first) = paths.first() else {
        return;
    };
    let Some(last) = paths.last() else {
        return;
    };
    if stroke.head.kind != ArrowType::None && first.len() >= 2 {
        let tip = first[0];
        let direction = normalize(tip, first[1]);
        draw_arrow(content, page, tip, direction, stroke.head, stroke, state);
    }
    if stroke.tail.kind != ArrowType::None && last.len() >= 2 {
        let tip = last[last.len() - 1];
        let direction = normalize(tip, last[last.len() - 2]);
        draw_arrow(content, page, tip, direction, stroke.tail, stroke, state);
    }
}

/// Draw one arrowhead at `tip`, pointing along `axis`.
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each arrowhead form, each writing its own path once"
)]
fn draw_arrow(
    content: &mut String,
    page: &Page,
    tip: (f64, f64),
    axis: (f64, f64),
    arrow: Arrow,
    stroke: &Stroke,
    state: &str,
) {
    let factor = |size: ArrowSize| match size {
        ArrowSize::Small => 2.0,
        ArrowSize::Medium => 3.0,
        ArrowSize::Large => 5.0,
    };
    let max = vocabulary().render.shape_arrow_pt_max;
    let length = (stroke.width_pt * factor(arrow.length)).min(max);
    let half_width = (stroke.width_pt * factor(arrow.width) / 2.0).min(max / 2.0);
    if length <= 0.0 || half_width <= 0.0 {
        return;
    }
    let perpendicular = (-axis.1, axis.0);
    let back = (tip.0 - axis.0 * length, tip.1 - axis.1 * length);
    let [r, g, b] = stroke.ink.colour;
    let color = format!(
        "{} {} {}",
        draw::number(r),
        draw::number(g),
        draw::number(b)
    );
    let point = |content: &mut String, p: (f64, f64)| {
        let _ = write!(
            content,
            "{} {} ",
            draw::number(p.0),
            draw::number(page.geometry.height_pt - p.1)
        );
    };
    match arrow.kind {
        ArrowType::None => {}
        ArrowType::Triangle => {
            let left = (
                back.0 + perpendicular.0 * half_width,
                back.1 + perpendicular.1 * half_width,
            );
            let right = (
                back.0 - perpendicular.0 * half_width,
                back.1 - perpendicular.1 * half_width,
            );
            let _ = write!(content, "q /{state} gs {color} rg ");
            point(content, tip);
            let _ = write!(content, "m ");
            point(content, left);
            let _ = write!(content, "l ");
            point(content, right);
            let _ = writeln!(content, "l f Q");
        }
        ArrowType::Stealth => {
            let left = (
                back.0 + perpendicular.0 * half_width,
                back.1 + perpendicular.1 * half_width,
            );
            let right = (
                back.0 - perpendicular.0 * half_width,
                back.1 - perpendicular.1 * half_width,
            );
            let notch = (tip.0 - axis.0 * length * 0.7, tip.1 - axis.1 * length * 0.7);
            let _ = write!(content, "q /{state} gs {color} rg ");
            point(content, tip);
            let _ = write!(content, "m ");
            point(content, left);
            let _ = write!(content, "l ");
            point(content, notch);
            let _ = write!(content, "l ");
            point(content, right);
            let _ = writeln!(content, "l f Q");
        }
        ArrowType::Diamond => {
            let mid = (tip.0 - axis.0 * length / 2.0, tip.1 - axis.1 * length / 2.0);
            let left = (
                mid.0 + perpendicular.0 * half_width,
                mid.1 + perpendicular.1 * half_width,
            );
            let right = (
                mid.0 - perpendicular.0 * half_width,
                mid.1 - perpendicular.1 * half_width,
            );
            let _ = write!(content, "q /{state} gs {color} rg ");
            point(content, tip);
            let _ = write!(content, "m ");
            point(content, left);
            let _ = write!(content, "l ");
            point(content, back);
            let _ = write!(content, "l ");
            point(content, right);
            let _ = writeln!(content, "l f Q");
        }
        ArrowType::Oval => {
            let centre = (tip.0 - axis.0 * length / 2.0, tip.1 - axis.1 * length / 2.0);
            let rx = length / 2.0;
            let ry = half_width;
            let k = 0.552_284_8;
            let point_on = |angle: f64| -> (f64, f64) {
                let (sin, cos) = angle.sin_cos();
                (
                    centre.0 + axis.0 * rx * cos + perpendicular.0 * ry * sin,
                    centre.1 + axis.1 * rx * cos + perpendicular.1 * ry * sin,
                )
            };
            let tangent = |angle: f64| -> (f64, f64) {
                let (sin, cos) = angle.sin_cos();
                (
                    -axis.0 * rx * sin + perpendicular.0 * ry * cos,
                    -axis.1 * rx * sin + perpendicular.1 * ry * cos,
                )
            };
            let _ = write!(content, "q /{state} gs {color} rg ");
            point(content, point_on(0.0));
            let _ = write!(content, "m ");
            let mut previous = 0.0;
            for quarter in 1..=4 {
                let angle = f64::from(quarter) * std::f64::consts::FRAC_PI_2;
                let p0 = point_on(previous);
                let t0 = tangent(previous);
                let p1 = point_on(angle);
                let t1 = tangent(angle);
                let c1 = (p0.0 + t0.0 * k, p0.1 + t0.1 * k);
                let c2 = (p1.0 - t1.0 * k, p1.1 - t1.1 * k);
                point(content, c1);
                point(content, c2);
                point(content, p1);
                let _ = write!(content, "c ");
                previous = angle;
            }
            let _ = writeln!(content, "f Q");
        }
        ArrowType::Arrow => {
            let left = (
                back.0 + perpendicular.0 * half_width,
                back.1 + perpendicular.1 * half_width,
            );
            let right = (
                back.0 - perpendicular.0 * half_width,
                back.1 - perpendicular.1 * half_width,
            );
            let _ = write!(
                content,
                "q /{state} gs {color} RG {} w 1 J 1 j ",
                draw::number(stroke.width_pt)
            );
            point(content, left);
            let _ = write!(content, "m ");
            point(content, tip);
            let _ = write!(content, "l ");
            point(content, right);
            let _ = writeln!(content, "l S Q");
        }
    }
}

/// Draw the reflected copy of a shape in fading strips below it.
#[expect(
    clippy::cast_precision_loss,
    reason = "a reflection's strip index and count are bounded by the vocabulary's strip bound"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "one reflection: the page, the shape, its resources, its bounds, the offset and strips"
)]
fn draw_reflection(
    content: &mut String,
    page: &Page,
    shape: &PageShape,
    prep: &ShapePrep,
    bbox: (f64, f64, f64, f64),
    dx: f64,
    dy: f64,
    states: &ReflectionPrep,
) {
    let (x, y, width, height) = bbox;
    let bottom = y + height;
    let reflected: Vec<Vec<PathSegment>> = shape
        .paths
        .iter()
        .map(|path| {
            path.segments
                .iter()
                .map(|segment| match *segment {
                    PathSegment::Move(px, py) => PathSegment::Move(px + dx, 2.0 * bottom - py + dy),
                    PathSegment::Line(px, py) => PathSegment::Line(px + dx, 2.0 * bottom - py + dy),
                    PathSegment::Curve(x1, y1, x2, y2, px, py) => PathSegment::Curve(
                        x1 + dx,
                        2.0 * bottom - y1 + dy,
                        x2 + dx,
                        2.0 * bottom - y2 + dy,
                        px + dx,
                        2.0 * bottom - py + dy,
                    ),
                })
                .collect()
        })
        .collect();
    let top = bottom + dy;
    let strips = states.strips;
    let step = height / strips.max(1) as f64;
    for index in 0..strips {
        let band_top = top + index as f64 * step;
        let band_bottom = band_top + step;
        let _ = write!(
            content,
            "q {} {} {} {} re W n ",
            draw::number(x + dx),
            draw::number(page.geometry.height_pt - band_bottom),
            draw::number(width),
            draw::number(step)
        );
        for (path_index, (path, segments)) in shape.paths.iter().zip(&reflected).enumerate() {
            let state = states
                .paths
                .get(path_index)
                .and_then(|path| path.get(index));
            if let Some(state) = state {
                let _ = write!(content, "/{state} gs ");
            }
            if let Fill::Solid(ink) = &path.fill {
                let [red, green, blue] = ink.colour;
                let _ = write!(
                    content,
                    "{} {} {} rg ",
                    draw::number(red),
                    draw::number(green),
                    draw::number(blue)
                );
                emit_segments(content, page.geometry.height_pt, segments);
                let _ = write!(content, "f ");
            }
            if let (
                Fill::Picture { .. },
                Some(PathPrep {
                    fill: FillPrep::Picture(key, _),
                    ..
                }),
            ) = (&path.fill, prep.paths.get(path_index))
            {
                let _ = write!(content, "q ");
                emit_segments(content, page.geometry.height_pt, segments);
                let _ = write!(content, "W n ");
                draw_picture_fill(content, page, path, key, Some((dx, dy, bottom)));
                let _ = write!(content, "Q ");
            }
            if let Some(stroke) = &path.stroke {
                let [red, green, blue] = stroke.ink.colour;
                let _ = write!(
                    content,
                    "{} {} {} RG {} w 1 J 1 j ",
                    draw::number(red),
                    draw::number(green),
                    draw::number(blue),
                    draw::number(stroke.width_pt)
                );
                emit_segments(content, page.geometry.height_pt, segments);
                let _ = write!(content, "S ");
            }
        }
        let _ = writeln!(content, "Q");
    }
}

/// Emit a path's segments in PDF's bottom-left coordinates.
fn emit_segments(content: &mut String, page_height: f64, segments: &[PathSegment]) {
    for segment in segments {
        match *segment {
            PathSegment::Move(x, y) => {
                let _ = write!(
                    content,
                    "{} {} m ",
                    draw::number(x),
                    draw::number(page_height - y)
                );
            }
            PathSegment::Line(x, y) => {
                let _ = write!(
                    content,
                    "{} {} l ",
                    draw::number(x),
                    draw::number(page_height - y)
                );
            }
            PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                let _ = write!(
                    content,
                    "{} {} {} {} {} {} c ",
                    draw::number(x1),
                    draw::number(page_height - y1),
                    draw::number(x2),
                    draw::number(page_height - y2),
                    draw::number(x),
                    draw::number(page_height - y)
                );
            }
        }
    }
}

/// Emit a flattened polyline as a path.
fn emit_polyline(content: &mut String, page_height: f64, points: &[(f64, f64)]) {
    for (index, &(x, y)) in points.iter().enumerate() {
        let operator = if index == 0 { 'm' } else { 'l' };
        let _ = write!(
            content,
            "{} {} {operator} ",
            draw::number(x),
            draw::number(page_height - y)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::font::Builder;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// A face of `family` that draws `a`, whose name table states `name` as its PostScript name: a
    /// document's face names itself, so the name is the document's own text and may be anything.
    fn face_named(family: &str, name: &str) -> Vec<u8> {
        let mut bytes = Builder::new(family)
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('a', 1)
            .build();
        let from: Vec<u8> = format!("{family}-Regular")
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        let to: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(
            from.len(),
            to.len(),
            "the replacement keeps the table's offsets"
        );
        let at = bytes
            .windows(from.len())
            .position(|window| window == from)
            .expect("the name table states the PostScript name");
        bytes[at..at + to.len()].copy_from_slice(&to);
        bytes
    }

    /// One run of `text` in the face `family`, drawn at ten points.
    fn run(text: &str, family: &str) -> Item {
        Item::Text(Text {
            text: text.to_string(),
            geometry: crate::render::page::TextGeometry {
                x_pt: 20.0,
                baseline_pt: 40.0,
                size_pt: 10.0,
                transform: None,
            },
            style: crate::render::page::TextStyle {
                bold: false,
                italic: false,
                colour: [0.0, 0.0, 0.0],
                spaced: false,
                named: crate::font::set::Named {
                    latin: Some(family.to_string()),
                    ..crate::font::set::Named::default()
                },
                direction: crate::font::order::Direction::Ltr,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
            },
            shape: None,
            reported: None,
            clip_x: None,
            word: None,
            symbols: Vec::new(),
            quiet: false,
            missing: false,
            events: Vec::new(),
        })
    }

    #[test]
    fn a_page_with_text_and_a_rule_draws_ink() {
        let faces = Faces::carried();
        let mut page = Page::new(200.0, 100.0);
        page.push_text(
            faces,
            Text {
                text: "Hello".to_string(),
                geometry: crate::render::page::TextGeometry {
                    x_pt: 20.0,
                    baseline_pt: 40.0,
                    size_pt: 18.0,
                    transform: None,
                },
                style: crate::render::page::TextStyle {
                    bold: false,
                    italic: false,
                    colour: [0.0, 0.0, 0.0],
                    spaced: false,
                    named: crate::font::set::Named::default(),
                    direction: crate::font::order::Direction::Ltr,
                    kerning: false,
                    ligatures: false,
                    letter_spacing_pt: 0.0,
                },
                shape: None,
                reported: None,
                clip_x: None,
                word: None,
                symbols: Vec::new(),
                quiet: false,
                missing: false,
                events: Vec::new(),
            },
        );
        page.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 10.0,
            width_pt: 180.0,
            height_pt: 2.0,
            colour: [0.5, 0.5, 0.5],
            transform: None,
            restate: None,
        }));
        let drawn = draw_pages(&mut [page], 1, 400, 3.0, faces).expect("a page renders");
        assert!(
            drawn.unsupported.listed.is_empty(),
            "the text needs no fallback"
        );
        let picture = drawn.pictures.into_iter().next().expect("one page");
        let PagePicture::Drawn(picture) = picture else {
            panic!("the page drew");
        };
        assert!(picture.width > 0 && picture.height > 0);
        assert!(
            picture.rgba.chunks(4).any(|pixel| pixel[0] < 128),
            "the page draws text and a rule, not blank paper"
        );
    }

    #[test]
    fn a_face_s_own_name_is_sanitised_into_the_page_s_resource_key() {
        // The PostScript name is document-controlled, and the page writes the key raw into its
        // content stream while lopdf escapes the same key in the resource dictionary: a name holding
        // a space, a `#`, a bracket or a newline would make the two disagree, and a newline would
        // forge a line the page never drew.
        let faces = Faces::of(vec![face_named("Hostile", "A #()\nBCDEFGHIJ")]);
        let mut page = Page::new(200.0, 100.0);
        let Item::Text(text) = run("a", "Hostile") else {
            panic!("a run is text");
        };
        page.push_text(&faces, text);
        let bytes = build(&mut [page], 1, &faces).expect("the page is built");
        let document = lopdf::Document::load_mem(&bytes).expect("a readable PDF");
        let page_id = *document.get_pages().values().next().expect("one page");
        let (resources, _) = document
            .get_page_resources(page_id)
            .expect("the page's resources");
        let fonts = match resources.and_then(|resources| resources.get(b"Font").ok()) {
            Some(lopdf::Object::Dictionary(fonts)) => fonts,
            other => panic!("the page states its font resources: {other:?}"),
        };
        let keys: Vec<String> = fonts
            .iter()
            .map(|(key, _)| String::from_utf8_lossy(key).into_owned())
            .collect();
        assert_eq!(keys, ["A_____BCDEFGHIJ"], "every other byte is replaced");

        let content = String::from_utf8_lossy(
            &document
                .get_page_content(page_id)
                .expect("the page's content stream"),
        )
        .into_owned();
        // The name the content stream selects is the resource dictionary's key, character for
        // character: the face's own name is the `/BaseFont`, which lopdf escapes where it is written.
        let selected: Vec<&str> = content
            .split_whitespace()
            .collect::<Vec<&str>>()
            .windows(3)
            .filter(|window| window[2] == "Tf")
            .map(|window| window[0])
            .collect();
        assert_eq!(selected, ["/A_____BCDEFGHIJ"], "{content:?}");
        // Every line is one the renderer wrote — the page's own `q`…`Q` around the drawing, and a
        // run's `Tf`, its stroke width, its `Tj` and the `Q` that closes it: a name that reached the
        // stream unescaped would add a line whose last token is none of these.
        for line in content.lines().filter(|line| !line.trim().is_empty()) {
            let operator = line.split_whitespace().next_back().unwrap_or_default();
            assert!(
                matches!(operator, "q" | "Q" | "Tf" | "w" | "Tj"),
                "the page drew a line no operator here states: {line:?}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the test samples fixed points inside the page's pixel bounds"
    )]
    fn a_rotated_shape_turns_its_gradient_fill() {
        use crate::render::page::{FillSpace, Frame, Item, Shape, Transform};
        let frame = Frame {
            x: 50.0,
            y: 25.0,
            width: 100.0,
            height: 50.0,
        };
        let transform = Transform {
            rotation_deg: 90.0,
            flip_h: false,
            flip_v: false,
            centre_x: 100.0,
            centre_y: 50.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        };
        let corners = [(50.0, 25.0), (150.0, 25.0), (150.0, 75.0), (50.0, 75.0)];
        let points: Vec<(f64, f64)> = corners
            .iter()
            .map(|(x, y)| transform.apply(*x, *y))
            .collect();
        let segments = vec![
            PathSegment::Move(points[0].0, points[0].1),
            PathSegment::Line(points[1].0, points[1].1),
            PathSegment::Line(points[2].0, points[2].1),
            PathSegment::Line(points[3].0, points[3].1),
            PathSegment::Line(points[0].0, points[0].1),
        ];
        let mut page = Page::new(200.0, 100.0);
        page.push(Item::Shape(Shape {
            paths: vec![ShapePath {
                segments,
                fill: Fill::Gradient(Gradient {
                    kind: GradientKind::Linear { angle_deg: 0.0 },
                    stops: vec![
                        (0.0, Ink::opaque([1.0, 0.0, 0.0])),
                        (1.0, Ink::opaque([0.0, 0.0, 1.0])),
                    ],
                }),
                stroke: None,
                space: FillSpace { frame, transform },
            }],
            effects: Vec::new(),
        }));
        let drawn =
            draw_pages(&mut [page], 1, 400, 4.0, Faces::carried()).expect("the page renders");
        let PagePicture::Drawn(picture) = drawn.pictures.into_iter().next().expect("one page")
        else {
            panic!("the page drew");
        };
        let sample = |x_pt: f64, y_pt: f64| -> [u8; 4] {
            let x = (x_pt / 200.0 * f64::from(picture.width)) as usize;
            let y = (y_pt / 100.0 * f64::from(picture.height)) as usize;
            let at = (y * picture.width as usize + x) * 4;
            picture.rgba[at..at + 4].try_into().expect("RGBA")
        };
        let top = sample(100.0, 5.0);
        let bottom = sample(100.0, 90.0);
        assert!(
            top[0] > top[2] + 40,
            "the gradient's first stop turns to the top: {top:?}"
        );
        assert!(
            bottom[2] > bottom[0] + 40,
            "the gradient's last stop turns to the bottom: {bottom:?}"
        );
    }

    #[test]
    fn a_compound_line_offsets_across_the_path() {
        let offset = offset_paths(&[vec![(0.0, 0.0), (10.0, 0.0)]], 2.0);
        assert_eq!(offset, vec![vec![(0.0, 2.0), (10.0, 2.0)]]);
    }

    #[test]
    fn a_right_to_left_glyph_gets_its_own_matrix() {
        // A `Tj` advances to the right, so two glyphs of a right-to-left run can never share one: the
        // second stands to the left of the first, and one string would draw it to the right.
        let left_to_right = Some((10.0, 5.0));
        assert!(continues(false, left_to_right, 10.0, 5.0));
        assert!(!continues(false, left_to_right, 12.0, 5.0), "the pen moved");
        assert!(!continues(true, left_to_right, 10.0, 5.0));
        assert!(!continues(false, None, 10.0, 5.0), "the first glyph");
    }
}
