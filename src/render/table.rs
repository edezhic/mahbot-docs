//! The table pieces the three Office arms share: a border edge in the form the document states,
//! resolving one edge against another, a cell's vertical alignment and a row's height rule.
//!
//! Each format spells a border differently, and each arm reads its own spelling into one [`Edge`]:
//! a stroke (weight, colour, dash and compound form) or nothing. An edge the page cannot draw in
//! the stated form — a wave — is drawn as a simpler form and names the one it replaced.
//!
//! A shared edge between two cells resolves as the format resolves it: the heavier stroke wins,
//! comparing the stated width in eighths times the form's border number (dotted and dashed forms
//! weighing one), then the form's precedence, then the ink's brightness, and finally the earlier
//! side in reading order; the caller passes the preferred edge first.

use super::page::{
    self, ArrowType, Compound, Fill, FillSpace, Frame, Item, LineCap, PathSegment, Rule, Shape,
    ShapePath, Stroke, Transform,
};
use crate::vocabulary::vocabulary;
use std::cmp::Ordering;

/// The border form a document states, for the format's own conflict rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BorderForm {
    /// No border stated.
    #[default]
    None,
    /// An explicit `nil`: the side suppresses a border it inherits.
    Nil,
    Single,
    Thick,
    Double,
    Dotted,
    Dashed,
    DotDash,
    DotDotDash,
    Triple,
    ThinThickSmallGap,
    ThickThinSmallGap,
    ThinThickThinSmallGap,
    ThinThickMediumGap,
    ThickThinMediumGap,
    ThinThickThinMediumGap,
    ThinThickLargeGap,
    ThickThinLargeGap,
    ThinThickThinLargeGap,
    Wave,
    DoubleWave,
    DashSmallGap,
    DashDotStroked,
    ThreeDEmboss,
    ThreeDEngrave,
    Outset,
    Inset,
}

impl BorderForm {
    /// The form a WordprocessingML `w:val` names.
    pub(crate) fn word(form: &str) -> Self {
        match form {
            "nil" => Self::Nil,
            "single" => Self::Single,
            "thick" => Self::Thick,
            "double" => Self::Double,
            "dotted" => Self::Dotted,
            "dashed" => Self::Dashed,
            "dotDash" => Self::DotDash,
            "dotDotDash" => Self::DotDotDash,
            "triple" => Self::Triple,
            "thinThickSmallGap" => Self::ThinThickSmallGap,
            "thickThinSmallGap" => Self::ThickThinSmallGap,
            "thinThickThinSmallGap" => Self::ThinThickThinSmallGap,
            "thinThickMediumGap" => Self::ThinThickMediumGap,
            "thickThinMediumGap" => Self::ThickThinMediumGap,
            "thinThickThinMediumGap" => Self::ThinThickThinMediumGap,
            "thinThickLargeGap" => Self::ThinThickLargeGap,
            "thickThinLargeGap" => Self::ThickThinLargeGap,
            "thinThickThinLargeGap" => Self::ThinThickThinLargeGap,
            "wave" => Self::Wave,
            "doubleWave" => Self::DoubleWave,
            "dashSmallGap" => Self::DashSmallGap,
            "dashDotStroked" => Self::DashDotStroked,
            "threeDEmboss" => Self::ThreeDEmboss,
            "threeDEngrave" => Self::ThreeDEngrave,
            "outset" => Self::Outset,
            "inset" => Self::Inset,
            _ => Self::None,
        }
    }

    /// The border number the format's conflict weight multiplies the width by.
    fn border_number(self) -> u32 {
        match self {
            Self::None | Self::Nil => 0,
            Self::Single | Self::Dotted | Self::Dashed => 1,
            Self::Thick => 2,
            Self::Double => 3,
            Self::DotDash => 8,
            Self::DotDotDash => 9,
            Self::Triple => 10,
            Self::ThinThickSmallGap => 11,
            Self::ThickThinSmallGap => 12,
            Self::ThinThickThinSmallGap => 13,
            Self::ThinThickMediumGap => 14,
            Self::ThickThinMediumGap => 15,
            Self::ThinThickThinMediumGap => 16,
            Self::ThinThickLargeGap => 17,
            Self::ThickThinLargeGap => 18,
            Self::ThinThickThinLargeGap => 19,
            Self::Wave => 20,
            Self::DoubleWave => 21,
            Self::DashSmallGap => 22,
            Self::DashDotStroked => 23,
            Self::ThreeDEmboss => 24,
            Self::ThreeDEngrave => 25,
            Self::Outset => 26,
            Self::Inset => 27,
        }
    }

    /// Where the form stands on the format's precedence list: lower wins.
    fn precedence(self) -> u8 {
        match self {
            Self::Single => 0,
            Self::Thick => 1,
            Self::Double => 2,
            Self::Dotted => 3,
            Self::Dashed => 4,
            Self::DotDash => 5,
            Self::DotDotDash => 6,
            Self::Triple => 7,
            Self::ThinThickSmallGap => 8,
            Self::ThickThinSmallGap => 9,
            Self::ThinThickThinSmallGap => 10,
            Self::ThinThickMediumGap => 11,
            Self::ThickThinMediumGap => 12,
            Self::ThinThickThinMediumGap => 13,
            Self::ThinThickLargeGap => 14,
            Self::ThickThinLargeGap => 15,
            Self::ThinThickThinLargeGap => 16,
            Self::Wave => 17,
            Self::DoubleWave => 18,
            Self::DashSmallGap => 19,
            Self::DashDotStroked => 20,
            Self::ThreeDEmboss => 21,
            Self::ThreeDEngrave => 22,
            Self::Outset => 23,
            Self::Inset => 24,
            Self::None | Self::Nil => u8::MAX,
        }
    }

    /// The form a DrawingML line's compound and dash state names.
    pub(crate) fn drawing(
        compound: Compound,
        dashed: bool,
        fallback: Option<&FallbackForm>,
    ) -> Self {
        match fallback {
            Some(FallbackForm::Wave) => Self::Wave,
            Some(FallbackForm::DrawingCompound(_)) => Self::compound(compound),
            Some(_) => Self::Dashed,
            None => {
                if dashed && compound == Compound::Single {
                    Self::Dashed
                } else {
                    Self::compound(compound)
                }
            }
        }
    }

    /// The form a DrawingML compound line names.
    fn compound(compound: Compound) -> Self {
        match compound {
            Compound::Single => Self::Single,
            Compound::Double => Self::Double,
            Compound::Triple => Self::Triple,
            Compound::ThickThin => Self::ThickThinSmallGap,
            Compound::ThinThick => Self::ThinThickSmallGap,
        }
    }
}

/// The form a document states that this renderer cannot draw, and the form it draws instead.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FallbackForm {
    /// Word's wave form, drawn as a dash.
    Wave,
    /// Word's double wave form, drawn as a double dash.
    DoubleWave,
    /// Excel's slanted dash-dot form, drawn as a dash-dot.
    SlantDashDot,
    /// A DrawingML dash this renderer cannot draw, drawn as a dash.
    DrawingDash(String),
    /// A DrawingML compound line with an unsupported dash, drawn as a compound line.
    DrawingCompound(String),
}

impl FallbackForm {
    /// The form the document stated, as the report names it.
    fn stated(&self) -> &str {
        match self {
            Self::Wave => "wave",
            Self::DoubleWave => "double wave",
            Self::SlantDashDot => "slantDashDot",
            Self::DrawingDash(form) | Self::DrawingCompound(form) => form,
        }
    }

    /// The form the page drew instead.
    fn drawn(&self) -> &'static str {
        match self {
            Self::Wave | Self::DrawingDash(_) => "dashed",
            Self::DoubleWave => "double dashed",
            Self::SlantDashDot => "dashDot",
            Self::DrawingCompound(_) => "compound",
        }
    }
}

/// One side of a border as the format resolves it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Edge {
    /// The stroke to draw, or `None` when the side draws nothing.
    pub(crate) stroke: Option<Stroke>,
    /// The stated form this renderer could not draw, when it drew a simpler one instead.
    pub(crate) fallback: Option<FallbackForm>,
    /// The form the document states, which decides conflict precedence and weight.
    pub(crate) form: BorderForm,
}

impl Edge {
    /// A side that draws nothing.
    pub(crate) fn none() -> Self {
        Self::default()
    }

    /// An explicit `nil` side, which suppresses a border it inherits.
    pub(crate) fn nil() -> Self {
        Self {
            form: BorderForm::Nil,
            ..Self::default()
        }
    }

    /// Whether the side states no border at all, rather than an explicit suppression.
    pub(crate) fn is_absent(&self) -> bool {
        self.form == BorderForm::None
    }

    /// Whether the side draws nothing.
    pub(crate) fn is_none(&self) -> bool {
        self.stroke
            .as_ref()
            .is_none_or(|stroke| stroke.width_pt <= 0.0)
    }

    /// The width the side draws at, in points: zero when it draws nothing.
    pub(crate) fn width(&self) -> f64 {
        if self.is_none() {
            0.0
        } else {
            self.stroke.as_ref().map_or(0.0, |stroke| stroke.width_pt)
        }
    }

    /// Note on `page` when this edge fell back from a form the renderer cannot draw.
    pub(crate) fn note_fallback(&self, page: &mut page::Page) {
        let Some(fallback) = &self.fallback else {
            return;
        };
        let form = crate::support::sentence_value(fallback.stated().to_string());
        page.note(vocabulary().marks.format(
            "render_table_border_form",
            &[("form", &form), ("drawn", fallback.drawn())],
        ));
    }

    /// The format's conflict weight: width in eighths of a point times the form's border number,
    /// with dotted and dashed forms fixed at one.
    fn weight(&self) -> f64 {
        if self.is_none() {
            return 0.0;
        }
        match self.form {
            BorderForm::Dotted | BorderForm::Dashed => 1.0,
            BorderForm::None | BorderForm::Nil => 0.0,
            form => (self.width() * 8.0).round().max(0.0) * f64::from(form.border_number()),
        }
    }

    /// The format's colour brightness tiers for an identical-style tie: smaller wins.
    fn brightness(&self) -> [f64; 3] {
        let Some(stroke) = &self.stroke else {
            return [f64::INFINITY; 3];
        };
        let [r, g, b] = stroke.ink.colour;
        [r + b + 2.0 * g, b + 2.0 * g, g]
    }

    /// The heavier of two edges by the format's full conflict rule. An explicit `Nil` on either
    /// side suppresses the other edge. Otherwise `own` is the earlier edge in reading order, so an
    /// exact tie keeps it.
    pub(crate) fn heavier(own: &Self, other: &Self) -> Self {
        if own.form == BorderForm::Nil || other.form == BorderForm::Nil {
            return if own.form == BorderForm::Nil {
                own.clone()
            } else {
                other.clone()
            };
        }
        if own.is_absent() {
            return other.clone();
        }
        if other.is_absent() {
            return own.clone();
        }
        if own.is_none() {
            return other.clone();
        }
        if other.is_none() {
            return own.clone();
        }
        let own_weight = own.weight();
        let other_weight = other.weight();
        if other_weight > own_weight + 1e-9 {
            return other.clone();
        }
        if own_weight > other_weight + 1e-9 {
            return own.clone();
        }
        if own.form != other.form {
            return if other.form.precedence() < own.form.precedence() {
                other.clone()
            } else {
                own.clone()
            };
        }
        for (own_level, other_level) in own.brightness().into_iter().zip(other.brightness()) {
            if other_level < own_level - 1e-9 {
                return other.clone();
            }
            if own_level < other_level - 1e-9 {
                return own.clone();
            }
        }
        own.clone()
    }

    /// The edge scaled by `scale`: its width, dash and compound offsets.
    pub(crate) fn scaled(&self, scale: f64) -> Self {
        let Some(stroke) = &self.stroke else {
            return self.clone();
        };
        let mut stroke = stroke.clone();
        stroke.width_pt *= scale;
        if let Some(dash) = &mut stroke.dash {
            for (on, off) in dash {
                *on *= scale;
                *off *= scale;
            }
        }
        Self {
            stroke: Some(stroke),
            fallback: self.fallback.clone(),
            form: self.form,
        }
    }

    /// Draw this edge as a straight line from `from` to `to`, in points. A solid single opaque line
    /// is a filled rectangle; every other form is a stroked path so its dash and compound parts
    /// are drawn as stated.
    pub(crate) fn draw(&self, page: &mut page::Page, from: (f64, f64), to: (f64, f64)) {
        let Some(stroke) = &self.stroke else {
            return;
        };
        if stroke.width_pt <= 0.0 {
            return;
        }
        let horizontal = (from.1 - to.1).abs() <= page::FIT;
        let vertical = (from.0 - to.0).abs() <= page::FIT;
        let plain = stroke.ink.alpha >= 1.0
            && stroke.dash.is_none()
            && stroke.compound == Compound::Single
            && stroke.cap == LineCap::Flat
            && stroke.head.kind == ArrowType::None
            && stroke.tail.kind == ArrowType::None;
        if plain && (horizontal || vertical) {
            let (x, y, width, height) = if horizontal {
                (
                    from.0.min(to.0),
                    from.1 - stroke.width_pt / 2.0,
                    (to.0 - from.0).abs(),
                    stroke.width_pt,
                )
            } else {
                (
                    from.0 - stroke.width_pt / 2.0,
                    from.1.min(to.1),
                    stroke.width_pt,
                    (to.1 - from.1).abs(),
                )
            };
            page.push(Item::Rule(Rule {
                x_pt: x,
                y_pt: y,
                width_pt: width,
                height_pt: height,
                colour: stroke.ink.colour,
                transform: None,
                restate: None,
            }));
            return;
        }
        let frame = Frame {
            x: from.0.min(to.0),
            y: from.1.min(to.1),
            width: (to.0 - from.0).abs(),
            height: (to.1 - from.1).abs(),
        };
        page.push(Item::Shape(Shape {
            paths: vec![ShapePath {
                segments: vec![
                    PathSegment::Move(from.0, from.1),
                    PathSegment::Line(to.0, to.1),
                ],
                fill: Fill::None,
                stroke: Some(stroke.clone()),
                space: FillSpace {
                    frame,
                    transform: Transform::default(),
                },
            }],
            effects: Vec::new(),
        }));
    }
}

/// One straight border segment, ready to draw and merge with its neighbours.
pub(crate) struct Segment {
    pub(crate) edge: Edge,
    pub(crate) from: (f64, f64),
    pub(crate) to: (f64, f64),
}

/// One axis-aligned border segment during merging.
struct Pending {
    segment: Segment,
    order: usize,
    /// 0 for horizontal, 1 for vertical.
    orientation: u8,
    /// Segments whose fixed coordinates lie within `page::FIT` share a group.
    group: usize,
    /// The fixed coordinate: y for horizontal, x for vertical.
    coord: f64,
    start: f64,
    end: f64,
}

/// The order two edges' drawn forms sort in, grouping identical strokes before the sweep.
fn style_order(one: &Edge, two: &Edge) -> Ordering {
    one.form
        .cmp(&two.form)
        .then_with(|| one.fallback.cmp(&two.fallback))
        .then_with(|| match (&one.stroke, &two.stroke) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(one), Some(two)) => one.total_order(two),
        })
}

/// Merge collinear contiguous border segments that draw the same stroke, as the format draws a
/// table's shared edge as one line rather than one segment per cell. Sorted by line, style and
/// start, so the sweep is linear after the sort.
pub(crate) fn merge_segments(segments: Vec<Segment>) -> Vec<Segment> {
    let mut axis: Vec<Pending> = Vec::new();
    let mut other: Vec<Pending> = Vec::new();
    for (order, mut segment) in segments.into_iter().enumerate() {
        let horizontal = (segment.from.1 - segment.to.1).abs() <= page::FIT;
        let vertical = (segment.from.0 - segment.to.0).abs() <= page::FIT;
        if horizontal {
            if segment.from.0 > segment.to.0 {
                std::mem::swap(&mut segment.from.0, &mut segment.to.0);
            }
            axis.push(Pending {
                coord: segment.from.1,
                start: segment.from.0,
                end: segment.to.0,
                segment,
                order,
                orientation: 0,
                group: 0,
            });
        } else if vertical {
            if segment.from.1 > segment.to.1 {
                std::mem::swap(&mut segment.from.1, &mut segment.to.1);
            }
            axis.push(Pending {
                coord: segment.from.0,
                start: segment.from.1,
                end: segment.to.1,
                segment,
                order,
                orientation: 1,
                group: 0,
            });
        } else {
            other.push(Pending {
                coord: 0.0,
                start: 0.0,
                end: 0.0,
                segment,
                order,
                orientation: 2,
                group: 0,
            });
        }
    }
    axis.sort_by(|one, two| {
        one.orientation
            .cmp(&two.orientation)
            .then_with(|| one.coord.total_cmp(&two.coord))
    });
    let mut group = 0_usize;
    let mut anchor: Option<(u8, f64)> = None;
    for pending in &mut axis {
        if anchor.is_none_or(|(orientation, coord)| {
            orientation != pending.orientation || (pending.coord - coord).abs() > page::FIT
        }) {
            group += 1;
            anchor = Some((pending.orientation, pending.coord));
        }
        pending.group = group;
    }
    axis.sort_by(|one, two| {
        one.orientation
            .cmp(&two.orientation)
            .then_with(|| one.group.cmp(&two.group))
            .then_with(|| style_order(&one.segment.edge, &two.segment.edge))
            .then_with(|| one.start.total_cmp(&two.start))
            .then_with(|| one.order.cmp(&two.order))
    });
    let mut merged: Vec<Pending> = Vec::new();
    for pending in axis {
        if let Some(last) = merged.last_mut()
            && last.orientation == pending.orientation
            && last.group == pending.group
            && last.segment.edge == pending.segment.edge
            && pending.start <= last.end + page::FIT
        {
            last.end = last.end.max(pending.end);
            if last.orientation == 0 {
                last.segment.from = (last.start, last.coord);
                last.segment.to = (last.end, last.coord);
            } else {
                last.segment.from = (last.coord, last.start);
                last.segment.to = (last.coord, last.end);
            }
            continue;
        }
        merged.push(pending);
    }
    merged.extend(other);
    merged.sort_by_key(|pending| pending.order);
    merged.into_iter().map(|pending| pending.segment).collect()
}

/// How a cell's text stands inside its box when the box is taller than the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum VerticalAlign {
    #[default]
    Top,
    Center,
    Bottom,
    /// Spreads the lines from the top of the box to its bottom.
    Distributed,
}

impl VerticalAlign {
    /// The offset of `content` inside `height`.
    pub(crate) fn offset(self, content: f64, height: f64) -> f64 {
        let slack = (height - content).max(0.0);
        match self {
            Self::Top | Self::Distributed => 0.0,
            Self::Center => slack / 2.0,
            Self::Bottom => slack,
        }
    }

    /// The extra gap between `lines` lines of `content` in `height`.
    pub(crate) fn line_gap(self, content: f64, height: f64, lines: usize) -> f64 {
        if self == Self::Distributed && lines > 1 {
            ((height - content) / f64::from(u32::try_from(lines - 1).unwrap_or(u32::MAX))).max(0.0)
        } else {
            0.0
        }
    }
}

/// How a row's height relates to its content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum HeightRule {
    /// At least the content: a row grows to fit what it holds.
    #[default]
    Auto,
    /// At least the stated height, growing to fit taller content.
    AtLeast(f64),
    /// Exactly the stated height: content past it is clipped.
    Exact(f64),
}

impl HeightRule {
    /// The row's height for content `content` points tall.
    pub(crate) fn height(self, content: f64) -> f64 {
        match self {
            Self::Auto => content,
            Self::AtLeast(height) => content.max(height.max(0.0)),
            Self::Exact(height) => height.max(0.0),
        }
    }

    /// The height content is clipped at, when the rule states one.
    pub(crate) fn clip(self) -> Option<f64> {
        match self {
            Self::Exact(height) => Some(height.max(0.0)),
            Self::Auto | Self::AtLeast(_) => None,
        }
    }
}

/// The stroke a border's dash and compound form states, built from a width, ink and form.
pub(crate) fn stroke(
    ink: page::Ink,
    width_pt: f64,
    dash: Option<Vec<(f64, f64)>>,
    compound: Compound,
    fallback: Option<FallbackForm>,
    form: BorderForm,
) -> Edge {
    let mut stroke = Stroke::solid(ink, width_pt);
    stroke.dash = dash;
    stroke.compound = compound;
    Edge {
        stroke: Some(stroke),
        fallback,
        form,
    }
}

/// A dash pattern scaled by a line's width.
pub(crate) fn scaled_dash(pattern: &[f64], width_pt: f64) -> Option<Vec<(f64, f64)>> {
    let scaled: Vec<f64> = pattern.iter().map(|unit| unit * width_pt).collect();
    let pairs: Vec<(f64, f64)> = scaled
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .filter(|(on, off)| *on > 0.0 || *off > 0.0)
        .collect();
    (!pairs.is_empty()).then_some(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collinear_segments_within_a_rounding_step_merge_across_another_style() {
        let ink = page::Ink::opaque(page::colour(Some("FF0000")).expect("red"));
        let red = stroke(ink, 1.0, None, Compound::Single, None, BorderForm::Single);
        let blue = stroke(
            page::Ink::opaque(page::colour(Some("0000FF")).expect("blue")),
            1.0,
            None,
            Compound::Single,
            None,
            BorderForm::Single,
        );
        let segment = |edge: Edge, y: f64, from: f64, to: f64| Segment {
            edge,
            from: (from, y),
            to: (to, y),
        };
        let merged = merge_segments(vec![
            segment(red.clone(), 10.0, 0.0, 10.0),
            segment(blue.clone(), 10.0, 0.0, 10.0),
            segment(red.clone(), 10.0005, 10.0, 20.0),
        ]);
        assert!(
            merged.iter().any(|segment| segment.edge == red
                && segment.from.0.abs() < 0.01
                && (segment.to.0 - 20.0).abs() < 0.01),
            "the red halves merge into one line across the blue style"
        );
        assert!(
            merged
                .iter()
                .any(|segment| segment.edge == blue && (segment.to.0 - 10.0).abs() < 0.01),
            "the blue style stays its own segment"
        );
    }

    #[test]
    fn a_negative_stated_height_clamps_to_zero() {
        assert!(HeightRule::Exact(-5.0).height(10.0).abs() < f64::EPSILON);
        assert!(
            matches!(HeightRule::Exact(-5.0).clip(), Some(value) if value.abs() < f64::EPSILON)
        );
        assert!((HeightRule::AtLeast(-5.0).height(10.0) - 10.0).abs() < f64::EPSILON);
    }
}
