//! A SmartArt diagram's cached drawing (`dsp:drawing`): its shapes, groups and text.

use super::colour;
use super::package::Package;
use super::page::{self, Frame, Page, Text, TextGeometry, TextStyle};
use super::shape::{self, Placement, paint};
use super::xml::Node;
use crate::font::order::Direction;
use crate::font::set::{Faces, Named};
use crate::support::sentence_value;
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;

/// The size a diagram run states when its `a:rPr` states none, in points.
const DEFAULT_SIZE_PT: f64 = 12.0;
/// The points one hundredth of a point is worth: `a:rPr@sz` is stated in hundredths.
const SIZE_UNIT_PT: f64 = 0.01;

/// Whether the package holds a diagram data part with a cached drawing the drawer can put on the
/// page under `context` with `faces`.
pub(crate) fn drawable(
    package: &Package<'_>,
    data: Option<&str>,
    context: &paint::Context<'_>,
    frame: Option<Frame>,
    faces: &Faces,
) -> bool {
    let Some(data) = data else {
        return false;
    };
    let Some(frame) = frame else {
        return false;
    };
    if !frame.draws() {
        return false;
    }
    if package.tree(data).is_none() {
        return false;
    }
    let Some((_, root)) = cached_drawing(package, data) else {
        return false;
    };
    let mut page = Page::new(frame.width, frame.height);
    draw_cached(&root, &mut page, faces, frame, context).drew
}

/// Whether a cached drawing holds any shape or group in its shape tree.
fn has_shapes(root: &Node) -> bool {
    root.find("dsp:spTree")
        .is_some_and(|tree| tree.holds("dsp:sp") || tree.holds("dsp:grpSp"))
}

/// How many shapes a skipped group holds.
fn shape_count(node: &Node) -> usize {
    node.children
        .iter()
        .map(|child| match child.name.as_str() {
            "dsp:sp" => 1,
            "dsp:grpSp" => shape_count(child),
            _ => 0,
        })
        .sum()
}

/// The placement a group's own transform states after `placement`.
fn group_placement(node: &Node, placement: Placement) -> Placement {
    let xfrm = node
        .child("dsp:grpSpPr")
        .and_then(|properties| properties.child("a:xfrm"))
        .or_else(|| {
            node.child("dsp:spPr")
                .and_then(|properties| properties.child("a:xfrm"))
        });
    shape::compose_group_placement(placement, xfrm, None).0
}

/// Draw the cached drawing of the SmartArt diagram whose data part is `data` into `frame` on `page`.
/// Marks the data part (and the drawing part, when held) placed.
pub(crate) fn draw(
    package: &Package<'_>,
    page: &mut Page,
    faces: &Faces,
    frame: Frame,
    data: Option<&str>,
    context: &paint::Context<'_>,
) {
    let Some(data) = data else {
        page.add_unshown(UnshownKind::Diagram, 1);
        return;
    };
    if package.part(data).is_none() {
        unreadable(page, data);
        return;
    }
    package.mark_placed(data);
    if package.tree(data).is_none() {
        unreadable(page, data);
        return;
    }
    let Some(drawing) = drawing_part(package, data) else {
        no_cache(page, data);
        return;
    };
    let Some(root) = package.tree(&drawing) else {
        if package.part(&drawing).is_some() {
            unreadable(page, &drawing);
        } else {
            no_cache(page, data);
        }
        return;
    };
    package.mark_placed(&drawing);
    let shapes = has_shapes(&root);
    let drawn = draw_cached(&root, page, faces, frame, context);
    if !drawn.drew {
        if shapes {
            page.add_part_unshown(UnshownKind::Diagram, data);
        } else {
            no_cache(page, data);
        }
    } else if drawn.dropped > 0 {
        page.count_dropped(drawn.dropped);
    }
}

/// What one pass over a cached drawing put on the page.
struct Drawn {
    /// Whether any item reached the page.
    drew: bool,
    /// Shapes the pass skipped without reaching the page.
    dropped: usize,
}

/// Draw a cached drawing's shape tree into `frame`, answering what it drew and skipped.
fn draw_cached(
    root: &Node,
    page: &mut Page,
    faces: &Faces,
    frame: Frame,
    context: &paint::Context<'_>,
) -> Drawn {
    if !frame.draws() {
        return Drawn {
            drew: false,
            dropped: 0,
        };
    }
    let first = page.items.len();
    let dropped = if let Some(tree) = root.find("dsp:spTree") {
        let placement = Placement::scale_translate(1.0, 1.0, frame.x, frame.y);
        let mut drawer = Drawer {
            page,
            faces,
            context,
            first,
            dropped: 0,
        };
        drawer.container(tree, placement, 0);
        drawer.dropped
    } else {
        0
    };
    Drawn {
        drew: page.items.len() > first,
        dropped,
    }
}

/// Note a diagram part the page cannot read, naming its basename once.
fn unreadable(page: &mut Page, part: &str) {
    page.add_part_unshown(UnshownKind::Diagram, part);
    let name = part.rsplit('/').next().unwrap_or(part);
    let name = sentence_value(name.to_string());
    page.note(
        vocabulary()
            .marks
            .format("render_diagram_unreadable", &[("name", &name)]),
    );
}

/// Note a diagram carrying no cached drawing this renderer can draw.
fn no_cache(page: &mut Page, part: &str) {
    page.add_part_unshown(UnshownKind::Diagram, part);
    page.note(
        vocabulary()
            .marks
            .get("render_diagram_no_cache")
            .to_string(),
    );
}

/// The cached drawing part a data part's relationships name, read as its element tree.
fn cached_drawing(package: &Package<'_>, data: &str) -> Option<(String, std::rc::Rc<Node>)> {
    let drawing = drawing_part(package, data)?;
    let root = package.tree(&drawing)?;
    Some((drawing, root))
}

/// The cached drawing part a data part's relationships name.
fn drawing_part(package: &Package<'_>, data: &str) -> Option<String> {
    let relationships = package.relationships(data);
    relationships
        .values()
        .filter(|relationship| relationship.kind.ends_with("/diagramDrawing"))
        .min_by_key(|relationship| relationship.order)
        .map(|relationship| relationship.target.clone())
}

/// One drawing pass over a cached diagram's shapes.
struct Drawer<'a, 'c> {
    page: &'a mut Page,
    faces: &'a Faces,
    context: &'a paint::Context<'c>,
    /// The page's item count before this diagram began drawing.
    first: usize,
    /// Shapes this drawing skipped without reaching the page.
    dropped: usize,
}

impl Drawer<'_, '_> {
    /// Walk a container's children, drawing shapes and groups and descending into containers that
    /// hold them.
    fn container(&mut self, node: &Node, placement: Placement, depth: usize) {
        for child in &node.children {
            match child.name.as_str() {
                "dsp:sp" => self.shape(child, placement),
                "dsp:grpSp" => self.group(child, placement, depth),
                _ if child.holds("dsp:sp") || child.holds("dsp:grpSp") => {
                    self.container(child, placement, depth);
                }
                _ => {}
            }
        }
    }

    /// Draw one group's children under its own placement.
    fn group(&mut self, node: &Node, placement: Placement, depth: usize) {
        if depth >= vocabulary().render.shape_group_depth_max {
            self.dropped += shape_count(node).max(1);
            return;
        }
        let inner = group_placement(node, placement);
        self.container(node, inner, depth + 1);
    }

    /// Draw one shape: its paint and its text body.
    fn shape(&mut self, node: &Node, placement: Placement) {
        let properties = node.child("dsp:spPr");
        let Some(local) = properties
            .and_then(|properties| properties.child("a:xfrm"))
            .and_then(|xfrm| shape::shape_frame(xfrm).ok().flatten())
        else {
            self.dropped += 1;
            return;
        };
        if self.page.full() {
            if self.page.items.len() > self.first {
                self.page.count_dropped(1);
            }
            return;
        }
        let frame = placement.frame(local);
        let mut painted = paint::read(properties, node.child("dsp:style"), frame, self.context);
        shape::note_issues(self.page, painted.issues);
        shape::apply_placement(&mut painted.paint, placement);
        let (item, text_rect, transform) = paint::to_item(&painted.paint, frame);
        if let Some(item) = shape::non_empty(item) {
            self.page.push(item);
        }
        if let Some(body) = node.child("dsp:txBody") {
            self.text(body, text_rect.unwrap_or(frame), frame, transform);
        }
    }

    /// Draw a shape's text body: each paragraph's runs in their own styles, aligned as the paragraph
    /// states and anchored vertically as the body states.
    fn text(
        &mut self,
        body: &Node,
        rect: Frame,
        shape_frame: Frame,
        transform: Option<page::Transform>,
    ) {
        let first = self.page.items.len();
        let mut room = vocabulary()
            .render
            .items_max_per_page
            .saturating_sub(self.page.items.len());
        let mut lines: Vec<TextLine> = Vec::new();
        for paragraph in body.children_named("a:p") {
            let properties = paragraph.child("a:pPr");
            let align = properties
                .and_then(|properties| properties.attribute("algn"))
                .map_or(Align::Left, align_of);
            let default = properties.and_then(|properties| properties.child("a:defRPr"));
            let mut runs = Vec::new();
            for child in &paragraph.children {
                match child.name.as_str() {
                    "a:r" | "a:fld" => {
                        let Some(text) = child.child("a:t") else {
                            continue;
                        };
                        if text.text.is_empty() {
                            continue;
                        }
                        runs.push(Run {
                            text: text.text.clone(),
                            style: run_style(child.child("a:rPr"), default, self.context),
                        });
                    }
                    "a:br" if !runs.is_empty() => {
                        lines.push(self.shape_line(std::mem::take(&mut runs), align, &mut room));
                    }
                    _ => {}
                }
            }
            if !runs.is_empty() {
                lines.push(self.shape_line(runs, align, &mut room));
            }
        }
        let total: f64 = lines
            .iter()
            .map(|line| line.ascent() + line.descent())
            .sum();
        let slack = (rect.height - total).max(0.0);
        let mut cursor = rect.y
            + match body
                .child("a:bodyPr")
                .and_then(|properties| properties.attribute("anchor"))
            {
                Some("ctr") => slack / 2.0,
                Some("b") => slack,
                _ => 0.0,
            };
        for line in lines {
            let ascent = line.ascent();
            let descent = line.descent();
            let baseline = cursor + ascent;
            let width = line.width();
            let mut x = line.align.x(rect, width);
            for mut item in line.items {
                item.geometry.x_pt = x;
                item.geometry.baseline_pt = baseline;
                if width > shape_frame.width {
                    item.clip_x = Some((shape_frame.x, shape_frame.x + shape_frame.width));
                }
                x += item.width();
                self.page.push_text(self.faces, item);
            }
            cursor += ascent + descent;
        }
        page::transform_items(&mut self.page.items[first..], transform);
    }

    /// Shape a line's runs into text items without placing them, spending at most `room` items.
    fn shape_line(&mut self, runs: Vec<Run>, align: Align, room: &mut usize) -> TextLine {
        let total = runs.len();
        let taken = total.min(*room);
        if total > taken {
            self.page.count_dropped(total - taken);
        }
        let items: Vec<Text> = runs
            .into_iter()
            .take(taken)
            .map(|run| {
                let mut item = Text {
                    text: run.text,
                    geometry: TextGeometry {
                        x_pt: 0.0,
                        baseline_pt: 0.0,
                        size_pt: run.style.size,
                        transform: None,
                    },
                    style: TextStyle {
                        bold: run.style.bold,
                        italic: run.style.italic,
                        colour: run.style.colour,
                        spaced: false,
                        named: Named::default(),
                        direction: Direction::Ltr,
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
                };
                self.page.shape_text(self.faces, &mut item);
                item
            })
            .collect();
        *room = room.saturating_sub(items.len());
        TextLine { items, align }
    }
}

/// How a paragraph's lines sit across the text rect.
#[derive(Clone, Copy)]
enum Align {
    Left,
    Centre,
    Right,
}

impl Align {
    /// The left edge a line of `width` takes in `rect`.
    fn x(self, rect: Frame, width: f64) -> f64 {
        match self {
            Self::Left => rect.x,
            Self::Centre => rect.x + (rect.width - width) / 2.0,
            Self::Right => rect.x + rect.width - width,
        }
    }
}

/// The alignment an `a:pPr@algn` names; justified and distributed sit left.
fn align_of(value: &str) -> Align {
    match value {
        "ctr" => Align::Centre,
        "r" => Align::Right,
        _ => Align::Left,
    }
}

/// One line of a text body: its shaped runs and the alignment they sit at.
struct TextLine {
    items: Vec<Text>,
    align: Align,
}

impl TextLine {
    /// The line's width: the sum of its runs.
    fn width(&self) -> f64 {
        self.items.iter().map(Text::width).sum()
    }

    /// The tallest ascent among the line's runs.
    fn ascent(&self) -> f64 {
        self.items.iter().map(Text::ascent).fold(0.0, f64::max)
    }

    /// The deepest descent among the line's runs.
    fn descent(&self) -> f64 {
        self.items.iter().map(Text::descent).fold(0.0, f64::max)
    }
}

/// One run of a paragraph's text in its own style.
struct Run {
    text: String,
    style: RunStyle,
}

/// How one run is drawn.
struct RunStyle {
    size: f64,
    bold: bool,
    italic: bool,
    colour: page::Colour,
}

/// The style a run states in `rpr`, falling back to its paragraph's `a:defRPr`, then the defaults.
fn run_style(rpr: Option<&Node>, def: Option<&Node>, context: &paint::Context<'_>) -> RunStyle {
    let chain: Vec<&Node> = rpr.into_iter().chain(def).collect();
    let size = chain
        .iter()
        .find_map(|node| node.attribute("sz").and_then(super::parsed))
        .map_or(DEFAULT_SIZE_PT, |value| value * SIZE_UNIT_PT);
    let flag = |name: &str| {
        chain
            .iter()
            .find_map(|node| node.attribute(name))
            .is_some_and(|value| matches!(value, "1" | "true"))
    };
    let colour = chain
        .iter()
        .find_map(|node| {
            node.child("a:solidFill")
                .and_then(|fill| {
                    fill.children.iter().find(|child| {
                        matches!(
                            child.name.as_str(),
                            "a:srgbClr"
                                | "a:schemeClr"
                                | "a:sysClr"
                                | "a:prstClr"
                                | "a:scrgbClr"
                                | "a:hslClr"
                        )
                    })
                })
                .and_then(|element| {
                    colour::read(element, context.theme.colours.scheme(), context.map, None)
                })
        })
        .map_or(page::BLACK, |ink| ink.colour);
    RunStyle {
        size,
        bold: flag("b"),
        italic: flag("i"),
        colour,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::render::page::Item;

    const DRAWING: &str = r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr><dsp:txBody><a:p><a:r><a:rPr sz="1200"/><a:t>Alpha</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>"#;

    fn data_parts() -> Vec<(String, Vec<u8>)> {
        vec![(
            "xl/diagrams/data1.xml".to_string(),
            br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"/>"#
                .to_vec(),
        )]
    }

    fn drawing_parts(drawing: &str) -> Vec<(String, Vec<u8>)> {
        let mut parts = data_parts();
        parts.push((
            "xl/diagrams/_rels/data1.xml.rels".to_string(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramDrawing" Target="../diagrams/drawing1.xml"/></Relationships>"#.to_vec(),
        ));
        parts.push((
            "xl/diagrams/drawing1.xml".to_string(),
            drawing.as_bytes().to_vec(),
        ));
        parts
    }

    fn context<'a>(
        theme: &'a paint::ThemeScheme,
        map: &'a BTreeMap<String, String>,
    ) -> paint::Context<'a> {
        paint::Context {
            theme,
            map,
            rels: None,
            group_fill: None,
            group_picture: None,
        }
    }

    /// Render a cached drawing whose data part is `xl/diagrams/data1.xml`, answering the page and
    /// whether the data and drawing parts were marked placed.
    fn render(drawing: &str) -> (Page, bool, bool) {
        let parts = drawing_parts(drawing);
        let package = Package::new(&parts);
        let mut page = Page::new(600.0, 800.0);
        let faces = Faces::carried();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let frame = Frame {
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 100.0,
        };
        draw(
            &package,
            &mut page,
            faces,
            frame,
            Some("xl/diagrams/data1.xml"),
            &context(&theme, &map),
        );
        (
            page,
            package.placed("xl/diagrams/data1.xml"),
            package.placed("xl/diagrams/drawing1.xml"),
        )
    }

    fn drawing_xml(inner: &str) -> String {
        format!(
            r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{inner}</dsp:drawing>"#
        )
    }

    /// A cached drawing with one rectangular shape whose text body is `body`.
    fn one_shape(body: &str) -> String {
        drawing_xml(&format!(
            r#"<dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></dsp:spPr><dsp:txBody>{body}</dsp:txBody></dsp:sp></dsp:spTree>"#
        ))
    }

    fn texts(page: &Page) -> Vec<&Text> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_cached_drawing_draws_its_shape_and_text() {
        let (page, data, drawing) = render(DRAWING);
        assert!(page.items.iter().any(|item| matches!(item, Item::Shape(_))));
        let label = texts(&page).first().map(|text| text.text.as_str());
        assert_eq!(label, Some("Alpha"));
        assert!(data);
        assert!(drawing);
    }

    #[test]
    fn a_diagram_with_no_cached_drawing_is_named() {
        let parts = data_parts();
        let package = Package::new(&parts);
        let mut page = Page::new(600.0, 800.0);
        let faces = Faces::carried();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let frame = Frame {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };
        draw(
            &package,
            &mut page,
            faces,
            frame,
            Some("xl/diagrams/data1.xml"),
            &context(&theme, &map),
        );
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
        assert!(
            page.report.notes.contains(
                &vocabulary()
                    .marks
                    .get("render_diagram_no_cache")
                    .to_string()
            )
        );
        assert!(package.placed("xl/diagrams/data1.xml"));
    }

    #[test]
    fn a_blank_cached_drawing_is_named_unshown() {
        for xml in [
            drawing_xml("<dsp:spTree/>"),
            drawing_xml(""),
            drawing_xml("<dsp:spTree><dsp:sp><dsp:spPr/></dsp:sp></dsp:spTree>"),
        ] {
            let (page, data, drawing) = render(&xml);
            assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
            assert!(data);
            assert!(drawing);
        }
    }

    #[test]
    fn a_cached_drawing_without_a_positioned_shape_is_not_drawable() {
        let data = "xl/diagrams/data1.xml";
        for xml in [
            drawing_xml("<dsp:spTree/>"),
            drawing_xml("<dsp:spTree><dsp:sp><dsp:spPr/></dsp:sp></dsp:spTree>"),
            drawing_xml(
                "<dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></dsp:spPr><dsp:style><a:fillRef idx=\"0\"/></dsp:style></dsp:sp></dsp:spTree>",
            ),
            drawing_xml(
                "<dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm></dsp:spPr></dsp:sp></dsp:spTree>",
            ),
        ] {
            let parts = drawing_parts(&xml);
            let package = Package::new(&parts);
            let theme = paint::ThemeScheme::default();
            let map = BTreeMap::new();
            let context = context(&theme, &map);
            assert!(
                !drawable(
                    &package,
                    Some(data),
                    &context,
                    Some(Frame {
                        x: 0.0,
                        y: 0.0,
                        width: 100.0,
                        height: 100.0,
                    }),
                    Faces::carried(),
                ),
                "{xml}"
            );
        }
        let parts = drawing_parts(DRAWING);
        let package = Package::new(&parts);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = context(&theme, &map);
        assert!(drawable(
            &package,
            Some(data),
            &context,
            Some(Frame {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            }),
            Faces::carried(),
        ));
    }

    #[test]
    fn a_mixed_drawing_counts_a_shape_it_could_not_place_once() {
        let xml = drawing_xml(
            r#"<dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr></dsp:sp><dsp:sp><dsp:spPr/></dsp:sp></dsp:spTree>"#,
        );
        let (page, _, _) = render(&xml);
        assert_eq!(page.report.dropped, 1);
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 0);
    }

    #[test]
    fn a_drawing_with_only_unpositioned_shapes_is_named_once() {
        let xml = drawing_xml("<dsp:spTree><dsp:sp><dsp:spPr/></dsp:sp></dsp:spTree>");
        let (page, _, _) = render(&xml);
        assert_eq!(page.report.dropped, 0);
        assert_eq!(page.report.unshown.count(UnshownKind::Diagram), 1);
    }

    #[test]
    fn a_text_body_anchors_its_lines_as_it_states() {
        let baseline = |anchor: Option<&str>| {
            let body_pr = anchor.map_or_else(String::new, |anchor| {
                format!(r#"<a:bodyPr anchor="{anchor}"/>"#)
            });
            let body =
                format!(r#"{body_pr}<a:p><a:r><a:rPr sz="1200"/><a:t>Alpha</a:t></a:r></a:p>"#);
            let (page, _, _) = render(&one_shape(&body));
            texts(&page)[0].geometry.baseline_pt
        };
        let top = baseline(None);
        assert!((baseline(Some("t")) - top).abs() < 1e-9);
        let middle = baseline(Some("ctr"));
        let bottom = baseline(Some("b"));
        assert!(top < middle && middle < bottom);
    }

    #[test]
    fn a_paragraph_aligns_its_line_as_it_states() {
        let x = |align: &str| {
            let body = format!(
                r#"<a:p><a:pPr algn="{align}"/><a:r><a:rPr sz="1200"/><a:t>Alpha</a:t></a:r></a:p>"#
            );
            let (page, _, _) = render(&one_shape(&body));
            texts(&page)[0].geometry.x_pt
        };
        let left = x("l");
        for align in ["just", "dist"] {
            assert!((x(align) - left).abs() < 1e-9);
        }
        let centre = x("ctr");
        let right = x("r");
        assert!(left < centre && centre < right);
        assert!((f64::midpoint(left, right) - centre).abs() < 1e-6);
    }

    #[test]
    fn each_run_draws_in_its_own_style_falling_back_to_the_paragraph_default() {
        let body = r#"<a:p><a:pPr><a:defRPr sz="1600" b="1"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:defRPr></a:pPr><a:r><a:rPr sz="2000" b="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t>Big</a:t></a:r><a:r><a:rPr i="1"/><a:t>Small</a:t></a:r></a:p>"#;
        let (page, _, _) = render(&one_shape(body));
        let drawn = texts(&page);
        assert_eq!(drawn.len(), 2);
        assert!((drawn[0].geometry.size_pt - 20.0).abs() < 1e-9);
        assert!(drawn[0].style.bold);
        assert!(!drawn[0].style.italic);
        assert_eq!(drawn[0].style.colour, [1.0, 0.0, 0.0]);
        assert!((drawn[1].geometry.size_pt - 16.0).abs() < 1e-9);
        assert!(drawn[1].style.bold);
        assert!(drawn[1].style.italic);
        assert_eq!(drawn[1].style.colour, [0.0, 1.0, 0.0]);
        assert!(drawn[0].geometry.x_pt < drawn[1].geometry.x_pt);
        assert!((drawn[0].geometry.baseline_pt - drawn[1].geometry.baseline_pt).abs() < 1e-9);
    }

    #[test]
    fn a_line_break_starts_a_new_line() {
        let body = r#"<a:p><a:r><a:rPr sz="1200"/><a:t>Alpha</a:t></a:r><a:br/><a:r><a:rPr sz="1200"/><a:t>Beta</a:t></a:r></a:p>"#;
        let (page, _, _) = render(&one_shape(body));
        let drawn = texts(&page);
        assert_eq!(drawn.len(), 2);
        assert!(drawn[0].geometry.baseline_pt < drawn[1].geometry.baseline_pt);
        assert!((drawn[0].geometry.x_pt - drawn[1].geometry.x_pt).abs() < 1e-9);
    }
}
