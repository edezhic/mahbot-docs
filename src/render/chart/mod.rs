//! A classic chart part: its structural reading (`read`) and its drawing (`draw`).

mod draw;
mod read;

use crate::font::set::Faces;
use crate::render::package::Package;
use crate::render::page::{Frame, Page};
use crate::render::shape::paint;
use crate::unshown::UnshownKind;
use crate::vocabulary::vocabulary;

/// What the chart states and the drawing does not draw, collected once and stated on the page.
#[derive(Default)]
pub(super) struct Notes {
    features: Vec<String>,
    /// Whether the chart states a three-dimensional variant drawn flat.
    pub(super) three_d: bool,
}

impl Notes {
    /// Note a feature the drawing did not draw, once.
    pub(super) fn feature(&mut self, feature: impl Into<String>) {
        let feature = feature.into();
        if !self.features.contains(&feature) {
            self.features.push(feature);
        }
    }
}

/// One chart part's neutral model and the features its reading noted.
struct ParsedChart {
    chart: read::Chart,
    features: Vec<String>,
    three_d: bool,
}

/// One parsed chart and the context it was parsed with.
#[derive(PartialEq)]
struct CacheKey {
    part: String,
    theme: paint::ThemeScheme,
    map: std::collections::BTreeMap<String, String>,
    rels: Option<std::collections::BTreeMap<String, String>>,
}

impl CacheKey {
    /// Whether this key was built for `part` under `context`.
    fn matches(&self, part: &str, context: &paint::Context<'_>) -> bool {
        self.part == part
            && self.theme == *context.theme
            && self.map == *context.map
            && self.rels.as_ref() == context.rels
    }
}

/// The charts parsed during one render, keyed by what each was parsed with.
#[derive(Default)]
struct Cache {
    entries: Vec<(CacheKey, std::rc::Rc<ParsedChart>)>,
}

thread_local! {
    static CACHE: std::cell::RefCell<Option<Cache>> = const { std::cell::RefCell::new(None) };
}

/// Run one render's layout with a chart cache scoped to it.
pub(crate) fn with_cache<T>(run: impl FnOnce() -> T) -> T {
    struct Restore {
        previous: Option<Cache>,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            CACHE.with(|slot| *slot.borrow_mut() = self.previous.take());
        }
    }
    let previous = CACHE.with(|slot| slot.borrow_mut().replace(Cache::default()));
    let _restore = Restore { previous };
    run()
}

/// The parsed chart for `part` under `context`, read once per part and drawing context.
fn parsed(
    part: &str,
    root: &std::rc::Rc<crate::render::xml::Node>,
    context: &paint::Context<'_>,
) -> std::rc::Rc<ParsedChart> {
    let cacheable = context.group_fill.is_none() && context.group_picture.is_none();
    if cacheable
        && let Some(parsed) = CACHE.with(|slot| {
            slot.borrow().as_ref().and_then(|cache| {
                cache
                    .entries
                    .iter()
                    .find(|(held, _)| held.matches(part, context))
                    .map(|(_, parsed)| std::rc::Rc::clone(parsed))
            })
        })
    {
        return parsed;
    }
    let mut notes = Notes::default();
    let chart = read::read_chart(root, context, &mut notes);
    let parsed = std::rc::Rc::new(ParsedChart {
        chart,
        features: notes.features,
        three_d: notes.three_d,
    });
    if cacheable {
        let key = CacheKey {
            part: part.to_string(),
            theme: (*context.theme).clone(),
            map: (*context.map).clone(),
            rels: context.rels.cloned(),
        };
        CACHE.with(|slot| {
            if let Some(cache) = slot.borrow_mut().as_mut() {
                cache.entries.push((key, std::rc::Rc::clone(&parsed)));
            }
        });
    }
    parsed
}

/// A chart feature sentence with `{max}` replaced by the bound.
pub(super) fn feature_max(template: &str, max: usize) -> String {
    template.replace("{max}", &max.to_string())
}

/// Whether the package holds a classic chart part the drawer can draw under `context` in `frame`
/// with `faces`.
pub(crate) fn drawable(
    package: &Package<'_>,
    part: Option<&str>,
    context: &paint::Context<'_>,
    frame: Option<Frame>,
    faces: &Faces,
) -> bool {
    let Some(part) = part else {
        return false;
    };
    let Some(frame) = frame else {
        return false;
    };
    if !frame.draws() {
        return false;
    }
    let Some(root) = classic_root(package, part) else {
        return false;
    };
    let parsed = parsed(part, &root, context);
    if parsed.chart.workbook_only() {
        return false;
    }
    has_content(&parsed.chart, frame, faces)
}

/// The classic chart part's root, when the package holds it and it states a chart.
fn classic_root(
    package: &Package<'_>,
    part: &str,
) -> Option<std::rc::Rc<crate::render::xml::Node>> {
    let root = package.tree(part)?;
    (root.name == "c:chartSpace" && root.child("c:chart").is_some()).then_some(root)
}

/// Whether the chart states anything the drawer puts on the page.
fn has_content(chart: &read::Chart, frame: Frame, faces: &Faces) -> bool {
    let mut page = Page::new(200.0, 200.0);
    let mut notes = Notes::default();
    draw::draw_chart(&mut page, faces, frame, chart, &mut notes)
}

/// Note a chart part the page cannot read, naming its basename.
fn unreadable(page: &mut Page, part: &str) {
    page.add_part_unshown(UnshownKind::Chart, part);
    let name = part.rsplit('/').next().unwrap_or(part);
    let name = crate::support::sentence_value(name.to_string());
    page.note(
        vocabulary()
            .marks
            .format("render_chart_unreadable", &[("name", &name)]),
    );
}

/// Draw the chart part `part` into `frame` on `page`, marking the part placed when the package
/// holds it.
pub(crate) fn draw(
    package: &Package<'_>,
    page: &mut Page,
    faces: &Faces,
    frame: Frame,
    part: Option<&str>,
    context: &paint::Context<'_>,
) {
    let marks = &vocabulary().marks;
    let Some(part) = part else {
        page.add_unshown(UnshownKind::Chart, 1);
        return;
    };
    if package.part(part).is_none() {
        unreadable(page, part);
        return;
    }
    package.mark_placed(part);
    if !frame.draws() {
        page.add_part_unshown(UnshownKind::Chart, part);
        return;
    }
    let Some(root) = package.tree(part) else {
        unreadable(page, part);
        return;
    };
    if root.name == "cx:chartSpace" || root.name == "cx:chartData" {
        page.add_part_unshown(UnshownKind::Chart, part);
        page.note(marks.get("render_chart_extended").to_string());
        return;
    }
    let Some(root) = classic_root(package, part) else {
        unreadable(page, part);
        return;
    };
    if page.full() {
        page.add_part_unshown(UnshownKind::Chart, part);
        return;
    }
    let parsed = parsed(part, &root, context);
    if parsed.chart.workbook_only() {
        page.add_part_unshown(UnshownKind::Chart, part);
        page.note(marks.get("render_chart_workbook").to_string());
        return;
    }
    let mut notes = Notes {
        features: parsed.features.clone(),
        three_d: parsed.three_d,
    };
    let drew = draw::draw_chart(page, faces, frame, &parsed.chart, &mut notes);
    if notes.three_d {
        page.note(marks.get("render_chart_3d_flat").to_string());
    }
    for feature in notes.features {
        page.note(marks.format("render_chart_feature", &[("feature", &feature)]));
    }
    if !drew {
        page.add_part_unshown(UnshownKind::Chart, part);
    }
}

/// A number as a chart label shows it: an integer without a fraction, otherwise trimmed to at most
/// two decimals.
#[expect(
    clippy::cast_possible_truncation,
    reason = "an integral value is printed as its integer text"
)]
pub(super) fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if (value - value.round()).abs() < 1e-9 {
        return format!("{}", value.round() as i64);
    }
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::render::package::Package;
    use crate::render::page::{Fill, Frame, Item, Page, PathSegment, ShapePath};
    use crate::render::shape::paint;

    const PART: &str = "word/charts/chart1.xml";

    fn chart_with(plot: &str, chart_extra: &str, space_extra: &str) -> String {
        format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{space_extra}<c:chart>{chart_extra}<c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#
        )
    }

    fn chart(plot: &str) -> String {
        chart_with(plot, "", "")
    }

    fn str_cache(values: &[&str]) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        for (index, value) in values.iter().enumerate() {
            write!(out, r#"<c:pt idx="{index}"><c:v>{value}</c:v></c:pt>"#)
                .expect("writing to a string cannot fail");
        }
        out
    }

    fn num_cache(values: &[f64]) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        for (index, value) in values.iter().enumerate() {
            write!(out, r#"<c:pt idx="{index}"><c:v>{value}</c:v></c:pt>"#)
                .expect("writing to a string cannot fail");
        }
        out
    }

    fn series(name: &str, categories: &[&str], values: &[f64]) -> String {
        format!(
            r#"<c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:val></c:ser>"#,
            str_cache(categories),
            num_cache(values)
        )
    }

    fn axes() -> &'static str {
        r#"<c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#
    }

    fn frame() -> Frame {
        Frame {
            x: 20.0,
            y: 30.0,
            width: 300.0,
            height: 200.0,
        }
    }

    fn parts(xml: &str) -> Vec<(String, Vec<u8>)> {
        vec![(PART.to_string(), xml.as_bytes().to_vec())]
    }

    fn draw_xml(parts: &[(String, Vec<u8>)], part: &str, frame: Frame) -> (bool, Page, bool) {
        let package = Package::new(parts);
        let mut page = Page::new(600.0, 800.0);
        let faces = Faces::carried();
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context {
            theme: &theme,
            map: &map,
            rels: None,
            group_fill: None,
            group_picture: None,
        };
        draw(&package, &mut page, faces, frame, Some(part), &context);
        let placed = package.placed(part);
        let drawn = !page.items.is_empty();
        (drawn, page, placed)
    }

    fn paths(page: &Page) -> Vec<&ShapePath> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Shape(shape) => Some(shape.paths.iter()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn texts(page: &Page) -> Vec<&str> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[expect(
        clippy::float_cmp,
        reason = "the rectangle's corners are the coordinates the chart placed"
    )]
    fn rect(path: &ShapePath) -> Option<(f64, f64, f64, f64)> {
        let [
            PathSegment::Move(x0, y0),
            PathSegment::Line(x1, y1),
            PathSegment::Line(x2, y2),
            PathSegment::Line(x3, y3),
            PathSegment::Line(x4, y4),
        ] = path.segments.as_slice()
        else {
            return None;
        };
        if x1 == x2 && y0 == y1 && y2 == y3 && x0 == x3 && x4 == x0 && y0 == y4 {
            Some((*x0, *y0, *x1, *y2))
        } else {
            None
        }
    }

    fn has_filled_rect(page: &Page, target: (f64, f64, f64, f64)) -> bool {
        paths(page).into_iter().any(|path| {
            !matches!(path.fill, Fill::None)
                && rect(path).is_some_and(|found| {
                    (found.0 - target.0).abs() < 1e-6
                        && (found.1 - target.1).abs() < 1e-6
                        && (found.2 - target.2).abs() < 1e-6
                        && (found.3 - target.3).abs() < 1e-6
                })
        })
    }

    #[expect(
        clippy::float_cmp,
        reason = "the chart-area fill is the white the default area states"
    )]
    fn bar_rects(page: &Page, frame: Frame) -> Vec<(f64, f64, f64, f64)> {
        paths(page)
            .into_iter()
            .filter_map(|path| {
                let Fill::Solid(ink) = &path.fill else {
                    return None;
                };
                if ink.colour == [1.0, 1.0, 1.0] {
                    return None;
                }
                let found = rect(path)?;
                if (found.0 - frame.x).abs() < 1e-6
                    && (found.1 - frame.y).abs() < 1e-6
                    && (found.2 - (frame.x + frame.width)).abs() < 1e-6
                    && (found.3 - (frame.y + frame.height)).abs() < 1e-6
                {
                    return None;
                }
                Some(found)
            })
            .collect()
    }

    #[test]
    fn a_column_chart_draws_its_area_fill_and_bars() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan", "Feb"], &[10.0, 20.0]),
            axes()
        );
        let parts = parts(&chart(&plot));
        let frame = frame();
        let (drawn, page, placed) = draw_xml(&parts, PART, frame);
        assert!(drawn);
        assert!(placed);
        assert!(page.items.iter().any(|item| matches!(item, Item::Shape(_))));
        assert_ne!(texts(&page).len(), 0);
        assert!(has_filled_rect(
            &page,
            (
                frame.x,
                frame.y,
                frame.x + frame.width,
                frame.y + frame.height
            )
        ));
        assert_eq!(bar_rects(&page, frame).len(), 2);
    }

    #[test]
    fn an_explicit_no_fill_chart_area_draws_no_background() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan", "Feb"], &[10.0, 20.0]),
            axes()
        );
        let xml = chart_with(&plot, "", "<c:spPr><a:noFill/></c:spPr>");
        let parts = parts(&xml);
        let frame = frame();
        let (drawn, page, _) = draw_xml(&parts, PART, frame);
        assert!(drawn);
        assert!(!has_filled_rect(
            &page,
            (
                frame.x,
                frame.y,
                frame.x + frame.width,
                frame.y + frame.height
            )
        ));
        assert_ne!(bar_rects(&page, frame).len(), 0);
    }

    #[test]
    fn stacked_and_percent_stacked_columns_stack_their_bars() {
        for grouping in ["stacked", "percentStacked"] {
            let plot = format!(
                r#"<c:barChart><c:barDir val="col"/><c:grouping val="{grouping}"/>{}{}</c:barChart>{}"#,
                series("A", &["Jan", "Feb"], &[10.0, 10.0]),
                series("B", &["Jan", "Feb"], &[20.0, 20.0]),
                axes()
            );
            let parts = parts(&chart(&plot));
            let frame = frame();
            let (drawn, page, _) = draw_xml(&parts, PART, frame);
            assert!(drawn, "{grouping}");
            let rects = bar_rects(&page, frame);
            assert_eq!(rects.len(), 4, "{grouping}");
            let mut stacked_pairs = 0;
            for (index, first) in rects.iter().enumerate() {
                for second in &rects[index + 1..] {
                    if (first.0 - second.0).abs() < 1e-6 && (first.2 - second.2).abs() < 1e-6 {
                        assert!(
                            (first.3 - second.1).abs() < 1e-6 || (second.3 - first.1).abs() < 1e-6,
                            "{grouping}: {first:?} {second:?}"
                        );
                        stacked_pairs += 1;
                    }
                }
            }
            assert_eq!(stacked_pairs, 2, "{grouping}");
        }
    }

    #[test]
    fn a_pie_chart_draws_curved_filled_sectors() {
        let plot = format!(
            r"<c:pieChart>{}</c:pieChart>",
            series("Share", &["A", "B", "C"], &[10.0, 20.0, 30.0])
        );
        let parts = parts(&chart(&plot));
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        let sectors = paths(&page)
            .into_iter()
            .filter(|path| {
                !matches!(path.fill, Fill::None)
                    && path
                        .segments
                        .iter()
                        .any(|segment| matches!(segment, PathSegment::Curve(..)))
            })
            .count();
        assert_eq!(sectors, 3);
    }

    #[test]
    fn title_and_legend_text_are_pushed() {
        let title = r"<c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title>";
        let legend = r#"<c:legend><c:legendPos val="r"/></c:legend>"#;
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes()
        );
        let xml = chart_with(&plot, &format!("{title}{legend}"), "");
        let parts = parts(&xml);
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        let texts = texts(&page);
        assert!(texts.contains(&"Sales"));
        assert!(texts.contains(&"Revenue"));
    }

    #[test]
    fn a_combined_plot_with_a_secondary_axis_draws() {
        let bar = format!(
            r#"<c:barChart><c:barDir val="col"/><c:axId val="1"/><c:axId val="2"/>{}</c:barChart>"#,
            series("Bars", &["Jan", "Feb"], &[1.0, 2.0])
        );
        let line = format!(
            r#"<c:lineChart><c:axId val="1"/><c:axId val="4"/>{}</c:lineChart>"#,
            series("Line", &["Jan", "Feb"], &[100.0, 200.0])
        );
        let axes = r#"<c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx><c:valAx><c:axId val="4"/><c:axPos val="r"/></c:valAx>"#;
        let parts = parts(&chart(&format!("{bar}{line}{axes}")));
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        assert!(texts(&page).contains(&"120"));
    }

    #[test]
    fn a_three_dimensional_chart_draws_flat_and_is_noted() {
        let plot = format!(
            r#"<c:bar3DChart><c:barDir val="col"/>{}</c:bar3DChart>{}"#,
            series("Revenue", &["Jan", "Feb"], &[10.0, 20.0]),
            axes()
        );
        let parts = parts(&chart(&plot));
        let frame = frame();
        let (drawn, page, _) = draw_xml(&parts, PART, frame);
        assert!(drawn);
        assert_ne!(bar_rects(&page, frame).len(), 0);
        assert!(
            page.report
                .notes
                .contains(&vocabulary().marks.get("render_chart_3d_flat").to_string())
        );
    }

    #[test]
    fn an_extended_chart_space_is_named_not_drawn() {
        let parts = vec![(
            PART.to_string(),
            br#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"/>"#
                .to_vec(),
        )];
        let (drawn, page, placed) = draw_xml(&parts, PART, frame());
        assert!(!drawn);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        assert!(
            page.report
                .notes
                .contains(&vocabulary().marks.get("render_chart_extended").to_string())
        );
        assert!(placed);
    }

    #[test]
    fn a_workbook_only_chart_is_named_not_drawn() {
        let plot = r#"<c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#;
        let xml = chart_with(plot, "", r#"<c:externalData r:id="rId1"/>"#);
        let parts = parts(&xml);
        let (drawn, page, placed) = draw_xml(&parts, PART, frame());
        assert!(!drawn);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        assert!(
            page.report
                .notes
                .contains(&vocabulary().marks.get("render_chart_workbook").to_string())
        );
        assert!(placed);
    }

    #[test]
    fn a_reference_with_no_cache_is_workbook_only() {
        let plot = r#"<c:barChart><c:barDir val="col"/><c:ser><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#;
        let xml = chart_with(plot, "", "");
        let parts = parts(&xml);
        let (drawn, page, placed) = draw_xml(&parts, PART, frame());
        assert!(!drawn);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        assert!(
            page.report
                .notes
                .contains(&vocabulary().marks.get("render_chart_workbook").to_string())
        );
        assert!(placed);
    }

    #[test]
    fn a_chart_parsed_under_one_theme_is_not_served_to_another() {
        let series = format!(
            r#"<c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></c:spPr><c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:val></c:ser>"#,
            str_cache(&["Jan", "Feb"]),
            num_cache(&[10.0, 20.0]),
        );
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{series}</c:barChart>{}"#,
            axes(),
        );
        let parts = parts(&chart(&plot));
        let package = Package::new(&parts);
        let faces = Faces::carried();
        let map = BTreeMap::new();
        let theme = |hex: &str| {
            let xml = format!(
                r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="T"><a:accent1><a:srgbClr val="{hex}"/></a:accent1></a:clrScheme></a:themeElements></a:theme>"#
            );
            let (root, _) = crate::render::xml::tree(xml.as_bytes()).expect("theme tree");
            paint::ThemeScheme::read(&root)
        };
        let draw_with = |theme: &paint::ThemeScheme| {
            let mut page = Page::new(600.0, 800.0);
            let context = paint::Context::plain(theme, &map);
            draw(&package, &mut page, faces, frame(), Some(PART), &context);
            page
        };
        let red = theme("FF0000");
        let blue = theme("0000FF");
        let (first, second) = with_cache(|| (draw_with(&red), draw_with(&blue)));
        let has_colour = |page: &Page, colour: [f64; 3]| {
            paths(page).into_iter().any(|path| {
                matches!(
                    path.fill,
                    Fill::Solid(ink)
                        if (ink.colour[0] - colour[0]).abs() < 1e-9
                            && (ink.colour[1] - colour[1]).abs() < 1e-9
                            && (ink.colour[2] - colour[2]).abs() < 1e-9
                )
            })
        };
        assert!(has_colour(&first, [1.0, 0.0, 0.0]));
        assert!(has_colour(&second, [0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_data_label_number_format_is_named() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/><c:dLbls><c:numFmt formatCode="0.00"/><c:showVal val="1"/></c:dLbls>{}</c:barChart>{}"#,
            series("Revenue", &["Jan", "Feb"], &[10.0, 20.0]),
            axes(),
        );
        let parts = parts(&chart(&plot));
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        let expected = vocabulary().marks.format(
            "render_chart_feature",
            &[("feature", &vocabulary().render.chart_features.label_format)],
        );
        assert!(
            page.report.notes.contains(&expected),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_data_label_number_format_without_labels_is_not_named() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/><c:dLbls><c:numFmt formatCode="0.00"/></c:dLbls>{}</c:barChart>{}"#,
            series("Revenue", &["Jan", "Feb"], &[10.0, 20.0]),
            axes(),
        );
        let parts = parts(&chart(&plot));
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        let expected = vocabulary().marks.format(
            "render_chart_feature",
            &[("feature", &vocabulary().render.chart_features.label_format)],
        );
        assert!(
            !page.report.notes.contains(&expected),
            "{:?}",
            page.report.notes
        );
    }

    #[test]
    fn a_data_label_number_format_with_disabled_or_deleted_labels_is_not_named() {
        let disabled = format!(
            r#"<c:barChart><c:barDir val="col"/><c:dLbls><c:numFmt formatCode="0.00"/><c:showVal val="0"/></c:dLbls>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes(),
        );
        let deleted = format!(
            r#"<c:barChart><c:barDir val="col"/><c:dLbls><c:numFmt formatCode="0.00"/><c:showVal val="1"/><c:dLbl><c:idx val="0"/><c:delete val="1"/></c:dLbl></c:dLbls>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes(),
        );
        for plot in [disabled, deleted] {
            let parts = parts(&chart(&plot));
            let (drawn, page, _) = draw_xml(&parts, PART, frame());
            assert!(drawn);
            let expected = vocabulary().marks.format(
                "render_chart_feature",
                &[("feature", &vocabulary().render.chart_features.label_format)],
            );
            assert!(
                !page.report.notes.contains(&expected),
                "{:?}",
                page.report.notes
            );
        }
    }

    #[test]
    fn a_chart_picture_fill_is_named_and_keeps_the_area_opaque() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes(),
        );
        let xml = chart_with(
            &plot,
            "",
            r#"<c:spPr><a:blipFill><a:blip r:embed="rId1"/></a:blipFill></c:spPr>"#,
        );
        let parts = parts(&xml);
        let frame = frame();
        let (drawn, page, _) = draw_xml(&parts, PART, frame);
        assert!(drawn);
        let expected = vocabulary().marks.format(
            "render_chart_feature",
            &[("feature", &vocabulary().render.chart_features.fill)],
        );
        assert!(
            page.report.notes.contains(&expected),
            "{:?}",
            page.report.notes
        );
        assert!(has_filled_rect(
            &page,
            (
                frame.x,
                frame.y,
                frame.x + frame.width,
                frame.y + frame.height
            )
        ));
    }

    #[test]
    fn a_reference_with_no_cache_is_not_drawable() {
        let plot = r#"<c:barChart><c:barDir val="col"/><c:ser><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#;
        let parts = parts(&chart(plot));
        let package = Package::new(&parts);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        assert!(!drawable(
            &package,
            Some(PART),
            &context,
            None,
            Faces::carried()
        ));
    }

    #[test]
    fn a_chart_is_drawable_only_when_the_drawer_draws_something() {
        let drawable_xml = |xml: &str| {
            let parts = parts(xml);
            let package = Package::new(&parts);
            let theme = paint::ThemeScheme::default();
            let map = BTreeMap::new();
            let context = paint::Context::plain(&theme, &map);
            drawable(
                &package,
                Some(PART),
                &context,
                Some(Frame {
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 100.0,
                }),
                Faces::carried(),
            )
        };
        let plot = r#"<c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx></c:ser></c:barChart>"#;
        assert!(!drawable_xml(&chart_with(
            plot,
            "",
            "<c:spPr><a:noFill/></c:spPr>"
        )));
        assert!(drawable_xml(&chart_with(
            plot,
            "<c:legend><c:legendPos val=\"r\"/></c:legend>",
            "<c:spPr><a:noFill/></c:spPr>"
        )));
        let pie_axes = r#"<c:pieChart/><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
        assert!(!drawable_xml(&chart_with(
            pie_axes,
            "",
            "<c:spPr><a:noFill/></c:spPr>"
        )));
    }

    #[test]
    fn a_chart_in_a_zero_extent_frame_is_not_drawable() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes(),
        );
        let parts = parts(&chart(&plot));
        let package = Package::new(&parts);
        let theme = paint::ThemeScheme::default();
        let map = BTreeMap::new();
        let context = paint::Context::plain(&theme, &map);
        let faces = Faces::carried();
        let frame = |width, height| {
            Some(Frame {
                x: 0.0,
                y: 0.0,
                width,
                height,
            })
        };
        assert!(!drawable(
            &package,
            Some(PART),
            &context,
            frame(0.0, 100.0),
            faces
        ));
        assert!(!drawable(
            &package,
            Some(PART),
            &context,
            frame(100.0, 0.0),
            faces
        ));
        assert!(drawable(
            &package,
            Some(PART),
            &context,
            frame(100.0, 100.0),
            faces
        ));
    }

    #[test]
    fn an_unreadable_chart_part_is_named_not_drawn() {
        let parts = vec![(PART.to_string(), b"<c:chartSpace".to_vec())];
        let (drawn, page, placed) = draw_xml(&parts, PART, frame());
        assert!(!drawn);
        assert_eq!(page.report.unshown.count(UnshownKind::Chart), 1);
        let name = crate::support::sentence_value("chart1.xml".to_string());
        let expected = vocabulary()
            .marks
            .format("render_chart_unreadable", &[("name", &name)]);
        assert!(page.report.notes.contains(&expected));
        assert!(placed);
    }

    #[test]
    fn a_chart_with_no_title_still_draws() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart>{}"#,
            series("Revenue", &["Jan"], &[10.0]),
            axes()
        );
        let parts = parts(&chart(&plot));
        let (drawn, page, _) = draw_xml(&parts, PART, frame());
        assert!(drawn);
        assert!(page.items.iter().any(|item| matches!(item, Item::Shape(_))));
        assert_eq!(page.report.notes.len(), 0);
    }

    #[test]
    fn radar_scatter_bubble_and_doughnut_draw_their_marks() {
        let scatter = format!(
            r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:axId val="1"/><c:axId val="2"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Points</c:v></c:pt></c:strCache></c:strRef></c:tx><c:xVal><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:xVal><c:yVal><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:yVal></c:ser></c:scatterChart><c:valAx><c:axId val="1"/><c:axPos val="b"/></c:valAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#,
            num_cache(&[1.0, 2.0]),
            num_cache(&[3.0, 4.0])
        );
        let bubble = format!(
            r#"<c:bubbleChart><c:axId val="1"/><c:axId val="2"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Bubbles</c:v></c:pt></c:strCache></c:strRef></c:tx><c:xVal><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:xVal><c:yVal><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:yVal><c:bubbleSize><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:bubbleSize></c:ser></c:bubbleChart><c:valAx><c:axId val="1"/><c:axPos val="b"/></c:valAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#,
            num_cache(&[1.0, 2.0]),
            num_cache(&[3.0, 4.0]),
            num_cache(&[5.0, 10.0])
        );
        let radar = format!(
            r#"<c:radarChart><c:radarStyle val="filled"/><c:axId val="1"/><c:axId val="2"/>{}</c:radarChart>{}"#,
            series("Radar", &["A", "B", "C"], &[1.0, 2.0, 3.0]),
            axes()
        );
        let doughnut = format!(
            r#"<c:doughnutChart><c:holeSize val="50"/>{}</c:doughnutChart>"#,
            series("Share", &["A", "B"], &[10.0, 20.0])
        );
        for (name, plot) in [
            ("scatter", scatter),
            ("bubble", bubble),
            ("radar", radar),
            ("doughnut", doughnut),
        ] {
            let parts = parts(&chart(&plot));
            let (drawn, page, _) = draw_xml(&parts, PART, frame());
            assert!(drawn, "{name}");
            assert_ne!(paths(&page).len(), 0, "{name}");
        }
    }

    #[test]
    fn title_and_axis_title_use_their_stated_run_styles() {
        let title = r#"<c:title><c:tx><c:rich><a:p><a:r><a:rPr sz="1400" b="1"/><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title>"#;
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/>{}</c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:title><c:tx><c:rich><a:p><a:r><a:rPr sz="1000"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t>Month</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#,
            series("Revenue", &["Jan"], &[10.0])
        );
        let parts = parts(&chart_with(&plot, title, ""));
        let (_, page, _) = draw_xml(&parts, PART, frame());
        let text = |value: &str| {
            page.items
                .iter()
                .find_map(|item| match item {
                    Item::Text(text) if text.text == value => Some(text),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{value} is drawn"))
        };
        let title = text("Sales");
        assert!((title.geometry.size_pt - 14.0).abs() < 1e-6);
        assert!(title.style.bold);
        let axis = text("Month");
        assert!((axis.geometry.size_pt - 10.0).abs() < 1e-6);
        assert_eq!(axis.style.colour, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn degenerate_chart_data_draws_without_panicking_and_keeps_coordinates_finite() {
        let plots = [
            r#"<c:pieChart><c:ser><c:val><c:numRef><c:numCache><c:pt idx="0"><c:v>0</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:pieChart>"#,
            r#"<c:barChart><c:barDir val="col"/><c:ser><c:val><c:numRef><c:numCache><c:pt idx="0"><c:v>NaN</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart>"#,
            r#"<c:radarChart><c:radarStyle val="filled"/><c:ser><c:val><c:numRef><c:numCache><c:pt idx="0"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:radarChart>"#,
        ];
        for plot in plots {
            let parts = parts(&chart(plot));
            let zero = Frame {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
            let (_, page, _) = draw_xml(&parts, PART, zero);
            for path in paths(&page) {
                for segment in &path.segments {
                    let coordinates: Vec<f64> = match segment {
                        PathSegment::Move(x, y) | PathSegment::Line(x, y) => vec![*x, *y],
                        PathSegment::Curve(x1, y1, x2, y2, x3, y3) => {
                            vec![*x1, *y1, *x2, *y2, *x3, *y3]
                        }
                    };
                    assert!(coordinates.iter().all(|value| value.is_finite()));
                }
            }
            for item in &page.items {
                if let Item::Text(text) = item {
                    assert!(text.geometry.x_pt.is_finite());
                    assert!(text.geometry.baseline_pt.is_finite());
                }
            }
        }
    }
    #[test]
    fn a_series_with_no_name_draws_the_vocabulary_fallback_label() {
        let unnamed = format!(
            r"<c:ser><c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:val></c:ser>",
            str_cache(&["Jan"]),
            num_cache(&[1.0])
        );
        let xml = chart_with(
            &format!(
                r#"<c:barChart><c:barDir val="col"/>{unnamed}</c:barChart>{}"#,
                axes()
            ),
            "<c:legend/>",
            "",
        );
        let (_, page, _) = draw_xml(&parts(&xml), PART, frame());
        assert!(texts(&page).contains(&"Series 1"), "{:?}", texts(&page));
    }
}
