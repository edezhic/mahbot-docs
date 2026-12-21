//! The layout an equation is drawn by: its symbols, its fractions, its scripts, its radicals, its
//! large operators with their limits, its matrices and its delimiters, placed the way the markup
//! describes rather than the way its text reads.
//!
//! One equation is laid out into a [`MathBox`]: its width, how far it reaches above and below its
//! baseline, and the [`MathPiece`]s it is drawn as. A piece is a run of text in the math face, a
//! filled rule — a fraction bar, a vinculum, an accent bar — or a stroked path: the radical's check
//! mark, the delimiters that grow with what they hold and a group character's brace. The box is
//! placed by the arm that owns the paragraph: its baseline joins the line's, and its pieces are
//! drawn in page coordinates.
//!
//! The geometry is the engine's own. No face states a fraction bar, a radical's vinculum or a group
//! character's brace; a delimiter that must grow is drawn from its own curve where the layout states
//! one and as its own glyph, scaled to cover what it holds, where it does not. The characters are
//! the math face's: a run names [`MATH_FAMILY`], so an equation's symbols are drawn in it without
//! displacing the face a prose run names.
//!
//! A display paragraph is laid out one equation at a time: the arm that owns the paragraph asks
//! [`crate::math::equation_elements`] for the equations it states, lays each out here, and places
//! each on a line of its own as [`crate::math::Element::justification`] states.
//!
//! A construct the layout cannot reach — the markup is nested past
//! [`math_depth_max`](crate::vocabulary::EngineBounds::math_depth_max) — is left undrawn,
//! and the box says so in [`MathBox::unlaid`]; the arm prints that on the page. An equation that is
//! partly drawn is not counted as an equation nothing drew.
use crate::font::MATH_FAMILY;
use crate::font::order::Direction;
use crate::font::set::{Faces, Named, Run};
use crate::math::{self, Element};
use crate::vocabulary::vocabulary;

use super::page::{Colour, Item, Page, Path, PathSegment, Rule, Text};
use super::xml::Node;

/// The share of the base size a script is drawn at.
const SCRIPT: f64 = 0.7;
/// How far a superscript rises and a subscript drops, as a share of the base size.
const SUP_RISE: f64 = 0.45;
const SUB_DROP: f64 = 0.2;
/// The general gap between two constructs, as a share of the base size.
const GAP: f64 = 0.12;
/// The thickness of a bar, a vinculum or a radical's stroke, as a share of the base size.
const STROKE: f64 = 0.06;
/// How far above the baseline the axis of an equation stands — the height a fraction's bar takes —
/// as a share of the base size.
const AXIS: f64 = 0.25;
/// The gap a fraction puts between its bar and each side, as a share of the base size.
const FRACTION_GAP: f64 = 0.15;
/// The padding a fraction or a delimited group puts around its content.
const PADDING: f64 = 0.08;
/// The gap a radical puts between its top and what it covers.
const RADICAL_GAP: f64 = 0.12;
/// How tall a group character's brace stands, and the narrowest it is drawn, as shares of the base
/// size: a brace stretched over a narrow base keeps its shape rather than collapsing to a sliver.
const BRACE_HEIGHT: f64 = 0.45;
const BRACE_MIN_WIDTH: f64 = 1.0;
/// The gap between a matrix's columns and between its rows, as a share of the base size.
const MATRIX_GAP: f64 = 0.3;
const MATRIX_ROW_GAP: f64 = 0.2;
/// The gap a display equation keeps above itself, as a share of the base size: between it and the
/// equation before it, and between the first of them and whatever stands above it.
pub(crate) const DISPLAY_GAP: f64 = 0.6;
/// How much larger a large operator is drawn than the text around it, at least.
const OPERATOR_MIN: f64 = 1.4;
/// The largest an operator or a delimiter glyph is scaled from its stated size: past it the glyph is
/// drawn at the bound rather than at the height its content needs, so a delimiter grown past it
/// reaches less far than what it encloses.
const OPERATOR_MAX: f64 = 3.5;

/// One equation laid out: its width, its reach above and below its baseline, and the things drawn.
#[derive(Clone)]
pub(crate) struct MathBox {
    pub(crate) width: f64,
    /// How far it reaches above the baseline, in points.
    pub(crate) ascent: f64,
    /// How far it reaches below the baseline, in points, positive downwards.
    pub(crate) descent: f64,
    /// What is drawn, in coordinates from the box's left edge and its baseline.
    pub(crate) pieces: Vec<MathPiece>,
    /// Whether a construct of the equation was nested past the depth the engine walks.
    pub(crate) unlaid: bool,
}

/// One thing an equation draws.
#[derive(Clone)]
pub(crate) enum MathPiece {
    /// A run of text in the math face, at its own baseline.
    Text(Box<Text>),
    /// A filled rule: a fraction bar, a vinculum, an accent bar, a border.
    Rule(Rule),
    /// A stroked path: a radical's check mark, a delimiter that grows, a group character's brace.
    Path(Path),
}

impl MathPiece {
    /// Move this piece by `dx` to the right and `dy` down.
    fn shift(&mut self, dx: f64, dy: f64) {
        match self {
            Self::Text(text) => {
                text.geometry.x_pt += dx;
                text.geometry.baseline_pt += dy;
            }
            Self::Rule(rule) => {
                rule.x_pt += dx;
                rule.y_pt += dy;
            }
            Self::Path(path) => {
                path.x_pt += dx;
                path.y_pt += dy;
            }
        }
    }

    /// Scale this piece about the box's origin and baseline.
    fn scale(&mut self, scale: f64) {
        match self {
            Self::Text(text) => {
                text.geometry.x_pt *= scale;
                text.geometry.baseline_pt *= scale;
                text.geometry.size_pt *= scale;
                // A run drawn at another size is another run: the answer it was shaped at no longer
                // holds, so the page shapes it again at the size it is now drawn at.
                text.shape = None;
            }
            Self::Rule(rule) => {
                rule.x_pt *= scale;
                rule.y_pt *= scale;
                rule.width_pt *= scale;
                rule.height_pt *= scale;
            }
            Self::Path(path) => {
                path.x_pt *= scale;
                path.y_pt *= scale;
                path.width_pt *= scale;
                for segment in &mut path.segments {
                    match segment {
                        PathSegment::Move(x, y) | PathSegment::Line(x, y) => {
                            *x *= scale;
                            *y *= scale;
                        }
                        PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                            *x1 *= scale;
                            *y1 *= scale;
                            *x2 *= scale;
                            *y2 *= scale;
                            *x *= scale;
                            *y *= scale;
                        }
                    }
                }
            }
        }
    }
}

impl MathBox {
    /// A box of this width and reach with nothing drawn.
    fn empty() -> Self {
        Self::of(0.0, 0.0, 0.0, Vec::new())
    }

    /// A box of this width and reach drawing these pieces. Only the layout sets
    /// [`unlaid`](Self::unlaid), and it says so on the box it answers.
    fn of(width: f64, ascent: f64, descent: f64, pieces: Vec<MathPiece>) -> Self {
        Self {
            width,
            ascent,
            descent,
            pieces,
            unlaid: false,
        }
    }

    /// This box moved by `dx` to the right and `dy` down.
    fn shifted(mut self, dx: f64, dy: f64) -> Self {
        for piece in &mut self.pieces {
            piece.shift(dx, dy);
        }
        self
    }

    /// This box centred in `width`.
    fn centred(self, width: f64) -> Self {
        let dx = (width - self.width) / 2.0;
        self.shifted(dx, 0.0)
    }

    /// The pieces of this box placed at `x` on `baseline` and scaled by `scale`, in page
    /// coordinates.
    fn placed(&self, x: f64, baseline: f64, scale: f64) -> Vec<Item> {
        self.pieces
            .iter()
            .map(|piece| {
                let mut piece = piece.clone();
                if (scale - 1.0).abs() > f64::EPSILON {
                    piece.scale(scale);
                }
                match piece {
                    MathPiece::Text(mut text) => {
                        text.geometry.x_pt += x;
                        text.geometry.baseline_pt += baseline;
                        Item::Text(*text)
                    }
                    MathPiece::Rule(mut rule) => {
                        rule.x_pt += x;
                        rule.y_pt += baseline;
                        Item::Rule(rule)
                    }
                    MathPiece::Path(mut path) => {
                        path.x_pt += x;
                        path.y_pt += baseline;
                        Item::Path(path)
                    }
                }
            })
            .collect()
    }

    /// Place this box's pieces on `page` at `x` on `baseline`, and note the constructs the layout
    /// could not reach. `scale` is the deck's body scale, 1.0 where the box is drawn as laid out.
    pub(crate) fn place(
        &self,
        page: &mut Page,
        faces: &Faces,
        x: f64,
        baseline: f64,
        scale: f64,
    ) -> usize {
        // An equation is shaped where the paragraph is read, before a page exists, so the page it is
        // placed on pays for choosing its faces. The math family is the engine's own and named, so a
        // character of the text is one candidate a page's face choice would have asked.
        page.spend(
            self.pieces
                .iter()
                .map(|piece| match piece {
                    MathPiece::Text(text) => text.text.chars().count(),
                    MathPiece::Rule(_) | MathPiece::Path(_) => 0,
                })
                .sum(),
        );
        let first = page.items.len();
        for item in self.placed(x, baseline, scale) {
            match item {
                Item::Text(text) => page.push_text(faces, text),
                other => {
                    page.push(other);
                }
            }
        }
        let at = page.inline(first, baseline);
        if self.unlaid {
            page.note(vocabulary().marks.get("render_math_unlaid").to_string());
        }
        at
    }
}

/// What an equation's runs are drawn in, inherited from the paragraph's own run.
#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub(crate) size: f64,
    pub(crate) colour: Colour,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

impl Style {
    /// The style an equation standing in a paragraph run is drawn in: the run's size, weight and
    /// colour, in the math italic that tells a variable from a word.
    pub(crate) fn of(size: f64, colour: Colour, bold: bool) -> Self {
        Self {
            size,
            colour,
            bold,
            italic: true,
        }
    }
}

/// How far a line that carries an equation reaches above and below its baseline: as far above as its
/// text or its tallest equation does, and as far below as the deeper of the two or as the line's own
/// height leaves. The line's extra room — the gap a face states between lines, or the spacing the
/// document states — falls below the baseline, so the baseline stands one ascent below the top of the
/// line and a tall equation never rises above it.
pub(crate) fn reach(height: f64, text: (f64, f64), math: (f64, f64)) -> (f64, f64) {
    let ascent = text.0.max(math.0);
    let descent = text.1.max(math.1).max(height - ascent);
    (ascent, descent)
}

/// Lay one equation out.
///
/// `element` is the `m:oMath` (or an `m:oMathPara`) as [`crate::math::Element`] read it; `style` is
/// the paragraph run the equation stands in.
fn layout(element: &Element, style: Style, faces: &Faces) -> MathBox {
    let mut lay = Lay {
        faces,
        unlaid: false,
    };
    let mut boxed = lay.boxed(element, style, 0);
    boxed.unlaid = lay.unlaid;
    boxed
}

/// What a page draws of one equation's markup: one box per equation that laid out to something, in
/// the order the markup states them, and how many of its equations stated a construct and drew no
/// piece at all. An equation that states nothing is no equation: it appears in neither and takes no
/// line. Both arms read this one function, so a page counts an equation it did not draw the same way
/// whichever family states it.
pub(crate) fn drawn(element: &Element, style: Style, faces: &Faces) -> (Vec<MathBox>, usize) {
    let mut boxes = Vec::new();
    let mut undrawn = 0_usize;
    for equation in crate::math::equation_elements(element) {
        if equation.states_nothing() {
            continue;
        }
        let laid = layout(equation, style, faces);
        if laid.pieces.is_empty() {
            undrawn += 1;
        } else {
            boxes.push(laid);
        }
    }
    (boxes, undrawn)
}

/// One equation being laid out: the set it is measured in, and the constructs it could not reach.
struct Lay<'a> {
    faces: &'a Faces,
    unlaid: bool,
}

impl Lay<'_> {
    /// Lay one element out as its construct states.
    #[expect(
        clippy::too_many_lines,
        reason = "one walk over every construct the markup states, each one beside the element it is"
    )]
    fn boxed(&mut self, element: &Element, style: Style, depth: usize) -> MathBox {
        if depth > vocabulary().engine.math_depth_max {
            self.unlaid = true;
            return MathBox::empty();
        }
        let depth = depth + 1;
        match element.name.as_str() {
            "r" => {
                let text: String = element
                    .children_named("t")
                    .map(|text| text.text.as_str())
                    .collect();
                self.run(&text, run_style(element, style))
            }
            "t" => self.run(&element.text, style),
            "f" => {
                let numerator = self.content(element.child("num"), style, depth);
                let denominator = self.content(element.child("den"), style, depth);
                match element.fraction_type() {
                    "lin" => {
                        let slash = self.text("/", style.size, style);
                        row(vec![numerator, slash, denominator], GAP * style.size)
                    }
                    "noBar" | "skw" => fraction(numerator, denominator, style, false, self.faces),
                    _ => fraction(numerator, denominator, style, true, self.faces),
                }
            }
            "sSup" => {
                let base = self.content(element.child("e"), style, depth);
                let sup = self.content(element.child("sup"), script(style), depth);
                scripts(base, Some(sup), None, style.size)
            }
            "sSub" => {
                let base = self.content(element.child("e"), style, depth);
                let sub = self.content(element.child("sub"), script(style), depth);
                scripts(base, None, Some(sub), style.size)
            }
            "sSubSup" => {
                let base = self.content(element.child("e"), style, depth);
                let sub = self.content(element.child("sub"), script(style), depth);
                let sup = self.content(element.child("sup"), script(style), depth);
                scripts(base, Some(sup), Some(sub), style.size)
            }
            "sPre" => {
                let base = self.content(element.child("e"), style, depth);
                let sub = self.content(element.child("sub"), script(style), depth);
                let sup = self.content(element.child("sup"), script(style), depth);
                prescripts(base, Some(sup), Some(sub), style.size)
            }
            "rad" => {
                let radicand = self.content(element.child("e"), style, depth);
                let degree = if element.hides("degHide") || element.child("deg").is_none() {
                    None
                } else {
                    Some(self.content(element.child("deg"), script(style), depth))
                };
                radical(radicand, degree, style, self.faces)
            }
            "nary" => {
                let operator = element.nary_character();
                let operand = self.content(element.child("e"), style, depth);
                let sub = if element.hides("subHide") {
                    None
                } else {
                    Some(self.content(element.child("sub"), script(style), depth))
                };
                let sup = if element.hides("supHide") {
                    None
                } else {
                    Some(self.content(element.child("sup"), script(style), depth))
                };
                let size = (OPERATOR_MIN * style.size)
                    .max(0.8 * (operand.ascent + operand.descent))
                    .min(OPERATOR_MAX * style.size);
                let glyph = self.text(operator, size, style);
                let core = if element.limit_location() == Some("subSup") {
                    scripts(glyph, sup, sub, style.size)
                } else {
                    let mut core = glyph;
                    if let Some(sup) = sup {
                        core = above(sup, core, 0.05 * style.size, self.faces);
                    }
                    if let Some(sub) = sub {
                        core = below(core, sub, 0.05 * style.size, self.faces);
                    }
                    core
                };
                row(vec![core, operand], GAP * style.size)
            }
            "d" => {
                let (begin, separator, end) = element.delimiters();
                let content = self.delimited(element, style, depth, separator);
                delimiter(begin, content, end, style, self.faces)
            }
            "m" => {
                let rows: Vec<Vec<MathBox>> = element
                    .children_named("mr")
                    .map(|row| {
                        row.children_named("e")
                            .map(|cell| self.content(Some(cell), style, depth))
                            .collect()
                    })
                    .collect();
                matrix(&rows, style.size)
            }
            "acc" => {
                let base = self.content(element.child("e"), style, depth);
                let accent = self.text(
                    math::spacing(element.accent_character()),
                    script(style).size,
                    style,
                );
                above(marked(accent), base, 0.05 * style.size, self.faces)
            }
            "bar" => {
                let base = self.content(element.child("e"), style, depth);
                let over = element.bar_over();
                bar(base, over, style, self.faces)
            }
            "func" => {
                let name = self.content(element.child("fName"), style, depth);
                let argument = self.content(element.child("e"), style, depth);
                row(vec![name, argument], GAP * style.size)
            }
            "eqArr" => {
                let rows: Vec<MathBox> = element
                    .children_named("e")
                    .map(|line| self.content(Some(line), style, depth))
                    .collect();
                stack(rows, MATRIX_ROW_GAP * style.size)
            }
            "limLow" => {
                let base = self.content(element.child("e"), style, depth);
                let limit = self.content(element.child("lim"), script(style), depth);
                below(base, limit, 0.05 * style.size, self.faces)
            }
            "limUpp" => {
                let base = self.content(element.child("e"), style, depth);
                let limit = self.content(element.child("lim"), script(style), depth);
                above(limit, base, 0.05 * style.size, self.faces)
            }
            "groupChr" => {
                let base = self.content(element.child("e"), style, depth);
                let character = element.group_character();
                let over = element.value("groupChrPr", "pos") == Some("top");
                let mark = brace(character, base.width, over, style).unwrap_or_else(|| {
                    // A character this layout states no curve for is drawn as its own glyph, grown
                    // to the width it groups and never squashed below the size it is set at.
                    let glyph = self.text(character, script(style).size, style);
                    let factor = if glyph.width > 0.0 {
                        (base.width / glyph.width).clamp(1.0, OPERATOR_MAX)
                    } else {
                        1.0
                    };
                    self.text(character, script(style).size * factor, style)
                });
                if over {
                    above(marked(mark), base, 0.02 * style.size, self.faces)
                } else {
                    below(base, marked(mark), 0.02 * style.size, self.faces)
                }
            }
            "box" => self.content(element.child("e"), style, depth),
            "borderBox" => {
                let base = self.content(element.child("e"), style, depth);
                border(base, style)
            }
            "phant" => {
                let mut base = self.content(element.child("e"), style, depth);
                base.pieces.clear();
                base
            }
            _ if element.is_property() => MathBox::empty(),
            // A container this layout does not know holds the equation's content: its children are
            // laid out in order, so an unknown wrapper loses nothing.
            _ => self.row_of(element, style, depth),
        }
    }

    /// Lay every child of `element` out in a row, with a gap between two constructs beside each
    /// other. A run states its own spacing, so `a+b` is drawn tight; an equation array beside a
    /// function, or one limit beside another, is told apart from the construct it stands next to.
    fn row_of(&mut self, element: &Element, style: Style, depth: usize) -> MathBox {
        let gap = GAP * style.size;
        let mut boxes: Vec<MathBox> = Vec::new();
        let mut construct = false;
        for child in &element.children {
            let next = !matches!(child.name.as_str(), "r" | "t") && !child.is_property();
            if next && construct {
                boxes.push(MathBox::of(gap, 0.0, 0.0, Vec::new()));
            }
            construct = next;
            boxes.push(self.boxed(child, style, depth));
        }
        row(boxes, 0.0)
    }

    /// One named argument of a construct, or an empty box when the markup states none.
    fn content(&mut self, element: Option<&Element>, style: Style, depth: usize) -> MathBox {
        element.map_or_else(MathBox::empty, |element| self.boxed(element, style, depth))
    }

    /// The pieces a delimiter group holds: its `m:e` arguments separated by `separator`.
    fn delimited(
        &mut self,
        element: &Element,
        style: Style,
        depth: usize,
        separator: &str,
    ) -> MathBox {
        let mut boxes = Vec::new();
        for (at, item) in element.children_named("e").enumerate() {
            if at > 0 {
                boxes.push(self.text(separator, style.size, style));
            }
            boxes.push(self.boxed(item, style, depth));
        }
        row(boxes, 0.0)
    }

    /// A run of math text: the letters of a math run are italic and everything else upright, which
    /// is what tells a variable from a word.
    fn run(&self, text: &str, style: Style) -> MathBox {
        let mut boxes = Vec::new();
        let mut span = String::new();
        let mut italic = None;
        for character in text.chars() {
            let next = style.italic && character.is_alphabetic();
            if italic.is_some_and(|held| held != next) && !span.is_empty() {
                boxes.push(self.text(
                    &span,
                    style.size,
                    Style {
                        italic: italic.unwrap_or(false),
                        ..style
                    },
                ));
                span.clear();
            }
            italic = Some(next);
            span.push(character);
        }
        if !span.is_empty() {
            boxes.push(self.text(
                &span,
                style.size,
                Style {
                    italic: italic.unwrap_or(false),
                    ..style
                },
            ));
        }
        row(boxes, 0.0)
    }

    /// One run of characters in the math face, at `size`.
    fn text(&self, text: &str, size: f64, style: Style) -> MathBox {
        text_of(self.faces, text, size, style)
    }
}

/// `text` as the page draws it: every run of whitespace is one space.
///
/// A prose run's whitespace is a space on the page, and a break or a tab inside an equation's run is
/// the gap between two words, never a glyph no face draws and never the words glued together. The
/// reading prints the document's own characters, so it prints one space per break: two breaks in a
/// row draw as one space here and print as two.
fn normalised(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(character);
        }
    }
    out
}

/// One run of characters in the math face, at `size`, shaped once: the answer the face gives is the
/// box's width and reach and the run's own drawing, so the page places the run without shaping it
/// again.
fn text_of(faces: &Faces, text: &str, size: f64, style: Style) -> MathBox {
    let text = normalised(text);
    if text.is_empty() || !(size.is_finite() && size > 0.0) {
        return MathBox::empty();
    }
    // The engine names this family for itself, so the copy the crate carries is the one drawn: an
    // equation's picture is the same whatever the machine installed under that name.
    let named = Named {
        latin: Some(MATH_FAMILY.to_owned()),
        carried: true,
        ..Named::default()
    };
    let run = Run {
        text: &text,
        named: &named,
        bold: style.bold,
        italic: style.italic,
        direction: Direction::Ltr,
        kerning: false,
        ligatures: false,
        letter_spacing_pt: 0.0,
        missing: false,
    };
    let drawn = faces.draw(&run, size);
    let width = drawn.width;
    let ascent = drawn
        .segments
        .iter()
        .map(|segment| segment.ascent_pt)
        .fold(0.0, f64::max);
    let descent = drawn
        .segments
        .iter()
        .map(|segment| segment.descent_pt)
        .fold(0.0, f64::max);
    MathBox::of(
        width,
        ascent,
        descent,
        vec![MathPiece::Text(Box::new(Text {
            text: text.clone(),
            geometry: super::page::TextGeometry {
                x_pt: 0.0,
                baseline_pt: 0.0,
                size_pt: size,
                transform: None,
            },
            style: super::page::TextStyle {
                bold: style.bold,
                italic: style.italic,
                colour: style.colour,
                spaced: false,
                named,
                direction: Direction::Ltr,
                kerning: false,
                ligatures: false,
                letter_spacing_pt: 0.0,
            },
            shape: Some(super::page::Shaped {
                width_pt: width,
                drawn,
                ascent_pt: ascent,
                descent_pt: descent,
            }),
            reported: None,
            clip_x: None,
            word: None,
            symbols: Vec::new(),
            quiet: false,
            missing: false,
            events: Vec::new(),
        }))],
    )
}

/// A box drawn at a script's size.
fn script(style: Style) -> Style {
    Style {
        size: style.size * SCRIPT,
        ..style
    }
}

/// The style one `m:r` states: its math style (`m:sty`, `m:nor`) and its Word run properties
/// (`w:sz`, `w:b`, `w:i`), over the paragraph's own.
fn run_style(element: &Element, base: Style) -> Style {
    let mut style = base;
    if let Some(properties) = properties(element, "m", "rPr") {
        match properties
            .child("sty")
            .and_then(|style| style.attribute("val"))
        {
            Some("p") => style.italic = false,
            Some("b") => {
                style.bold = true;
                style.italic = false;
            }
            Some("bi") => {
                style.bold = true;
                style.italic = true;
            }
            Some("i") => style.italic = true,
            _ => {}
        }
        if crate::math::on(properties.child("nor")) {
            style.italic = false;
        }
    }
    if let Some(properties) = properties(element, "w", "rPr") {
        if let Some(size) = properties
            .child("sz")
            .and_then(|size| size.attribute("val"))
            .and_then(super::parsed)
        {
            // `w:sz` counts half-points.
            style.size = (size / 2.0).clamp(0.0, vocabulary().render.page_pt_max);
        }
        if crate::math::on(properties.child("b")) {
            style.bold = true;
        }
        if crate::math::on(properties.child("i")) {
            style.italic = true;
        }
    }
    style
}

/// The child `name` written with `prefix`.
fn properties<'a>(element: &'a Element, prefix: &str, name: &str) -> Option<&'a Element> {
    element
        .children
        .iter()
        .find(|child| child.name == name && (prefix.is_empty() || child.prefix == prefix))
}

/// Boxes laid out side by side, their baselines aligned, with `gap` between each two.
fn row(boxes: Vec<MathBox>, gap: f64) -> MathBox {
    let mut width = 0.0;
    let mut ascent: f64 = 0.0;
    let mut descent: f64 = 0.0;
    let mut pieces = Vec::new();
    for (at, boxed) in boxes.into_iter().enumerate() {
        if at > 0 {
            width += gap;
        }
        ascent = ascent.max(boxed.ascent);
        descent = descent.max(boxed.descent);
        let advance = boxed.width;
        pieces.extend(boxed.shifted(width, 0.0).pieces);
        width += advance;
    }
    MathBox::of(width, ascent, descent, pieces)
}

/// `top` above `bottom`, both centred on the same axis, `gap` between their ink.
///
/// The gap is measured from what the two draw, not from the face's line box: an operator's limit
/// sits just clear of the operator's ink instead of most of an em above it.
fn above(top: MathBox, bottom: MathBox, gap: f64, faces: &Faces) -> MathBox {
    let width = top.width.max(bottom.width);
    let (top_ink, top_descent) = ink_reach(&top, faces);
    let (bottom_ink, bottom_descent) = ink_reach(&bottom, faces);
    let dy = -(bottom_ink + gap + top_descent);
    let (ascent, descent) = (bottom_ink + gap + top_ink + top_descent, bottom_descent);
    MathBox::of(
        width,
        ascent,
        descent,
        top.centred(width)
            .shifted(0.0, dy)
            .pieces
            .into_iter()
            .chain(bottom.centred(width).pieces)
            .collect(),
    )
}

/// `bottom` below `top`, both centred on the same axis, `gap` between their ink.
fn below(top: MathBox, bottom: MathBox, gap: f64, faces: &Faces) -> MathBox {
    let width = top.width.max(bottom.width);
    let (top_ink, top_descent) = ink_reach(&top, faces);
    let (bottom_ink, bottom_descent) = ink_reach(&bottom, faces);
    let dy = top_descent + gap + bottom_ink;
    let (ascent, descent) = (top_ink, dy + bottom_descent);
    MathBox::of(
        width,
        ascent,
        descent,
        top.centred(width)
            .pieces
            .into_iter()
            .chain(bottom.centred(width).shifted(0.0, dy).pieces)
            .collect(),
    )
}

/// Boxes stacked one under the other, each left-aligned in the widest.
fn stack(boxes: Vec<MathBox>, gap: f64) -> MathBox {
    let width = boxes.iter().map(|boxed| boxed.width).fold(0.0, f64::max);
    let mut pieces = Vec::new();
    let mut bottom = 0.0;
    let mut first = true;
    let mut ascent = 0.0;
    for boxed in boxes {
        if first {
            ascent = boxed.ascent;
            first = false;
        } else {
            bottom += gap + boxed.ascent;
        }
        let descent = boxed.descent;
        pieces.extend(boxed.shifted(0.0, bottom).pieces);
        bottom += descent;
    }
    MathBox::of(width, ascent, bottom, pieces)
}

/// A fraction: the numerator over the denominator, with a bar between them or without.
///
/// The bar stands on the equation's axis rather than on the text baseline, so a fraction set inline
/// among words sits where a person reads one: its bar at the height of a minus sign. Each side keeps
/// the same gap from the bar, measured from the ink it draws rather than from the face's line box,
/// and the box's own reach covers that ink so a fraction inline in a sentence does not overhang the
/// line below.
fn fraction(
    numerator: MathBox,
    denominator: MathBox,
    style: Style,
    bar: bool,
    faces: &Faces,
) -> MathBox {
    let size = style.size;
    let gap = FRACTION_GAP * size;
    let axis = AXIS * size;
    let thickness = if bar { (STROKE * size).max(0.4) } else { 0.0 };
    let half = thickness / 2.0;
    let width = numerator.width.max(denominator.width) + 2.0 * PADDING * size;
    let (numerator_ink, numerator_descent) = ink_reach(&numerator, faces);
    let (denominator_ink, denominator_descent) = ink_reach(&denominator, faces);
    let numerator_dy = -(axis + half + gap + numerator_descent);
    let denominator_dy = -axis + half + gap + denominator_ink;
    let (ascent, descent) = (
        axis + half + gap + numerator_ink + numerator_descent,
        (gap + half + denominator_ink + denominator_descent - axis).max(0.0),
    );
    let mut pieces: Vec<MathPiece> = numerator
        .centred(width)
        .shifted(0.0, numerator_dy)
        .pieces
        .into_iter()
        .chain(
            denominator
                .centred(width)
                .shifted(0.0, denominator_dy)
                .pieces,
        )
        .collect();
    if bar {
        pieces.push(MathPiece::Rule(Rule {
            x_pt: 0.0,
            y_pt: -(axis + half),
            width_pt: width,
            height_pt: thickness,
            colour: style.colour,
            transform: None,
            restate: None,
        }));
    }
    MathBox::of(width, ascent, descent, pieces)
}

/// A base with its scripts to the right: a superscript raised and a subscript dropped.
fn scripts(base: MathBox, sup: Option<MathBox>, sub: Option<MathBox>, size: f64) -> MathBox {
    let Scripts {
        rise,
        drop,
        gap,
        width: scripts,
        ascent,
        descent,
    } = Scripts::of(&base, sup.as_ref(), sub.as_ref(), size);
    let at = base.width + gap;
    let mut pieces = base.pieces;
    if let Some(sup) = sup {
        pieces.extend(sup.shifted(at, -rise).pieces);
    }
    if let Some(sub) = sub {
        pieces.extend(sub.shifted(at, drop).pieces);
    }
    MathBox::of(base.width + gap + scripts, ascent, descent, pieces)
}

/// A base with its scripts to the left.
fn prescripts(base: MathBox, sup: Option<MathBox>, sub: Option<MathBox>, size: f64) -> MathBox {
    let Scripts {
        rise,
        drop,
        gap,
        width: scripts,
        ascent,
        descent,
    } = Scripts::of(&base, sup.as_ref(), sub.as_ref(), size);
    let mut pieces = Vec::new();
    if let Some(sup) = sup {
        let at = scripts - sup.width;
        pieces.extend(sup.shifted(at, -rise).pieces);
    }
    if let Some(sub) = sub {
        let at = scripts - sub.width;
        pieces.extend(sub.shifted(at, drop).pieces);
    }
    let width = scripts + gap + base.width;
    pieces.extend(base.shifted(scripts + gap, 0.0).pieces);
    MathBox::of(width, ascent, descent, pieces)
}

/// Where a base's scripts stand and what they add: how far a superscript rises and a subscript drops,
/// the column the two take beside the base, and the reach the taller of them gives the whole.
struct Scripts {
    rise: f64,
    drop: f64,
    gap: f64,
    width: f64,
    ascent: f64,
    descent: f64,
}

impl Scripts {
    fn of(base: &MathBox, sup: Option<&MathBox>, sub: Option<&MathBox>, size: f64) -> Self {
        let (rise, drop, gap) = (SUP_RISE * size, SUB_DROP * size, GAP * size);
        let width = sup
            .map_or(0.0, |sup| sup.width)
            .max(sub.map_or(0.0, |sub| sub.width));
        let ascent = sup.map_or(base.ascent, |sup| base.ascent.max(rise + sup.ascent));
        let descent = sub.map_or(base.descent, |sub| base.descent.max(drop + sub.descent));
        Self {
            rise,
            drop,
            gap,
            width,
            ascent,
            descent,
        }
    }
}

/// A radical: the check mark and the vinculum over what it covers, with its degree when stated.
///
/// The vinculum sits on the radicand's ink, not on the face's line ascent, which reaches a whole em
/// above the baseline and would leave the bar floating over what it covers.
fn radical(radicand: MathBox, degree: Option<MathBox>, style: Style, faces: &Faces) -> MathBox {
    let size = style.size;
    let gap = RADICAL_GAP * size;
    let stroke = (STROKE * size).max(0.4);
    let ink = ink_reach(&radicand, faces).0;
    let top = -(ink + gap);
    let height = -top + radicand.descent;
    let sign = (0.35 * size + 0.08 * height).max(0.4 * size);
    let padding = 0.05 * size;
    let mut width = sign + radicand.width + padding;
    let mut pieces = vec![
        MathPiece::Path(Path {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: stroke,
            colour: style.colour,
            segments: vec![
                PathSegment::Move(0.0, top + 0.55 * height),
                PathSegment::Line(0.25 * sign, top + height),
                PathSegment::Line(sign, top),
            ],
        }),
        MathPiece::Rule(Rule {
            x_pt: sign,
            y_pt: top - stroke / 2.0,
            width_pt: radicand.width + padding,
            height_pt: stroke,
            colour: style.colour,
            transform: None,
            restate: None,
        }),
    ];
    let descent = radicand.descent;
    pieces.extend(radicand.shifted(sign, 0.0).pieces);
    let mut ascent = ink + gap + stroke / 2.0;
    if let Some(degree) = degree {
        let dy = top - degree.descent - 0.05 * size;
        ascent = ascent.max(-dy + degree.ascent);
        width = width.max(degree.width);
        pieces.extend(degree.shifted(0.0, dy).pieces);
    }
    MathBox::of(width, ascent, descent, pieces)
}

/// A delimiter group: the character before and the one after, grown to what they enclose.
fn delimiter(begin: &str, content: MathBox, end: &str, style: Style, faces: &Faces) -> MathBox {
    let gap = 0.05 * style.size;
    let (ascent, descent) = ink_reach(&content, faces);
    let mut boxes = Vec::new();
    if !begin.is_empty() {
        boxes.push(grown(begin, ascent, descent, style, faces));
    }
    boxes.push(content);
    if !end.is_empty() {
        boxes.push(grown(end, ascent, descent, style, faces));
    }
    row(boxes, gap)
}

/// One delimiter character, drawn as the geometry it names or as a glyph scaled to the height it
/// must cover.
fn grown(character: &str, ascent: f64, descent: f64, style: Style, faces: &Faces) -> MathBox {
    let size = style.size;
    let padding = PADDING * size;
    let ascent = ascent + padding;
    let descent = descent + padding;
    let height = ascent + descent;
    let stroke = (STROKE * size).max(0.4);
    let top = -ascent;
    let width = (0.35 * size + 0.05 * height).max(0.35 * size);
    let Some(segments) = delimiter_segments(character, width, top, descent) else {
        // A delimiter this layout states no geometry for is drawn as its own glyph, scaled to cover
        // what it holds, up to the largest a glyph is ever scaled: past that it is drawn at the bound
        // and reaches less far than what it encloses.
        let glyph_size = (height / 0.8).max(size).min(OPERATOR_MAX * size);
        let mut glyph = text_of(faces, character, glyph_size, style);
        let dy = ((glyph.ascent - glyph.descent) - (ascent - descent)) / 2.0;
        glyph = glyph.shifted(0.0, dy);
        glyph.ascent = glyph.ascent.max(ascent);
        glyph.descent = glyph.descent.max(descent);
        return glyph;
    };
    MathBox::of(
        width,
        ascent,
        descent,
        vec![MathPiece::Path(Path {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: stroke,
            colour: style.colour,
            segments,
        })],
    )
}

/// The geometry a delimiter character names, or `None` when this layout draws it as a glyph instead.
fn delimiter_segments(
    character: &str,
    width: f64,
    top: f64,
    descent: f64,
) -> Option<Vec<PathSegment>> {
    let height = descent - top;
    let mid = f64::midpoint(top, descent);
    Some(match character {
        "(" => vec![
            PathSegment::Move(width, top),
            PathSegment::Curve(
                0.0,
                top + 0.35 * height,
                0.0,
                descent - 0.35 * height,
                width,
                descent,
            ),
        ],
        ")" => vec![
            PathSegment::Move(0.0, top),
            PathSegment::Curve(
                width,
                top + 0.35 * height,
                width,
                descent - 0.35 * height,
                0.0,
                descent,
            ),
        ],
        "[" => vec![
            PathSegment::Move(width, top),
            PathSegment::Line(0.2 * width, top),
            PathSegment::Line(0.2 * width, descent),
            PathSegment::Line(width, descent),
        ],
        "]" => vec![
            PathSegment::Move(0.0, top),
            PathSegment::Line(0.8 * width, top),
            PathSegment::Line(0.8 * width, descent),
            PathSegment::Line(0.0, descent),
        ],
        "{" => vec![
            PathSegment::Move(width, top),
            PathSegment::Curve(0.1 * width, top, 0.1 * width, mid, 0.35 * width, mid),
            PathSegment::Curve(0.1 * width, mid, 0.1 * width, descent, width, descent),
        ],
        "}" => vec![
            PathSegment::Move(0.0, top),
            PathSegment::Curve(0.9 * width, top, 0.9 * width, mid, 0.65 * width, mid),
            PathSegment::Curve(0.9 * width, mid, 0.9 * width, descent, 0.0, descent),
        ],
        "|" => vec![
            PathSegment::Move(width / 2.0, top),
            PathSegment::Line(width / 2.0, descent),
        ],
        "\u{2016}" => vec![
            PathSegment::Move(0.3 * width, top),
            PathSegment::Line(0.3 * width, descent),
            PathSegment::Move(0.7 * width, top),
            PathSegment::Line(0.7 * width, descent),
        ],
        "\u{27e8}" => vec![
            PathSegment::Move(width, top),
            PathSegment::Line(0.0, mid),
            PathSegment::Line(width, descent),
        ],
        "\u{27e9}" => vec![
            PathSegment::Move(0.0, top),
            PathSegment::Line(width, mid),
            PathSegment::Line(0.0, descent),
        ],
        _ => return None,
    })
}

/// A matrix: its rows and columns, each cell centred in its column.
#[expect(
    clippy::cast_precision_loss,
    reason = "a matrix's column count is bounded by the elements one part may hold, far below 2^53"
)]
fn matrix(rows: &[Vec<MathBox>], size: f64) -> MathBox {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let gap = MATRIX_GAP * size;
    let row_gap = MATRIX_ROW_GAP * size;
    let mut widths = vec![0.0_f64; columns];
    for row in rows {
        for (at, cell) in row.iter().enumerate() {
            widths[at] = widths[at].max(cell.width);
        }
    }
    let width = widths.iter().sum::<f64>() + gap * (columns.saturating_sub(1)) as f64;
    let mut pieces = Vec::new();
    let mut baseline = 0.0;
    let mut previous_descent: f64 = 0.0;
    let mut ascent = 0.0;
    let mut descent = 0.0;
    for (at, row) in rows.iter().enumerate() {
        let row_ascent = row.iter().map(|cell| cell.ascent).fold(0.0, f64::max);
        let row_descent = row.iter().map(|cell| cell.descent).fold(0.0, f64::max);
        if at == 0 {
            ascent = row_ascent;
        } else {
            baseline += previous_descent + row_gap + row_ascent;
        }
        let mut x = 0.0;
        for (column, cell) in row.iter().enumerate() {
            let dx = x + (widths[column] - cell.width) / 2.0;
            pieces.extend(cell.clone().shifted(dx, baseline).pieces);
            x += widths[column] + gap;
        }
        previous_descent = row_descent;
        descent = baseline + row_descent;
    }
    MathBox::of(width, ascent, descent, pieces)
}

/// A bar over or under its base, `gap` from the ink it draws.
fn bar(base: MathBox, over: bool, style: Style, faces: &Faces) -> MathBox {
    let size = style.size;
    let gap = 0.1 * size;
    let thickness = (STROKE * size).max(0.4);
    let width = base.width + 0.1 * size;
    let (base_ascent, base_descent) = ink_reach(&base, faces);
    let (ink, ascent, descent) = if over {
        (base_ascent, base_ascent + gap + thickness, base_descent)
    } else {
        (base_descent, base_ascent, base_descent + gap + thickness)
    };
    let y = if over {
        -(ink + gap + thickness)
    } else {
        ink + gap
    };
    let rule = MathPiece::Rule(Rule {
        x_pt: 0.0,
        y_pt: y,
        width_pt: width,
        height_pt: thickness,
        colour: style.colour,
        transform: None,
        restate: None,
    });
    let mut pieces = base.centred(width).pieces;
    pieces.push(rule);
    MathBox::of(width, ascent, descent, pieces)
}

/// A group character's brace, stretched over the width it groups.
///
/// The two characters the markup names for a group — `⏞` over and `⏟` under — are drawn from their
/// own curve rather than as a glyph: a glyph scaled uniformly to a wide base grows taller than the
/// brace it states, and one scaled to a narrow base is flattened. `None` for a character this layout
/// states no curve for, which the caller draws as its own glyph.
fn brace(character: &str, width: f64, over: bool, style: Style) -> Option<MathBox> {
    if !matches!(character, "\u{23de}" | "\u{23df}") {
        return None;
    }
    let width = width.max(BRACE_MIN_WIDTH * style.size);
    // The ends stand nearest the base, the shoulders part way out, and the cusp in the middle.
    let reach = if over {
        -(BRACE_HEIGHT * style.size)
    } else {
        BRACE_HEIGHT * style.size
    };
    let shoulder = 0.6 * reach;
    let cusp = f64::midpoint(0.0, width);
    let segments = vec![
        PathSegment::Move(0.0, 0.0),
        PathSegment::Curve(
            0.18 * width,
            0.0,
            0.12 * width,
            shoulder,
            0.35 * width,
            shoulder,
        ),
        PathSegment::Curve(0.45 * width, shoulder, 0.4 * width, reach, cusp, reach),
        PathSegment::Curve(
            0.6 * width,
            reach,
            0.55 * width,
            shoulder,
            0.65 * width,
            shoulder,
        ),
        PathSegment::Curve(0.88 * width, shoulder, 0.82 * width, 0.0, width, 0.0),
    ];
    let (ascent, descent) = if over { (-reach, 0.0) } else { (0.0, reach) };
    Some(MathBox::of(
        width,
        ascent,
        descent,
        vec![MathPiece::Path(Path {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: (STROKE * style.size).max(0.4),
            colour: style.colour,
            segments,
        })],
    ))
}

/// A box whose runs the line's text states as words of their own: a mark set over or under its base
/// is drawn where the base stands, and the page's text names it beside the base rather than glued to
/// it, so the word the base states stays findable.
fn marked(mut boxed: MathBox) -> MathBox {
    for piece in &mut boxed.pieces {
        if let MathPiece::Text(text) = piece {
            text.style.spaced = true;
        }
    }
    boxed
}

/// How far the ink of `boxed` reaches above and below its baseline, in points, both positive: the one
/// walk a construct that stacks against a box's ink makes, rather than measuring its pieces twice. A
/// rule or a path is geometry this layout stated, so what it reaches is the box's own.
fn ink_reach(boxed: &MathBox, faces: &Faces) -> (f64, f64) {
    let mut band: Option<(f64, f64)> = None;
    for piece in &boxed.pieces {
        let (top, bottom) = match piece {
            MathPiece::Text(text) => text_ink(text, faces),
            _ => (boxed.ascent, -boxed.descent),
        };
        band = Some(match band {
            Some((was_top, was_bottom)) => (was_top.max(top), was_bottom.min(bottom)),
            None => (top, bottom),
        });
    }
    let (top, bottom) = band.unwrap_or((0.0, 0.0));
    (top, -bottom)
}

/// How far a run's ink reaches above and below the baseline of the box it stands in, in points: the
/// box the face states for each glyph it drew, at the size and offset it is drawn at, and at the
/// baseline a script raised or dropped the run to. `top` is above the baseline and `bottom` is below
/// it; a spacing mark's box lies wholly above its own baseline, so `bottom` is not zero for every run.
/// A face that states no glyph box — a `CFF ` face — is measured by its own ascent, which is what the
/// face guarantees it draws within.
fn text_ink(text: &Text, faces: &Faces) -> (f64, f64) {
    // The run's pieces are placed at its own baseline; the box's is the one the ink is answered at.
    let shift = -text.geometry.baseline_pt;
    let Some(drawn) = text.drawn() else {
        return (text.ascent() + shift, shift - text.descent());
    };
    let mut ink: Option<(f64, f64)> = None;
    let mut fold = |top: f64, bottom: f64| {
        ink = Some(match ink {
            Some((was_top, was_bottom)) => (was_top.max(top), was_bottom.min(bottom)),
            None => (top, bottom),
        });
    };
    for segment in &drawn.segments {
        let Ok(face) = faces.face(segment.face) else {
            continue;
        };
        let factor = text.geometry.size_pt / f64::from(face.units_per_em());
        let mut measured = false;
        for glyph in &segment.glyphs {
            if let Some([_, y_min, _, y_max]) = face.glyph_box(glyph.id) {
                measured = true;
                fold(
                    f64::from(y_max) * factor + glyph.y_pt + shift,
                    f64::from(y_min) * factor + glyph.y_pt + shift,
                );
            }
        }
        if !measured {
            fold(segment.ascent_pt + shift, shift - segment.descent_pt);
        }
    }
    ink.unwrap_or((text.ascent() + shift, shift - text.descent()))
}

/// A box drawn around its base.
fn border(base: MathBox, style: Style) -> MathBox {
    let size = style.size;
    let padding = PADDING * size;
    let thickness = (STROKE * size).max(0.4);
    let width = base.width + 2.0 * padding;
    let ascent = base.ascent + padding + thickness;
    let descent = base.descent + padding + thickness;
    let mut pieces = base.shifted(padding, 0.0).pieces;
    for (x, y, w, h) in [
        (0.0, -ascent, width, thickness),
        (0.0, descent - thickness, width, thickness),
        (0.0, -ascent, thickness, ascent + descent),
        (width - thickness, -ascent, thickness, ascent + descent),
    ] {
        pieces.push(MathPiece::Rule(Rule {
            x_pt: x,
            y_pt: y,
            width_pt: w,
            height_pt: h,
            colour: style.colour,
            transform: None,
            restate: None,
        }));
    }
    MathBox::of(width, ascent, descent, pieces)
}

/// One equation as a part's tree states it, with the prefix split off its name and attributes.
pub(crate) fn element(node: &Node) -> Element {
    let (prefix, name) = math::split(&node.name);
    let mut tree = Element::with(
        prefix.to_owned(),
        name.to_owned(),
        node.attributes()
            .map(|(key, value)| {
                let (_, name) = math::split(key);
                (name.to_owned(), value.to_owned())
            })
            .collect(),
    );
    tree.text.clone_from(&node.text);
    tree.children = node.children.iter().map(element).collect();
    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Element;

    /// One equation's tree from the markup a part states.
    fn element(markup: &str) -> Element {
        let mut reader = quick_xml::Reader::from_str(markup);
        reader.config_mut().trim_text(false);
        let start = loop {
            match reader.read_event().expect("an element") {
                quick_xml::events::Event::Start(event) => break Element::of_start(&event),
                quick_xml::events::Event::Eof => panic!("no element"),
                _ => {}
            }
        };
        crate::math::read(
            &mut reader,
            start,
            vocabulary().engine.math_depth_max,
            vocabulary().engine.math_elements_max,
        )
        .expect("a subtree")
        .element
    }

    fn style() -> Style {
        Style::of(11.0, [0.0, 0.0, 0.0], false)
    }

    fn laid(markup: &str) -> MathBox {
        layout(&element(markup), style(), Faces::carried())
    }

    /// The text of every text piece, with its baseline.
    fn texts(boxed: &MathBox) -> Vec<(String, f64)> {
        boxed
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                MathPiece::Text(text) => Some((text.text.clone(), text.geometry.baseline_pt)),
                _ => None,
            })
            .collect()
    }

    /// The run drawing exactly `wanted`.
    fn drawn<'a>(boxed: &'a MathBox, wanted: &str) -> &'a Text {
        boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Text(text) if text.text == wanted => Some(text.as_ref()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("`{wanted}` is drawn"))
    }

    fn rules(boxed: &MathBox) -> usize {
        boxed
            .pieces
            .iter()
            .filter(|piece| matches!(piece, MathPiece::Rule(_)))
            .count()
    }

    fn paths(boxed: &MathBox) -> usize {
        boxed
            .pieces
            .iter()
            .filter(|piece| matches!(piece, MathPiece::Path(_)))
            .count()
    }

    /// The one path the box draws.
    fn path(boxed: &MathBox) -> &Path {
        boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Path(path) => Some(path),
                _ => None,
            })
            .expect("the box draws a path")
    }

    #[test]
    fn a_line_reaches_as_far_as_its_tallest_part() {
        // An equation deeper than the text but shorter than it does not push the text above the
        // line's own top: the ascent is the true maximum of the three.
        assert_eq!(reach(12.0, (9.0, 3.0), (6.0, 8.0)), (9.0, 8.0));
        assert_eq!(reach(12.0, (9.0, 3.0), (14.0, 3.0)), (14.0, 3.0));
        // The room the line's own height leaves over falls below the baseline, so the baseline stands
        // one ascent below the top of the line whatever spacing the document states.
        assert_eq!(reach(12.0, (9.0, 1.0), (2.0, 1.0)), (9.0, 3.0));
    }

    #[test]
    fn an_equation_s_face_choice_is_the_page_s() {
        // An equation is shaped where the paragraph is read, before a page exists, so the page it is
        // placed on pays for choosing its faces: a page of equations spends the bound a page of prose
        // does, and the characters it has no bound left for are named undrawn.
        let boxed = laid("<m:oMath><m:r><m:t>abc</m:t></m:r></m:oMath>");
        let mut page = crate::render::page::Page::new(600.0, 800.0);
        let before = page.face_choice_left();
        boxed.place(&mut page, Faces::carried(), 0.0, 100.0, 1.0);
        assert_eq!(page.face_choice_left(), before - 3);
    }

    #[test]
    fn an_equation_is_drawn_in_the_carried_face_whatever_the_machine_installed() {
        // A machine copy of the math family draws other glyphs under the same name. The engine names
        // the family for itself, so the copy it carries is the one an equation is drawn in and the
        // picture does not depend on what the machine installed.
        let impostor = crate::test_support::font::Builder::new(MATH_FAMILY)
            .glyph(1, 500, &crate::test_support::font::SQUARE_OUTLINE)
            .map('x', 1)
            .build();
        let directory = tempfile::TempDir::new().expect("a directory");
        std::fs::write(directory.path().join("math.ttf"), &impostor).expect("a face");
        let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
        assert!(
            faces.names().iter().any(|name| name == MATH_FAMILY),
            "the machine's copy of the family is in the set"
        );
        let boxed = layout(
            &element("<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>"),
            style(),
            &faces,
        );
        let run = drawn(&boxed, "x");
        let segment = run
            .drawn()
            .as_ref()
            .expect("the run is shaped")
            .segments
            .first()
            .expect("a segment");
        let carried = Faces::carried();
        let index = carried
            .names()
            .iter()
            .position(|name| name == MATH_FAMILY)
            .expect("the carried math face");
        assert_eq!(
            faces.face_digest(segment.face),
            carried.face_digest(index),
            "the equation is drawn in the copy the crate carries, not the machine's"
        );
    }

    #[test]
    fn an_accent_sits_on_the_ink_of_its_base() {
        let boxed = laid(
            "<m:oMath><m:acc><m:accPr><m:chr m:val=\"\u{302}\"/></m:accPr><m:e><m:r><m:t>x</m:t></m:r></m:e></m:acc></m:oMath>",
        );
        let faces = Faces::carried();
        let base = drawn(&boxed, "x");
        let accent = boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Text(text) if text.text != "x" => Some(text.as_ref()),
                _ => None,
            })
            .expect("the accent is drawn");
        // The accent's ink starts a stated gap above the base's ink, not a whole em above it, and the
        // box's ascent covers the ink the accent draws.
        let (base_top, _) = text_ink(base, faces);
        let (accent_top, accent_bottom) = text_ink(accent, faces);
        let clearance = accent_bottom - base_top;
        let stated = 0.05 * style().size;
        assert!(
            (clearance - stated).abs() < 0.5,
            "the accent's ink stands {clearance} pt above the base's, not the {stated} pt stated"
        );
        assert!(
            boxed.ascent + 0.01 >= accent_top,
            "the box reaches the accent's ink: {} against {accent_top}",
            boxed.ascent,
        );
    }

    #[test]
    fn a_bar_clears_the_ink_of_a_script_inside_it() {
        // The same bar over a plain base and over a base with a superscript. The superscript is drawn
        // above the box's baseline, so the bar over it stands higher than the bar over the plain
        // base; a measurement that read every run as if it stood on that baseline would put both at
        // one height and draw the bar through the script.
        let plain = laid(concat!(
            "<m:oMath><m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr>",
            "<m:e><m:r><m:t>x</m:t></m:r></m:e></m:bar></m:oMath>",
        ));
        let scripted = laid(concat!(
            "<m:oMath><m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr><m:e>",
            "<m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup>",
            "</m:sSup></m:e></m:bar></m:oMath>",
        ));
        let bar = |boxed: &MathBox| {
            boxed
                .pieces
                .iter()
                .find_map(|piece| match piece {
                    MathPiece::Rule(rule) => Some(rule.y_pt),
                    _ => None,
                })
                .expect("the bar is drawn")
        };
        let (over_plain, over_script) = (bar(&plain), bar(&scripted));
        assert!(
            over_script < over_plain - 2.0,
            "the bar over the superscript stands above the bar over the plain base: \
             {over_script} against {over_plain}"
        );
        let superscript = drawn(&scripted, "2");
        assert!(
            scripted.ascent >= -over_script,
            "the box reaches the bar it draws over the script: {} against {}",
            scripted.ascent,
            -over_script
        );
        assert!(
            superscript.geometry.baseline_pt < 0.0,
            "the superscript stands above the box's baseline"
        );
    }

    #[test]
    fn a_bar_sits_on_the_ink_of_what_it_covers() {
        let boxed = laid(concat!(
            "<m:oMath><m:bar><m:barPr><m:pos m:val=\"top\"/></m:barPr>",
            "<m:e><m:r><m:t>y</m:t></m:r></m:e></m:bar></m:oMath>",
        ));
        let base = drawn(&boxed, "y");
        let rule = boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Rule(rule) => Some(rule),
                _ => None,
            })
            .expect("the bar is drawn");
        // The bar's underside stands a fraction of the size above the glyph's own ink, not the
        // face's line ascent, which would leave it floating.
        let (ink_top, _) = text_ink(base, Faces::carried());
        let clearance = -(rule.y_pt + rule.height_pt) - ink_top;
        assert!(
            clearance > 0.0 && clearance < 0.2 * style().size,
            "the bar stands {clearance} pt above the ink of its base"
        );
    }

    #[test]
    fn a_break_inside_a_run_is_the_gap_between_two_words() {
        // The reading states the equation's text with its breaks as spaces, and the page draws the
        // same: a line break or a tab inside a run is the gap between two words, never a glyph no
        // face draws and never the words glued together.
        let boxed = laid("<m:oMath><m:r><m:t>one\ntwo\tthree</m:t></m:r></m:oMath>");
        let drawn: String = texts(&boxed)
            .iter()
            .map(|(text, _)| text.as_str())
            .collect();
        assert_eq!(drawn, "one two three");
    }

    #[test]
    fn a_brace_stretches_over_what_it_groups() {
        let grouped = |content: &str| {
            laid(&format!(
                concat!(
                    "<m:oMath><m:groupChr><m:groupChrPr><m:chr m:val=\"\u{23df}\"/>",
                    "<m:pos m:val=\"bot\"/></m:groupChrPr><m:e><m:r><m:t>{}</m:t>",
                    "</m:r></m:e></m:groupChr></m:oMath>",
                ),
                content
            ))
        };
        let base = |content: &str| {
            laid(&format!(
                "<m:oMath><m:r><m:t>{content}</m:t></m:r></m:oMath>"
            ))
        };
        let (narrow, wide) = (grouped("i"), grouped("i+j+k"));
        // The brace is the layout's own curve, not the character drawn as a glyph scaled to the
        // width it groups: a glyph squashed onto a narrow base is flattened, and one stretched onto
        // a wide base grows taller than the brace it states.
        assert!(
            texts(&narrow).iter().all(|(text, _)| text != "\u{23df}"),
            "the brace is geometry, not the group character drawn as text"
        );
        assert!(
            wide.width >= base("i+j+k").width,
            "the brace reaches over what it groups: {} against {}",
            wide.width,
            base("i+j+k").width
        );
        assert!(
            narrow.width >= BRACE_MIN_WIDTH * style().size,
            "a brace over a narrow base keeps its shape: {}",
            narrow.width
        );
        // The cusp stands under the baseline, and the box reaches the curve it draws.
        let cusp = path(&narrow)
            .segments
            .iter()
            .filter_map(|segment| match segment {
                PathSegment::Curve(.., y) => Some(*y),
                _ => None,
            })
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(cusp > 0.0, "the brace stands under its base: {cusp}");
        assert!(
            narrow.descent >= cusp,
            "the box reaches the cusp it draws: {} against {cusp}",
            narrow.descent
        );
    }

    #[test]
    fn two_constructs_beside_each_other_are_told_apart() {
        let boxed = laid(concat!(
            "<m:oMath><m:eqArr><m:e><m:r><m:t>a</m:t></m:r></m:e></m:eqArr>",
            "<m:func><m:fName><m:r><m:t>sin</m:t></m:r></m:fName>",
            "<m:e><m:r><m:t>x</m:t></m:r></m:e></m:func></m:oMath>",
        ));
        let drawn = |wanted: &str| {
            boxed
                .pieces
                .iter()
                .find_map(|piece| match piece {
                    MathPiece::Text(text) if text.text == wanted => Some(text.as_ref()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("`{wanted}` is drawn"))
        };
        let (array, name) = (drawn("a"), drawn("sin"));
        assert_eq!(
            array.geometry.baseline_pt, name.geometry.baseline_pt,
            "the two stand on one line"
        );
        let end = array.geometry.x_pt + array.width();
        assert!(
            name.geometry.x_pt > end + 0.5,
            "a gap stands between the array and the function beside it: {} against {end}",
            name.geometry.x_pt
        );
    }

    #[test]
    fn a_fraction_draws_a_bar_between_its_sides() {
        let boxed = laid(
            "<m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>",
        );
        assert_eq!(rules(&boxed), 1, "the fraction bar is drawn");
        let faces = Faces::carried();
        let numerator = drawn(&boxed, "a");
        let denominator = drawn(&boxed, "b");
        assert!(
            numerator.geometry.baseline_pt < 0.0,
            "the numerator stands over the bar"
        );
        assert!(
            denominator.geometry.baseline_pt > 0.0,
            "the denominator stands under it"
        );
        // The bar stands on the equation's axis, not on the text baseline a word beside it sits on.
        let bar = boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Rule(rule) => Some(rule),
                _ => None,
            })
            .expect("the bar");
        let axis = -(bar.y_pt + bar.height_pt / 2.0);
        assert!(
            (axis - AXIS * style().size).abs() < 0.01,
            "the bar's centre stands {axis} pt above the baseline, not the axis's {} pt",
            AXIS * style().size
        );
        // Each side keeps the same gap from the bar, measured from the ink it draws. The ink is
        // answered as a reach above the baseline, so the bar's own edges are read the same way.
        let numerator_ink = text_ink(numerator, faces);
        let denominator_ink = text_ink(denominator, faces);
        let above = numerator_ink.1 + bar.y_pt;
        let below = -(bar.y_pt + bar.height_pt) - denominator_ink.0;
        assert!(
            (above - below).abs() < 0.01,
            "the bar keeps {above} pt above it and {below} pt below it"
        );
        assert!(
            (above - FRACTION_GAP * style().size).abs() < 0.01,
            "the gap is the fraction's own: {above} pt against {} pt",
            FRACTION_GAP * style().size
        );
        // The box's reach covers the ink it draws, so an inline fraction does not overhang the line
        // below it.
        assert!(
            boxed.ascent >= numerator_ink.0 - 0.01,
            "the box reaches the numerator's ink: {} against {}",
            boxed.ascent,
            numerator_ink.0
        );
        assert!(
            boxed.descent >= -denominator_ink.1 - 0.01,
            "the box reaches the denominator's ink: {} against {}",
            boxed.descent,
            -denominator_ink.1
        );
    }

    #[test]
    fn a_radical_draws_its_check_mark_and_vinculum() {
        let boxed = laid(
            "<m:oMath><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>",
        );
        assert_eq!(paths(&boxed), 1, "the check mark is drawn");
        assert_eq!(rules(&boxed), 1, "the vinculum is drawn");
        let radicand = drawn(&boxed, "x");
        assert_eq!(radicand.text, "x");
        // The vinculum covers the radicand's ink: its underside stands the radical's gap above the
        // glyph, not the face's line ascent, which would leave the bar floating over what it covers.
        let rule = boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Rule(rule) => Some(rule),
                _ => None,
            })
            .expect("the vinculum");
        let (ink_top, _) = text_ink(radicand, Faces::carried());
        let clearance = -(rule.y_pt + rule.height_pt) - ink_top;
        assert!(
            clearance > 0.0 && clearance < 0.2 * style().size,
            "the vinculum stands {clearance} pt above the ink of what it covers"
        );
    }

    #[test]
    fn a_sum_puts_its_limits_over_and_under_the_operator() {
        let boxed = laid(
            "<m:oMath><m:nary><m:naryPr><m:chr m:val=\"\u{2211}\"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath>",
        );
        let texts = texts(&boxed);
        let operator = texts
            .iter()
            .find(|(text, _)| text == "\u{2211}")
            .expect("the operator");
        let upper = texts.iter().find(|(text, _)| text == "n").expect("n");
        let lower = texts
            .iter()
            .find(|(text, baseline)| text.starts_with('i') && *baseline > operator.1)
            .expect("the lower limit");
        assert!(upper.1 < operator.1, "the upper limit is above");
        assert!(lower.1 > operator.1, "the lower limit is below");
        assert_eq!(operator.0.chars().count(), 1);
        // Each limit stands the operator's own gap from its ink, not from the face's line box, which
        // would leave it most of an em away. The ink is answered as a reach above the baseline.
        let faces = Faces::carried();
        let gap = 0.05 * style().size;
        let lower = boxed
            .pieces
            .iter()
            .find_map(|piece| match piece {
                MathPiece::Text(text) if text.text.starts_with('i') => Some(text.as_ref()),
                _ => None,
            })
            .expect("the lower limit");
        let operator_ink = text_ink(drawn(&boxed, "\u{2211}"), faces);
        let upper_ink = text_ink(drawn(&boxed, "n"), faces);
        let lower_ink = text_ink(lower, faces);
        assert!(
            (upper_ink.1 - operator_ink.0 - gap).abs() < 0.01,
            "the upper limit stands {} pt above the operator's ink, not {gap} pt",
            upper_ink.1 - operator_ink.0
        );
        assert!(
            (operator_ink.1 - lower_ink.0 - gap).abs() < 0.01,
            "the lower limit stands {} pt below it, not {gap} pt",
            operator_ink.1 - lower_ink.0
        );
    }

    #[test]
    fn a_matrix_places_its_rows_and_columns() {
        let boxed = laid(
            "<m:oMath><m:m><m:mr><m:e><m:r><m:t>1</m:t></m:r></m:e><m:e><m:r><m:t>0</m:t></m:r></m:e></m:mr><m:mr><m:e><m:r><m:t>0</m:t></m:r></m:e><m:e><m:r><m:t>1</m:t></m:r></m:e></m:mr></m:m></m:oMath>",
        );
        let texts = texts(&boxed);
        assert_eq!(texts.len(), 4, "four cells are drawn");
        let first: Vec<f64> = texts
            .iter()
            .filter(|(text, _)| text == "1")
            .map(|(_, baseline)| *baseline)
            .collect();
        assert_eq!(first.len(), 2);
        assert!(
            (first[0] - first[1]).abs() > 1.0,
            "the two ones stand on different rows"
        );
        let zero = texts.iter().find(|(text, _)| text == "0").expect("a zero");
        assert!(zero.1.abs() < 1.0, "the first row is on the baseline");
    }

    #[test]
    fn a_script_rises_and_drops() {
        let boxed = laid(
            "<m:oMath><m:sSubSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSubSup></m:oMath>",
        );
        let texts = texts(&boxed);
        let base = texts.iter().find(|(text, _)| text == "x").expect("x");
        let sup = texts.iter().find(|(text, _)| text == "2").expect("2");
        let sub = texts.iter().find(|(text, _)| text == "i").expect("i");
        assert!(sup.1 < base.1, "the superscript rises");
        assert!(sub.1 > base.1, "the subscript drops");
    }

    #[test]
    fn a_delimiter_grows_with_what_it_holds() {
        let boxed = laid(
            "<m:oMath><m:d><m:dPr><m:begChr m:val=\"(\"/><m:endChr m:val=\")\"/></m:dPr><m:e><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:e></m:d></m:oMath>",
        );
        assert_eq!(paths(&boxed), 2, "both delimiters are drawn as geometry");
        let (low, high) = boxed
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                MathPiece::Path(path) => Some(path.segments.iter().map(|segment| match segment {
                    PathSegment::Move(_, y)
                    | PathSegment::Line(_, y)
                    | PathSegment::Curve(_, _, _, _, _, y) => *y,
                })),
                _ => None,
            })
            .flatten()
            .fold((f64::MAX, f64::MIN), |(low, high), y| {
                (low.min(y), high.max(y))
            });
        // The delimiters grow to the ink of what they enclose, not to its face's line box: each end
        // stands the layout's own padding beyond the ink it holds.
        let faces = Faces::carried();
        let fraction = laid(
            "<m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>",
        );
        let padding = PADDING * style().size;
        let (ink, descent) = ink_reach(&fraction, faces);
        let top = -(ink + padding);
        let bottom = descent + padding;
        assert!(
            (high - bottom).abs() < 0.01 && (low - top).abs() < 0.01,
            "the delimiter covers {low}..{high}, not the ink's {top}..{bottom}"
        );
    }

    #[test]
    fn a_construct_past_the_bound_is_named() {
        // The part's own tree is deeper than the walk's bound; the layout names what it could not
        // reach and draws what it can.
        let run = Element {
            name: "r".to_owned(),
            children: vec![Element {
                name: "t".to_owned(),
                text: "x".to_owned(),
                ..Element::default()
            }],
            ..Element::default()
        };
        let mut element = run;
        for _ in 0..=vocabulary().engine.math_depth_max {
            element = Element {
                name: "f".to_owned(),
                children: vec![
                    Element {
                        name: "num".to_owned(),
                        children: vec![element],
                        ..Element::default()
                    },
                    Element {
                        name: "den".to_owned(),
                        children: vec![Element {
                            name: "r".to_owned(),
                            children: vec![Element {
                                name: "t".to_owned(),
                                text: "1".to_owned(),
                                ..Element::default()
                            }],
                            ..Element::default()
                        }],
                        ..Element::default()
                    },
                ],
                ..Element::default()
            };
        }
        let boxed = layout(&element, style(), Faces::carried());
        assert!(boxed.unlaid, "the construct it could not reach is named");
    }

    #[test]
    fn a_run_is_drawn_in_the_style_its_markup_states() {
        // The math italic tells a variable from a word, and the markup states which it is: `m:sty`
        // names the style, `m:nor` turns the italic off — by its presence, or by the value it states
        // — and Word's own run properties, in a `w:rPr` beside the `m:rPr`, state the size, the
        // weight and the slant.
        let faces = Faces::carried();
        let run = |math: &str, word: &str| {
            let markup = format!(
                "<m:oMath><m:r><m:rPr>{math}</m:rPr><w:rPr>{word}</w:rPr><m:t>x</m:t></m:r></m:oMath>"
            );
            let boxed = layout(&element(&markup), style(), faces);
            let text = drawn(&boxed, "x");
            (text.style.italic, text.style.bold, text.geometry.size_pt)
        };
        assert_eq!(
            run("", ""),
            (true, false, 11.0),
            "the math italic is the default"
        );
        assert_eq!(
            run(r#"<m:sty m:val="p"/>"#, ""),
            (false, false, 11.0),
            "plain"
        );
        assert_eq!(
            run(r#"<m:sty m:val="i"/>"#, ""),
            (true, false, 11.0),
            "italic"
        );
        assert_eq!(
            run(r#"<m:sty m:val="b"/>"#, ""),
            (false, true, 11.0),
            "bold"
        );
        assert_eq!(
            run(r#"<m:sty m:val="bi"/>"#, ""),
            (true, true, 11.0),
            "bold italic"
        );
        assert_eq!(
            run("<m:nor/>", ""),
            (false, false, 11.0),
            "a stated no-italic"
        );
        assert_eq!(
            run(r#"<m:nor m:val="0"/>"#, ""),
            (true, false, 11.0),
            "a no-italic that states it is off"
        );
        // `w:sz` counts half-points.
        assert_eq!(
            run("", r#"<w:sz w:val="40"/>"#),
            (true, false, 20.0),
            "a stated size"
        );
        assert_eq!(run("", "<w:b/>"), (true, true, 11.0), "a stated bold");
        assert_eq!(run("", "<w:i/>"), (true, false, 11.0), "a stated italic");
        // The paragraph's own style is the base a run's properties are stated over.
        let paragraph = Style {
            italic: false,
            ..style()
        };
        let boxed = layout(
            &element(
                "<m:oMath><m:r><m:rPr><m:sty m:val=\"i\"/></m:rPr><m:t>x</m:t></m:r></m:oMath>",
            ),
            paragraph,
            faces,
        );
        assert!(
            drawn(&boxed, "x").style.italic,
            "a run states its own italic"
        );
    }

    #[test]
    fn the_same_equation_lays_out_the_same_way_twice() {
        let markup = "<m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>";
        let one = laid(markup);
        let other = laid(markup);
        assert_eq!(one.width.to_bits(), other.width.to_bits());
        assert_eq!(one.ascent.to_bits(), other.ascent.to_bits());
        assert_eq!(one.descent.to_bits(), other.descent.to_bits());
        assert_eq!(texts(&one), texts(&other));
    }
}
