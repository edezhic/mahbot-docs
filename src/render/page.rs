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

use std::collections::{BTreeMap, BTreeSet};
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

/// The flow ranks a page orders its text by: header, body, notes, footer.
pub(crate) const FLOW_HEADER: u8 = 0;
pub(crate) const FLOW_BODY: u8 = 1;
pub(crate) const FLOW_NOTES: u8 = 2;
pub(crate) const FLOW_FOOTER: u8 = u8::MAX;

/// The room a word may overrun the space it is placed in by and still count as fitting, in points:
/// a measured width and a stated box never agree to the last bit.
pub(crate) const FIT: f64 = 0.001;

/// The half-width shift of a centered line when a page count standing on it grows.
const CENTER_SHIFT: f64 = 0.5;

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

/// The break opportunities of one word, with a soft hyphen turning into a break that draws its own
/// hyphen.
///
/// The soft hyphen itself is never drawn: a break at the opportunity after it replaces it with
/// `-`, and an unbroken word drops it.
pub(crate) struct WordBreaks {
    pub(crate) characters: Vec<char>,
    opportunities: BTreeSet<usize>,
}

impl WordBreaks {
    pub(crate) fn new(text: &str, ideographs: bool) -> Self {
        let characters: Vec<char> = text.chars().collect();
        let opportunities = crate::font::r#break::opportunities(&characters, ideographs);
        Self {
            characters,
            opportunities,
        }
    }

    pub(crate) fn opportunities(&self) -> &BTreeSet<usize> {
        &self.opportunities
    }

    /// The characters before `at`, with a soft hyphen at the cut replaced by its drawn hyphen.
    pub(crate) fn prefix(&self, at: usize) -> String {
        let hyphen = at > 0 && self.characters[at - 1] == '\u{AD}';
        let end = if hyphen { at - 1 } else { at };
        let mut prefix: String = self.characters[..end]
            .iter()
            .filter(|character| **character != '\u{AD}')
            .collect();
        if hyphen {
            prefix.push('-');
        }
        prefix
    }

    /// The byte length of the word's first `at` characters.
    pub(crate) fn bytes(&self, at: usize) -> usize {
        self.characters[..at]
            .iter()
            .map(|character| character.len_utf8())
            .sum()
    }

    /// The last of this word's opportunities that fits in `room`, with the width it is drawn at,
    /// from the displayed text's own prefix widths, `leading` spaces before it and the width a
    /// drawn soft hyphen takes.
    pub(crate) fn fit(
        &self,
        displayed: &[f64],
        leading: usize,
        hyphen: f64,
        room: f64,
        fits: impl Fn(f64) -> bool,
    ) -> Option<(usize, f64)> {
        let running = if self.characters.contains(&'\u{AD}') {
            self.widths(displayed, leading, hyphen)
        } else {
            displayed.get(leading..).unwrap_or_default().to_vec()
        };
        let measure = |at: usize| {
            let width = running.get(at).copied().unwrap_or(0.0);
            (width, fits(width))
        };
        last_break(self.opportunities(), &running, room, measure)
    }

    /// The advance of each prefix from the displayed text's own prefix widths: a prefix ending at a
    /// soft hyphen adds the drawn hyphen's width, and `leading` spaces stand before the word.
    pub(crate) fn widths(&self, displayed: &[f64], leading: usize, hyphen: f64) -> Vec<f64> {
        let mut widths = vec![0.0; self.characters.len() + 1];
        let mut shown = 0_usize;
        for (at, width) in widths.iter_mut().enumerate() {
            let hyphenated = at > 0 && self.characters[at - 1] == '\u{AD}';
            *width = displayed.get(leading + shown).copied().unwrap_or(0.0)
                + if hyphenated { hyphen } else { 0.0 };
            if at < self.characters.len() && self.characters[at] != '\u{AD}' {
                shown += 1;
            }
        }
        widths
    }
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

/// Where a rule or run stands relative to the page-count field that grew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Before,
    Field,
    After,
}

/// How one line's runs move when a page count standing on it grows, as multiples of the growth.
#[derive(Clone, Copy, Debug)]
enum RestateShift {
    Fixed {
        before: f64,
        field: f64,
        following: f64,
        rtl: bool,
    },
    Justified {
        left: f64,
        right: f64,
        slack: f64,
        total_spaces: usize,
        direction: Direction,
        /// The width the line's spaces have to shrink into before they would close up.
        space_room: f64,
    },
}

/// How a line's runs keep their edge when a page count standing on it grows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RestateAlign {
    Left,
    Right,
    Center,
    Justified,
}

/// A line's placement, enough to move its runs when a page count grows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RestateLayout {
    align: RestateAlign,
    direction: Direction,
    left: f64,
    right: f64,
    slack: f64,
    total_spaces: usize,
    space_room: f64,
}

impl RestateLayout {
    pub(crate) fn new(
        align: RestateAlign,
        direction: Direction,
        left: f64,
        right: f64,
        slack: f64,
        total_spaces: usize,
    ) -> Self {
        Self {
            align,
            direction,
            left,
            right,
            slack,
            total_spaces,
            space_room: 0.0,
        }
    }

    /// State the width the line's spaces can shrink by before they would close up.
    pub(crate) fn with_space_room(mut self, space_room: f64) -> Self {
        self.space_room = space_room;
        self
    }

    fn shift(self) -> RestateShift {
        let rtl = self.direction == Direction::Rtl;
        let (before, field, following) = match (self.align, rtl) {
            (RestateAlign::Left, false) => (0.0, 0.0, 1.0),
            (RestateAlign::Right, false) => (-1.0, -1.0, 0.0),
            (RestateAlign::Center, false) => (-CENTER_SHIFT, -CENTER_SHIFT, CENTER_SHIFT),
            (RestateAlign::Left, true) => (0.0, -1.0, -1.0),
            (RestateAlign::Right, true) => (1.0, 0.0, 0.0),
            (RestateAlign::Center, true) => (CENTER_SHIFT, -CENTER_SHIFT, -CENTER_SHIFT),
            (RestateAlign::Justified, _) => {
                return RestateShift::Justified {
                    left: self.left,
                    right: self.right,
                    slack: self.slack,
                    total_spaces: self.total_spaces,
                    direction: self.direction,
                    space_room: self.space_room,
                };
            }
        };
        RestateShift::Fixed {
            before,
            field,
            following,
            rtl,
        }
    }
}

/// One inline item of a line — an equation, a picture or a shape — with its item range, the
/// baseline it stands on, the line it belongs to, its logical place on that line and the
/// inter-word spaces before it, so a growing page count moves it with the line's text.
#[derive(Clone, Debug)]
pub(crate) struct Inline {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) baseline: f64,
    pub(crate) line: u64,
    pub(crate) order: u32,
    pub(crate) spaces: u32,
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
    /// from [`Page::events`], and a fact about the whole document is stated once in the document's
    /// notes.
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
    /// The items each inline item of a line placed, with the baseline it stands on: a page count
    /// that widens its line moves everything the item drew with the text beside it.
    inlines: Vec<Inline>,
    /// How a line's runs move when one of its page counts grows: the shift coefficients for runs
    /// before the field, the field itself and the runs after it.
    restates: BTreeMap<u64, RestateShift>,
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
    /// The next visual-line id a flow drawing on this page may take. Shared with the pages a box
    /// builds, so lines in a table cell, header, footer or text box never collide with the body's.
    line_ids: std::rc::Rc<std::cell::Cell<u64>>,
    /// Whether this page is a scratch measurement page, whose face-choice bound never runs out.
    measuring: bool,
}

/// What a layout spent of the face-choice bound of the page it was laid on, snapshotted when the
/// layout ends: a layout discarded before it is drawn gives it back with
/// [`FaceChoiceSpent::restore`], or hands it to the page it is drawn on with
/// [`FaceChoiceSpent::charge`], whichever page the flow stands on now.
pub(crate) struct FaceChoiceSpent {
    left: std::rc::Rc<std::cell::Cell<usize>>,
    spent: usize,
}

impl FaceChoiceSpent {
    /// Give the bound back what the discarded layout spent.
    pub(crate) fn restore(self) {
        self.left.set(self.left.get().saturating_add(self.spent));
    }

    /// Move what the layout spent from the page it was laid on to `page`, where it is drawn: the
    /// page it was laid on gives it back and the page it is drawn on pays for it. A layout placed
    /// on the page it was laid on keeps its charge as it stands.
    pub(crate) fn charge(self, page: &Page) {
        if std::rc::Rc::ptr_eq(&self.left, &page.face_choice) {
            return;
        }
        self.left.set(self.left.get().saturating_add(self.spent));
        page.spend(self.spent);
    }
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
    /// The translation after the rotation and flip, in points.
    pub(crate) offset_x_pt: f64,
    pub(crate) offset_y_pt: f64,
}

impl Transform {
    /// Whether this transform moves nothing.
    pub(crate) fn is_identity(&self) -> bool {
        self.rotation_deg == 0.0
            && !self.flip_h
            && !self.flip_v
            && self.offset_x_pt == 0.0
            && self.offset_y_pt == 0.0
    }

    /// Map one point of the page through this transform.
    pub(crate) fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [xx, xy, yx, yy] = matrix(self.rotation_deg, self.flip_h, self.flip_v);
        let dx = x - self.centre_x;
        let dy = y - self.centre_y;
        (
            self.centre_x + xx * dx + xy * dy + self.offset_x_pt,
            self.centre_y + yx * dx + yy * dy + self.offset_y_pt,
        )
    }

    /// Map a vector through the transform's linear part.
    pub(crate) fn vector(&self, dx: f64, dy: f64) -> (f64, f64) {
        let [xx, xy, yx, yy] = matrix(self.rotation_deg, self.flip_h, self.flip_v);
        (xx * dx + xy * dy, yx * dx + yy * dy)
    }
}

/// One thing drawn on a page.
#[expect(
    clippy::large_enum_variant,
    reason = "a text run carries the most state because every item is one of these and boxing it would ripple through every match"
)]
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

/// A page count the body states and the settling pass fills in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Count {
    Pages,
    SectionPages,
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
    /// Letter spacing, in points, added after each character's advance.
    pub(crate) letter_spacing_pt: f64,
    /// Which visual line the run belongs to, so two lines on one baseline in different columns stay
    /// distinct; zero when the arm states no line.
    pub(crate) line_id: u64,
    /// Which line's page-count restatement moves this run: a table row's cells share `line_id` for
    /// reading order but keep their own cell line so one cell's field does not move the next.
    pub(crate) restate_id: u64,
    /// How many inter-word spaces precede the run, which a justified line restates over.
    pub(crate) restate_spaces: u32,
    /// The run's logical place on its line: what a restatement compares to know whether it stands
    /// before, at or after the field that grew. Zero when the run states none.
    pub(crate) restate_order: u32,
    /// Which flow the run belongs to, ordering a page's header, body, notes and footer lines.
    pub(crate) flow_rank: u8,
    /// The page count this run stands for, filled in when the document's pages are known.
    pub(crate) count: Option<Count>,
    /// The characters the line reports for this run when they differ from the characters it draws:
    /// an all-caps or small-caps run is drawn in capitals while the line states the document's own
    /// spelling. `None` when the drawn text is the reported one.
    pub(crate) reported: Option<String>,
    /// The page's x range this run's ink is clipped to, when a word cannot fit its column.
    pub(crate) clip_x: Option<(f64, f64)>,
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
            letter_spacing_pt: self.letter_spacing_pt,
        }
    }
}

/// Move one thing by `(dx, dy)`: a run keeps its clip and baseline with it, a rule, picture or path
/// its top, and a shape every point.
pub(crate) fn translate(item: &mut Item, dx: f64, dy: f64) {
    match item {
        Item::Text(text) => {
            text.x_pt += dx;
            text.baseline_pt += dy;
            if let Some((left, right)) = &mut text.clip_x {
                *left += dx;
                *right += dx;
            }
            if let Some(transform) = &mut text.transform {
                transform.centre_x += dx;
                transform.centre_y += dy;
            }
        }
        Item::Rule(rule) => {
            rule.x_pt += dx;
            rule.y_pt += dy;
            if let Some(transform) = &mut rule.transform {
                transform.centre_x += dx;
                transform.centre_y += dy;
            }
        }
        Item::Image(image) => {
            image.x_pt += dx;
            image.y_pt += dy;
        }
        Item::Path(path) => {
            path.x_pt += dx;
            path.y_pt += dy;
        }
        Item::Shape(shape) => shape.move_by(dx, dy),
    }
}

/// Apply `outer` to every text, rule, path, picture and shape in `items`. A clipped run's clip
/// stays in the run's own coordinates and the drawing applies the transform before the clip, so
/// the clip turns with the glyphs it clips.
pub(crate) fn transform_items(items: &mut [Item], outer: Option<Transform>) {
    let Some(outer) = outer else {
        return;
    };
    for item in items {
        match item {
            Item::Text(text) => text.transform = compose(Some(outer), text.transform),
            Item::Rule(rule) => rule.transform = compose(Some(outer), rule.transform),
            Item::Path(path) => transform_path(path, outer),
            Item::Image(image) => transform_image(image, outer),
            Item::Shape(shape) => transform_shape(shape, outer),
        }
    }
}

/// Map a shape's sub-paths through `transform`, and fold it into each path's fill space so a
/// gradient or picture fill turns with the shape. The fill's frame is the shape's own local box,
/// which the transform maps, so the frame stays and the transform composes with it.
fn transform_shape(shape: &mut Shape, transform: Transform) {
    for path in &mut shape.paths {
        for segment in &mut path.segments {
            segment.map(|x, y| transform.apply(x, y));
        }
        let inner = path.space.transform;
        path.space.transform = compose(Some(transform), Some(inner)).unwrap_or(Transform {
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            centre_x: inner.centre_x,
            centre_y: inner.centre_y,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        });
    }
    for effect in &mut shape.effects {
        let (x, y) = effect.offsets_mut();
        (*x, *y) = transform.vector(*x, *y);
    }
}

/// Apply `outer` after `inner`, either of which may state no transform at all.
fn compose(outer: Option<Transform>, inner: Option<Transform>) -> Option<Transform> {
    match (outer, inner) {
        (None, transform) | (transform, None) => transform,
        (Some(outer), Some(inner)) => super::shape::Placement::of_transform(outer)
            .then(super::shape::Placement::of_transform(inner))
            .and_then(super::shape::Placement::as_transform),
    }
}

/// Map a stroked path through `transform`: its origin and every segment move with it.
fn transform_path(path: &mut Path, transform: Transform) {
    let (x, y) = (path.x_pt, path.y_pt);
    let (origin_x, origin_y) = transform.apply(x, y);
    for segment in &mut path.segments {
        segment.map(|sx, sy| {
            let (tx, ty) = transform.apply(x + sx, y + sy);
            (tx - origin_x, ty - origin_y)
        });
    }
    path.x_pt = origin_x;
    path.y_pt = origin_y;
}

/// Map a picture's box through `transform`: its centre moves with it and its turn and flips compose
/// with its own.
fn transform_image(image: &mut Image, transform: Transform) {
    let (width, height) = (image.width_pt, image.height_pt);
    let (centre_x, centre_y) = transform.apply(image.x_pt + width / 2.0, image.y_pt + height / 2.0);
    image.x_pt = centre_x - width / 2.0;
    image.y_pt = centre_y - height / 2.0;
    let combined = super::shape::Orientation {
        rotation_deg: transform.rotation_deg,
        flip_h: transform.flip_h,
        flip_v: transform.flip_v,
    }
    .then(super::shape::Orientation {
        rotation_deg: image.rotation_deg,
        flip_h: image.flip_h,
        flip_v: image.flip_v,
    });
    image.rotation_deg = combined.rotation_deg;
    image.flip_h = combined.flip_h;
    image.flip_v = combined.flip_v;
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
    /// The transform the rule is drawn under, when it belongs to a rotated or flipped shape.
    pub(crate) transform: Option<Transform>,
    /// How a decoration rule moves when a page count on its line grows.
    pub(crate) restate: Option<RuleRestate>,
}

/// A decoration rule's span on its line, enough to move and widen it when a count grows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleRestate {
    /// The line whose restatement moves the rule.
    pub(crate) id: u64,
    /// The logical order of the first and last runs the decoration spans.
    pub(crate) start_order: u32,
    pub(crate) end_order: u32,
    /// The inter-word spaces before the first and last run.
    pub(crate) start_spaces: u32,
    pub(crate) end_spaces: u32,
    /// The x range the decoration is clipped to, when its runs are clipped.
    pub(crate) clip: Option<(f64, f64)>,
    /// The dash and gap of a dotted or dashed decoration whose rule stands in at zero width for a
    /// page-count field: the dashes are laid out once the field's width is known.
    pub(crate) dash: Option<(f64, f64)>,
}

/// How an underline is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnderlineStyle {
    #[default]
    None,
    Single,
    Double,
    Thick,
    Dotted,
    Dashed,
}

/// How a strikethrough is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StrikeStyle {
    #[default]
    None,
    Single,
    Double,
}

/// The fraction of the run's size an underline stands below the baseline.
const UNDERLINE_OFFSET: f64 = 0.1;
/// The fraction of the run's size the stroke of an underline or a strikethrough takes.
const LINE_THICKNESS: f64 = 0.06;
/// The fraction of the run's size a double line's two strokes stand apart.
const DOUBLE_GAP: f64 = 0.05;
/// The fraction of the run's size above the baseline a strikethrough stands.
const STRIKE_OFFSET: f64 = 0.28;
/// The fraction of the run's size a dotted underline's dash takes.
const DOT_LENGTH: f64 = 0.08;
/// The fraction of the run's size a dashed underline's dash takes.
const DASH_LENGTH: f64 = 0.3;

/// The x range `start..start + width` clipped to `clip`, or `None` when nothing remains.
fn clipped(start: f64, width: f64, clip: Option<(f64, f64)>) -> Option<(f64, f64)> {
    let left = clip.map_or(start, |(from, _)| start.max(from));
    let right = clip.map_or(start + width, |(_, to)| (start + width).min(to));
    (right - left > FIT).then_some((left, right))
}

/// The zero-width placeholder a page-count field's decoration stands in at `x`, when the field is
/// not clipped away: a field outside its clip draws no decoration once it grows.
fn zero_at(x: f64, clip: Option<(f64, f64)>, zero: bool) -> Option<(f64, f64)> {
    let inside = clip.is_none_or(|(from, to)| x >= from - FIT && x <= to + FIT);
    (zero && inside).then_some((x, x))
}

/// Draw a highlight behind a run: the rectangle its ink stands in.
#[expect(
    clippy::too_many_arguments,
    reason = "one run's highlight: its place, size, ink and clip"
)]
pub(crate) fn highlight(
    page: &mut Page,
    x_pt: f64,
    width_pt: f64,
    baseline_pt: f64,
    size_pt: f64,
    colour: Colour,
    clip: Option<(f64, f64)>,
    zero: bool,
) {
    let Some((left, right)) = clipped(x_pt, width_pt, clip).or_else(|| zero_at(x_pt, clip, zero))
    else {
        return;
    };
    page.push(Item::Rule(Rule {
        x_pt: left,
        y_pt: baseline_pt - size_pt * 0.85,
        width_pt: right - left,
        height_pt: size_pt * 1.15,
        colour,
        transform: None,
        restate: None,
    }));
}

/// Draw a run's underline below its baseline.
#[expect(
    clippy::too_many_arguments,
    reason = "one run's underline: its place, size, ink, style and clip"
)]
pub(crate) fn underline(
    page: &mut Page,
    x_pt: f64,
    width_pt: f64,
    baseline_pt: f64,
    size_pt: f64,
    colour: Colour,
    style: UnderlineStyle,
    clip: Option<(f64, f64)>,
    zero: bool,
) {
    let thickness = match style {
        UnderlineStyle::Thick => size_pt * LINE_THICKNESS * 2.0,
        _ => (size_pt * LINE_THICKNESS).max(0.4),
    };
    let offset = baseline_pt + size_pt * UNDERLINE_OFFSET;
    match style {
        UnderlineStyle::None => {}
        UnderlineStyle::Single | UnderlineStyle::Thick => {
            push_line(page, x_pt, offset, width_pt, thickness, colour, clip, zero);
        }
        UnderlineStyle::Double => {
            let gap = size_pt * DOUBLE_GAP;
            push_line(page, x_pt, offset, width_pt, thickness, colour, clip, zero);
            push_line(
                page,
                x_pt,
                offset + thickness + gap,
                width_pt,
                thickness,
                colour,
                clip,
                zero,
            );
        }
        UnderlineStyle::Dotted | UnderlineStyle::Dashed => {
            if let Some((dash, gap)) = dash_pattern(style, size_pt) {
                push_dashes(
                    page, x_pt, offset, width_pt, thickness, dash, gap, colour, clip, zero,
                );
            }
        }
    }
}

/// The dash and gap lengths a dotted or dashed underline of `size_pt` is drawn with.
pub(crate) fn dash_pattern(style: UnderlineStyle, size_pt: f64) -> Option<(f64, f64)> {
    let thickness = (size_pt * LINE_THICKNESS).max(0.4);
    match style {
        UnderlineStyle::Dotted => {
            let dash = (size_pt * DOT_LENGTH).max(thickness);
            Some((dash, dash))
        }
        UnderlineStyle::Dashed => Some((
            (size_pt * DASH_LENGTH).max(thickness),
            (size_pt * DOT_LENGTH).max(thickness),
        )),
        _ => None,
    }
}

/// Draw a run's strikethrough above its baseline.
#[expect(
    clippy::too_many_arguments,
    reason = "one run's strikethrough: its place, size, ink, style and clip"
)]
pub(crate) fn strikethrough(
    page: &mut Page,
    x_pt: f64,
    width_pt: f64,
    baseline_pt: f64,
    size_pt: f64,
    colour: Colour,
    style: StrikeStyle,
    clip: Option<(f64, f64)>,
    zero: bool,
) {
    let thickness = (size_pt * LINE_THICKNESS).max(0.4);
    let offset = baseline_pt - size_pt * STRIKE_OFFSET;
    match style {
        StrikeStyle::None => {}
        StrikeStyle::Single => {
            push_line(page, x_pt, offset, width_pt, thickness, colour, clip, zero);
        }
        StrikeStyle::Double => {
            let gap = size_pt * DOUBLE_GAP;
            push_line(
                page,
                x_pt,
                offset - thickness - gap,
                width_pt,
                thickness,
                colour,
                clip,
                zero,
            );
            push_line(page, x_pt, offset, width_pt, thickness, colour, clip, zero);
        }
    }
}

/// Push one horizontal rule, clipped to `clip` when it is stated.
#[expect(
    clippy::too_many_arguments,
    reason = "one horizontal rule: its place, size, ink and clip"
)]
fn push_line(
    page: &mut Page,
    x_pt: f64,
    y_pt: f64,
    width_pt: f64,
    height_pt: f64,
    colour: Colour,
    clip: Option<(f64, f64)>,
    zero: bool,
) {
    let Some((left, right)) = clipped(x_pt, width_pt, clip).or_else(|| zero_at(x_pt, clip, zero))
    else {
        return;
    };
    page.push(Item::Rule(Rule {
        x_pt: left,
        y_pt,
        width_pt: right - left,
        height_pt,
        colour,
        transform: None,
        restate: None,
    }));
}

/// The drawn spans of a dotted or dashed rule across `[left, right]`: `dash` long with `gap`
/// between, the last cut at `right`, skipping spans too short to draw.
fn dash_spans(left: f64, right: f64, dash: f64, gap: f64) -> impl Iterator<Item = (f64, f64)> {
    let mut at = left;
    std::iter::from_fn(move || {
        while at < right {
            let end = (at + dash).min(right);
            let span = (at, end);
            at = end + gap;
            if span.1 - span.0 > FIT {
                return Some(span);
            }
        }
        None
    })
}

/// The share of a rule standing at the middle of `[x, x + width]` inside a band running from
/// `start` across `span`, interpolating the band's `start_spaces..end_spaces` shares across it.
pub(crate) fn share_across(
    start_spaces: u32,
    end_spaces: u32,
    start: f64,
    span: f64,
    x: f64,
    width: f64,
    rtl: bool,
) -> u32 {
    let at = if span > FIT {
        ((x + width / 2.0 - start) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (from, to) = if rtl {
        (end_spaces, start_spaces)
    } else {
        (start_spaces, end_spaces)
    };
    let share = f64::from(from) * (1.0 - at) + f64::from(to) * at;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a share is a small space count"
    )]
    let share = share.round() as u32;
    share
}

/// Push a dotted or dashed line of rules across `width_pt`.
#[expect(
    clippy::too_many_arguments,
    reason = "one dashed line: its place, size, dash, gap and ink"
)]
fn push_dashes(
    page: &mut Page,
    x_pt: f64,
    y_pt: f64,
    width_pt: f64,
    height_pt: f64,
    dash: f64,
    gap: f64,
    colour: Colour,
    clip: Option<(f64, f64)>,
    zero: bool,
) {
    let Some((left, right)) = clipped(x_pt, width_pt, clip).or_else(|| zero_at(x_pt, clip, zero))
    else {
        return;
    };
    if right - left <= FIT {
        if zero {
            page.push(Item::Rule(Rule {
                x_pt: left,
                y_pt,
                width_pt: 0.0,
                height_pt,
                colour,
                transform: None,
                restate: None,
            }));
        }
        return;
    }
    for (start, end) in dash_spans(left, right, dash, gap) {
        page.push(Item::Rule(Rule {
            x_pt: start,
            y_pt,
            width_pt: end - start,
            height_pt,
            colour,
            transform: None,
            restate: None,
        }));
    }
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
            face_ids: Vec::new(),
            drawn: 0,
            faces: Vec::new(),
            events: Vec::new(),
            inlines: Vec::new(),
            restates: BTreeMap::new(),
            face_choice: std::rc::Rc::new(std::cell::Cell::new(
                vocabulary().render.items_max_per_page,
            )),
            #[cfg(test)]
            measures: std::rc::Rc::new(std::cell::Cell::new(0)),
            line_ids: std::rc::Rc::new(std::cell::Cell::new(1)),
            measuring: false,
        }
    }

    /// A page a dry run measures on: its face-choice bound never runs out, so a paragraph or
    /// section longer than one page is still measured at its true widths and heights.
    pub(crate) fn measurement(width_pt: f64, height_pt: f64) -> Self {
        let mut page = Self::new(width_pt, height_pt);
        page.measuring = true;
        page
    }

    /// A fresh page that continues this page's visual-line numbering, so a line allocated before a
    /// page turn keeps its place before the lines the next page draws.
    pub(crate) fn continuing_line_ids(&self, width_pt: f64, height_pt: f64) -> Self {
        let mut page = Self::new(width_pt, height_pt);
        page.line_ids = std::rc::Rc::clone(&self.line_ids);
        page.measuring = self.measuring;
        page
    }

    /// A fresh visual-line id, unique on this page and every box carried onto it.
    pub(crate) fn next_line_id(&self) -> u64 {
        let id = self.line_ids.get();
        self.line_ids.set(id.wrapping_add(1));
        id
    }

    /// Record how a line's runs move when one of its page counts grows.
    pub(crate) fn restate_line(&mut self, line_id: u64, layout: RestateLayout) {
        if line_id != 0 {
            self.restates.insert(line_id, layout.shift());
        }
    }

    /// Note that the items from `first` to the page's end are one inline item's — an equation,
    /// picture or shape — standing on `baseline`: they move with the line when a page count widens
    /// it.
    pub(crate) fn inline(&mut self, first: usize, baseline: f64) -> usize {
        let at = self.inlines.len();
        self.inlines.push(Inline {
            range: first..self.items.len(),
            baseline,
            line: 0,
            order: 0,
            spaces: 0,
        });
        at
    }

    /// Attach the inline item at `at` to the line its runs belong to, and record its logical place
    /// on that line and the spaces before it, so a page count widening another line at the same
    /// baseline does not move it and a field before it does not treat it as following.
    pub(crate) fn inline_line(&mut self, at: usize, line_id: u64, order: u32, spaces: u32) {
        if line_id == 0 {
            return;
        }
        if let Some(inline) = self.inlines.get_mut(at) {
            inline.line = line_id;
            inline.order = order;
            inline.spaces = spaces;
        }
    }

    /// Move every inline item's recorded range by `by`, after `by` items are prepended.
    pub(crate) fn shift_inlines(&mut self, by: usize) {
        if by == 0 {
            return;
        }
        for inline in &mut self.inlines {
            inline.range.start += by;
            inline.range.end += by;
        }
    }

    /// Take the inline item ranges a flow recorded, so they can be carried to the page the flow's
    /// items are pushed onto at the offset they actually land at.
    pub(crate) fn take_inlines(&mut self) -> Vec<Inline> {
        std::mem::take(&mut self.inlines)
    }

    /// Record inline items whose item ranges are relative to `offset` on this page, clamped to the
    /// items the page actually holds: a transfer that hit the item bound pushed fewer items than the
    /// source recorded, and a range past them would match items added later.
    pub(crate) fn add_inlines(&mut self, inlines: Vec<Inline>, offset: usize) {
        let len = self.items.len();
        for inline in inlines {
            let start = inline.range.start.saturating_add(offset);
            let end = inline.range.end.saturating_add(offset).min(len);
            if start < end {
                self.inlines.push(Inline {
                    range: start..end,
                    ..inline
                });
            }
        }
    }

    /// Drop inline item ranges that no item holds and trim the rest to the page's items.
    pub(crate) fn clamp_inlines(&mut self) {
        let len = self.items.len();
        self.inlines.retain_mut(|inline| {
            inline.range.start = inline.range.start.min(len);
            inline.range.end = inline.range.end.min(len);
            inline.range.start < inline.range.end
        });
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
    /// onto `parent`: the box shares `parent`'s face-choice bound, or measures without one when the
    /// parent is a measurement page, so a page of many boxes is still one page's worth of choosing.
    pub(crate) fn within(parent: &Page, width: f64, height: f64) -> Page {
        Page {
            face_choice: std::rc::Rc::clone(&parent.face_choice),
            #[cfg(test)]
            measures: std::rc::Rc::clone(&parent.measures),
            line_ids: std::rc::Rc::clone(&parent.line_ids),
            measuring: parent.measuring,
            ..Page::new(width, height)
        }
    }

    /// Spend `work` of the page's face-choice bound: what choosing the faces of text the page did not
    /// shape itself — an equation's runs — cost.
    pub(crate) fn spend(&self, work: usize) {
        Self::spending(&self.face_choice, self.measuring, |left| {
            *left = left.saturating_sub(work);
        });
    }

    /// The page's face-choice bound as it stands, to measure what a layout spends with
    /// [`Self::face_choice_spent`].
    #[must_use]
    pub(crate) fn face_choice_mark(&self) -> usize {
        self.face_choice.get()
    }

    /// The face-choice bound spent since `mark` was taken, snapshotted into a token tied to the
    /// page it was spent on: a layout discarded before it is drawn gives it back with
    /// [`FaceChoiceSpent::restore`].
    #[must_use]
    pub(crate) fn face_choice_spent(&self, mark: usize) -> FaceChoiceSpent {
        FaceChoiceSpent {
            left: std::rc::Rc::clone(&self.face_choice),
            spent: mark.saturating_sub(self.face_choice.get()),
        }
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
    fn spending<R>(
        face_choice: &std::cell::Cell<usize>,
        measuring: bool,
        draw: impl FnOnce(&mut usize) -> R,
    ) -> R {
        if measuring {
            let mut unlimited = usize::MAX;
            return draw(&mut unlimited);
        }
        let mut work = face_choice.get();
        let answer = draw(&mut work);
        face_choice.set(work);
        answer
    }

    /// The width `faces` draws `run` at, spending the page's face-choice bound as the drawing does.
    pub(crate) fn measure(&self, faces: &Faces, run: &Run<'_>, size_pt: f64) -> f64 {
        #[cfg(test)]
        self.counted();
        Self::spending(&self.face_choice, self.measuring, |work| {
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
        Self::spending(&self.face_choice, self.measuring, |work| {
            faces.measure_prefixes(run, size_pt, work)
        })
    }

    /// Shape one run on this page, spending the page's face-choice bound, without placing it: what a
    /// line needs before its height and the break it takes are decided.
    pub(crate) fn shape_text(&self, faces: &Faces, text: &mut Text) {
        if text.width_pt.is_none() {
            Self::spending(&self.face_choice, self.measuring, |work| {
                shape(faces, text, work);
            });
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
    /// The line's runs move by the width the field gained and by the alignment the line states: the
    /// field and the runs after it shift so the line keeps its left edge, centre or right edge, and
    /// a line drawn right to left grows to the left with the field's own edge moving with it.
    pub(crate) fn restate(&mut self, faces: &Faces, at: usize, characters: String) {
        let mut grew = None;
        let mut answered = (Vec::new(), Vec::new());
        if let Some(Item::Text(text)) = self.items.get_mut(at) {
            let before = text.width_pt.unwrap_or_default();
            let field_span = (text.x_pt, text.x_pt + before);
            text.text = characters;
            text.width_pt = None;
            Self::spending(&self.face_choice, self.measuring, |work| {
                shape(faces, text, work);
            });
            text.count = None;
            let restate_id = if text.restate_id != 0 {
                text.restate_id
            } else {
                text.line_id
            };
            let shift = self.restates.remove(&restate_id).unwrap_or_else(|| {
                RestateLayout::new(RestateAlign::Left, text.direction, 0.0, 0.0, 0.0, 0).shift()
            });
            grew = Some((
                text.width_pt.unwrap_or_default() - before,
                text.baseline_pt,
                restate_id,
                text.restate_order,
                field_span,
                shift,
            ));
            answered = noted(text.drawn.as_ref(), &self.events);
        }
        self.note_drawn(faces, answered.0, answered.1);
        if let Some((grew, baseline_pt, line_id, field_order, field_span, mut shift)) = grew {
            self.shift_line(
                at,
                baseline_pt,
                line_id,
                field_order,
                grew,
                field_span,
                &mut shift,
            );
            if line_id != 0 {
                self.restates.insert(line_id, shift);
            }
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

    /// Move the field at `at` and the runs after it on the same line by `grew`: a fixed-alignment
    /// line keeps its edge by the shift its alignment states, and a justified line keeps its right
    /// edge by shedding the growth from the slack its spaces share. An equation, picture or shape
    /// standing on the line moves with it too, and a decoration rule moves and widens with the runs
    /// it spans.
    #[expect(
        clippy::too_many_lines,
        clippy::too_many_arguments,
        reason = "one field's growth moved through a fixed or justified line's runs and rules"
    )]
    fn shift_line(
        &mut self,
        at: usize,
        baseline_pt: f64,
        line_id: u64,
        field_order: u32,
        grew: f64,
        field_span: (f64, f64),
        shift: &mut RestateShift,
    ) {
        if grew == 0.0 {
            return;
        }
        let inlines: Vec<(std::ops::Range<usize>, u32, u32)> = self
            .inlines
            .iter()
            .filter(|inline| {
                if line_id != 0 && inline.line != 0 {
                    inline.line == line_id
                } else if line_id == 0 && inline.line == 0 {
                    (inline.baseline - baseline_pt).abs() <= FIT
                } else {
                    false
                }
            })
            .map(|inline| (inline.range.clone(), inline.order, inline.spaces))
            .collect();
        let on_line = |index: usize, item: &Item| {
            inlines.iter().any(|(range, _, _)| range.contains(&index))
                || match item {
                    Item::Text(text) => {
                        let id = if text.restate_id != 0 {
                            text.restate_id
                        } else {
                            text.line_id
                        };
                        if line_id != 0 && id != 0 {
                            id == line_id
                        } else if line_id == 0 && id == 0 {
                            (text.baseline_pt - baseline_pt).abs() <= FIT
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
        };
        // The line's items stand together in the page's items — its runs, decorations and inline
        // items were pushed in one pass — so the scan stays inside its own block rather than walking
        // the whole page for every count.
        let belongs = |index: usize, item: &Item| -> bool {
            on_line(index, item)
                || matches!(item, Item::Rule(rule)
                    if rule.restate.is_some_and(|meta| meta.id == line_id))
        };
        let mut first = at;
        while first > 0 && belongs(first - 1, &self.items[first - 1]) {
            first -= 1;
        }
        let mut last = at + 1;
        while last < self.items.len() && belongs(last, &self.items[last]) {
            last += 1;
        }
        let inline_of = |index: usize| -> Option<(u32, u32)> {
            inlines
                .iter()
                .find(|(range, _, _)| range.contains(&index))
                .map(|(_, order, spaces)| (*order, *spaces))
        };
        let order_of = |index: usize, item: &Item| -> u32 {
            if let Some((order, _)) = inline_of(index) {
                return order;
            }
            match item {
                Item::Text(text) => text.restate_order,
                _ => 0,
            }
        };
        let role_of_order = |order: u32| -> Option<Role> {
            (field_order != 0 && order != 0).then(|| match order.cmp(&field_order) {
                std::cmp::Ordering::Less => Role::Before,
                std::cmp::Ordering::Equal => Role::Field,
                std::cmp::Ordering::Greater => Role::After,
            })
        };
        let role_of = |order: u32, index: usize| -> Role {
            role_of_order(order).unwrap_or(match index.cmp(&at) {
                std::cmp::Ordering::Less => Role::Before,
                std::cmp::Ordering::Equal => Role::Field,
                std::cmp::Ordering::Greater => Role::After,
            })
        };
        let (field_left, field_right) = field_span;
        let geometric_roles = |left: f64, right: f64, rtl: bool| -> (Role, Role) {
            if right <= field_left + FIT {
                if rtl {
                    (Role::After, Role::After)
                } else {
                    (Role::Before, Role::Before)
                }
            } else if left >= field_right - FIT {
                if rtl {
                    (Role::Before, Role::Before)
                } else {
                    (Role::After, Role::After)
                }
            } else {
                (Role::Before, Role::After)
            }
        };
        let rule_roles = |rule: &Rule, meta: &RuleRestate, rtl: bool| -> (Role, Role) {
            if let (Some(start), Some(end)) = (
                role_of_order(meta.start_order),
                role_of_order(meta.end_order),
            ) {
                (start, end)
            } else {
                geometric_roles(rule.x_pt, rule.x_pt + rule.width_pt, rtl)
            }
        };
        let clipped_rule = |left: f64, right: f64, clip: Option<(f64, f64)>| -> (f64, f64) {
            let (left, right) = (left.min(right), left.max(right));
            let (left, right) = match clip {
                Some((from, to)) => (left.max(from), right.min(to)),
                None => (left, right),
            };
            if right < left {
                (left, left)
            } else {
                (left, right)
            }
        };
        let rtl_shift = match *shift {
            RestateShift::Fixed { rtl, .. } => rtl,
            RestateShift::Justified { direction, .. } => direction == Direction::Rtl,
        };
        match *shift {
            RestateShift::Fixed {
                before,
                field,
                following,
                rtl,
            } => {
                let coefficient = |role: Role| match role {
                    Role::Before => before,
                    Role::Field => field,
                    Role::After => following,
                };
                let start_edge = |role: Role| {
                    if rtl {
                        if role == Role::After {
                            following
                        } else {
                            before
                        }
                    } else {
                        coefficient(role)
                    }
                };
                let end_edge = |role: Role| {
                    if role == Role::Before {
                        before
                    } else {
                        following
                    }
                };
                for index in first..last {
                    let item = &mut self.items[index];
                    if index == at {
                        translate(item, field * grew, 0.0);
                        continue;
                    }
                    if let Item::Rule(rule) = item
                        && let Some(meta) = rule.restate
                        && meta.id == line_id
                    {
                        let (start_role, end_role) = rule_roles(rule, &meta, rtl);
                        let start_coeff = start_edge(start_role);
                        let end_coeff = end_edge(end_role);
                        let (left, right) = if rtl {
                            (
                                rule.x_pt + end_coeff * grew,
                                rule.x_pt + rule.width_pt + start_coeff * grew,
                            )
                        } else {
                            (
                                rule.x_pt + start_coeff * grew,
                                rule.x_pt + rule.width_pt + end_coeff * grew,
                            )
                        };
                        let (left, right) = clipped_rule(left, right, meta.clip);
                        rule.x_pt = left;
                        rule.width_pt = right - left;
                        continue;
                    }
                    if !on_line(index, item) {
                        continue;
                    }
                    let order = order_of(index, item);
                    let step = coefficient(role_of(order, index)) * grew;
                    if step != 0.0 {
                        translate(item, step, 0.0);
                    }
                }
            }
            RestateShift::Justified {
                left,
                right,
                slack,
                total_spaces,
                direction,
                space_room,
            } => {
                let old_slack = slack;
                let rtl = direction == Direction::Rtl;
                let new_slack = (old_slack - grew).max(-space_room);
                // What the line's spaces cannot absorb is shed from the field and the runs after
                // it, only as far as the field's own edge has room before the column's start edge:
                // a field that stands first has none, and the line overflows its end instead of
                // its start.
                let excess = (grew - old_slack - space_room).max(0.0);
                let total = f64::from(u32::try_from(total_spaces).unwrap_or(u32::MAX));
                let field_room = match self.items.get(at) {
                    Some(Item::Text(text)) => {
                        let width = text.width_pt.unwrap_or_default();
                        let old_width = (width - grew).max(0.0);
                        let share = if total > 0.0 {
                            f64::from(text.restate_spaces) / total
                        } else {
                            0.0
                        };
                        let base = if rtl {
                            left + right - text.x_pt - share * old_slack - old_width
                        } else {
                            text.x_pt - share * old_slack
                        };
                        (base + share * new_slack - left).max(0.0)
                    }
                    _ => 0.0,
                };
                let excess_shift = if rtl {
                    excess.min(field_room)
                } else {
                    -excess.min(field_room)
                };
                for index in first..last {
                    let item = &mut self.items[index];
                    if let Item::Rule(rule) = item
                        && let Some(meta) = rule.restate
                        && meta.id == line_id
                    {
                        let share_start = if total > 0.0 {
                            f64::from(meta.start_spaces) / total
                        } else {
                            0.0
                        };
                        let share_end = if total > 0.0 {
                            f64::from(meta.end_spaces) / total
                        } else {
                            0.0
                        };
                        let (left_old, right_old) = (rule.x_pt, rule.x_pt + rule.width_pt);
                        let (base_start, base_end) = if rtl {
                            (
                                left + right - right_old - share_start * old_slack,
                                left + right - left_old - share_end * old_slack,
                            )
                        } else {
                            (
                                left_old - share_start * old_slack,
                                right_old - share_end * old_slack,
                            )
                        };
                        let (start_role, end_role) = rule_roles(rule, &meta, rtl);
                        let after_start = start_role == Role::After;
                        let after_end = end_role != Role::Before;
                        let new_base_start = base_start + if after_start { grew } else { 0.0 };
                        let new_base_end = base_end + if after_end { grew } else { 0.0 };
                        let (new_left, new_right) = if rtl {
                            (
                                left + right - (new_base_end + share_end * new_slack),
                                left + right - (new_base_start + share_start * new_slack),
                            )
                        } else {
                            (
                                new_base_start + share_start * new_slack,
                                new_base_end + share_end * new_slack,
                            )
                        };
                        let shift = |role: Role| {
                            if role == Role::Before {
                                0.0
                            } else {
                                excess_shift
                            }
                        };
                        let (new_left, new_right) = if rtl {
                            (new_left + shift(end_role), new_right + shift(start_role))
                        } else {
                            (new_left + shift(start_role), new_right + shift(end_role))
                        };
                        let (new_left, new_right) = clipped_rule(new_left, new_right, meta.clip);
                        rule.x_pt = new_left;
                        rule.width_pt = new_right - new_left;
                        continue;
                    }
                    if !on_line(index, item) {
                        continue;
                    }
                    // An equation, picture or shape on the line is not a text run of its own: it
                    // moves with the spaces before it, not with the run's own place.
                    if let Some((order, spaces)) = inline_of(index) {
                        let following = if field_order != 0 && order != 0 {
                            order > field_order
                        } else {
                            index > at
                        };
                        let share = if total > 0.0 {
                            f64::from(spaces) / total
                        } else {
                            0.0
                        };
                        let mut delta = if rtl {
                            -share * (new_slack - old_slack)
                        } else {
                            share * (new_slack - old_slack)
                        };
                        if following {
                            delta += if rtl { -grew } else { grew } + excess_shift;
                        }
                        if delta != 0.0 {
                            translate(item, delta, 0.0);
                        }
                        continue;
                    }
                    let Item::Text(text) = item else {
                        continue;
                    };
                    let following = if field_order != 0 && text.restate_order != 0 {
                        text.restate_order > field_order
                    } else {
                        index > at
                    };
                    let width = text.width_pt.unwrap_or_default();
                    let old_width = if index == at {
                        (width - grew).max(0.0)
                    } else {
                        width
                    };
                    let share = if total > 0.0 {
                        f64::from(text.restate_spaces) / total
                    } else {
                        0.0
                    };
                    let old_x = text.x_pt;
                    let old_base = if rtl {
                        left + right - old_x - share * old_slack - old_width
                    } else {
                        old_x - share * old_slack
                    };
                    let base = if following { old_base + grew } else { old_base };
                    let new_x = if rtl {
                        left + right - (base + share * new_slack + width)
                    } else {
                        base + share * new_slack
                    };
                    let new_x = if following || index == at {
                        new_x + excess_shift
                    } else {
                        new_x
                    };
                    let delta = new_x - old_x;
                    if delta != 0.0 {
                        translate(item, delta, 0.0);
                    }
                }
                if let RestateShift::Justified { slack: current, .. } = shift {
                    *current = new_slack;
                }
            }
        }
        self.expand_dashes(line_id, rtl_shift, first..last);
    }

    /// Lay out the dashes of a dotted or dashed decoration whose rule stood in at zero width for a
    /// page-count field, once the field's width is known. The placeholder is replaced in one splice,
    /// dashes past the page's item bound are counted as dropped, and the placeholders are expanded
    /// from the last to the first so the indices of the ones before stay valid.
    fn expand_dashes(&mut self, line_id: u64, rtl: bool, line: std::ops::Range<usize>) {
        let start = line.start;
        let mut expansions: Vec<(usize, Rule)> = self.items[line]
            .iter()
            .enumerate()
            .filter_map(|(offset, item)| match item {
                Item::Rule(rule)
                    if rule.width_pt > FIT
                        && rule
                            .restate
                            .is_some_and(|meta| meta.id == line_id && meta.dash.is_some()) =>
                {
                    Some((start + offset, rule.clone()))
                }
                _ => None,
            })
            .collect();
        expansions.reverse();
        let limit = vocabulary().render.items_max_per_page;
        for (index, rule) in expansions {
            let Some(meta) = rule.restate else {
                continue;
            };
            let Some((dash, gap)) = meta.dash else {
                continue;
            };
            let Some((left, right)) = clipped(rule.x_pt, rule.width_pt, meta.clip) else {
                continue;
            };
            let span = right - left;
            let room = limit.saturating_sub(self.items.len().saturating_sub(1));
            let mut rules = Vec::new();
            let mut dropped = 0_usize;
            for (x, end) in dash_spans(left, right, dash, gap) {
                if rules.len() >= room {
                    dropped += 1;
                    continue;
                }
                let share = share_across(
                    meta.start_spaces,
                    meta.end_spaces,
                    left,
                    span,
                    x,
                    end - x,
                    rtl,
                );
                rules.push(Item::Rule(Rule {
                    x_pt: x,
                    width_pt: end - x,
                    restate: Some(RuleRestate {
                        start_spaces: share,
                        end_spaces: share,
                        dash: None,
                        ..meta
                    }),
                    ..rule.clone()
                }));
            }
            self.dropped = self.dropped.saturating_add(dropped);
            let added = rules.len().cast_signed() - 1;
            self.items.splice(index..=index, rules);
            if added != 0 {
                for inline in &mut self.inlines {
                    if inline.range.start > index {
                        inline.range.start = inline.range.start.saturating_add_signed(added);
                    }
                    if inline.range.end > index {
                        inline.range.end = inline.range.end.saturating_add_signed(added);
                    }
                }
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
        let drawn_right = text.x_pt + text.width_pt.unwrap_or_default();
        let (left, right) = text.clip_x.map_or((text.x_pt, drawn_right), |(from, to)| {
            (text.x_pt.max(from), drawn_right.min(to))
        });
        left < -FIT || left > width + FIT || right > width + FIT
    }

    /// Whether a run's box reaches past the page's own edge, on either axis: its ink, from the
    /// baseline it is drawn on, measured by the faces that drew it. The finishing pass names such a
    /// run; an arm that names one itself asks [`Page::past_side`] and [`Page::drawable`] instead, so
    /// the two cannot disagree about the same run.
    pub(crate) fn outside(text: &Text, width: f64, height: f64) -> bool {
        let right = text.x_pt + text.width_pt.unwrap_or_default();
        let (left, right) = text.clip_x.map_or((text.x_pt, right), |(from, to)| {
            (text.x_pt.max(from), right.min(to))
        });
        let top = text.baseline_pt - text.ascent_pt;
        let bottom = text.baseline_pt + text.descent_pt;
        if let Some(transform) = text.transform {
            let corners = [
                transform.apply(left, top),
                transform.apply(right, top),
                transform.apply(left, bottom),
                transform.apply(right, bottom),
            ];
            let min_x = corners
                .iter()
                .map(|(x, _)| *x)
                .fold(f64::INFINITY, f64::min);
            let max_x = corners
                .iter()
                .map(|(x, _)| *x)
                .fold(f64::NEG_INFINITY, f64::max);
            let min_y = corners
                .iter()
                .map(|(_, y)| *y)
                .fold(f64::INFINITY, f64::min);
            let max_y = corners
                .iter()
                .map(|(_, y)| *y)
                .fold(f64::NEG_INFINITY, f64::max);
            return min_x < -FIT || max_x > width + FIT || min_y < -FIT || max_y > height + FIT;
        }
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
        self.absorb_at(faces, other, 0);
    }

    /// Fold another page's report and faces into this one, with its inline item ranges moved by
    /// `offset`: the index the first of its items was carried onto this page at.
    pub(crate) fn absorb_at(&mut self, faces: &Faces, other: Self, offset: usize) {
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
        self.restates.extend(other.restates);
        for inline in other.inlines {
            self.inlines.push(Inline {
                range: inline.range.start.saturating_add(offset)
                    ..inline.range.end.saturating_add(offset),
                ..inline
            });
        }
        self.clamp_inlines();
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
            letter_spacing_pt: 0.0,
            line_id: 0,
            restate_id: 0,
            restate_spaces: 0,
            restate_order: 0,
            flow_rank: FLOW_BODY,
            count: None,
            reported: None,
            clip_x: None,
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
                transform: None,
                restate: None,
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
    fn a_dotted_count_underline_cut_by_the_item_bound_counts_its_dashes_as_dropped() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            1,
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut count = run("", None, Direction::Ltr);
        count.line_id = 1;
        count.restate_id = 1;
        count.restate_order = 1;
        count.x_pt = 100.0;
        count.count = Some(Count::Pages);
        page.push_text(faces, count);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.baseline_pt,
            _ => panic!("the count"),
        };
        page.push(Item::Rule(Rule {
            x_pt: 100.0,
            y_pt: baseline + 1.0,
            width_pt: 0.0,
            height_pt: 0.6,
            colour: [0.0, 0.0, 0.0],
            transform: None,
            restate: Some(RuleRestate {
                id: 1,
                start_order: 1,
                end_order: 1,
                start_spaces: 0,
                end_spaces: 0,
                clip: None,
                dash: Some((0.8, 0.8)),
            }),
        }));
        let bound = vocabulary().render.items_max_per_page;
        while page.items.len() < bound {
            page.push(Item::Rule(Rule {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                height_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                transform: None,
                restate: None,
            }));
        }
        page.restate(faces, 0, "1".to_string());
        assert_eq!(page.items.len(), bound, "the page keeps its item bound");
        assert!(
            page.dropped > 0,
            "the dashes the item bound cut are counted as dropped"
        );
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
    fn a_zero_width_decoration_placeholder_outside_its_clip_is_not_created() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            1,
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut count = run("", None, Direction::Ltr);
        count.line_id = 1;
        count.restate_id = 1;
        count.restate_order = 2;
        count.x_pt = 100.0;
        page.push_text(faces, count);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.baseline_pt,
            _ => panic!("the count"),
        };
        let before = page.items.len();
        highlight(
            &mut page,
            100.0,
            0.0,
            baseline,
            10.0,
            [1.0, 1.0, 0.0],
            Some((200.0, 300.0)),
            true,
        );
        assert_eq!(
            page.items.len(),
            before,
            "a field outside its clip draws no placeholder"
        );
        highlight(
            &mut page,
            100.0,
            0.0,
            baseline,
            10.0,
            [1.0, 1.0, 0.0],
            Some((50.0, 105.0)),
            true,
        );
        let Item::Rule(rule) = page.items.last_mut().expect("the placeholder") else {
            panic!("the highlight");
        };
        rule.restate = Some(RuleRestate {
            id: 1,
            start_order: 2,
            end_order: 2,
            start_spaces: 0,
            end_spaces: 0,
            clip: Some((50.0, 105.0)),
            dash: None,
        });
        page.restate(faces, 0, "12".to_string());
        let Item::Rule(rule) = page.items.last().expect("the grown highlight") else {
            panic!("the highlight");
        };
        assert!(rule.width_pt > 0.0, "the highlight grows over the count");
        assert!(
            rule.x_pt + rule.width_pt <= 105.0 + FIT,
            "the grown highlight stays inside its clip: {}",
            rule.x_pt + rule.width_pt
        );
    }

    #[test]
    fn a_count_on_a_right_aligned_or_centered_line_keeps_its_alignment() {
        let faces = Faces::carried();
        for (align, field_shift, following_shift) in [
            (RestateAlign::Right, -1.0, 0.0),
            (RestateAlign::Center, -0.5, 0.5),
        ] {
            let mut page = Page::new(600.0, 800.0);
            page.restate_line(
                1,
                RestateLayout::new(align, Direction::Ltr, 0.0, 600.0, 0.0, 0),
            );
            let mut count = run("", None, Direction::Ltr);
            count.line_id = 1;
            count.restate_id = 1;
            count.x_pt = 100.0;
            page.push_text(faces, count);
            let mut after = run("after", None, Direction::Ltr);
            after.line_id = 1;
            after.restate_id = 1;
            after.x_pt = 120.0;
            page.push_text(faces, after);
            page.restate(faces, 0, "12".to_string());
            let (Item::Text(count), Item::Text(after)) = (&page.items[0], &page.items[1]) else {
                panic!("the page holds the count and the run after it");
            };
            let grew = count.width_pt.expect("the count is shaped");
            assert!(
                (count.x_pt - (100.0 + field_shift * grew)).abs() < 1e-9,
                "the count moves by its alignment share: {} against {}",
                count.x_pt,
                100.0 + field_shift * grew
            );
            assert!(
                (after.x_pt - (120.0 + following_shift * grew)).abs() < 1e-9,
                "the run after it moves by its alignment share: {} against {}",
                after.x_pt,
                120.0 + following_shift * grew
            );
        }
    }

    #[test]
    fn a_count_after_an_equation_leaves_the_equation_before_it_in_place() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            1,
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.line_id = 1;
        field.restate_id = 1;
        field.restate_order = 2;
        field.x_pt = 100.0;
        page.push_text(faces, field);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.baseline_pt,
            _ => panic!("the count"),
        };
        let first = page.items.len();
        let mut script = run("x", None, Direction::Ltr);
        script.baseline_pt = baseline;
        script.x_pt = 50.0;
        script.line_id = 1;
        script.restate_id = 1;
        script.restate_order = 1;
        page.push_text(faces, script);
        let at = page.inline(first, baseline);
        page.inline_line(at, 1, 1, 0);
        let mut after = run("after", None, Direction::Ltr);
        after.baseline_pt = baseline;
        after.x_pt = 150.0;
        after.line_id = 1;
        after.restate_id = 1;
        after.restate_order = 3;
        page.push_text(faces, after);
        let equation_before = match &page.items[1] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the equation"),
        };
        let after_before = match &page.items[2] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the following run"),
        };
        page.restate(faces, 0, "12".to_string());
        let grew = match &page.items[0] {
            Item::Text(text) => text.width_pt.expect("the count is shaped"),
            _ => panic!("the count"),
        };
        let equation_after = match &page.items[1] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the equation"),
        };
        let after_after = match &page.items[2] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the following run"),
        };
        assert!(
            (equation_after - equation_before).abs() < 1e-9,
            "the equation before the field stays in place: {equation_after} against {equation_before}"
        );
        assert!(
            (after_after - (after_before + grew)).abs() < 1e-9,
            "the run after the field moves by its width: {after_after} against {}",
            after_before + grew
        );
    }

    #[test]
    fn an_equation_range_clamped_at_the_item_bound_does_not_move_a_later_run() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        page.restate_line(
            1,
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.line_id = 1;
        field.restate_id = 1;
        field.restate_order = 1;
        field.x_pt = 10.0;
        page.push_text(faces, field);
        let baseline = match &page.items[0] {
            Item::Text(text) => text.baseline_pt,
            _ => panic!("the count"),
        };
        page.push(Item::Rule(Rule {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 1.0,
            height_pt: 1.0,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        // A source page recorded an equation over items 0..1, carried at an offset past the items
        // this page holds at the time: the range must stop at the items actually carried.
        page.add_inlines(
            vec![Inline {
                range: 0..1,
                baseline,
                line: 0,
                order: 2,
                spaces: 0,
            }],
            2,
        );
        page.inline_line(0, 1, 2, 0);
        let mut unrelated = run("far", None, Direction::Ltr);
        unrelated.baseline_pt = baseline;
        unrelated.x_pt = 200.0;
        page.push_text(faces, unrelated);
        let before = match &page.items[2] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the unrelated run"),
        };
        page.restate(faces, 0, "12".to_string());
        let after = match &page.items[2] {
            Item::Text(text) => text.x_pt,
            _ => panic!("the unrelated run"),
        };
        assert!(
            (after - before).abs() < 1e-9,
            "the unrelated run stays put: {after} against {before}"
        );
    }

    #[test]
    fn a_count_does_not_move_an_equation_on_another_line_at_its_baseline() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        let mut field_run = run("", None, Direction::Ltr);
        field_run.line_id = 1;
        page.push_text(faces, field_run);
        let Item::Text(field) = &page.items[0] else {
            panic!("the page holds the count");
        };
        let baseline = field.baseline_pt;
        let mut other = run("", None, Direction::Ltr);
        other.line_id = 9;
        page.push_text(faces, other);
        let first = page.items.len();
        let mut script = run("2", None, Direction::Ltr);
        script.baseline_pt = baseline - 4.0;
        page.push_text(faces, script);
        let at = page.inline(first, baseline);
        page.inline_line(at, 9, 0, 0);
        let Item::Text(other_before) = &page.items[1] else {
            panic!("the page holds the other line");
        };
        let other_before = other_before.x_pt;
        page.restate(faces, 0, "12".to_string());
        let Item::Text(other_after) = &page.items[1] else {
            panic!("the page holds the other line");
        };
        assert!(
            (other_after.x_pt - other_before).abs() < 1e-9,
            "the other line's equation stays put"
        );
    }

    #[test]
    fn a_count_on_a_right_to_left_line_keeps_its_own_alignment() {
        let faces = Faces::carried();
        for (align, before_shift, field_shift, following_shift) in [
            (RestateAlign::Right, 1.0, 0.0, 0.0),
            (RestateAlign::Center, 0.5, -0.5, -0.5),
        ] {
            let mut page = Page::new(600.0, 800.0);
            page.restate_line(
                1,
                RestateLayout::new(align, Direction::Rtl, 0.0, 600.0, 0.0, 0),
            );
            let mut before = run("before", None, Direction::Rtl);
            before.line_id = 1;
            before.restate_id = 1;
            before.x_pt = 80.0;
            page.push_text(faces, before);
            let mut count = run("", None, Direction::Rtl);
            count.line_id = 1;
            count.restate_id = 1;
            count.x_pt = 100.0;
            page.push_text(faces, count);
            let mut after = run("after", None, Direction::Rtl);
            after.line_id = 1;
            after.restate_id = 1;
            after.x_pt = 120.0;
            page.push_text(faces, after);
            page.restate(faces, 1, "12".to_string());
            let grew = match &page.items[1] {
                Item::Text(text) => text.width_pt.expect("the count is shaped"),
                _ => panic!("the count"),
            };
            let x = |at: usize| match &page.items[at] {
                Item::Text(text) => text.x_pt,
                _ => panic!("text"),
            };
            assert!((x(0) - (80.0 + before_shift * grew)).abs() < 1e-9);
            assert!((x(1) - (100.0 + field_shift * grew)).abs() < 1e-9);
            assert!((x(2) - (120.0 + following_shift * grew)).abs() < 1e-9);
        }
    }

    #[test]
    fn a_page_folded_into_another_moves_the_equation_on_its_restated_line() {
        let faces = Faces::carried();
        let mut inner = Page::new(600.0, 800.0);
        inner.restate_line(
            1,
            RestateLayout::new(RestateAlign::Left, Direction::Ltr, 0.0, 600.0, 0.0, 0),
        );
        let mut field = run("", None, Direction::Ltr);
        field.line_id = 1;
        field.restate_id = 1;
        field.x_pt = 0.0;
        inner.push_text(faces, field);
        let baseline = 100.0;
        let first = inner.items.len();
        inner.push(Item::Rule(Rule {
            x_pt: 10.0,
            y_pt: 20.0,
            width_pt: 5.0,
            height_pt: 0.5,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        let mut script = run("2", None, Direction::Ltr);
        script.baseline_pt = baseline - 4.0;
        inner.push_text(faces, script);
        let at = inner.inline(first, baseline);
        inner.inline_line(at, 1, 0, 0);

        let mut outer = Page::new(600.0, 800.0);
        outer.push(Item::Rule(Rule {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 1.0,
            height_pt: 1.0,
            colour: BLACK,
            transform: None,
            restate: None,
        }));
        let offset = outer.items.len();
        for item in std::mem::take(&mut inner.items) {
            outer.push(item);
        }
        outer.absorb_at(faces, inner, offset);
        outer.restate(faces, offset, "12".to_string());
        let grew = match &outer.items[offset] {
            Item::Text(text) => text.width_pt.expect("the count is shaped"),
            _ => panic!("the count"),
        };
        let Item::Rule(rule) = &outer.items[offset + 1] else {
            panic!("the equation's rule");
        };
        assert!(
            (rule.x_pt - (10.0 + grew)).abs() < 1e-9,
            "the absorbed equation moves with its line: {} against {grew}",
            rule.x_pt - 10.0
        );
    }

    #[test]
    fn a_transformed_shape_turns_its_paths_and_its_fill_space() {
        let space = FillSpace {
            frame: Frame {
                x: 10.0,
                y: 20.0,
                width: 30.0,
                height: 10.0,
            },
            transform: Transform {
                rotation_deg: 30.0,
                flip_h: false,
                flip_v: false,
                centre_x: 25.0,
                centre_y: 25.0,
                offset_x_pt: 2.0,
                offset_y_pt: -3.0,
            },
        };
        let mut items = vec![Item::Shape(Shape {
            paths: vec![ShapePath {
                segments: vec![PathSegment::Move(10.0, 20.0), PathSegment::Line(40.0, 20.0)],
                fill: Fill::None,
                stroke: None,
                space,
            }],
            effects: vec![Effect::Shadow {
                ink: Ink::opaque([0.0, 0.0, 0.0]),
                offset_x_pt: 3.0,
                offset_y_pt: -2.0,
            }],
        })];
        let outer = Transform {
            rotation_deg: 90.0,
            flip_h: true,
            flip_v: false,
            centre_x: 100.0,
            centre_y: 100.0,
            offset_x_pt: 5.0,
            offset_y_pt: 0.0,
        };
        transform_items(&mut items, Some(outer));
        let Item::Shape(shape) = &items[0] else {
            panic!("the item stays a shape");
        };
        let PathSegment::Move(x, y) = shape.paths[0].segments[0] else {
            panic!("the path starts with a move");
        };
        let (ex, ey) = outer.apply(10.0, 20.0);
        assert!(
            (x - ex).abs() < 1e-9 && (y - ey).abs() < 1e-9,
            "the path's point turns with the shape: ({x}, {y}) against ({ex}, {ey})"
        );
        let (mx, my) = shape.paths[0]
            .space
            .transform
            .apply(space.frame.x, space.frame.y);
        let (px, py) = space.transform.apply(space.frame.x, space.frame.y);
        let (fx, fy) = outer.apply(px, py);
        assert!(
            (mx - fx).abs() < 1e-9 && (my - fy).abs() < 1e-9,
            "the fill space turns with the shape: ({mx}, {my}) against ({fx}, {fy})"
        );
        let Effect::Shadow {
            offset_x_pt,
            offset_y_pt,
            ..
        } = shape.effects[0]
        else {
            panic!("the effect stays a shadow");
        };
        let (vx, vy) = outer.vector(3.0, -2.0);
        assert!(
            (offset_x_pt - vx).abs() < 1e-9 && (offset_y_pt - vy).abs() < 1e-9,
            "the effect's offset turns with the shape: ({offset_x_pt}, {offset_y_pt}) against ({vx}, {vy})"
        );
    }

    #[test]
    fn a_transformed_run_is_judged_outside_by_its_drawn_box() {
        let mut text = run("wide", None, Direction::Ltr);
        text.width_pt = Some(350.0);
        text.ascent_pt = 8.0;
        text.descent_pt = 2.0;
        text.x_pt = 100.0;
        text.baseline_pt = 200.0;
        text.transform = Some(Transform {
            rotation_deg: 90.0,
            flip_h: false,
            flip_v: false,
            centre_x: 275.0,
            centre_y: 200.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        });
        assert!(
            !Page::outside(&text, 400.0, 400.0),
            "the rotated run lies inside the page even though its unrotated box crosses the edge"
        );
        let mut high = text.clone();
        high.baseline_pt = 10.0;
        high.ascent_pt = 8.0;
        high.transform = Some(Transform {
            rotation_deg: 90.0,
            flip_h: false,
            flip_v: false,
            centre_x: 250.0,
            centre_y: 10.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        });
        assert!(
            Page::outside(&high, 400.0, 400.0),
            "a rotated run whose drawn box crosses the top edge is outside"
        );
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
            transform: None,
            restate: None,
        }));
        // A script, raised above the line's baseline: an item the equation placed that no baseline of
        // its own would find.
        let mut script = run("2", None, Direction::Ltr);
        script.baseline_pt = baseline - 4.0;
        page.push_text(faces, script);
        page.inline(first, baseline);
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
    #[test]
    fn a_count_restated_moves_only_its_own_visual_line() {
        let faces = Faces::carried();
        let mut page = Page::new(600.0, 800.0);
        let mut count = run("", None, Direction::Ltr);
        count.line_id = 1;
        let mut after = run("after", None, Direction::Ltr);
        after.line_id = 1;
        after.x_pt = 20.0;
        let mut other = run("other", None, Direction::Ltr);
        other.line_id = 2;
        other.x_pt = 20.0;
        page.push_text(faces, count);
        page.push_text(faces, after);
        page.push_text(faces, other);
        page.restate(faces, 0, "12".to_string());
        let (Item::Text(count), Item::Text(after), Item::Text(other)) =
            (&page.items[0], &page.items[1], &page.items[2])
        else {
            panic!("the page holds three runs");
        };
        let grew = count.width_pt.expect("the count is shaped");
        assert!((after.x_pt - (20.0 + grew)).abs() < 0.01);
        assert!(
            (other.x_pt - 20.0).abs() < 0.001,
            "the other column stays put"
        );
    }
}
