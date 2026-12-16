//! The neutral page a renderer builds, before it is rasterised.
//!
//! Every family's arm produces the same shape: a page size in points, the things drawn on it, and
//! the report of what was found and not drawn. The coordinates are the page's own, with the origin
//! at its top-left corner and y growing downward; the rasteriser turns them into the PDF model's
//! bottom-left origin. A page never states pixels: the picture's size is the rasteriser's one
//! decision for the whole document.
//!
//! A run of text is not measured here and never was: the page asks the set of faces for the glyphs
//! the run is drawn as, keeps them beside the run, and every later question — its width, the face
//! that drew it, the characters nothing could draw — is read from that answer rather than measured
//! again. A run moved from the box a header, a footer or a footnote was laid out in carries the
//! answer it was given there, so one run is shaped once however many pages it is drawn on.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::font::order::Direction;
use crate::font::set::{Drawn, Event, Faces, Named, Run};
use crate::unshown::{Unshown, UnshownKind};
use crate::vocabulary::vocabulary;
use crate::writing::image::Picture as Embedded;

/// A colour's three channels, each in `0.0..=1.0`.
pub(crate) type Colour = [f64; CHANNELS];

/// The channels a colour states: red, green and blue.
const CHANNELS: usize = 3;

/// The digits one byte of a colour is written in, and the base those digits are counted in.
const BYTE_DIGITS: usize = 2;
const HEX_RADIX: u32 = 16;

/// The points one English Metric Unit is worth: a point is 12 700 of them.
pub(crate) const EMU_PER_POINT: f64 = 12_700.0;
/// The points one pixel at 96 DPI states: 0.75.
pub(crate) const POINTS_PER_PIXEL: f64 = 0.75;

/// The black a page draws what states no colour of its own in.
pub(crate) const BLACK: Colour = [0.0, 0.0, 0.0];

/// The room a word may overrun the space it is placed in by and still count as fitting, in points:
/// a measured width and a stated box never agree to the last bit.
pub(crate) const FIT: f64 = 0.001;

/// The last of `opportunities` whose text fits, and the width it is drawn at: chosen from the running
/// totals `running` — `running[at]` is the advance of the text's first `at` characters, compared with
/// the room `room` — and confirmed by `measure`, which measures a prefix exactly and answers its
/// width and whether it fits. `fits` is the arm's own comparison — it holds the space before the word
/// and the edge the line is laid out to — so the totals cannot restate it in the last bit.
///
/// The running total is one shaping's own, so it can differ from the width the same characters are
/// measured at by the kerning pair, the ligature or the joining form the cut falls inside. It
/// therefore only proposes, and a line costs one measure of what is left of the word plus the ones
/// confirming the break it takes: the candidate is measured, the opportunities above it until one
/// does not fit, and the ones below it until one does.
///
/// Stopping at the first opportunity that does not fit rests on the text's invariant that a longer
/// prefix is never narrower than a shorter one, which a combining mark or a kerning pair can falsify.
/// Every prefix the walk measures is compared with the one measured before it — one of the same width,
/// which a character nothing draws gives, falsifies nothing — and where one is narrower, the exact scan
/// of the ones above decides instead. The prefixes beyond the first one that does not fit are taken on
/// the invariant's word: that is the cost a line pays instead of measuring the whole word.
pub(crate) fn last_break(
    opportunities: &BTreeSet<usize>,
    running: &[f64],
    room: f64,
    measure: impl Fn(usize) -> (f64, bool),
) -> Option<(usize, f64)> {
    let fitting = |at: usize| {
        let (width, fits) = measure(at);
        fits.then_some((at, width))
    };
    let Some(candidate) = opportunities
        .iter()
        .rev()
        .copied()
        .find(|at| running[*at] <= room)
    else {
        // No running total fits, so they are no guide: measure every opportunity, as a line with no
        // running total does.
        return opportunities.iter().rev().copied().find_map(fitting);
    };
    let below = || {
        opportunities
            .range(..candidate)
            .rev()
            .copied()
            .find_map(fitting)
    };
    let (width, fits) = measure(candidate);
    let mut last = fits.then_some((candidate, width));
    let mut previous = width;
    for at in opportunities.range(candidate + 1..).copied() {
        let (width, fits) = measure(at);
        if width < previous {
            // Narrower than the one before it, which the invariant forbids: measure the ones above
            // too, and keep the highest of those, this one and the ones below it.
            return opportunities
                .range(at + 1..)
                .rev()
                .copied()
                .find_map(fitting)
                .or(fits.then_some((at, width)))
                .or(last)
                .or_else(below);
        }
        previous = width;
        if !fits {
            break;
        }
        last = Some((at, width));
    }
    last.or_else(below)
}

/// Whether a part's own name states a vector drawing — EMF, WMF, SVG, PICT — which no rasteriser here
/// draws: the kind a report names as [`UnshownKind::Drawing`] rather than a picture whose bytes it
/// could not read.
///
/// The extensions are the reading's own list, so a part the reading calls a drawing is a drawing here
/// too and one part is never counted at two levels.
pub(crate) fn is_drawing(part: &str) -> bool {
    crate::support::has_extension(
        std::path::Path::new(part),
        crate::reading::DRAWING_EXTENSIONS,
    )
}

/// A colour from its hexadecimal digits, each channel in `0.0..=1.0`, and its alpha: six digits
/// for an opaque colour and eight for one whose last byte is its alpha. Anything else states no
/// colour this renderer can draw.
pub(crate) fn rgba(value: Option<&str>) -> Option<(Colour, f64)> {
    let digits = value?.trim();
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let (offset, has_alpha) = match digits.len() {
        length if length == CHANNELS * BYTE_DIGITS => (1, false),
        length if length == (CHANNELS + 1) * BYTE_DIGITS => (0, true),
        _ => return None,
    };
    let value = u32::from_str_radix(digits, HEX_RADIX).ok()?;
    let bytes = value.to_be_bytes();
    let channel = |byte: u8| f64::from(byte) / f64::from(u8::MAX);
    let colour = [
        channel(bytes[offset]),
        channel(bytes[offset + 1]),
        channel(bytes[offset + 2]),
    ];
    let alpha = if has_alpha {
        channel(bytes[CHANNELS])
    } else {
        1.0
    };
    Some((colour, alpha))
}

/// A colour from its hexadecimal digits, each channel in `0.0..=1.0`: six digits for a colour and
/// eight for one with an alpha channel, which is dropped. Anything else — a theme reference, `auto`,
/// a name — states no colour this renderer can draw.
pub(crate) fn colour(value: Option<&str>) -> Option<Colour> {
    rgba(value).map(|(colour, _)| colour)
}

/// One page, in the document's own points.
pub(crate) struct Page {
    /// The page's number in the document, counted from one, or `None` for the next page in order: a
    /// file whose page tree names a page this renderer could not produce keeps its later pages'
    /// numbers, so a page is never presented as the one before it.
    pub(crate) number: Option<usize>,
    /// What the picture is a picture of, when the document names it — a deck's slide, a workbook's
    /// sheet and its page within it. `None` for a Word or PDF page, whose number states it.
    pub(crate) source: Option<String>,
    /// The page's width, in points.
    pub(crate) width_pt: f64,
    /// Its height, in points.
    pub(crate) height_pt: f64,
    /// The things drawn on it, in drawing order.
    pub(crate) items: Vec<Item>,
    /// What was found on it and not drawn, counted per kind.
    pub(crate) unshown: Unshown,
    /// Lines the renderer states directly rather than through a kind: a column wider than the
    /// printable area, a run past the page's edge, a truncation.
    pub(crate) stated: Vec<String>,
    /// Lines that state what this page *did* draw where the document stated it differently — a run
    /// drawn at a smaller size, an anchor resolved to the text's own place. They are this page's
    /// notes, answered with it; a flow over a box builds a page of its own, so the box's notes join
    /// the page the box is carried onto. What a run found about the face it was drawn in is stated
    /// from [`Page::events`], and a fact about the whole document — a justified paragraph drawn
    /// flush left — is counted here and stated once in the document's notes.
    pub(crate) notes: Vec<String>,
    /// The things past the page's item bound, counted so the report can name them.
    pub(crate) dropped: usize,
    /// The placeholders this page drew in a default area because no part stated their frame. A note
    /// of the document's rather than a loss — the page drew what the document stated — so they are
    /// counted here and stated once, with the document's other notes.
    defaulted: usize,
    /// The runs on this page that another line of the report already names as falling outside it — a
    /// value in a column the sheet states wider than the printable area — so the finishing pass does
    /// not name the same loss twice. Counted only for a run that really reaches past the page's side,
    /// by [`Page::past_side`], so the count is exactly what the finishing pass would otherwise name.
    named_outside: usize,
    /// The characters the page drew as a missing-glyph box of its own — the face's missing glyph or
    /// the engine's box, drawn for a character no face the set held draws. A shape the character
    /// names is ink of the page's and not a box, and a blank no face maps draws nothing; both are
    /// counted for nothing. Counted where the page's ink is laid, so a run the page does not draw and
    /// a face it could not embed add nothing.
    pub(crate) boxed: usize,
    /// Whether a paragraph drawn on this page is justified and drawn flush left: a fact about the
    /// document rather than about the page, so the page only counts it and the document's notes
    /// state it once.
    pub(crate) justified: bool,
    /// The ids of the faces this page's runs drew text in, in first-use order, deduplicated — every
    /// one of them, including those past the bound.
    face_ids: Vec<usize>,
    /// How many of [`Page::face_ids`] the page draws: the bound
    /// [`faces_per_page_max`](crate::vocabulary::RenderBounds::faces_per_page_max) is applied to
    /// these ids, and the rest are the faces the report names as not drawn.
    drawn: usize,
    /// The families the answer names, in first-use order, once each: a page drawing regular and bold
    /// members of one family drew one family, and the answer says so.
    pub(crate) faces: Vec<String>,
    /// What the runs on this page said about the faces they were drawn in, deduplicated: the facts
    /// true of the whole document are stated once in its notes, and the ones about this page's own
    /// text in the page's.
    pub(crate) events: Vec<Event>,
    /// The items each equation placed, with the baseline it stands on: a page count that widens its
    /// line moves everything the equation drew with the text beside it.
    equations: Vec<(std::ops::Range<usize>, f64)>,
    /// What is left of the page's face-choice bound: the candidates its runs may ask before the
    /// characters they would have drawn are named undrawn. It is
    /// [`items_max_per_page`](crate::vocabulary::RenderBounds::items_max_per_page), spent by each
    /// unit's walk for the candidates that walk asked; a unit the document's keep already decided
    /// asks none, and a line's measurement spends it as its drawing does.
    ///
    /// Shared with the pages a box builds for its own text — a cell, a header, a footer, a footnote —
    /// because that text is carried onto this page and the work spent is this page's. A cell, because
    /// a measurement takes the page by shared reference and still spends the bound.
    face_choice: std::rc::Rc<std::cell::Cell<usize>>,
    /// How many times the page measured a run of text. Fitting a line into its column is what
    /// measures text, so this is the work a page spends laying its text out; it is shared with the
    /// pages a box builds, as the face-choice bound is, because that text is carried onto this page.
    #[cfg(test)]
    measures: std::rc::Rc<std::cell::Cell<usize>>,
}

/// A colour with the alpha the document states for it: each channel and the alpha in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink {
    pub(crate) colour: Colour,
    pub(crate) alpha: f64,
}

impl Ink {
    /// An opaque colour.
    pub(crate) fn opaque(colour: Colour) -> Self {
        Self { colour, alpha: 1.0 }
    }
}

/// How a stroke ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineCap {
    Flat,
    Round,
    Square,
}

/// How a stroke joins two segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineJoin {
    Miter,
    Round,
    Bevel,
}

/// The compound line forms DrawingML states: one line, two, or three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compound {
    Single,
    Double,
    ThickThin,
    ThinThick,
    Triple,
}

/// The arrowhead forms a line or a connector states, at either end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrowType {
    None,
    Triangle,
    Stealth,
    Diamond,
    Oval,
    Arrow,
}

/// How large an arrowhead is drawn along its axis and across it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrowSize {
    Small,
    Medium,
    Large,
}

/// One arrowhead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Arrow {
    pub(crate) kind: ArrowType,
    pub(crate) width: ArrowSize,
    pub(crate) length: ArrowSize,
}

impl Arrow {
    /// An end with no arrowhead.
    pub(crate) fn none() -> Self {
        Self {
            kind: ArrowType::None,
            width: ArrowSize::Medium,
            length: ArrowSize::Medium,
        }
    }
}

/// One outline: its width, colour, dash, ends and compound form, in points.
#[derive(Clone, Debug)]
pub(crate) struct Stroke {
    pub(crate) ink: Ink,
    pub(crate) width_pt: f64,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) miter: f64,
    /// The dash pattern as alternating on and off lengths in points; `None` for a solid line.
    pub(crate) dash: Option<Vec<(f64, f64)>>,
    pub(crate) compound: Compound,
    pub(crate) head: Arrow,
    pub(crate) tail: Arrow,
}

impl Stroke {
    /// A single solid stroke of `ink`.
    pub(crate) fn solid(ink: Ink, width_pt: f64) -> Self {
        Self {
            ink,
            width_pt,
            cap: LineCap::Flat,
            join: LineJoin::Miter,
            miter: 8.0,
            dash: None,
            compound: Compound::Single,
            head: Arrow::none(),
            tail: Arrow::none(),
        }
    }
}

/// How a gradient runs across the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GradientKind {
    /// A linear gradient at an angle clockwise from the page's x axis, in degrees.
    Linear { angle_deg: f64 },
    /// A gradient that follows the shape's own outline, centred at `(cx, cy)`, as fractions of the
    /// shape's frame; the page description draws it as a radial gradient centred there.
    Path { cx: f64, cy: f64 },
}

/// A gradient's stops, in order of position `0.0..=1.0`.
#[derive(Clone, Debug)]
pub(crate) struct Gradient {
    pub(crate) kind: GradientKind,
    pub(crate) stops: Vec<(f64, Ink)>,
}

/// A picture fill's crop, as fractions removed from each side: left, top, right, bottom.
pub(crate) type Crop = [f64; 4];

/// How a picture fill is placed inside the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PictureFit {
    /// Stretched across the shape.
    Stretch,
    /// Tiled at its own size, repeated.
    Tile,
}

/// What fills a shape.
#[derive(Clone, Debug)]
pub(crate) enum Fill {
    None,
    Solid(Ink),
    Gradient(Gradient),
    Picture {
        picture: Rc<Embedded>,
        crop: Option<Crop>,
        fit: PictureFit,
        alpha: f64,
    },
}

/// A visual effect the page can approximate as far as a PDF page description allows.
#[derive(Clone, Debug)]
pub(crate) enum Effect {
    /// An outer shadow: the shape's silhouette, offset and painted in the shadow's ink.
    Shadow {
        ink: Ink,
        offset_x_pt: f64,
        offset_y_pt: f64,
    },
    /// A reflection: a flipped copy below the shape whose alpha fades between the two bounds.
    Reflection {
        offset_x_pt: f64,
        offset_y_pt: f64,
        start_alpha: f64,
        end_alpha: f64,
        start_pos: f64,
        end_pos: f64,
    },
}

impl Effect {
    /// The effect's offset from the shape, in points.
    pub(crate) fn offsets_mut(&mut self) -> (&mut f64, &mut f64) {
        match self {
            Self::Shadow {
                offset_x_pt,
                offset_y_pt,
                ..
            }
            | Self::Reflection {
                offset_x_pt,
                offset_y_pt,
                ..
            } => (offset_x_pt, offset_y_pt),
        }
    }
}

/// A 2x2 linear matrix as `[a, b, c, d]`.
pub(crate) type Matrix = [f64; 4];

/// The 2x2 matrix a rotation and flip state, mapping `(x, y)` to `(a x + b y, c x + d y)`.
pub(crate) fn matrix(rotation_deg: f64, flip_h: bool, flip_v: bool) -> Matrix {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let sx = if flip_h { -1.0 } else { 1.0 };
    let sy = if flip_v { -1.0 } else { 1.0 };
    [sx * cos, -sy * sin, sx * sin, sy * cos]
}

/// A shape's rotation and flip about its frame's centre, in points on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transform {
    /// Clockwise turn in degrees.
    pub(crate) rotation_deg: f64,
    pub(crate) flip_h: bool,
    pub(crate) flip_v: bool,
    pub(crate) centre_x: f64,
    pub(crate) centre_y: f64,
}

impl Transform {
    /// Whether this transform moves nothing.
    pub(crate) fn is_identity(&self) -> bool {
        self.rotation_deg == 0.0 && !self.flip_h && !self.flip_v
    }

    /// Map one point of the page through this transform.
    pub(crate) fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [xx, xy, yx, yy] = matrix(self.rotation_deg, self.flip_h, self.flip_v);
        let dx = x - self.centre_x;
        let dy = y - self.centre_y;
        (
            self.centre_x + xx * dx + xy * dy,
            self.centre_y + yx * dx + yy * dy,
        )
    }

    /// Map a vector through the transform's linear part.
    pub(crate) fn vector(&self, dx: f64, dy: f64) -> (f64, f64) {
        let [xx, xy, yx, yy] = matrix(self.rotation_deg, self.flip_h, self.flip_v);
        (xx * dx + xy * dy, yx * dx + yy * dy)
    }
}

/// One thing drawn on a page.
pub(crate) enum Item {
    /// A run of text, placed at its baseline.
    Text(Text),
    /// A filled rectangle: a table border, a cell fill, a rule.
    Rule(Rule),
    /// A picture, at its own box.
    Image(Image),
    /// A stroked path: the geometry an equation's radicals, growing delimiters and group characters
    /// are drawn as.
    Path(Path),
    /// A shape: its filled and stroked sub-paths, with the effects the document states for it.
    Shape(Shape),
}

/// One shape drawn on a page: its sub-paths in absolute page coordinates, and its effects.
#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub(crate) paths: Vec<ShapePath>,
    pub(crate) effects: Vec<Effect>,
}

/// The original frame and shape transform a path's fill is placed in, so a gradient or picture fill
/// turns and scales with the shape.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FillSpace {
    pub(crate) frame: Frame,
    pub(crate) transform: Transform,
}

/// One sub-path of a shape, in absolute page coordinates with the top-left origin.
#[derive(Clone, Debug)]
pub(crate) struct ShapePath {
    pub(crate) segments: Vec<PathSegment>,
    pub(crate) fill: Fill,
    pub(crate) stroke: Option<Stroke>,
    pub(crate) space: FillSpace,
}

impl Shape {
    /// Move every point of the shape by `(dx, dy)`.
    pub(crate) fn move_by(&mut self, dx: f64, dy: f64) {
        for path in &mut self.paths {
            for segment in &mut path.segments {
                segment.map(|x, y| (x + dx, y + dy));
            }
            path.space.frame.x += dx;
            path.space.frame.y += dy;
            path.space.transform.centre_x += dx;
            path.space.transform.centre_y += dy;
        }
    }
}

/// One stroked path, in points from the page's top-left corner.
#[derive(Clone)]
pub(crate) struct Path {
    pub(crate) x_pt: f64,
    pub(crate) y_pt: f64,
    /// The width the stroke is drawn at, in points.
    pub(crate) width_pt: f64,
    pub(crate) colour: Colour,
    /// The path's own segments, from its origin.
    pub(crate) segments: Vec<PathSegment>,
}

/// One step of a stroked path, in points from the path's origin.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PathSegment {
    Move(f64, f64),
    Line(f64, f64),
    /// A cubic Bézier: its two control points and its end.
    Curve(f64, f64, f64, f64, f64, f64),
}

impl PathSegment {
    /// Map every point of the segment through `point`.
    pub(crate) fn map(&mut self, point: impl Fn(f64, f64) -> (f64, f64)) {
        match self {
            Self::Move(x, y) | Self::Line(x, y) => (*x, *y) = point(*x, *y),
            Self::Curve(x1, y1, x2, y2, x, y) => {
                (*x1, *y1) = point(*x1, *y1);
                (*x2, *y2) = point(*x2, *y2);
                (*x, *y) = point(*x, *y);
            }
        }
    }
}

/// One run of text, in points.
#[expect(
    clippy::struct_field_names,
    reason = "a text run's own characters are its text"
)]
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a run states four independent settings, and each is the document's own bit"
)]
pub(crate) struct Text {
    /// The characters.
    pub(crate) text: String,
    /// The left edge of the run, from the page's left edge.
    pub(crate) x_pt: f64,
    /// The baseline, from the page's top edge.
    pub(crate) baseline_pt: f64,
    /// The run's size.
    pub(crate) size_pt: f64,
    /// Whether the document states it bold.
    pub(crate) bold: bool,
    /// Whether the document states it italic.
    pub(crate) italic: bool,
    /// Its fill colour, each channel in `0.0..=1.0`.
    pub(crate) colour: Colour,
    /// The width it is drawn at, in points, from the glyphs it is drawn with — the same answer its
    /// line breaking used, so the report never measures a run twice. `None` until it is placed,
    /// which is what tells [`Page::push`] to shape it; a run moved from the box a header, a footer
    /// or a footnote was laid out in carries the width it was measured at there.
    pub(crate) width_pt: Option<f64>,
    /// Whether the page states a space before it: two runs the document separates are two words
    /// however narrow the gap between them, which a spreadsheet's adjacent cells always are — and a
    /// mark set over or under its base stands beside the base in the line's text rather than glued to
    /// it, so the word the base states stays a word.
    pub(crate) spaced: bool,
    /// The faces the document states for this run, by slot: its Latin face, its East Asian face and
    /// its complex-script face, with the theme's own names resolved where it names a theme
    /// reference. A slot it states none for takes its Latin name, and a run that states none at all
    /// is asked for the stated default.
    pub(crate) named: Named,
    /// The direction the paragraph this run stands in runs: what the document states for it, else
    /// the first strong character's. It decides the order the run's characters are drawn in.
    pub(crate) direction: Direction,
    /// Whether the document states its kerning on.
    pub(crate) kerning: bool,
    /// Whether the document states its ligatures on.
    pub(crate) ligatures: bool,
    /// The glyphs the run was drawn as, once it is placed: its stretches in the faces that drew
    /// them, the characters no face could draw, and what the choice said about itself. `None`
    /// until [`Page::push`] shapes the run, which it does only for a run that carries no width.
    pub(crate) drawn: Option<Drawn>,
    /// The tallest face the run drew with, above the baseline, in points.
    pub(crate) ascent_pt: f64,
    /// ... and below it, in points, positive downwards.
    pub(crate) descent_pt: f64,
    /// The transform the text is drawn under, when it belongs to a rotated or flipped shape.
    pub(crate) transform: Option<Transform>,
}

impl Text {
    /// What this run asks the set for: its characters, the faces it names by slot, its weight and
    /// slant, the paragraph's direction, and its kerning and ligatures.
    ///
    /// One place decides what a run asks for, so the measurement a line breaker makes and the
    /// drawing the page does can never ask for two different things.
    pub(crate) fn run(&self) -> Run<'_> {
        Run {
            text: &self.text,
            named: &self.named,
            bold: self.bold,
            italic: self.italic,
            direction: self.direction,
            kerning: self.kerning,
            ligatures: self.ligatures,
        }
    }
}

/// Move one thing sideways by `dx`: a run keeps its baseline, a rule or a path keeps its top.
fn moved(item: &mut Item, dx: f64) {
    match item {
        Item::Text(text) => {
            text.x_pt += dx;
            if let Some(transform) = &mut text.transform {
                transform.centre_x += dx;
            }
        }
        Item::Rule(rule) => rule.x_pt += dx,
        Item::Image(image) => image.x_pt += dx,
        Item::Path(path) => path.x_pt += dx,
        Item::Shape(_) => {}
    }
}

/// What one run's answer says the page must note: the faces it drew in, and the events it states
/// that the page has not recorded yet.
fn noted(drawn: Option<&Drawn>, recorded: &[Event]) -> (Vec<usize>, Vec<Event>) {
    let Some(drawn) = drawn else {
        return (Vec::new(), Vec::new());
    };
    let mut events: Vec<Event> = Vec::new();
    for event in &drawn.events {
        if !recorded.contains(event) && !events.contains(event) {
            events.push(event.clone());
        }
    }
    (
        drawn.segments.iter().map(|segment| segment.face).collect(),
        events,
    )
}

/// Shape one run in `faces`: the glyphs it is drawn as, its width, and the tallest face's ascent and
/// descent. One place shapes a run, so [`Page::push`] and [`Page::restate`] cannot disagree, and the
/// page's face-choice bound is spent here, where the page's own text is drawn.
fn shape(faces: &Faces, text: &mut Text, work: &mut usize) {
    let drawn = faces.draw_within(&text.run(), text.size_pt, work);
    text.width_pt = Some(drawn.width);
    text.ascent_pt = drawn
        .segments
        .iter()
        .map(|segment| segment.ascent_pt)
        .fold(0.0, f64::max);
    text.descent_pt = drawn
        .segments
        .iter()
        .map(|segment| segment.descent_pt)
        .fold(0.0, f64::max);
    text.drawn = Some(drawn);
}

/// A filled rectangle, in points from the page's top-left corner.
#[derive(Clone, Debug)]
pub(crate) struct Rule {
    pub(crate) x_pt: f64,
    pub(crate) y_pt: f64,
    pub(crate) width_pt: f64,
    pub(crate) height_pt: f64,
    pub(crate) colour: Colour,
}

/// A rectangle in points from the page's top-left corner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// A picture, in points from the page's top-left corner.
pub(crate) struct Image {
    pub(crate) x_pt: f64,
    pub(crate) y_pt: f64,
    pub(crate) width_pt: f64,
    pub(crate) height_pt: f64,
    /// Its turn about its own centre, in degrees clockwise.
    pub(crate) rotation_deg: f64,
    /// Whether the picture is mirrored horizontally about its centre.
    pub(crate) flip_h: bool,
    /// Whether the picture is mirrored vertically about its centre.
    pub(crate) flip_v: bool,
    pub(crate) picture: Embedded,
}

/// The units a DrawingML rotation is stated in: 60 000 to a degree.
pub(crate) const ROTATION_UNITS: f64 = 60_000.0;

/// A page's size, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// A page's box, in points: its size and the room it leaves on each side, with where a header and a
/// footer stand from the page's top and bottom edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Canvas {
    pub(crate) size: Size,
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
    pub(crate) header: f64,
    pub(crate) footer: f64,
}

impl Canvas {
    /// The page a document that states none is drawn on: the vocabulary's own, with its one margin
    /// on every side and its own header and footer distance — not the top margin, so a section
    /// stating no margins never draws its header over its body.
    pub(crate) fn default() -> Self {
        let page = &vocabulary().page;
        Self {
            size: Size {
                width: page.width_pt,
                height: page.height_pt,
            },
            left: page.margin_pt,
            top: page.margin_pt,
            right: page.margin_pt,
            bottom: page.margin_pt,
            header: page.header_pt,
            footer: page.footer_pt,
        }
    }

    /// The width the content may be drawn across, in points.
    pub(crate) fn across(&self) -> f64 {
        (self.size.width - self.left - self.right).max(0.0)
    }

    /// The height it may be drawn down.
    pub(crate) fn down(&self) -> f64 {
        (self.size.height - self.top - self.bottom).max(0.0)
    }
}

impl Page {
    /// A page of the stated size.
    pub(crate) fn new(width_pt: f64, height_pt: f64) -> Self {
        Self {
            number: None,
            source: None,
            width_pt,
            height_pt,
            items: Vec::new(),
            unshown: Unshown::default(),
            stated: Vec::new(),
            notes: Vec::new(),
            dropped: 0,
            defaulted: 0,
            named_outside: 0,
            boxed: 0,
            justified: false,
            face_ids: Vec::new(),
            drawn: 0,
            faces: Vec::new(),
            events: Vec::new(),
            equations: Vec::new(),
            face_choice: std::rc::Rc::new(std::cell::Cell::new(
                vocabulary().render.items_max_per_page,
            )),
            #[cfg(test)]
            measures: std::rc::Rc::new(std::cell::Cell::new(0)),
        }
    }

    /// Note that the items from `first` to the page's end are one equation's, standing on
    /// `baseline`: they move with the line when a page count widens it.
    pub(crate) fn equation(&mut self, first: usize, baseline: f64) {
        self.equations.push((first..self.items.len(), baseline));
    }

    /// Draw one thing — a rule, a picture, a run of text — answering whether the page took it, and
    /// counting it as not drawn when the page already holds its bound.
    pub(crate) fn push(&mut self, item: Item) -> bool {
        if self.full() {
            self.dropped += 1;
            return false;
        }
        self.items.push(item);
        true
    }

    /// Whether the page holds as many things as it may.
    pub(crate) fn full(&self) -> bool {
        self.items.len() >= vocabulary().render.items_max_per_page
    }

    /// A page for a box of text — a cell, a header, a footer, a footnote — whose runs are carried
    /// onto `parent`: the box spends `parent`'s face-choice bound, so a page of many boxes is still
    /// one page's worth of choosing.
    pub(crate) fn within(parent: &Page, width: f64, height: f64) -> Page {
        Page {
            face_choice: std::rc::Rc::clone(&parent.face_choice),
            #[cfg(test)]
            measures: std::rc::Rc::clone(&parent.measures),
            ..Page::new(width, height)
        }
    }

    /// Spend `work` of the page's face-choice bound: what choosing the faces of text the page did not
    /// shape itself — an equation's runs — cost.
    pub(crate) fn spend(&self, work: usize) {
        Self::spending(&self.face_choice, |left| *left = left.saturating_sub(work));
    }

    /// What is left of the page's face-choice bound.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn face_choice_left(&self) -> usize {
        self.face_choice.get()
    }

    /// Run `draw` with what is left of the page's face-choice bound, keeping what it leaves. The
    /// cell is passed rather than the page so a caller holding a borrow of the page's items can spend
    /// it.
    fn spending<R>(face_choice: &std::cell::Cell<usize>, draw: impl FnOnce(&mut usize) -> R) -> R {
        let mut work = face_choice.get();
        let answer = draw(&mut work);
        face_choice.set(work);
        answer
    }

    /// The width `faces` draws `run` at, spending the page's face-choice bound as the drawing does.
    pub(crate) fn measure(&self, faces: &Faces, run: &Run<'_>, size_pt: f64) -> f64 {
        #[cfg(test)]
        self.counted();
        Self::spending(&self.face_choice, |work| {
            faces.measure_within(run, size_pt, work)
        })
    }

    /// How many times the page measured a run of text.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn measures(&self) -> usize {
        self.measures.get()
    }

    /// Count one measurement of a run of text.
    #[cfg(test)]
    fn counted(&self) {
        self.measures.set(self.measures.get().saturating_add(1));
    }

    /// The advance of each prefix of `run`'s text, in points, spending the page's face-choice bound as
    /// [`Page::measure`] does.
    pub(crate) fn measure_prefixes(&self, faces: &Faces, run: &Run<'_>, size_pt: f64) -> Vec<f64> {
        #[cfg(test)]
        self.counted();
        Self::spending(&self.face_choice, |work| {
            faces.measure_prefixes(run, size_pt, work)
        })
    }

    /// Shape one run on this page, spending the page's face-choice bound, without placing it: what a
    /// line needs before its height and the break it takes are decided.
    pub(crate) fn shape_text(&self, faces: &Faces, text: &mut Text) {
        if text.width_pt.is_none() {
            Self::spending(&self.face_choice, |work| shape(faces, text, work));
        }
    }

    /// Draw one run of text, or count it as not drawn when the page already holds its bound.
    ///
    /// The run is shaped here, once, in the faces the set chooses for it: [`Faces::draw`] answers the
    /// glyphs it is drawn as, and from that answer the page takes the run's width, the tallest face's
    /// ascent and descent, and the faces it drew in. A run that already carries a width carries that
    /// answer too — shaped before a line's height was decided, or in the box a header, a footer or a
    /// footnote was laid out in — so it is never shaped twice.
    ///
    /// A run the page's item bound drops drew nothing, so it is neither shaped nor named: shaping is
    /// what the bound exists to bound, and a face named for a run the page does not hold is a face the
    /// page did not draw.
    pub(crate) fn push_text(&mut self, faces: &Faces, mut text: Text) {
        if self.full() {
            self.dropped += 1;
            return;
        }
        self.shape_text(faces, &mut text);
        let (used, events) = noted(text.drawn.as_ref(), &self.events);
        self.items.push(Item::Text(text));
        self.note_drawn(faces, used, events);
    }

    /// Replace the characters of the text item at `at` and shape it again: a field whose result the
    /// document states later than the run that holds it — a page count, which no pass knows until
    /// the document's pages are settled — is placed empty and restated once its text is known.
    ///
    /// The runs that follow it on its line move by the width it gained: they were placed against the
    /// width it had, which was nothing, and a count that arrives as `12` would otherwise be drawn
    /// over the run beside it. A line drawn right to left grows to the left, so its runs move the
    /// other way and the field's own left edge moves with them.
    ///
    /// One limit is stated rather than hidden: a line whose alignment would have placed the whole
    /// line again — centred or right-aligned — is not re-aligned. The field keeps its place and what
    /// follows moves by the difference, so no two runs overlap and the line stands up to half the
    /// count's width away from where the document's alignment would put it.
    pub(crate) fn restate(&mut self, faces: &Faces, at: usize, characters: String) {
        let mut grew = None;
        let mut answered = (Vec::new(), Vec::new());
        if let Some(Item::Text(text)) = self.items.get_mut(at) {
            let before = text.width_pt.unwrap_or_default();
            text.text = characters;
            text.width_pt = None;
            Self::spending(&self.face_choice, |work| shape(faces, text, work));
            grew = Some((
                text.width_pt.unwrap_or_default() - before,
                text.baseline_pt,
                text.direction,
            ));
            answered = noted(text.drawn.as_ref(), &self.events);
        }
        self.note_drawn(faces, answered.0, answered.1);
        if let Some((grew, baseline_pt, direction)) = grew {
            self.shift_line(at, baseline_pt, direction, grew);
        }
    }

    /// Note what one run drew: the faces it was drawn in, once each per page, and the events it
    /// states, once each however many runs meet them.
    fn note_drawn(&mut self, faces: &Faces, used: Vec<usize>, events: Vec<Event>) {
        for face in used {
            self.use_face(faces, face);
        }
        self.events.extend(events);
    }

    /// Move the field at `at` and the runs after it on the same line by `grew`, in the direction the
    /// line is drawn in: a left-to-right line grows to the right and a right-to-left one to the left.
    /// An equation standing on the line moves with it: every item the equation placed is part of the
    /// line, at whatever baseline — a fraction's bar, a radical, a superscript — and so does the
    /// field's own left edge on a right-to-left line.
    fn shift_line(&mut self, at: usize, baseline_pt: f64, direction: Direction, grew: f64) {
        if grew == 0.0 {
            return;
        }
        let step = if direction == Direction::Rtl {
            -grew
        } else {
            grew
        };
        let equations: Vec<std::ops::Range<usize>> = self
            .equations
            .iter()
            .filter(|(_, baseline)| (baseline - baseline_pt).abs() <= FIT)
            .map(|(range, _)| range.clone())
            .collect();
        if direction == Direction::Rtl
            && let Some(item) = self.items.get_mut(at)
        {
            moved(item, step);
        }
        for (index, item) in self.items.iter_mut().enumerate().skip(at + 1) {
            let on_line = equations.iter().any(|range| range.contains(&index))
                || match item {
                    Item::Text(text) => (text.baseline_pt - baseline_pt).abs() <= FIT,
                    _ => false,
                };
            if on_line {
                moved(item, step);
            }
        }
    }

    /// Note that this page drew text in the face at `id`, keeping the first-use order, cutting the
    /// ids at the bound and naming each family once: a face past the bound is not drawn, so the
    /// answer does not name it, and two members of one family are one family.
    fn use_face(&mut self, faces: &Faces, id: usize) {
        if self.face_ids.contains(&id) {
            return;
        }
        self.face_ids.push(id);
        if self.drawn < vocabulary().render.faces_per_page_max {
            self.drawn += 1;
            let name = faces.name(id);
            if !self.faces.iter().any(|named| named == name) {
                self.faces.push(name.to_owned());
            }
        }
    }

    /// The ids of the faces this page draws text in, in first-use order and cut at the bound: the
    /// faces a picture of this page embeds.
    pub(crate) fn face_ids(&self) -> &[usize] {
        &self.face_ids[..self.drawn]
    }

    /// How many faces this page's text drew in past the bound: faces whose text the page does not
    /// draw, and which the report names.
    pub(crate) fn faces_past(&self) -> usize {
        self.face_ids.len().saturating_sub(self.drawn)
    }

    /// Note what the face choice said about this page's text, once: a face that could not be
    /// embedded in the page is stated by the drawing half, which is the one that knows.
    pub(crate) fn event(&mut self, event: Event) {
        if !self.events.contains(&event) {
            self.events.push(event);
        }
    }

    /// Note one more of a kind the renderer found and did not draw.
    pub(crate) fn add_unshown(&mut self, kind: UnshownKind, count: usize) {
        self.unshown.add(kind, count);
    }

    /// Note one more placeholder this page drew in a default area because no part stated its frame.
    pub(crate) fn default_placeholder(&mut self) {
        self.defaulted += 1;
    }

    /// The placeholders this page drew in a default area, which the answer states once as a note.
    pub(crate) fn defaulted(&self) -> usize {
        self.defaulted
    }

    /// Note one run this page draws past its own side that the arm's own line already names, so the
    /// finishing pass does not name the same loss twice.
    pub(crate) fn name_outside(&mut self) {
        self.named_outside += 1;
    }

    /// The runs another line of this page's report already names as falling outside it.
    pub(crate) fn named_outside(&self) -> usize {
        self.named_outside
    }

    /// State a line of the report that no kind covers, once however many things raised it.
    pub(crate) fn state(&mut self, line: String) {
        if !self.stated.contains(&line) {
            self.stated.push(line);
        }
    }

    /// Note a line that states what the page drew where the document stated it differently, once
    /// however many things raised it. A note is not a loss, so it never joins the report of what was
    /// not drawn.
    pub(crate) fn note(&mut self, line: String) {
        if !self.notes.contains(&line) {
            self.notes.push(line);
        }
    }

    /// Whether a run's box reaches past the page's left or right edge: its ink, from where it is
    /// placed. The edge a column wider than the printable area pushes a value over, and the one test
    /// the arm that names such a value and the finishing pass both use.
    pub(crate) fn past_side(text: &Text, width: f64) -> bool {
        let right = text.x_pt + text.width_pt.unwrap_or_default();
        text.x_pt < -FIT || right > width + FIT
    }

    /// Whether a run's box reaches past the page's own edge, on either axis: its ink, from the
    /// baseline it is drawn on, measured by the faces that drew it. The finishing pass names such a
    /// run; an arm that names one itself asks [`Page::past_side`] and [`Page::drawable`] instead, so
    /// the two cannot disagree about the same run.
    pub(crate) fn outside(text: &Text, width: f64, height: f64) -> bool {
        let top = text.baseline_pt - text.ascent_pt;
        let bottom = text.baseline_pt + text.descent_pt;
        Self::past_side(text, width) || top < -FIT || bottom > height + FIT
    }

    /// Whether a run has ink the picture shows: a size the page places anything at. One test for the
    /// finishing pass that drops a run below it and an arm that names the runs it put outside, so a
    /// run the page does not keep is never counted as one its own line named.
    pub(crate) fn drawable(text: &Text) -> bool {
        text.size_pt.is_finite() && text.size_pt >= FIT
    }

    /// Fold another page's report and faces into this one: a flow over a box — a table cell, a
    /// header, a footer, a footnote — draws into a page of its own, and its findings belong to the
    /// page that carries it.
    ///
    /// Every per-page count is merged, the runs the arm's own line already named outside included: a
    /// box folded into this page named the same out-of-page run, so the finishing pass must not name
    /// it a second time.
    pub(crate) fn absorb(&mut self, faces: &Faces, other: Self) {
        self.unshown.merge(&other.unshown);
        for line in other.stated {
            self.state(line);
        }
        for line in other.notes {
            self.note(line);
        }
        for id in other.face_ids {
            self.use_face(faces, id);
        }
        for event in other.events {
            if !self.events.contains(&event) {
                self.events.push(event);
            }
        }
        self.dropped += other.dropped;
        self.defaulted += other.defaulted;
        self.named_outside += other.named_outside;
        self.justified |= other.justified;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::set::Placed;
    use crate::test_support::build;
    use crate::test_support::font::Builder;
    use crate::test_support::layout;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// A run of `text` in the face `named` states for its Latin slot, drawn at ten points.
    fn run(text: &str, named: Option<&str>, direction: Direction) -> Text {
        Text {
            text: text.to_string(),
            x_pt: 0.0,
            baseline_pt: 100.0,
            size_pt: 10.0,
            bold: false,
            italic: false,
            colour: BLACK,
            width_pt: None,
            spaced: false,
            named: Named {
                latin: named.map(str::to_string),
                ..Named::default()
            },
            direction,
            kerning: false,
            ligatures: false,
            drawn: None,
            ascent_pt: 0.0,
            descent_pt: 0.0,
            transform: None,
        }
    }

    /// The glyphs the first text item on `page` was drawn as.
    fn glyphs(page: &Page) -> Vec<Placed> {
        let Some(Item::Text(text)) = page.items.first() else {
            panic!("the page holds a run");
        };
        let drawn = text.drawn.as_ref().expect("the run is shaped");
        drawn
            .segments
            .iter()
            .flat_map(|segment| segment.glyphs.iter().copied())
            .collect()
    }

    #[test]
    fn a_break_the_running_total_proposes_is_confirmed_by_the_exact_measure() {
        // One shaping's running total can differ from the width the same characters are measured at
        // by the kerning pair the cut falls inside, so it only proposes the candidate: the ones above
        // are measured until one does not fit, and the ones below until one does. Every opportunity
        // taken is measured.
        let opportunities: BTreeSet<usize> = [2, 4, 6, 8].into_iter().collect();
        // The running total over the eight characters, stated at each opportunity.
        let running = |totals: [f64; 4]| {
            let mut running = vec![0.0; 9];
            for (index, total) in totals.iter().enumerate() {
                running[2 * index + 2] = *total;
            }
            running
        };
        // The exact measure of each opportunity: its width and whether it fits in seven points.
        let measure = |widths: [f64; 4]| {
            move |at: usize| {
                let width = widths[at / 2 - 1];
                (width, width <= 7.0)
            }
        };
        let break_at = |totals: [f64; 4], widths: [f64; 4]| {
            last_break(&opportunities, &running(totals), 7.0, measure(widths))
        };
        assert_eq!(
            break_at([2.0, 4.0, 6.0, 8.0], [2.0, 4.0, 6.0, 8.0]),
            Some((6, 6.0))
        );
        // The total understates a prefix, so the candidate it names does not fit and the one below
        // does.
        assert_eq!(
            break_at([2.0, 4.0, 6.0, 8.0], [2.0, 5.0, 8.0, 9.0]),
            Some((4, 5.0))
        );
        // The total overstates one, so an opportunity above the candidate fits too.
        assert_eq!(
            break_at([2.0, 4.0, 9.0, 9.0], [2.0, 5.0, 6.0, 8.0]),
            Some((6, 6.0))
        );
        // No total fits, so they are no guide and every opportunity is measured.
        assert_eq!(
            break_at([9.0, 9.0, 9.0, 9.0], [2.0, 4.0, 6.0, 8.0]),
            Some((6, 6.0))
        );
        // A prefix narrower than the one before it falsifies the invariant, so the ones above are
        // measured: the break is the last that fits, not the one the walk stopped at.
        assert_eq!(
            break_at([5.0, 8.0, 9.0, 9.0], [5.0, 3.0, 9.0, 4.0]),
            Some((8, 4.0))
        );
        // The total overstates the candidate, and the prefix above it is narrower still: the ones
        // above are measured, and one of them is the break.
        assert_eq!(
            break_at([2.0, 4.0, 6.0, 8.0], [2.0, 4.0, 8.0, 5.0]),
            Some((8, 5.0))
        );
        // Nothing fits, and the word is drawn where it stands.
        assert_eq!(break_at([2.0, 4.0, 6.0, 8.0], [9.0, 9.0, 9.0, 9.0]), None);
    }

    #[test]
    fn a_page_stops_at_the_item_bound() {
        let bound = vocabulary().render.items_max_per_page;
        let mut page = Page::new(100.0, 100.0);
        let rule = || {
            Item::Rule(Rule {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                height_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
            })
        };
        for _ in 0..bound {
            page.push(rule());
        }
        assert_eq!(page.items.len(), bound);
        assert_eq!(page.dropped, 0);
        page.push(rule());
        assert_eq!(page.items.len(), bound, "the page keeps its bound");
        assert_eq!(page.dropped, 1, "the thing past it is counted");
    }

    #[test]
    fn a_page_names_the_characters_its_face_choice_had_no_bound_left_for() {
        // A page's face choice spends the page's own item bound; a page that has spent it draws
        // nothing more and names the characters it did not choose a face for.
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.face_choice.set(0);
        page.push_text(faces, run("Hi", None, Direction::Ltr));
        let Some(Item::Text(text)) = page.items.first() else {
            panic!("the page holds the run");
        };
        let drawn = text.drawn.as_ref().expect("the run is shaped");
        assert!(drawn.segments.is_empty(), "no face was left to draw in");
        assert_eq!(
            drawn.undrawn.iter().copied().collect::<Vec<char>>(),
            ['H', 'i'],
            "the characters the bound left unanswered are named"
        );
    }

    #[test]
    fn a_measurement_spends_the_page_s_face_choice_bound() {
        // Laying out a line chooses faces, so a measurement spends the page's bound as its drawing
        // does; the second unit has nothing left to pay for and is named undrawn. The choice the
        // measurement made is the document's, so the drawing that follows spends nothing more.
        let faces = Faces::carried().document();
        let mut page = Page::new(600.0, 800.0);
        page.face_choice.set(1);
        let text = run("Hi", None, Direction::Ltr);
        let width = page.measure(&faces, &text.run(), text.size_pt);
        assert!(width > 0.0, "the unit the bound paid for is measured");
        assert_eq!(
            page.face_choice.get(),
            0,
            "the walk for the first unit spent the page's only item"
        );
        page.push_text(&faces, run("Hi", None, Direction::Ltr));
        let Some(Item::Text(text)) = page.items.first() else {
            panic!("the page holds the run");
        };
        let drawn = text.drawn.as_ref().expect("the run is shaped");
        assert_eq!(
            drawn.undrawn.iter().copied().collect::<Vec<char>>(),
            ['i'],
            "the unit the bound had nothing left to choose a face for is named"
        );
    }

    #[test]
    fn a_right_to_left_run_places_its_glyphs_from_the_right() {
        // The shaper answers a right-to-left run's glyphs in logical order and the first of them is
        // its rightmost: the glyphs stand right to left while the characters keep the document's
        // order, which is what makes an Arabic line read the way it was written.
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.push_text(
            faces,
            run(
                "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}",
                None,
                Direction::Rtl,
            ),
        );
        let glyphs = glyphs(&page);
        assert!(glyphs.len() > 1);
        assert!(
            glyphs.windows(2).all(|pair| pair[0].x_pt > pair[1].x_pt),
            "each glyph stands left of the one before it: {glyphs:?}"
        );
        assert!(
            glyphs
                .windows(2)
                .all(|pair| pair[0].cluster <= pair[1].cluster),
            "the glyphs keep the document's own character order: {glyphs:?}"
        );
        let Some(Item::Text(text)) = page.items.first() else {
            panic!("the page holds a run");
        };
        let drawn = text.drawn.as_ref().expect("the run is shaped");
        assert!(
            !drawn.segments[0].level.is_multiple_of(2),
            "the stretch is right-to-left"
        );
    }

    #[test]
    fn a_left_to_right_run_places_its_glyphs_from_the_left() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.push_text(faces, run("Hello", None, Direction::Ltr));
        let glyphs = glyphs(&page);
        assert!(glyphs.len() > 1);
        assert!(
            glyphs.windows(2).all(|pair| pair[0].x_pt < pair[1].x_pt),
            "each glyph stands right of the one before it: {glyphs:?}"
        );
    }

    #[test]
    fn a_combining_mark_is_placed_at_the_face_s_anchor() {
        // The mark belongs to the base it stands over: its position is the anchor the face states
        // for the pair, not where the pen has reached. At ten points and a thousand units to the em,
        // a base anchor at x 250, y 500 and a mark anchor at x 120, y 0 put the mark 1.3 points from
        // the run's left edge and 5 points above the baseline, while the pen stands at 5 points.
        let face = Builder::new("Anchored")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('e', 2)
            .glyph(3, 0, &SQUARE_OUTLINE)
            .map('\u{0301}', 3)
            .gpos(&layout::gpos(
                *b"latn",
                &[(b"mark", &[0])],
                &[layout::Lookup {
                    flag: 0,
                    subtables: vec![layout::Subtable::MarkBase {
                        marks: vec![3],
                        bases: vec![2],
                        mark_anchors: vec![(1, 120, 0)],
                        base_anchors: vec![Some((250, 500))],
                    }],
                }],
            ))
            .gdef(&layout::gdef(&[(2, 1), (3, 3)]))
            .build();
        let faces = Faces::of(vec![face]);
        let mut page = Page::new(600.0, 800.0);
        page.push_text(&faces, run("e\u{0301}", Some("Anchored"), Direction::Ltr));
        let glyphs = glyphs(&page);
        assert_eq!(glyphs.len(), 2, "{glyphs:?}");
        assert!(
            (glyphs[0].x_pt - 0.0).abs() < 1e-9,
            "the base stands at the pen"
        );
        assert!((glyphs[1].x_pt - 1.3).abs() < 1e-9, "{:?}", glyphs[1]);
        assert!((glyphs[1].y_pt - 5.0).abs() < 1e-9, "{:?}", glyphs[1]);
        assert_eq!(
            glyphs[1].cluster, 1,
            "the mark is drawn in its base's cluster"
        );
    }

    #[test]
    fn a_page_draws_in_the_faces_up_to_its_bound() {
        // A face past the bound is not drawn: the page keeps the faces up to it and counts the rest,
        // which the answer names rather than leaving the text silently undrawn.
        let bound = vocabulary().render.faces_per_page_max;
        let faces = Faces::of(
            (0..=bound)
                .map(|number| build::drawing_face(&format!("Family {number}"), "a"))
                .collect(),
        );
        let mut page = Page::new(600.0, 800.0);
        for number in 0..=bound {
            let text = run("a", Some(&format!("Family {number}")), Direction::Ltr);
            page.push_text(&faces, text);
        }
        assert_eq!(page.face_ids().len(), bound);
        assert_eq!(page.faces.len(), bound);
        assert_eq!(page.faces_past(), 1);
        assert_eq!(page.faces[0], "Family 0");
        assert_eq!(page.faces[bound - 1], format!("Family {}", bound - 1));
    }

    #[test]
    fn a_page_names_each_family_once_however_many_members_it_draws() {
        // A page drawing the regular and the bold member of one family drew one family: the bound is
        // applied to the faces a picture embeds, and the answer names families, so the same family
        // twice would be a page that says it drew two.
        let faces = Faces::of(vec![
            Builder::new("Family")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .build(),
            Builder::new("Family")
                .bold()
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .build(),
        ]);
        let mut page = Page::new(600.0, 800.0);
        page.push_text(&faces, run("a", Some("Family"), Direction::Ltr));
        let mut bold = run("a", Some("Family"), Direction::Ltr);
        bold.bold = true;
        page.push_text(&faces, bold);
        assert_eq!(page.face_ids().len(), 2, "the picture embeds both members");
        assert_eq!(page.faces, vec!["Family".to_string()], "one family, once");
        assert_eq!(page.faces_past(), 0);
    }

    #[test]
    fn a_page_folded_into_another_carries_the_runs_its_own_line_named_outside() {
        // A flow over a box — a table cell, a header, a footnote — draws into a page of its own, and
        // the runs its own report already named as falling outside it belong to the page that carries
        // it. Losing the count would name those runs a second time, in the finishing pass's sentence
        // for the same loss.
        let faces = Faces::carried();
        let mut inner = Page::new(600.0, 800.0);
        inner.name_outside();
        let mut outer = Page::new(600.0, 800.0);
        outer.name_outside();
        outer.absorb(faces, inner);
        assert_eq!(outer.named_outside(), 2);
    }

    #[test]
    fn a_count_filled_in_after_its_line_moves_what_follows_it() {
        // A page-count field is placed empty, because no pass knows the count while the page is being
        // built, and filled in once the pages are settled. What follows it on the line was placed
        // against the empty width, so it moves by the count's own width — and a line drawn right to
        // left grows to the left, so the count's own left edge moves with it.
        let faces = Faces::carried();
        for direction in [Direction::Ltr, Direction::Rtl] {
            let mut page = Page::new(600.0, 800.0);
            page.push_text(faces, run("", None, direction));
            page.push_text(faces, run("after", None, direction));
            let Item::Text(before) = &page.items[1] else {
                panic!("the page holds two runs");
            };
            let before = before.x_pt;
            page.restate(faces, 0, "12".to_string());
            let (Item::Text(count), Item::Text(after)) = (&page.items[0], &page.items[1]) else {
                panic!("the page holds two runs");
            };
            let grew = count.width_pt.expect("the count is shaped");
            assert!(grew > 0.0, "the count is wider than nothing");
            let moved = after.x_pt - before;
            let expected = if direction == Direction::Rtl {
                -grew
            } else {
                grew
            };
            assert!(
                (moved - expected).abs() < 1e-9,
                "{direction:?}: the run after the count moved by {moved}, not {expected}"
            );
        }
    }

    #[test]
    fn a_count_filled_in_moves_the_equation_standing_beside_it() {
        // An equation is one thing drawn in several items, and only some of them stand on the line's
        // baseline: a fraction's bar and its denominator do not, and neither does a superscript. Every
        // item the equation placed moves with the text beside it, so a count that widens the line
        // moves the whole equation rather than tearing it apart.
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.push_text(faces, run("", None, Direction::Ltr));
        let Item::Text(field) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let baseline = field.baseline_pt;
        let first = page.items.len();
        page.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 20.0,
            width_pt: 5.0,
            height_pt: 0.5,
            colour: BLACK,
        }));
        // A script, raised above the line's baseline: an item the equation placed that no baseline of
        // its own would find.
        let mut script = run("2", None, Direction::Ltr);
        script.baseline_pt = baseline - 4.0;
        page.push_text(faces, script);
        page.equation(first, baseline);
        page.restate(faces, 0, "12".to_string());
        let Item::Text(count) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let grew = count.width_pt.expect("the count is shaped");
        let Item::Rule(rule) = &page.items[1] else {
            panic!("the page holds the rule");
        };
        assert!(
            (rule.x_pt - (10.0 + grew)).abs() < 1e-9,
            "the rule moved by the count's width: {} against {grew}",
            rule.x_pt - 10.0
        );
        let Item::Text(script) = &page.items[2] else {
            panic!("the page holds the script");
        };
        assert!(
            (script.x_pt - grew).abs() < 1e-9,
            "the script moved by the count's width: {} against {grew}",
            script.x_pt
        );
    }
}
