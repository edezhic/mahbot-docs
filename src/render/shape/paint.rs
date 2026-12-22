//! Reading a DrawingML shape's paint: its geometry, fill, outline, effects and style reference.
//!
//! One reader answers all three OOXML arms: PresentationML `p:sp`, WordprocessingML `wps:wsp` and
//! SpreadsheetML `xdr:sp` all state their paint in the same DrawingML vocabulary. A shape's own
//! properties win over its style reference, the style reference resolves against the theme's fill,
//! outline and effect style lists, and whatever no rule can draw is returned as an [`Issue`] rather
//! than being silently replaced.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::render::picture::Embedded;

use super::super::theme::Palette;
use super::geometry;
use super::{
    ANGLE_UNITS, Arrow, ArrowSize, ArrowType, ColourChange, Compound, Crop, Effect, Fill,
    FillShade, Geometry, Gradient, GradientKind, Ink, Issue, LineCap, LineJoin, Orientation,
    PERCENT_UNITS, PictureFit, PictureTreatment, ShapePaint, Stroke, Transform,
};
use crate::render::colour;
use crate::render::page::{EMU_PER_POINT, FillSpace, Frame, Item, PathSegment, Shape, ShapePath};
use crate::render::parsed;
use crate::render::xml::Node;
use crate::vocabulary::vocabulary;

/// The default line width in points when a line states none.
const DEFAULT_LINE: f64 = 1.0;
/// The default miter limit, DrawingML's 800000 of a line width.
const DEFAULT_MITER: f64 = 8.0;
/// The default start alpha of a reflection.
const REFLECTION_START: f64 = 0.5;
/// The default fade direction of a reflection: 90 degrees.
const REFLECTION_FADE_DIRECTION: f64 = 90.0 * ANGLE_UNITS;

/// The theme's colour scheme, plus the format scheme's fill, line and effect style lists.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct ThemeScheme {
    pub(crate) colours: Rc<Palette>,
    fills: Vec<Node>,
    bg_fills: Vec<Node>,
    lines: Vec<Node>,
    effects: Vec<Node>,
}

impl ThemeScheme {
    /// The scheme a theme part states, or an empty one when it states none.
    pub(crate) fn read(root: &Node) -> Self {
        let mut scheme = Self {
            colours: Rc::new(Palette::from_root(root)),
            ..Self::default()
        };
        let Some(elements) = root.child("a:themeElements") else {
            return scheme;
        };
        let Some(formats) = elements.child("a:fmtScheme") else {
            return scheme;
        };
        let list = |name: &str| -> Vec<Node> {
            formats
                .child(name)
                .map(|node| node.children.clone())
                .unwrap_or_default()
        };
        scheme.fills = list("a:fillStyleLst");
        scheme.bg_fills = list("a:bgFillStyleLst");
        scheme.lines = list("a:lnStyleLst");
        scheme.effects = list("a:effectStyleLst");
        scheme
    }

    /// The fill style entry at `index`, counted from one.
    fn fill_style(&self, index: usize) -> Option<&Node> {
        index.checked_sub(1).and_then(|at| self.fills.get(at))
    }

    /// The fill style entry a background reference `index` names: 1..=999 from the fill style list
    /// and 1001..=1003 from the background fill style list.
    pub(crate) fn background_style(&self, index: usize) -> Option<&Node> {
        match index {
            1..=999 => self.fill_style(index),
            1001..=1003 => self.bg_fills.get(index - 1001),
            _ => None,
        }
    }

    /// The line style entry at `index`, counted from one.
    fn line_style(&self, index: usize) -> Option<&Node> {
        index.checked_sub(1).and_then(|at| self.lines.get(at))
    }

    /// The effect style entry at `index`, counted from one.
    fn effect_style(&self, index: usize) -> Option<&Node> {
        index.checked_sub(1).and_then(|at| self.effects.get(at))
    }
}

/// The logical colour map a document without its own uses: the four logical slots map onto the
/// theme's first dark and light colours, as DrawingML's default colour map states them.
pub(crate) fn default_map() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("tx1".to_string(), "dk1".to_string());
    map.insert("bg1".to_string(), "lt1".to_string());
    map.insert("tx2".to_string(), "dk2".to_string());
    map.insert("bg2".to_string(), "lt2".to_string());
    map
}

/// How a shape's fill resolves: the theme it names and the media its relationships resolve.
pub(crate) struct Context<'a> {
    pub(crate) theme: &'a ThemeScheme,
    pub(crate) map: &'a BTreeMap<String, String>,
    pub(crate) rels: Option<&'a BTreeMap<String, String>>,
    /// The fill a group gives its children when one of them states `a:grpFill`.
    pub(crate) group_fill: Option<&'a Fill>,
    /// The picture statement behind `group_fill`, when that fill is a picture.
    pub(crate) group_picture: Option<&'a PictureFill>,
}

impl<'a> Context<'a> {
    /// A context over `theme` and `map` with no relationships and no group paint.
    pub(crate) fn plain(theme: &'a ThemeScheme, map: &'a BTreeMap<String, String>) -> Self {
        Self {
            theme,
            map,
            rels: None,
            group_fill: None,
            group_picture: None,
        }
    }

    /// A context over `theme`, `map` and `rels` with no group paint.
    pub(crate) fn with_rels(
        theme: &'a ThemeScheme,
        map: &'a BTreeMap<String, String>,
        rels: &'a BTreeMap<String, String>,
    ) -> Self {
        Self {
            theme,
            map,
            rels: Some(rels),
            group_fill: None,
            group_picture: None,
        }
    }

    /// The same context over `rels`, keeping its group paint.
    pub(crate) fn over_rels<'b>(&self, rels: &'b BTreeMap<String, String>) -> Context<'b>
    where
        'a: 'b,
    {
        Context {
            theme: self.theme,
            map: self.map,
            rels: Some(rels),
            group_fill: self.group_fill,
            group_picture: self.group_picture,
        }
    }

    /// The same context with `group_fill` and `group_picture` as the group paint.
    pub(crate) fn with_group_paint<'b>(
        &self,
        group_fill: Option<&'b Fill>,
        group_picture: Option<&'b PictureFill>,
    ) -> Context<'b>
    where
        'a: 'b,
    {
        Context {
            theme: self.theme,
            map: self.map,
            rels: self.rels,
            group_fill,
            group_picture,
        }
    }

    /// The ink `element` states, through the theme and its colour map, with `placeholder` for
    /// `phClr`.
    fn ink(&self, element: &Node, placeholder: Option<Ink>) -> Option<Ink> {
        colour::read(element, self.theme.colours.scheme(), self.map, placeholder)
    }

    /// The first colour child of `parent`, resolved.
    fn ink_in(&self, parent: &Node, placeholder: Option<Ink>) -> Option<Ink> {
        parent
            .children
            .iter()
            .find(|child| is_colour(child))
            .and_then(|child| self.ink(child, placeholder))
    }
}

/// Whether `node` is one of the DrawingML colour choice elements.
fn is_colour(node: &Node) -> bool {
    matches!(
        node.name.as_str(),
        "a:srgbClr" | "a:schemeClr" | "a:sysClr" | "a:prstClr" | "a:scrgbClr" | "a:hslClr"
    )
}

/// A stated attribute parsed by `parse`, naming `issue` and answering `default` when it is
/// malformed.
fn attribute_or<T, I>(
    node: &Node,
    name: &str,
    parse: impl Fn(&str) -> Option<T>,
    issue: I,
    default: T,
    issues: &mut Vec<I>,
) -> T {
    match node.attribute(name) {
        Some(text) => parse(text).unwrap_or_else(|| {
            issues.push(issue);
            default
        }),
        None => default,
    }
}

/// One shape read from its DrawingML properties: the paint and the property kinds it could not draw.
pub(crate) struct Painted {
    pub(crate) paint: ShapePaint,
    pub(crate) issues: Vec<Issue>,
    /// The picture fill a shape states, before its part is resolved for the page.
    pub(crate) picture: Option<PictureFill>,
}

/// Read a shape's paint from its own properties (`spPr`) and its style reference, in `frame`.
pub(crate) fn read(
    properties: Option<&Node>,
    style: Option<&Node>,
    frame: Frame,
    context: &Context<'_>,
) -> Painted {
    read_common(properties, style, frame, context, true)
}

fn read_common(
    properties: Option<&Node>,
    style: Option<&Node>,
    frame: Frame,
    context: &Context<'_>,
    with_fill: bool,
) -> Painted {
    let mut issues = Vec::new();
    let centre = (frame.x + frame.width / 2.0, frame.y + frame.height / 2.0);
    let orientation = Orientation::checked(properties.and_then(|p| p.child("a:xfrm")), &mut issues);
    let transform = Transform {
        rotation_deg: orientation.rotation_deg,
        flip_h: orientation.flip_h,
        flip_v: orientation.flip_v,
        centre_x: centre.0,
        centre_y: centre.1,
        offset_x_pt: 0.0,
        offset_y_pt: 0.0,
    };
    let geometry = read_geometry(properties, frame, &mut issues);
    // Three dimensions are drawn flat as the shape's geometry and the property is named.
    if with_fill
        && properties.is_some_and(|p| p.child("a:sp3d").is_some() || p.child("a:scene3d").is_some())
    {
        issues.push(Issue::Property);
    }
    let ReadFill { fill, picture } = if with_fill {
        read_fill(properties, style, context, &mut issues)
    } else {
        ReadFill {
            fill: Fill::None,
            picture: None,
        }
    };
    if picture.is_some()
        && geometry
            .paths
            .iter()
            .any(|path| path.shade != FillShade::Normal)
    {
        issues.push(Issue::Fill);
    }
    let stroke = read_stroke(properties, style, context, &mut issues);
    let effects = read_effects(properties, style, context, transform, &mut issues);
    if effects
        .iter()
        .any(|effect| matches!(effect, Effect::Reflection { .. }))
        && matches!(fill, Fill::Gradient(_))
    {
        issues.push(Issue::Effect);
    }
    Painted {
        paint: ShapePaint {
            geometry,
            fill,
            stroke,
            effects,
            transform,
        },
        issues,
        picture,
    }
}

/// Read a shape's geometry: its preset, custom outline or the default rectangle.
fn read_geometry(properties: Option<&Node>, frame: Frame, issues: &mut Vec<Issue>) -> Geometry {
    let geometry = || -> Result<Geometry, geometry::Fault> {
        if let Some(preset) = properties.and_then(|p| p.child("a:prstGeom")) {
            let name = preset.attribute("prst").unwrap_or("rect");
            let adjust = super::definitions::adjustments(preset.child("a:avLst"))?;
            geometry::preset(name, &adjust, frame)
        } else if let Some(custom) = properties.and_then(|p| p.child("a:custGeom")) {
            geometry::custom(custom, frame)
        } else {
            geometry::preset("rect", &[], frame)
        }
    };
    if let Ok(geometry) = geometry() {
        geometry
    } else {
        issues.push(Issue::Geometry);
        geometry::rectangle_geometry(frame)
    }
}

/// The index and placeholder ink a style reference (`a:fillRef`, `a:lnRef` or `a:effectRef`)
/// states.
fn style_reference(
    style: Option<&Node>,
    name: &str,
    context: &Context<'_>,
    issue: Issue,
    issues: &mut Vec<Issue>,
) -> Option<(usize, Option<Ink>)> {
    let reference = style?.child(name)?;
    let index = attribute_or(
        reference,
        "idx",
        |value| value.parse().ok(),
        issue,
        0,
        issues,
    );
    Some((index, context.ink_in(reference, None)))
}

/// A fill read from one element, with the picture statement it came from when it is a picture fill.
pub(crate) struct ReadFill {
    pub(crate) fill: Fill,
    pub(crate) picture: Option<PictureFill>,
}

/// Read the fill a shape's properties or style reference state.
fn read_fill(
    properties: Option<&Node>,
    style: Option<&Node>,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> ReadFill {
    if let Some(properties) = properties
        && let Some(node) = super::fill_child(properties)
    {
        return fill_of(node, context, None, issues);
    }
    let Some((index, placeholder)) =
        style_reference(style, "a:fillRef", context, Issue::Fill, issues)
    else {
        return ReadFill {
            fill: Fill::None,
            picture: None,
        };
    };
    if index == 0 {
        return ReadFill {
            fill: Fill::None,
            picture: None,
        };
    }
    if let Some(node) = context.theme.fill_style(index) {
        let mut inner = Vec::new();
        let read = fill_of(node, context, placeholder, &mut inner);
        if !inner.is_empty() {
            issues.push(Issue::Fill);
        }
        read
    } else {
        issues.push(Issue::Fill);
        ReadFill {
            fill: Fill::None,
            picture: None,
        }
    }
}

/// Read one fill element, for a group's own fill which its children inherit.
pub(crate) fn fill_element(
    node: &Node,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> ReadFill {
    fill_of(node, context, None, issues)
}

/// The solid colour a pattern fill's background gives when the pattern itself cannot be painted:
/// white, the format's default background, when it states none.
pub(crate) fn pattern_colour(node: &Node, context: &Context<'_>) -> Ink {
    node.child("a:bgClr")
        .and_then(|colour| context.ink_in(colour, None))
        .unwrap_or(Ink::opaque([1.0, 1.0, 1.0]))
}

/// Read one fill element with `placeholder` for `phClr`, as a background reference's colour states.
pub(crate) fn fill_element_with(
    node: &Node,
    context: &Context<'_>,
    placeholder: Option<Ink>,
    issues: &mut Vec<Issue>,
) -> ReadFill {
    fill_of(node, context, placeholder, issues)
}

/// Read one `a:ln` element as a stroke, naming the parts it cannot draw as an outline issue.
pub(crate) fn stroke_element(
    node: &Node,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> Option<Stroke> {
    let mut parts = Vec::new();
    let stroke = stroke_of(node, None, None, context, &mut parts);
    if !parts.is_empty() {
        issues.push(Issue::Outline);
    }
    stroke
}

/// Read one fill element.
fn fill_of(
    node: &Node,
    context: &Context<'_>,
    placeholder: Option<Ink>,
    issues: &mut Vec<Issue>,
) -> ReadFill {
    match node.name.as_str() {
        "a:grpFill" => {
            if let Some(fill) = context.group_fill {
                ReadFill {
                    fill: fill.clone(),
                    picture: context.group_picture.cloned(),
                }
            } else {
                issues.push(Issue::Fill);
                ReadFill {
                    fill: Fill::None,
                    picture: None,
                }
            }
        }
        "a:pattFill" => {
            issues.push(Issue::Fill);
            ReadFill {
                fill: Fill::None,
                picture: None,
            }
        }
        "a:solidFill" => {
            if let Some(ink) = context.ink_in(node, placeholder) {
                ReadFill {
                    fill: Fill::Solid(ink),
                    picture: None,
                }
            } else {
                issues.push(Issue::Fill);
                ReadFill {
                    fill: Fill::None,
                    picture: None,
                }
            }
        }
        "a:gradFill" => ReadFill {
            fill: gradient_of(node, context, placeholder, issues),
            picture: None,
        },
        "a:blipFill" => picture_fill_of(node, context, issues),
        _ => ReadFill {
            fill: Fill::None,
            picture: None,
        },
    }
}

/// Read a gradient fill.
fn gradient_of(
    node: &Node,
    context: &Context<'_>,
    placeholder: Option<Ink>,
    issues: &mut Vec<Issue>,
) -> Fill {
    let mut stops: Vec<(f64, Ink)> = Vec::new();
    let Some(list) = node.child("a:gsLst") else {
        issues.push(Issue::Fill);
        return Fill::None;
    };
    let stop_limit = vocabulary().render.shape_gradient_stops_max;
    for (index, stop) in list.children_named("a:gs").enumerate() {
        if index >= stop_limit {
            issues.push(Issue::Fill);
            break;
        }
        let position = attribute_or(
            stop,
            "pos",
            |value| colour::parse_percentage(value).map(|value| value.clamp(0.0, 1.0)),
            Issue::Fill,
            0.0,
            issues,
        );
        let Some(ink) = context.ink_in(stop, placeholder) else {
            issues.push(Issue::Fill);
            continue;
        };
        stops.push((position, ink));
    }
    stops.sort_by(|one, other| one.0.total_cmp(&other.0));
    if stops.is_empty() {
        issues.push(Issue::Fill);
        return Fill::None;
    }
    if stops.len() == 1 {
        return Fill::Solid(stops[0].1);
    }
    if stops
        .windows(2)
        .any(|pair| (pair[1].0 - pair[0].0).abs() <= f64::EPSILON)
    {
        issues.push(Issue::Fill);
        stops.dedup_by(|one, other| (one.0 - other.0).abs() <= f64::EPSILON);
        if stops.len() < 2 {
            return Fill::None;
        }
    }
    if stops
        .iter()
        .any(|(_, ink)| (ink.alpha - stops[0].1.alpha).abs() > f64::EPSILON)
    {
        issues.push(Issue::Fill);
    }
    let kind = if let Some(linear) = node.child("a:lin") {
        let angle_deg = attribute_or(
            linear,
            "ang",
            |value| parsed(value).map(|value| value / ANGLE_UNITS),
            Issue::Fill,
            0.0,
            issues,
        );
        GradientKind::Linear { angle_deg }
    } else if node.child("a:path").is_some() {
        let (cx, cy) = node
            .child("a:path")
            .and_then(|path| path.child("a:fillToRect"))
            .map_or((0.5, 0.5), |rect| {
                let mut value = |name: &str, default: f64| {
                    attribute_or(
                        rect,
                        name,
                        colour::parse_percentage,
                        Issue::Fill,
                        default,
                        issues,
                    )
                };
                let l = value("l", 0.5);
                let t = value("t", 0.5);
                let r = value("r", 0.5);
                let b = value("b", 0.5);
                ((l + 1.0 - r) / 2.0, (t + 1.0 - b) / 2.0)
            });
        issues.push(Issue::Fill);
        GradientKind::Path { cx, cy }
    } else {
        GradientKind::Linear { angle_deg: 0.0 }
    };
    Fill::Gradient(Gradient { kind, stops })
}

/// A picture fill's own statement, before its media part is resolved.
#[derive(Clone)]
pub(crate) struct PictureFill {
    /// The media part the blip's relationship names, or `None` when it names none.
    pub(crate) part: Option<String>,
    pub(crate) crop: Option<Crop>,
    pub(crate) fit: PictureFit,
    pub(crate) alpha: f64,
    pub(crate) treatment: PictureTreatment,
    /// The SVG part the blip draws through its raster preview, when it carries one.
    pub(crate) svg_part: Option<String>,
}

impl Default for PictureFill {
    fn default() -> Self {
        Self {
            part: None,
            crop: None,
            fit: PictureFit::Stretch,
            alpha: 1.0,
            treatment: PictureTreatment::default(),
            svg_part: None,
        }
    }
}

impl PictureFill {
    /// The fill this statement makes once its picture is resolved.
    pub(crate) fn fill_with(&self, picture: Rc<Embedded>) -> Fill {
        Fill::Picture {
            picture,
            crop: self.crop,
            fit: self.fit,
            alpha: self.alpha,
            treatment: Box::new(self.treatment.clone()),
        }
    }
}

/// Read a picture fill: the media part its relationship names, stretched or tiled inside the shape.
fn picture_fill_of(node: &Node, context: &Context<'_>, issues: &mut Vec<Issue>) -> ReadFill {
    if node.find("a:blip").is_none() {
        issues.push(Issue::Fill);
        return ReadFill {
            fill: Fill::None,
            picture: None,
        };
    }
    let data = picture_fill_data(node, context, issues);
    ReadFill {
        fill: Fill::None,
        picture: Some(data),
    }
}

/// Parse a picture's four crop attributes, naming a malformed or fully-cropped statement as a fill
/// loss.
pub(crate) fn crop_of(
    node: Option<&Node>,
    names: [&str; 4],
    parse: impl Fn(&str) -> Option<f64>,
    issues: &mut Vec<Issue>,
) -> Option<Crop> {
    let node = node?;
    let mut crop = [0.0, 0.0, 0.0, 0.0];
    let mut cropped = false;
    let mut bad = false;
    for (index, name) in names.iter().enumerate() {
        if let Some(text) = node.attribute(name) {
            match parse(text) {
                Some(value) if value.is_finite() && (-1.0..=1.0).contains(&value) => {
                    crop[index] = value;
                    cropped |= value != 0.0;
                }
                _ => bad = true,
            }
        }
    }
    let invalid_span = crop[0] + crop[2] >= 1.0 || crop[1] + crop[3] >= 1.0;
    if bad || invalid_span {
        issues.push(Issue::Fill);
    }
    if invalid_span {
        return None;
    }
    cropped.then_some(crop)
}

/// Read a picture fill's own statement from its `blipFill`.
pub(crate) fn picture_fill_data(
    node: &Node,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> PictureFill {
    let blip = node.find("a:blip");
    let svg_part = blip.and_then(|blip| context.rels.and_then(|rels| svg_part_of(blip, rels)));
    let part = blip
        .and_then(|blip| blip.attribute("r:embed"))
        .and_then(|id| context.rels.and_then(|rels| rels.get(id)))
        .cloned();
    let crop = crop_of(
        node.child("a:srcRect"),
        ["l", "t", "r", "b"],
        colour::parse_percentage,
        issues,
    );
    let tile = node.child("a:tile");
    let fit = if let Some(tile) = tile {
        if crop.is_some()
            || ["tx", "ty", "sx", "sy", "flip", "algn"]
                .iter()
                .any(|name| tile.attribute(name).is_some())
        {
            issues.push(Issue::Fill);
        }
        PictureFit::Tile
    } else {
        let inset = node
            .child("a:stretch")
            .and_then(|stretch| stretch.child("a:fillRect"))
            .is_some_and(|rect| {
                ["l", "t", "r", "b"].iter().any(|name| {
                    rect.attribute(name).is_some_and(|text| {
                        colour::parse_percentage(text).is_none_or(|value| value != 0.0)
                    })
                })
            });
        if inset {
            issues.push(Issue::Fill);
        }
        PictureFit::Stretch
    };
    let (alpha, treatment) = match blip {
        Some(blip) => blip_treatment(blip, context, issues),
        None => (1.0, PictureTreatment::default()),
    };
    PictureFill {
        part,
        crop,
        fit,
        alpha,
        treatment,
        svg_part,
    }
}

/// The SVG part a blip's `svgBlip` names, when its relationship resolves.
pub(crate) fn svg_part_of(
    blip: &Node,
    rels: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    find_local(blip, "svgBlip")
        .and_then(|svg| svg.attribute("r:embed"))
        .and_then(|id| rels.get(id))
        .cloned()
}

/// The first descendant whose local name is `local`, whatever prefix or namespace the part binds
/// it to.
fn find_local<'a>(node: &'a Node, local: &str) -> Option<&'a Node> {
    for child in &node.children {
        let name = if let Some(inner) = child.name.strip_prefix('{') {
            inner.split_once('}').map_or(inner, |(_, local)| local)
        } else {
            child
                .name
                .rsplit_once(':')
                .map_or(child.name.as_str(), |(_, local)| local)
        };
        if name == local {
            return Some(child);
        }
        if let Some(found) = find_local(child, local) {
            return Some(found);
        }
    }
    None
}

/// Read a picture's shape paint — geometry, outline and effects — from its own properties. Its
/// picture fill is read separately and set on the result.
pub(crate) fn picture_shape(
    properties: Option<&Node>,
    frame: Frame,
    context: &Context<'_>,
) -> Painted {
    read_common(properties, None, frame, context, false)
}

/// The alpha and colour treatment a blip states: its uniform alpha and the effects that change the
/// pixels. An effect this page cannot draw is named rather than dropped.
#[expect(
    clippy::too_many_lines,
    reason = "one match over every blip effect a document may state"
)]
fn blip_treatment(
    blip: &Node,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> (f64, PictureTreatment) {
    let mut alpha = 1.0;
    let mut treatment = PictureTreatment::default();
    let mut unsupported = false;
    for effect in &blip.children {
        match effect.name.as_str() {
            "a:alphaModFix" | "a:alphaMod" => {
                alpha *= attribute_or(
                    effect,
                    "amt",
                    colour::parse_percentage,
                    Issue::Fill,
                    1.0,
                    issues,
                );
            }
            "a:alphaOff" => {
                let off = attribute_or(
                    effect,
                    "amt",
                    colour::parse_percentage,
                    Issue::Fill,
                    0.0,
                    issues,
                );
                if off != 0.0 {
                    treatment.alpha_off = Some(off);
                }
            }
            "a:alphaRepl" => {
                treatment.alpha_replace = Some(attribute_or(
                    effect,
                    "amt",
                    colour::parse_percentage,
                    Issue::Fill,
                    1.0,
                    issues,
                ));
            }
            "a:alphaInv" => treatment.alpha_invert = true,
            "a:alphaCeiling" => treatment.alpha_ceiling = true,
            "a:alphaFloor" => treatment.alpha_floor = true,
            "a:alphaBiLevel" => {
                treatment.alpha_bi_level = Some(
                    attribute_or(
                        effect,
                        "thresh",
                        colour::parse_percentage,
                        Issue::Fill,
                        0.5,
                        issues,
                    )
                    .clamp(0.0, 1.0),
                );
            }
            "a:grayscl" => treatment.greyscale = true,
            "a:biLevel" => {
                treatment.bi_level = Some(
                    attribute_or(
                        effect,
                        "thresh",
                        colour::parse_percentage,
                        Issue::Fill,
                        0.5,
                        issues,
                    )
                    .clamp(0.0, 1.0),
                );
            }
            "a:lum" => {
                let mut value = |name: &str| {
                    attribute_or(
                        effect,
                        name,
                        colour::parse_percentage,
                        Issue::Fill,
                        0.0,
                        issues,
                    )
                    .clamp(-1.0, 1.0)
                };
                let bright = value("bright");
                let contrast = value("contrast");
                if bright != 0.0 {
                    treatment.brightness = Some(bright);
                }
                if contrast != 0.0 {
                    treatment.contrast = Some(contrast);
                }
            }
            "a:duotone" => {
                let inks: Vec<Ink> = effect
                    .children
                    .iter()
                    .filter(|child| is_colour(child))
                    .filter_map(|child| context.ink(child, None))
                    .take(2)
                    .collect();
                match <[Ink; 2]>::try_from(inks) {
                    Ok(pair) => treatment.duotone = Some(pair),
                    Err(_) => issues.push(Issue::Fill),
                }
            }
            "a:clrChange" => {
                let from = effect
                    .child("a:clrFrom")
                    .and_then(|node| context.ink_in(node, None));
                let to = effect
                    .child("a:clrTo")
                    .and_then(|node| context.ink_in(node, None));
                match (from, to) {
                    (Some(from), Some(to)) => {
                        treatment.change = Some(ColourChange {
                            from,
                            to,
                            use_alpha: effect.attribute("useA").is_some_and(super::truthy),
                        });
                    }
                    _ => issues.push(Issue::Fill),
                }
            }
            "a:extLst" => {}
            _ => unsupported = true,
        }
    }
    if unsupported {
        issues.push(Issue::Fill);
    }
    (alpha.clamp(0.0, 1.0), treatment)
}

/// The part of a line an unreadable value belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StrokeIssue {
    Fill,
    Width,
    Cap,
    Compound,
    Miter,
    Dash,
    Head,
    Tail,
}

/// Read the outline a shape's properties or style reference states.
fn read_stroke(
    properties: Option<&Node>,
    style: Option<&Node>,
    context: &Context<'_>,
    issues: &mut Vec<Issue>,
) -> Option<Stroke> {
    let own = properties.and_then(|properties| properties.child("a:ln"));
    if own.is_some_and(|line| line.child("a:noFill").is_some()) {
        return None;
    }
    let (index, placeholder) =
        style_reference(style, "a:lnRef", context, Issue::Outline, issues).unwrap_or((0, None));
    let mut base_issues = Vec::new();
    let base = if index == 0 {
        None
    } else if let Some(node) = context.theme.line_style(index) {
        stroke_of(node, None, placeholder, context, &mut base_issues)
    } else {
        if own.is_none() {
            issues.push(Issue::Outline);
        }
        None
    };
    let stroke = if let Some(line) = own {
        let overrides = |part: StrokeIssue| match part {
            StrokeIssue::Fill => {
                line.child("a:solidFill").is_some()
                    || ["a:gradFill", "a:pattFill", "a:blipFill"]
                        .iter()
                        .any(|name| line.child(name).is_some())
            }
            StrokeIssue::Width => line.attribute("w").is_some(),
            StrokeIssue::Cap => line.attribute("cap").is_some(),
            StrokeIssue::Compound => line.attribute("cmpd").is_some(),
            StrokeIssue::Miter => ["a:round", "a:bevel", "a:miter"]
                .iter()
                .any(|name| line.child(name).is_some()),
            StrokeIssue::Dash => {
                line.child("a:prstDash").is_some() || line.child("a:custDash").is_some()
            }
            StrokeIssue::Head => line.child("a:headEnd").is_some(),
            StrokeIssue::Tail => line.child("a:tailEnd").is_some(),
        };
        let mut own_issues = Vec::new();
        let stroke = stroke_of(line, base.as_ref(), placeholder, context, &mut own_issues);
        base_issues.retain(|part| !overrides(*part));
        for part in own_issues {
            if !base_issues.contains(&part) {
                base_issues.push(part);
            }
        }
        stroke
    } else {
        base
    };
    if !base_issues.is_empty() {
        issues.push(Issue::Outline);
    }
    stroke
}

/// Read one `a:ln` element, taking every part it leaves unstated from `base`.
fn stroke_of(
    node: &Node,
    base: Option<&Stroke>,
    placeholder: Option<Ink>,
    context: &Context<'_>,
    issues: &mut Vec<StrokeIssue>,
) -> Option<Stroke> {
    if node.child("a:noFill").is_some() {
        return None;
    }
    let ink = if let Some(solid) = node.child("a:solidFill") {
        if let Some(ink) = context.ink_in(solid, placeholder) {
            ink
        } else {
            issues.push(StrokeIssue::Fill);
            return None;
        }
    } else if ["a:gradFill", "a:pattFill", "a:blipFill"]
        .iter()
        .any(|name| node.child(name).is_some())
    {
        issues.push(StrokeIssue::Fill);
        return None;
    } else if let Some(base) = base {
        base.ink
    } else {
        issues.push(StrokeIssue::Fill);
        return None;
    };
    let width_pt = attribute_or(
        node,
        "w",
        |value| parsed(value).map(|emu| emu / EMU_PER_POINT),
        StrokeIssue::Width,
        base.map_or(DEFAULT_LINE, |base| base.width_pt),
        issues,
    )
    .max(0.0);
    let mut stroke = Stroke::solid(ink, width_pt);
    stroke.cap = match node.attribute("cap") {
        Some("rnd") => LineCap::Round,
        Some("sq") => LineCap::Square,
        Some("flat") => LineCap::Flat,
        Some(_) => {
            issues.push(StrokeIssue::Cap);
            LineCap::Flat
        }
        None => base.map_or(LineCap::Flat, |base| base.cap),
    };
    stroke.compound = match node.attribute("cmpd") {
        Some("sng") => Compound::Single,
        Some("dbl") => Compound::Double,
        Some("thickThin") => Compound::ThickThin,
        Some("thinThick") => Compound::ThinThick,
        Some("tri") => Compound::Triple,
        Some(_) => {
            issues.push(StrokeIssue::Compound);
            Compound::Single
        }
        None => base.map_or(Compound::Single, |base| base.compound),
    };
    if node.child("a:round").is_some() {
        stroke.join = LineJoin::Round;
    } else if node.child("a:bevel").is_some() {
        stroke.join = LineJoin::Bevel;
    } else if let Some(miter) = node.child("a:miter") {
        stroke.join = LineJoin::Miter;
        stroke.miter = attribute_or(
            miter,
            "lim",
            |value| parsed(value).map(|limit| (limit / PERCENT_UNITS).max(1.0)),
            StrokeIssue::Miter,
            DEFAULT_MITER,
            issues,
        );
    } else if let Some(base) = base {
        stroke.join = base.join;
        stroke.miter = base.miter;
    }
    stroke.dash = if node.child("a:prstDash").is_some() || node.child("a:custDash").is_some() {
        dash_of(node, width_pt, issues)
    } else {
        base.and_then(|base| base.dash.clone())
    };
    stroke.head = match node.child("a:headEnd") {
        Some(end) => end_of(Some(end), StrokeIssue::Head, issues),
        None => base.map_or(Arrow::none(), |base| base.head),
    };
    stroke.tail = match node.child("a:tailEnd") {
        Some(end) => end_of(Some(end), StrokeIssue::Tail, issues),
        None => base.map_or(Arrow::none(), |base| base.tail),
    };
    Some(stroke)
}

/// The dash lengths a DrawingML preset dash states, as multiples of the line width.
pub(crate) fn dash_pattern(name: &str) -> Option<&'static [f64]> {
    const DOT: f64 = 1.0;
    const GAP: f64 = 3.0;
    const DASH: f64 = 4.0;
    const LONG: f64 = 8.0;
    const SOLID_PATTERN: &[f64] = &[];
    const DOT_PATTERN: &[f64] = &[DOT, DOT];
    const DASH_PATTERN: &[f64] = &[DASH, GAP];
    const LONG_PATTERN: &[f64] = &[LONG, GAP];
    const DASH_DOT_PATTERN: &[f64] = &[DASH, GAP, DOT, GAP];
    const LONG_DOT_PATTERN: &[f64] = &[LONG, GAP, DOT, GAP];
    const LONG_DOT_DOT_PATTERN: &[f64] = &[LONG, GAP, DOT, GAP, DOT, GAP];
    const SYS_DASH_PATTERN: &[f64] = &[GAP, DOT];
    const SYS_DASH_DOT_PATTERN: &[f64] = &[GAP, DOT, DOT, DOT];
    const SYS_DASH_DOT_DOT_PATTERN: &[f64] = &[GAP, DOT, DOT, DOT, DOT, DOT];
    Some(match name {
        "solid" => SOLID_PATTERN,
        "dot" | "sysDot" => DOT_PATTERN,
        "dash" => DASH_PATTERN,
        "lgDash" => LONG_PATTERN,
        "dashDot" => DASH_DOT_PATTERN,
        "lgDashDot" => LONG_DOT_PATTERN,
        "lgDashDotDot" => LONG_DOT_DOT_PATTERN,
        "sysDash" => SYS_DASH_PATTERN,
        "sysDashDot" => SYS_DASH_DOT_PATTERN,
        "sysDashDotDot" => SYS_DASH_DOT_DOT_PATTERN,
        _ => return None,
    })
}

/// Pair alternating on and off lengths into a dash pattern, dropping zero-length pairs.
pub(crate) fn dash_pairs(lengths: &[f64]) -> Option<Vec<(f64, f64)>> {
    let pairs: Vec<(f64, f64)> = lengths
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .filter(|(on, off)| *on > 0.0 || *off > 0.0)
        .collect();
    (!pairs.is_empty()).then_some(pairs)
}

/// A preset dash pattern scaled by the line width, in points.
pub(crate) fn preset_dash(pattern: &[f64], width: f64) -> Option<Vec<(f64, f64)>> {
    let scaled: Vec<f64> = pattern.iter().map(|unit| unit * width).collect();
    dash_pairs(&scaled)
}

/// Read a line's dash pattern, in points.
fn dash_of(node: &Node, width: f64, issues: &mut Vec<StrokeIssue>) -> Option<Vec<(f64, f64)>> {
    if let Some(preset) = node.child("a:prstDash") {
        let Some(value) = preset.attribute("val") else {
            issues.push(StrokeIssue::Dash);
            return None;
        };
        let Some(pattern) = dash_pattern(value) else {
            issues.push(StrokeIssue::Dash);
            return None;
        };
        return preset_dash(pattern, width);
    }
    let custom = node.child("a:custDash")?;
    let mut lengths = Vec::new();
    for stop in custom.children_named("a:ds") {
        let mut one = |name: &str| {
            attribute_or(
                stop,
                name,
                |text| colour::parse_percentage(text).map(|share| share * width),
                StrokeIssue::Dash,
                0.0,
                issues,
            )
        };
        lengths.push(one("d"));
        lengths.push(one("sp"));
    }
    let pairs = dash_pairs(&lengths);
    if pairs.is_none() {
        issues.push(StrokeIssue::Dash);
    }
    pairs
}

/// Read one arrowhead end.
fn end_of(node: Option<&Node>, part: StrokeIssue, issues: &mut Vec<StrokeIssue>) -> Arrow {
    let Some(node) = node else {
        return Arrow::none();
    };
    let kind = match node.attribute("type") {
        None | Some("none") => return Arrow::none(),
        Some("triangle") => ArrowType::Triangle,
        Some("stealth") => ArrowType::Stealth,
        Some("diamond") => ArrowType::Diamond,
        Some("oval") => ArrowType::Oval,
        Some("arrow") => ArrowType::Arrow,
        Some(_) => {
            issues.push(part);
            return Arrow::none();
        }
    };
    let size = |value: Option<&str>| match value {
        Some("sm") => Some(ArrowSize::Small),
        None | Some("med") => Some(ArrowSize::Medium),
        Some("lg") => Some(ArrowSize::Large),
        Some(_) => None,
    };
    let width = size(node.attribute("w"));
    let length = size(node.attribute("len"));
    if width.is_none() || length.is_none() {
        issues.push(part);
    }
    Arrow {
        kind,
        width: width.unwrap_or(ArrowSize::Medium),
        length: length.unwrap_or(ArrowSize::Medium),
    }
}

/// Read the effects a shape's properties or style reference state.
fn read_effects(
    properties: Option<&Node>,
    style: Option<&Node>,
    context: &Context<'_>,
    transform: Transform,
    issues: &mut Vec<Issue>,
) -> Vec<Effect> {
    let mut placeholder = None;
    let list = if let Some(list) =
        properties.and_then(|p| p.child("a:effectLst").or_else(|| p.child("a:effectDag")))
    {
        Some(list)
    } else if let Some((index, reference_placeholder)) =
        style_reference(style, "a:effectRef", context, Issue::Effect, issues)
    {
        placeholder = reference_placeholder;
        if index == 0 {
            None
        } else if let Some(entry) = context.theme.effect_style(index) {
            entry
                .child("a:effectLst")
                .or_else(|| entry.child("a:effectDag"))
        } else {
            issues.push(Issue::Effect);
            None
        }
    } else {
        None
    };
    let Some(list) = list else {
        return Vec::new();
    };
    let mut effects = Vec::new();
    let effect_limit = vocabulary().render.shape_effects_max;
    for (index, effect) in list.children.iter().enumerate() {
        if index >= effect_limit {
            issues.push(Issue::Effect);
            break;
        }
        match effect.name.as_str() {
            "a:outerShdw" => {
                let mut local = Vec::new();
                match shadow_of(effect, context, placeholder, transform, &mut local) {
                    Some(shadow) => {
                        effects.push(shadow);
                        if !local.is_empty() {
                            issues.push(Issue::Effect);
                        }
                    }
                    None => issues.push(Issue::Effect),
                }
            }
            "a:reflection" => {
                let mut local = Vec::new();
                effects.push(reflection_of(effect, transform, &mut local));
                if !local.is_empty() {
                    issues.push(Issue::Effect);
                }
            }
            _ => issues.push(Issue::Effect),
        }
    }
    effects
}

/// Whether an effect states a scale, skew or blur the page does not draw. Scales default to one,
/// while blur and skew default to zero; a malformed value is named too.
fn effect_states_unsupported(node: &Node) -> bool {
    let scaled = ["sx", "sy"].iter().any(|name| match node.attribute(name) {
        None => false,
        Some(text) => {
            colour::parse_percentage(text).is_none_or(|value| (value - 1.0).abs() > f64::EPSILON)
        }
    });
    let other = ["blurRad", "kx", "ky"]
        .iter()
        .any(|name| match node.attribute(name) {
            None => false,
            Some(text) => parsed(text).is_none_or(|value| value != 0.0),
        });
    scaled || other
}

/// Read an outer shadow as an offset silhouette.
fn shadow_of(
    node: &Node,
    context: &Context<'_>,
    placeholder: Option<Ink>,
    transform: Transform,
    issues: &mut Vec<Issue>,
) -> Option<Effect> {
    let ink = context.ink_in(node, placeholder)?;
    if effect_states_unsupported(node) {
        issues.push(Issue::Effect);
    }
    let distance = attribute_or(
        node,
        "dist",
        |value| parsed(value).map(|emu| emu / EMU_PER_POINT),
        Issue::Effect,
        0.0,
        issues,
    );
    let angle = attribute_or(
        node,
        "dir",
        |value| parsed(value).map(|value| value / ANGLE_UNITS),
        Issue::Effect,
        0.0,
        issues,
    );
    let (sin, cos) = angle.to_radians().sin_cos();
    let (mut dx, mut dy) = (cos * distance, sin * distance);
    let rot_with_shape = node.attribute("rotWithShape").is_none_or(super::truthy);
    if rot_with_shape {
        (dx, dy) = transform.vector(dx, dy);
    }
    Some(Effect::Shadow {
        ink,
        offset_x_pt: dx,
        offset_y_pt: dy,
    })
}

/// Read a reflection as a flipped, fading copy below the shape. A scale, skew or fade direction it
/// states is named rather than silently dropped.
fn reflection_of(node: &Node, transform: Transform, issues: &mut Vec<Issue>) -> Effect {
    let non_default_align = node
        .attribute("algn")
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("tl"));
    let non_default_fade = node.attribute("fadeDir").is_some_and(|value| {
        parsed(value).is_none_or(|value| (value - REFLECTION_FADE_DIRECTION).abs() > f64::EPSILON)
    });
    if effect_states_unsupported(node) || non_default_align || non_default_fade {
        issues.push(Issue::Effect);
    }
    let distance_pt = attribute_or(
        node,
        "dist",
        |value| parsed(value).map(|emu| emu / EMU_PER_POINT),
        Issue::Effect,
        0.0,
        issues,
    );
    let direction_deg = attribute_or(
        node,
        "dir",
        |value| parsed(value).map(|value| value / ANGLE_UNITS),
        Issue::Effect,
        0.0,
        issues,
    );
    let (sin, cos) = direction_deg.to_radians().sin_cos();
    let (mut dx, mut dy) = (cos * distance_pt, sin * distance_pt);
    if node.attribute("rotWithShape").is_none_or(super::truthy) {
        (dx, dy) = transform.vector(dx, dy);
    }
    Effect::Reflection {
        offset_x_pt: dx,
        offset_y_pt: dy,
        start_alpha: attribute_or(
            node,
            "stA",
            colour::parse_percentage,
            Issue::Effect,
            REFLECTION_START,
            issues,
        ),
        end_alpha: attribute_or(
            node,
            "endA",
            colour::parse_percentage,
            Issue::Effect,
            0.0,
            issues,
        ),
        start_pos: attribute_or(
            node,
            "stPos",
            colour::parse_percentage,
            Issue::Effect,
            0.0,
            issues,
        ),
        end_pos: attribute_or(
            node,
            "endPos",
            colour::parse_percentage,
            Issue::Effect,
            1.0,
            issues,
        ),
    }
}

/// Convert a shape's paint into the neutral page item, with the shape's transform applied to its
/// geometry and its text rectangle handed back for the text layout.
pub(crate) fn to_item(
    paint: &ShapePaint,
    frame: Frame,
) -> (Item, Option<Frame>, Option<Transform>) {
    to_item_at(paint, frame, 0.0, 0.0)
}

/// The shape's text rectangle in `frame`.
fn text_rect_at(paint: &ShapePaint, frame: Frame) -> Option<Frame> {
    paint.geometry.text_rect.map(|rect| Frame {
        x: frame.x + rect.x,
        y: frame.y + rect.y,
        width: rect.width,
        height: rect.height,
    })
}

/// The shape's transform with its position shifted by `(dx, dy)`.
fn placed_transform(paint: &ShapePaint, dx: f64, dy: f64) -> Transform {
    Transform {
        centre_x: paint.transform.centre_x + dx,
        centre_y: paint.transform.centre_y + dy,
        ..paint.transform
    }
}

/// [`to_item`] with the shape's position shifted by `(dx, dy)` without cloning its paint.
pub(crate) fn to_item_at(
    paint: &ShapePaint,
    frame: Frame,
    dx: f64,
    dy: f64,
) -> (Item, Option<Frame>, Option<Transform>) {
    let transform = placed_transform(paint, dx, dy);
    let space = FillSpace { frame, transform };
    let mut paths = Vec::new();
    for path in &paint.geometry.paths {
        if path.segments.is_empty() {
            continue;
        }
        let fill = if path.fill {
            shaded(&paint.fill, path.shade)
        } else {
            Fill::None
        };
        let stroke = if path.stroke {
            paint.stroke.clone()
        } else {
            None
        };
        if matches!(fill, Fill::None) && stroke.is_none() {
            continue;
        }
        let segments = path
            .segments
            .iter()
            .map(|segment| transform_segment(segment, frame, transform))
            .collect();
        paths.push(ShapePath {
            segments,
            fill,
            stroke,
            space,
        });
    }
    let text_rect = text_rect_at(paint, frame);
    (
        Item::Shape(Shape {
            paths,
            effects: paint.effects.clone(),
        }),
        text_rect,
        (!transform.is_identity()).then_some(transform),
    )
}

/// One geometry segment with the frame's origin added and the shape's transform applied.
fn transform_segment(segment: &PathSegment, frame: Frame, transform: Transform) -> PathSegment {
    let mut mapped = *segment;
    mapped.map(|x, y| transform.apply(frame.x + x, frame.y + y));
    mapped
}

/// A fill with a path's shade applied.
fn shaded(fill: &Fill, shade: FillShade) -> Fill {
    let amount: f64 = match shade {
        FillShade::Normal => return fill.clone(),
        FillShade::Lighten => 0.5,
        FillShade::LightenLess => 0.25,
        FillShade::Darken => -0.5,
        FillShade::DarkenLess => -0.25,
    };
    let shift = |ink: Ink| -> Ink {
        let target = if amount > 0.0 { 1.0 } else { 0.0 };
        let strength = amount.abs();
        let mix = |channel: f64| channel + (target - channel) * strength;
        Ink {
            colour: ink.colour.map(mix),
            alpha: ink.alpha,
        }
    };
    match fill {
        Fill::Solid(ink) => Fill::Solid(shift(*ink)),
        Fill::Gradient(gradient) => Fill::Gradient(Gradient {
            kind: gradient.kind,
            stops: gradient
                .stops
                .iter()
                .map(|(position, ink)| (*position, shift(*ink)))
                .collect(),
        }),
        other => other.clone(),
    }
}
