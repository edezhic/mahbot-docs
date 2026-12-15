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
use std::sync::Arc;

use crate::font::set::{Event, Faces, Segment};
use crate::operation::Failure;
use crate::unshown::UnshownKind;
use crate::writing::pdf::{
    draw,
    font::{Face, Subset},
    page, picture,
};

use super::finish::{Drawn, PagePicture, Unsupported};
use super::page::{Path, PathSegment};
use super::{Image, Item, Page, Rule, Text};

/// How thick a bold run's stroke is, as a fraction of its size: a face that states no bold member is
/// stroked rather than selected.
const BOLD_STROKE: f64 = 0.04;

/// How far a simulated italic leans: the tangent of about twelve degrees.
const ITALIC_SHEAR: f64 = 0.21;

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
            for character in text.drawn.iter().flat_map(|drawn| &drawn.undrawn) {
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
    for page in pages.iter_mut().take(pictures_for) {
        let id = page::blank_page_sized(&mut document, page.width_pt, page.height_pt);
        page::add_page(&mut document, id)?;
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
        // A picture whose bytes no decoder here can read is that page's own gap: the page keeps
        // every other thing it draws, and the document is never refused over one picture.
        let mut images = Vec::new();
        for item in &page.items {
            if let Item::Image(image) = item {
                let name = format!("RasterImage{}", images.len() + 1);
                let key = picture::embed(&mut document, &image.picture, &name)
                    .ok()
                    .map(|object| draw::add_resource(&mut document, id, "XObject", object, &name))
                    .transpose()?;
                images.push(key);
            }
        }
        let missed = images.iter().filter(|key| key.is_none()).count();
        let mut content = String::new();
        let mut drawn = 0_usize;
        let mut boxed = 0_usize;
        for item in &page.items {
            match item {
                Item::Text(text) => boxed += draw_text(&mut content, &fonts, page, text),
                Item::Rule(rule) => draw_rule(&mut content, page, rule),
                Item::Path(path) => draw_path(&mut content, page, path),
                Item::Image(image) => {
                    let key = images.get(drawn).and_then(Option::as_ref);
                    drawn += 1;
                    if let Some(key) = key {
                        draw_image(&mut content, page, image, key);
                    }
                }
            }
        }
        page.boxed = boxed;
        draw::push_content(&mut document, id, content.as_bytes())?;
        page.add_unshown(UnshownKind::Picture, missed);
        // A picture no decoder here could read is not one of the pictures the page drew: the page's
        // description names the ones it shows, and the report names the one it does not.
        let mut at = 0_usize;
        page.items.retain(|item| match item {
            Item::Image(_) => {
                let drawn = images[at].is_some();
                at += 1;
                drawn
            }
            _ => true,
        });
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
        let Some(drawn) = &text.drawn else { continue };
        for (face, id, cluster) in drawn.glyphs(&text.text) {
            faces.entry(face).or_default().push((id, cluster));
        }
    }
    faces
}

/// Draw one run of text: the glyphs of every stretch the shaper placed, in the face that drew it,
/// and then what a character no face holds puts on the page — answering how many of the page's
/// missing-glyph boxes it drew.
fn draw_text(
    content: &mut String,
    fonts: &BTreeMap<usize, Font>,
    page: &Page,
    text: &Text,
) -> usize {
    if !Page::drawable(text) {
        return 0;
    }
    let Some(drawn) = &text.drawn else {
        return 0;
    };
    let characters: Vec<char> = text.text.chars().collect();
    for segment in &drawn.segments {
        let Some(font) = fonts.get(&segment.face) else {
            continue;
        };
        draw_segment(content, font, page, text, &characters, segment);
    }
    draw_page_ink(content, fonts, page, text, &characters)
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
    let [red, green, blue] = text.colour;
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
        draw::number(text.size_pt)
    );
    // The weight and the lean are the segment's own: a face that states bold is drawn with its own
    // bold member, and one that does not is stroked.
    if segment.synthetic_bold {
        let _ = write!(
            content,
            "{colour} RG 2 Tr {} w ",
            draw::number(text.size_pt * BOLD_STROKE)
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
    let mut placed: Option<(f64, f64)> = None;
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
        let x = text.x_pt + glyph.x_pt;
        let y = page.height_pt - (text.baseline_pt - glyph.y_pt);
        let advance = f64::from(font.face.advance(glyph.id)) * text.size_pt / units;
        // A `Tj` advances the pen to the right, so only a left-to-right stretch of glyphs that stand
        // exactly where the pen left them can be one run; a right-to-left glyph stands to the left of
        // the one before it and gets its own matrix.
        let continues = continues(right_to_left, expected, x, y);
        if !continues {
            if !run.is_empty() {
                write_run(content, &run, placed, shear);
                run.clear();
            }
            placed = Some((x, y));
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
fn write_run(content: &mut String, codes: &[u16], placed: Option<(f64, f64)>, shear: f64) {
    let (x, y) = placed.expect("a run of glyphs stands where its first one was placed");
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
    let Some(drawn) = &text.drawn else { return 0 };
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
                let advance = f64::from(font.face.advance(glyph.id)) * text.size_pt / units;
                draw_shape(
                    content,
                    page,
                    text,
                    text.x_pt + glyph.x_pt + advance / 2.0,
                    shape,
                );
                continue;
            }
            boxes += 1;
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
    let [red, green, blue] = text.colour;
    let colour = format!(
        "{} {} {}",
        draw::number(red),
        draw::number(green),
        draw::number(blue)
    );
    let radius = text.size_pt * MARK_FRACTION;
    let centre = x;
    let y = page.height_pt - (text.baseline_pt - text.size_pt * MARK_RISE);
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

/// Draw one picture, turned about its own centre when the document states a rotation.
fn draw_image(content: &mut String, page: &Page, image: &Image, key: &str) {
    let (width, height) = (image.width_pt, image.height_pt);
    let (centre_x, centre_y) = (
        image.x_pt + width / 2.0,
        page.height_pt - image.y_pt - height / 2.0,
    );
    let (sin, cos) = image.rotation_deg.to_radians().sin_cos();
    let _ = writeln!(
        content,
        "q {} {} {} {} {} {} cm 1 0 0 1 {} {} cm {} 0 0 {} 0 0 cm /{} Do Q",
        draw::number(cos),
        draw::number(sin),
        draw::number(-sin),
        draw::number(cos),
        draw::number(centre_x),
        draw::number(centre_y),
        draw::number(-width / 2.0),
        draw::number(-height / 2.0),
        draw::number(width),
        draw::number(height),
        key,
    );
}

/// Draw one stroked path: the geometry an equation's radicals, growing delimiters and group characters
/// are drawn as.
fn draw_path(content: &mut String, page: &Page, path: &Path) {
    let [red, green, blue] = path.colour;
    let at = |x: f64, y: f64| {
        format!(
            "{} {}",
            draw::number(path.x_pt + x),
            draw::number(page.height_pt - path.y_pt - y)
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
    let _ = writeln!(
        content,
        "q {} {} {} rg {} {} {} {} re f Q",
        draw::number(red),
        draw::number(green),
        draw::number(blue),
        draw::number(rule.x_pt),
        draw::number(page.height_pt - rule.y_pt - rule.height_pt),
        draw::number(rule.width_pt),
        draw::number(rule.height_pt),
    );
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
            x_pt: 20.0,
            baseline_pt: 40.0,
            size_pt: 10.0,
            bold: false,
            italic: false,
            colour: [0.0, 0.0, 0.0],
            width_pt: None,
            spaced: false,
            named: crate::font::set::Named {
                latin: Some(family.to_string()),
                ..crate::font::set::Named::default()
            },
            direction: crate::font::order::Direction::Ltr,
            kerning: false,
            ligatures: false,
            drawn: None,
            ascent_pt: 0.0,
            descent_pt: 0.0,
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
                x_pt: 20.0,
                baseline_pt: 40.0,
                size_pt: 18.0,
                bold: false,
                italic: false,
                colour: [0.0, 0.0, 0.0],
                width_pt: None,
                spaced: false,
                named: crate::font::set::Named::default(),
                direction: crate::font::order::Direction::Ltr,
                kerning: false,
                ligatures: false,
                drawn: None,
                ascent_pt: 0.0,
                descent_pt: 0.0,
            },
        );
        page.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 10.0,
            width_pt: 180.0,
            height_pt: 2.0,
            colour: [0.5, 0.5, 0.5],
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
