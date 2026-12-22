//! What a shape states it is painted as, and how its geometry is constructed.
//!
//! The three OOXML arms read their own markup — PresentationML `p:sp`, WordprocessingML
//! `wps:wsp`/VML, SpreadsheetML `xdr:sp` — into the neutral paint this module states, then one
//! evaluator constructs the geometry and one painter draws it. A shape's geometry comes from the
//! standard's published preset definitions, a custom outline, a VML path or the shape's own frame
//! when the geometry cannot be constructed; its paint is a fill, an outline and an effect list, each
//! in every form the document states. Whatever the engine cannot draw is named, per property kind,
//! rather than silently replaced.

pub(crate) mod definitions;
pub(crate) mod geometry;
pub(crate) mod paint;

pub(crate) use super::colour::{ANGLE_UNITS, PERCENT_UNITS};
pub(crate) use super::page::{
    Arrow, ArrowSize, ArrowType, ColourChange, Compound, Crop, Effect, Fill, Gradient,
    GradientKind, Ink, LineCap, LineJoin, PictureFit, PictureTreatment, Stroke, Transform,
};
use super::page::{EMU_PER_POINT, Frame, Matrix, PathSegment};
use crate::render::xml::Node;

/// A shape's own frame from an `a:xfrm`: `None` when its offset or extent is absent, and an error
/// when a stated value cannot be parsed.
pub(crate) fn shape_frame(xfrm: &Node) -> Result<Option<Frame>, ()> {
    let offset = frame_pair(xfrm, "a:off", "x", "y")?;
    let extent = frame_pair(xfrm, "a:ext", "cx", "cy")?;
    Ok(match (offset, extent) {
        (Some((x, y)), Some((width, height))) => Some(Frame {
            x,
            y,
            width,
            height,
        }),
        _ => None,
    })
}

/// A stated offset or extent pair in points: `None` when the element is absent, and an error when a
/// stated value cannot be parsed.
fn frame_pair(
    xfrm: &Node,
    element: &str,
    first: &str,
    second: &str,
) -> Result<Option<(f64, f64)>, ()> {
    let Some(node) = xfrm.child(element) else {
        return Ok(None);
    };
    let length = |name: &str| {
        node.attribute(name)
            .and_then(crate::render::parsed)
            .map(|value| value / EMU_PER_POINT)
    };
    let (Some(first), Some(second)) = (length(first), length(second)) else {
        return Err(());
    };
    Ok(Some((first, second)))
}

/// The parts of an `a:xfrm` a placement reads, in points; `None` when a stated value is malformed.
struct XfrmParts {
    own_offset: Option<(f64, f64)>,
    own_extent: Option<(f64, f64)>,
    child_offset: Option<(f64, f64)>,
    child_extent: Option<(f64, f64)>,
    orientation: Orientation,
}

fn xfrm_parts(xfrm: &Node) -> Option<XfrmParts> {
    Some(XfrmParts {
        own_offset: frame_pair(xfrm, "a:off", "x", "y").ok()?,
        own_extent: frame_pair(xfrm, "a:ext", "cx", "cy").ok()?,
        child_offset: frame_pair(xfrm, "a:chOff", "x", "y").ok()?,
        child_extent: frame_pair(xfrm, "a:chExt", "cx", "cy").ok()?,
        orientation: Orientation::read(Some(xfrm))?,
    })
}

impl XfrmParts {
    fn own_origin(&self) -> (f64, f64) {
        self.own_offset.unwrap_or((0.0, 0.0))
    }

    fn child_origin(&self) -> (f64, f64) {
        self.child_offset.unwrap_or((0.0, 0.0))
    }

    fn child_extent(&self, default: (f64, f64)) -> (f64, f64) {
        self.child_extent.unwrap_or(default)
    }

    /// A group's own frame: its offset and extent, the extent falling back to its child space's.
    fn frame(&self) -> Option<Frame> {
        let (width, height) = self.own_extent.or(self.child_extent)?;
        let (x, y) = self.own_origin();
        Some(Frame {
            x,
            y,
            width,
            height,
        })
    }
}

/// A placement mapping `child` coordinates onto `frame`, rotated and flipped about the frame's
/// centre.
fn placement_in(
    parts: &XfrmParts,
    frame: Frame,
    child_offset: (f64, f64),
    child_extent: (f64, f64),
) -> Option<Placement> {
    let (dx, dy) = child_offset;
    let across = ratio(frame.width, child_extent.0);
    let down = ratio(frame.height, child_extent.1);
    Placement::scale_translate(across, down, frame.x - dx * across, frame.y - dy * down).oriented(
        parts.orientation,
        (frame.x + frame.width / 2.0, frame.y + frame.height / 2.0),
    )
}

/// The placement a group's `a:xfrm` states: its own offset and extent against the extent its
/// children were drawn in, rotated and flipped about the group's frame centre. A group stating
/// neither extent is zero-sized at its stated offset and still turns its children; a stated value
/// that cannot be parsed refuses the transform.
pub(crate) fn group_placement(xfrm: &Node) -> Option<Placement> {
    let parts = xfrm_parts(xfrm)?;
    let frame = parts.frame().unwrap_or_else(|| {
        let (x, y) = parts.own_origin();
        Frame {
            x,
            y,
            width: 0.0,
            height: 0.0,
        }
    });
    placement_in(
        &parts,
        frame,
        parts.child_origin(),
        parts.child_extent((frame.width, frame.height)),
    )
}

/// The placement a group's `a:xfrm` states into `frame`, its child coordinates defaulting to that
/// frame's extent.
pub(crate) fn group_placement_into(xfrm: &Node, frame: Frame) -> Option<Placement> {
    let parts = xfrm_parts(xfrm)?;
    placement_in(
        &parts,
        frame,
        parts.child_origin(),
        parts.child_extent((frame.width, frame.height)),
    )
}

/// The frame a group's `a:xfrm` states for its own box in its parent's coordinates: its offset,
/// defaulting to the origin, and its extent, falling back to its child space's; `None` when no
/// extent is stated or a stated transform value is malformed.
pub(crate) fn group_box(xfrm: &Node) -> Option<Frame> {
    xfrm_parts(xfrm)?.frame()
}

/// Compose a group's placement after `outer`, filling `anchor` for an outermost group placed by a
/// spreadsheet anchor, and naming whether a stated transform could not be parsed or composed; a
/// failed or absent transform keeps `outer`.
pub(crate) fn compose_group_placement(
    outer: Placement,
    xfrm: Option<&Node>,
    anchor: Option<Frame>,
) -> (Placement, bool) {
    let Some(xfrm) = xfrm else {
        return (outer, false);
    };
    let inner = match anchor {
        Some(anchor) => group_placement_into(xfrm, anchor),
        None => group_placement(xfrm),
    };
    let Some(inner) = inner else {
        return (outer, true);
    };
    match outer.then(inner) {
        Some(placement) => (placement, false),
        None => (outer, true),
    }
}

/// How much a path's fill is shaded from the shape's stated fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FillShade {
    Normal,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

/// One sub-path of a shape's geometry, in points relative to the frame's top-left corner.
#[derive(Clone, Debug)]
pub(crate) struct GeometryPath {
    pub(crate) segments: Vec<PathSegment>,
    /// Whether the fill paints this sub-path.
    pub(crate) fill: bool,
    /// Whether the outline strokes this sub-path.
    pub(crate) stroke: bool,
    /// How this sub-path's fill is shaded, when the definition states a shade.
    pub(crate) shade: FillShade,
}

/// A constructed shape geometry: its sub-paths and the rectangle its text stands in.
#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    pub(crate) paths: Vec<GeometryPath>,
    /// The preset's text rectangle, relative to the frame's top-left corner in points; `None` when
    /// the geometry defines none, and the shape's frame stands.
    pub(crate) text_rect: Option<Frame>,
}

/// One property kind the engine could not draw, named rather than silently dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Issue {
    /// A shape kind the renderer did not draw.
    Shape,
    /// A geometry the engine could not construct.
    Geometry,
    /// A fill the engine could not draw.
    Fill,
    /// An outline the engine could not draw.
    Outline,
    /// An effect the engine could not draw.
    Effect,
    /// A property the engine ignored — three dimensions, a shape attribute no rule applies.
    Property,
}

impl Issue {
    /// The page-kind an undrawn property is counted as.
    pub(crate) fn unshown(self) -> crate::unshown::UnshownKind {
        match self {
            Self::Shape => crate::unshown::UnshownKind::Shape,
            Self::Geometry => crate::unshown::UnshownKind::ShapeGeometry,
            Self::Fill => crate::unshown::UnshownKind::ShapeFill,
            Self::Outline => crate::unshown::UnshownKind::ShapeOutline,
            Self::Effect => crate::unshown::UnshownKind::ShapeEffect,
            Self::Property => crate::unshown::UnshownKind::ShapeProperty,
        }
    }
}

/// The fill elements a group's own properties may state.
pub(crate) const FILL_ELEMENTS: &[&str] = &[
    "a:noFill",
    "a:solidFill",
    "a:gradFill",
    "a:blipFill",
    "a:pattFill",
    "a:grpFill",
];
/// The first fill element `node` states.
pub(crate) fn fill_child(node: &Node) -> Option<&Node> {
    node.children
        .iter()
        .find(|child| FILL_ELEMENTS.contains(&child.name.as_str()))
}

/// Whether an XML boolean attribute value is true.
pub(crate) fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "t"
    )
}

/// A group's rotation and flip, without a centre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Orientation {
    pub(crate) rotation_deg: f64,
    pub(crate) flip_h: bool,
    pub(crate) flip_v: bool,
}

impl Orientation {
    /// The orientation an `a:xfrm` states, or `None` when its rotation cannot be parsed.
    fn read(xfrm: Option<&Node>) -> Option<Self> {
        let Some(xfrm) = xfrm else {
            return Some(Self::default());
        };
        Some(Self {
            rotation_deg: match xfrm.attribute("rot") {
                Some(value) => crate::render::parsed(value)? / ANGLE_UNITS,
                None => 0.0,
            },
            flip_h: xfrm.attribute("flipH").is_some_and(truthy),
            flip_v: xfrm.attribute("flipV").is_some_and(truthy),
        })
    }

    /// The orientation an `a:xfrm` states, naming a rotation that cannot be parsed.
    pub(crate) fn checked(xfrm: Option<&Node>, issues: &mut Vec<Issue>) -> Self {
        Self::read(xfrm).unwrap_or_else(|| {
            issues.push(Issue::Property);
            Self::default()
        })
    }

    /// Whether this transform moves nothing.
    pub(crate) fn is_identity(&self) -> bool {
        self.rotation_deg.rem_euclid(360.0) == 0.0 && !self.flip_h && !self.flip_v
    }

    /// The 2x2 matrix mapping `(x, y)` to `(a x + b y, c x + d y)`.
    fn linear(&self) -> Matrix {
        super::page::matrix(self.rotation_deg, self.flip_h, self.flip_v)
    }

    /// The rotation and flip a linear matrix states.
    fn from_linear([a, b, c, d]: Matrix) -> Self {
        let theta = c.atan2(a);
        let (sin, cos) = theta.sin_cos();
        Self {
            rotation_deg: theta.to_degrees(),
            flip_h: false,
            flip_v: -sin * b + cos * d < 0.0,
        }
    }

    /// This orientation applied after `inner`.
    pub(crate) fn then(self, inner: Self) -> Self {
        let [oa, ob, oc, od] = self.linear();
        let [ia, ib, ic, id] = inner.linear();
        Self::from_linear([
            oa * ia + ob * ic,
            oa * ib + ob * id,
            oc * ia + od * ic,
            oc * ib + od * id,
        ])
    }
}

/// A child coordinate space's affine map onto the page: scale, translation, rotation and flip.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Placement {
    pub(crate) fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub(crate) fn scale_translate(across: f64, down: f64, right: f64, under: f64) -> Self {
        Self {
            a: across,
            b: 0.0,
            c: 0.0,
            d: down,
            e: right,
            f: under,
        }
    }

    /// The affine map of a shape transform about its own centre.
    pub(crate) fn of_transform(transform: Transform) -> Self {
        let [a, b, c, d] =
            super::page::matrix(transform.rotation_deg, transform.flip_h, transform.flip_v);
        Self {
            a,
            b,
            c,
            d,
            e: transform.centre_x - (a * transform.centre_x + b * transform.centre_y)
                + transform.offset_x_pt,
            f: transform.centre_y - (c * transform.centre_x + d * transform.centre_y)
                + transform.offset_y_pt,
        }
    }

    /// This placement as a rotation, flip and translation, or `None` when it moves nothing.
    pub(crate) fn as_transform(self) -> Option<Transform> {
        const IDENTITY: f64 = 1e-12;
        if (self.a - 1.0).abs() <= IDENTITY
            && self.b.abs() <= IDENTITY
            && self.c.abs() <= IDENTITY
            && (self.d - 1.0).abs() <= IDENTITY
            && self.e.abs() <= IDENTITY
            && self.f.abs() <= IDENTITY
        {
            return None;
        }
        let orientation = Orientation::from_linear([self.a, self.b, self.c, self.d]);
        let reflection = orientation.flip_v;
        let det = (1.0 - self.a) * (1.0 - self.d) - self.b * self.c;
        let (centre_x, centre_y, shift_x, shift_y) = if reflection {
            // A reflection fixes every point of its mirror line, so `I - M` is rank one: the
            // least-squares centre picks the point on that line, and its residual translation is the
            // glide along the line, kept as the offset so the transform states the whole map.
            let norm =
                (1.0 - self.a).powi(2) + self.b.powi(2) + self.c.powi(2) + (1.0 - self.d).powi(2);
            let centre_x = ((1.0 - self.a) * self.e - self.b * self.f) / norm;
            let centre_y = (-self.c * self.e + (1.0 - self.d) * self.f) / norm;
            (
                centre_x,
                centre_y,
                self.e - ((1.0 - self.a) * centre_x - self.b * centre_y),
                self.f - (-self.c * centre_x + (1.0 - self.d) * centre_y),
            )
        } else if det.abs() > 1e-9 {
            (
                (self.e * (1.0 - self.d) + self.b * self.f) / det,
                ((1.0 - self.a) * self.f + self.c * self.e) / det,
                0.0,
                0.0,
            )
        } else {
            // A pure translation, or a rotation too small for `I - M` to state a centre: keeping
            // the linear part at the origin and the whole translation in the offset is exact.
            (0.0, 0.0, self.e, self.f)
        };
        Some(Transform {
            rotation_deg: orientation.rotation_deg,
            flip_h: orientation.flip_h,
            flip_v: orientation.flip_v,
            centre_x,
            centre_y,
            offset_x_pt: shift_x,
            offset_y_pt: shift_y,
        })
    }

    /// This placement with `orientation` applied after it, around `pivot` in parent coordinates.
    pub(crate) fn oriented(self, orientation: Orientation, pivot: (f64, f64)) -> Option<Self> {
        if orientation.is_identity() {
            return self.finite().then_some(self);
        }
        let [oa, ob, oc, od] = orientation.linear();
        let (px, py) = pivot;
        let composed = Self {
            a: oa * self.a + ob * self.c,
            b: oa * self.b + ob * self.d,
            c: oc * self.a + od * self.c,
            d: oc * self.b + od * self.d,
            e: oa * self.e + ob * self.f + px - (oa * px + ob * py),
            f: oc * self.e + od * self.f + py - (oc * px + od * py),
        };
        composed.finite().then_some(composed)
    }

    /// This placement applied after `inner`: `self(inner(point))`.
    pub(crate) fn then(self, inner: Self) -> Option<Self> {
        let composed = Self {
            a: self.a * inner.a + self.b * inner.c,
            b: self.a * inner.b + self.b * inner.d,
            c: self.c * inner.a + self.d * inner.c,
            d: self.c * inner.b + self.d * inner.d,
            e: self.a * inner.e + self.b * inner.f + self.e,
            f: self.c * inner.e + self.d * inner.f + self.f,
        };
        composed.finite().then_some(composed)
    }

    fn finite(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|value| value.is_finite())
    }

    fn map_point(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.b * y + self.e,
            self.c * x + self.d * y + self.f,
        )
    }

    /// `frame` in the page's own coordinates, held to the largest page a render draws.
    pub(crate) fn frame(self, frame: Frame) -> Frame {
        let centre_x = frame.x + frame.width / 2.0;
        let centre_y = frame.y + frame.height / 2.0;
        let (mx, my) = self.map_point(centre_x, centre_y);
        let width = held(frame.width * self.a.hypot(self.c));
        let height = held(frame.height * self.b.hypot(self.d));
        Frame {
            x: held(mx - width / 2.0),
            y: held(my - height / 2.0),
            width,
            height,
        }
    }

    /// The factor a child's vertical lengths and text size are scaled by.
    pub(crate) fn vertical_scale(self) -> f64 {
        self.b.hypot(self.d)
    }

    /// A vector mapped by this placement's linear part, including its scale.
    pub(crate) fn vector(self, dx: f64, dy: f64) -> (f64, f64) {
        (self.a * dx + self.b * dy, self.c * dx + self.d * dy)
    }

    /// The orientation this placement's linear part carries, unaffected by its scale.
    pub(crate) fn orientation(self) -> Orientation {
        Orientation::from_linear([self.a, self.b, self.c, self.d])
    }
}

/// Hold a coordinate to the largest page a render draws, mapping an infinity to zero.
pub(crate) fn held(value: f64) -> f64 {
    let max = crate::vocabulary::vocabulary().render.page_pt_max;
    if value.is_finite() {
        value.clamp(-max, max)
    } else {
        0.0
    }
}

/// A ratio of two lengths, one when the divisor is not positive or the quotient is not finite.
pub(crate) fn ratio(outer: f64, inner: f64) -> f64 {
    if inner > 0.0 {
        let ratio = outer / inner;
        if ratio.is_finite() { ratio } else { 1.0 }
    } else {
        1.0
    }
}

/// Apply `placement`'s rotation, flip and scale to a shape's own transform and effect offsets about
/// its mapped centre.
pub(crate) fn apply_placement(paint: &mut ShapePaint, placement: Placement) {
    let outer = placement.orientation();
    if !outer.is_identity() {
        let inner = paint.transform;
        let combined = outer.then(Orientation {
            rotation_deg: inner.rotation_deg,
            flip_h: inner.flip_h,
            flip_v: inner.flip_v,
        });
        paint.transform = Transform {
            rotation_deg: combined.rotation_deg,
            flip_h: combined.flip_h,
            flip_v: combined.flip_v,
            centre_x: inner.centre_x,
            centre_y: inner.centre_y,
            offset_x_pt: inner.offset_x_pt,
            offset_y_pt: inner.offset_y_pt,
        };
    }
    for effect in &mut paint.effects {
        let (x, y) = effect.offsets_mut();
        let (mapped_x, mapped_y) = placement.vector(*x, *y);
        *x = held(mapped_x);
        *y = held(mapped_y);
    }
}

/// Whether an item draws nothing: a shape with no paths is no page item.
pub(crate) fn is_empty(item: &crate::render::page::Item) -> bool {
    matches!(item, crate::render::page::Item::Shape(shape) if shape.paths.is_empty())
}

/// `item` when it draws something.
pub(crate) fn non_empty(item: crate::render::page::Item) -> Option<crate::render::page::Item> {
    (!is_empty(&item)).then_some(item)
}

/// Count each property kind a shape could not draw on `page`.
pub(crate) fn note_issues(
    page: &mut crate::render::page::Page,
    issues: impl IntoIterator<Item = Issue>,
) {
    for issue in unique_issues(issues) {
        page.add_unshown(issue.unshown(), 1);
    }
}

/// Report a picture's issues: every non-effect kind once, and each unsupported effect its own
/// picture-effect entry.
pub(crate) fn note_picture_issues(
    page: &mut crate::render::page::Page,
    issues: impl IntoIterator<Item = Issue>,
) {
    let mut seen = Vec::new();
    for issue in issues {
        if matches!(issue, Issue::Effect) || !seen.contains(&issue) {
            seen.push(issue);
            let kind = if matches!(issue, Issue::Effect) {
                crate::unshown::UnshownKind::PictureEffect
            } else {
                issue.unshown()
            };
            page.add_unshown(kind, 1);
        }
    }
}

/// Each picture a shape's paths fill, once per picture part, with every path that carries it.
pub(crate) fn pictures(
    shape: &crate::render::page::Shape,
) -> Vec<(
    &std::rc::Rc<crate::render::picture::Embedded>,
    Vec<&crate::render::page::ShapePath>,
)> {
    let mut grouped: Vec<(
        &std::rc::Rc<crate::render::picture::Embedded>,
        Vec<&crate::render::page::ShapePath>,
    )> = Vec::new();
    for path in &shape.paths {
        let Fill::Picture { picture, .. } = &path.fill else {
            continue;
        };
        if let Some((_, paths)) = grouped
            .iter_mut()
            .find(|(held, _)| std::rc::Rc::ptr_eq(held, picture))
        {
            paths.push(path);
        } else {
            grouped.push((picture, vec![path]));
        }
    }
    grouped
}

/// Each property kind once, in the order first named.
pub(crate) fn unique_issues(issues: impl IntoIterator<Item = Issue>) -> Vec<Issue> {
    let mut unique = Vec::new();
    for issue in issues {
        if !unique.contains(&issue) {
            unique.push(issue);
        }
    }
    unique
}

/// One shape ready to paint: its geometry, fill, outline, effects and transform.
#[derive(Clone, Debug)]
pub(crate) struct ShapePaint {
    pub(crate) geometry: Geometry,
    pub(crate) fill: Fill,
    pub(crate) stroke: Option<Stroke>,
    pub(crate) effects: Vec<Effect>,
    pub(crate) transform: Transform,
}

impl ShapePaint {
    /// Whether the shape states any paint at all: a fill, an outline or an effect. This is the
    /// loss-naming test — an effect-only shape draws no path but is still named as not drawn.
    pub(crate) fn paints(&self) -> bool {
        !matches!(self.fill, Fill::None) || self.stroke.is_some() || !self.effects.is_empty()
    }
    /// Whether the shape states a fill or an outline a page draws; an effect alone draws no path,
    /// so it does not make a branch drawable.
    pub(crate) fn draws_path(&self) -> bool {
        !matches!(self.fill, Fill::None) || self.stroke.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_turns_its_children_s_effect_offsets() {
        let mut paint = ShapePaint {
            geometry: Geometry {
                paths: Vec::new(),
                text_rect: None,
            },
            fill: Fill::None,
            stroke: None,
            effects: vec![Effect::Shadow {
                ink: Ink::opaque([0.0, 0.0, 0.0]),
                offset_x_pt: 10.0,
                offset_y_pt: 0.0,
            }],
            transform: Transform {
                rotation_deg: 0.0,
                flip_h: false,
                flip_v: false,
                centre_x: 0.0,
                centre_y: 0.0,
                offset_x_pt: 0.0,
                offset_y_pt: 0.0,
            },
        };
        let placement = Placement::scale_translate(1.0, 1.0, 0.0, 0.0)
            .oriented(
                Orientation {
                    rotation_deg: 90.0,
                    flip_h: false,
                    flip_v: false,
                },
                (0.0, 0.0),
            )
            .expect("a finite placement");
        apply_placement(&mut paint, placement);
        let Effect::Shadow {
            offset_x_pt,
            offset_y_pt,
            ..
        } = paint.effects[0]
        else {
            panic!("the shadow remains");
        };
        assert!(offset_x_pt.abs() < 1e-9);
        assert!((offset_y_pt - 10.0).abs() < 1e-9);
    }

    #[test]
    fn a_group_stating_only_rotation_keeps_it() {
        let (xfrm, _) = crate::render::xml::tree(br#"<a:xfrm rot="5400000"/>"#).expect("a tree");
        let placement = group_placement(&xfrm).expect("a placement");
        let orientation = placement.orientation();
        assert!(!orientation.flip_h && !orientation.flip_v);
        assert!(!orientation.is_identity());
        assert!((orientation.rotation_deg - 90.0).abs() < 1e-9);
    }

    #[test]
    fn a_group_stating_only_its_offset_keeps_it() {
        let (xfrm, _) = crate::render::xml::tree(
            br#"<a:xfrm xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
                 <a:off x="1270000" y="635000"/></a:xfrm>"#,
        )
        .expect("a tree");
        let placement = group_placement(&xfrm).expect("a placement");
        let (x, y) = placement.map_point(0.0, 0.0);
        assert!((x - 100.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_shape_frame_ignores_its_child_space() {
        let (xfrm, _) = crate::render::xml::tree(
            br#"<a:xfrm xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
                 <a:off x="127000" y="63500"/><a:ext cx="254000" cy="127000"/>
                 <a:chOff x="bad" y="0"/><a:chExt cx="bad" cy="0"/></a:xfrm>"#,
        )
        .expect("a tree");
        let frame = shape_frame(&xfrm)
            .expect("the child space is not read")
            .expect("a frame");
        assert!((frame.x - 10.0).abs() < 1e-9 && (frame.width - 20.0).abs() < 1e-9);
    }

    #[test]
    fn an_overflowing_effect_offset_is_held_finite() {
        let mut paint = ShapePaint {
            geometry: Geometry {
                paths: Vec::new(),
                text_rect: None,
            },
            fill: Fill::None,
            stroke: None,
            effects: vec![Effect::Shadow {
                ink: Ink::opaque([0.0, 0.0, 0.0]),
                offset_x_pt: 1e308,
                offset_y_pt: 1e308,
            }],
            transform: Transform {
                rotation_deg: 0.0,
                flip_h: false,
                flip_v: false,
                centre_x: 0.0,
                centre_y: 0.0,
                offset_x_pt: 0.0,
                offset_y_pt: 0.0,
            },
        };
        let placement = Placement::scale_translate(1e10, 1e10, 0.0, 0.0);
        apply_placement(&mut paint, placement);
        let Effect::Shadow {
            offset_x_pt,
            offset_y_pt,
            ..
        } = paint.effects[0]
        else {
            panic!("the shadow remains");
        };
        assert!(offset_x_pt.is_finite() && offset_y_pt.is_finite());
    }
    #[test]
    fn an_identity_placement_is_not_a_transform() {
        assert!(Placement::identity().as_transform().is_none());
    }

    #[test]
    fn a_translation_round_trips_through_a_transform() {
        let placement = Placement::scale_translate(1.0, 1.0, 12.0, -4.0);
        let transform = placement
            .as_transform()
            .expect("a translation is a transform");
        for (x, y) in [(0.0, 0.0), (10.0, 20.0)] {
            let (want_x, want_y) = placement.map_point(x, y);
            let (got_x, got_y) = transform.apply(x, y);
            assert!((got_x - want_x).abs() < 1e-9 && (got_y - want_y).abs() < 1e-9);
        }
    }

    #[test]
    fn a_tiny_rotation_round_trips_through_a_transform() {
        let placement = Placement::scale_translate(1.0, 1.0, 0.0, 0.0)
            .oriented(
                Orientation {
                    rotation_deg: 0.001,
                    flip_h: false,
                    flip_v: false,
                },
                (50.0, 50.0),
            )
            .expect("a finite placement");
        let transform = placement
            .as_transform()
            .expect("a tiny rotation is a transform");
        for (x, y) in [(0.0, 0.0), (120.0, 40.0), (50.0, 50.0)] {
            let (want_x, want_y) = placement.map_point(x, y);
            let (got_x, got_y) = transform.apply(x, y);
            assert!((got_x - want_x).abs() < 1e-6 && (got_y - want_y).abs() < 1e-6);
        }
    }

    #[test]
    fn a_reflection_round_trips_through_a_transform() {
        let flip = Transform {
            rotation_deg: 0.0,
            flip_h: true,
            flip_v: false,
            centre_x: 100.0,
            centre_y: 50.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        };
        let placement = Placement::of_transform(flip);
        let back = placement.as_transform().expect("a reflection has a centre");
        for (x, y) in [(0.0, 0.0), (120.0, 40.0), (100.0, 50.0)] {
            let (want_x, want_y) = flip.apply(x, y);
            let (got_x, got_y) = back.apply(x, y);
            assert!((got_x - want_x).abs() < 1e-9 && (got_y - want_y).abs() < 1e-9);
        }
        let turned = Transform {
            rotation_deg: 90.0,
            ..flip
        };
        assert!(
            Placement::of_transform(turned)
                .then(Placement::of_transform(flip))
                .and_then(Placement::as_transform)
                .is_some(),
            "a composed flipped placement keeps a transform"
        );
    }

    #[test]
    fn a_composed_flip_and_glide_round_trips_through_a_transform() {
        let flipped = Placement::of_transform(Transform {
            rotation_deg: 23.0,
            flip_h: true,
            flip_v: false,
            centre_x: 100.0,
            centre_y: 50.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
        });
        let placement = flipped
            .then(Placement::scale_translate(1.0, 1.0, 12.0, -7.0))
            .expect("a finite composition");
        let transform = placement
            .as_transform()
            .expect("a composed flip is a transform");
        for (x, y) in [(0.0, 0.0), (120.0, 40.0), (100.0, 50.0)] {
            let (want_x, want_y) = placement.map_point(x, y);
            let (got_x, got_y) = transform.apply(x, y);
            assert!(
                (got_x - want_x).abs() < 1e-9 && (got_y - want_y).abs() < 1e-9,
                "({x}, {y}): ({got_x}, {got_y}) against ({want_x}, {want_y})"
            );
        }
    }
}
