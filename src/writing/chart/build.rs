//! Writing a classic 2-D chart part from the resolved series its content names, under a caller's
//! namespace prefixes so an edit writes the spelling the part already uses.

use super::{ChartContent, Kind, NumSource, SeriesData, StrSource, TextSource};
use crate::number::js_number;
use crate::support::escaped_x_string;
use crate::writing::xml::xml_escape;
use std::fmt::Write as _;

/// The prefixes generated chart elements take: the chart namespace's own prefix in a part the
/// writer builds, and the prefix an existing part binds the two namespaces to.
pub(super) struct Names {
    pub(super) chart: String,
    pub(super) drawing: String,
    pub(super) drawing_uri: String,
}

impl Names {
    pub(super) fn c(&self, local: &str) -> String {
        if self.chart.is_empty() {
            local.to_string()
        } else {
            format!("{}:{local}", self.chart)
        }
    }
}

const BAR_PLOT_ORDER: &[&str] = &[
    "barDir",
    "grouping",
    "varyColors",
    "ser",
    "dLbls",
    "gapWidth",
    "overlap",
    "serLines",
    "axId",
    "extLst",
];
const LINE_PLOT_ORDER: &[&str] = &[
    "grouping",
    "varyColors",
    "ser",
    "dLbls",
    "dropLines",
    "hiLowLines",
    "upDownBars",
    "marker",
    "smooth",
    "axId",
    "extLst",
];
const AREA_PLOT_ORDER: &[&str] = &[
    "grouping",
    "varyColors",
    "ser",
    "dLbls",
    "dropLines",
    "axId",
    "extLst",
];
const PIE_PLOT_ORDER: &[&str] = &["varyColors", "ser", "dLbls", "firstSliceAng", "extLst"];
const DOUGHNUT_PLOT_ORDER: &[&str] = &[
    "varyColors",
    "ser",
    "dLbls",
    "firstSliceAng",
    "holeSize",
    "extLst",
];
const SCATTER_PLOT_ORDER: &[&str] = &[
    "scatterStyle",
    "varyColors",
    "ser",
    "dLbls",
    "axId",
    "extLst",
];
const BUBBLE_PLOT_ORDER: &[&str] = &[
    "varyColors",
    "ser",
    "dLbls",
    "bubble3D",
    "bubbleScale",
    "showNegBubbles",
    "sizeRepresents",
    "axId",
    "extLst",
];
const RADAR_PLOT_ORDER: &[&str] = &["radarStyle", "varyColors", "ser", "dLbls", "axId", "extLst"];
const BAR_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "invertIfNegative",
    "pictureOptions",
    "dPt",
    "dLbls",
    "trendline",
    "errBars",
    "cat",
    "val",
    "shape",
    "extLst",
];
const LINE_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "marker",
    "dPt",
    "dLbls",
    "trendline",
    "errBars",
    "cat",
    "val",
    "smooth",
    "extLst",
];
const AREA_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "pictureOptions",
    "dPt",
    "dLbls",
    "trendline",
    "errBars",
    "cat",
    "val",
    "extLst",
];
const PIE_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "explosion",
    "dPt",
    "dLbls",
    "cat",
    "val",
    "extLst",
];
const DOUGHNUT_SERIES_ORDER: &[&str] = PIE_SERIES_ORDER;
const SCATTER_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "marker",
    "dPt",
    "dLbls",
    "trendline",
    "errBars",
    "xVal",
    "yVal",
    "smooth",
    "extLst",
];
const BUBBLE_SERIES_ORDER: &[&str] = &[
    "idx",
    "order",
    "tx",
    "spPr",
    "invertIfNegative",
    "dPt",
    "dLbls",
    "trendline",
    "errBars",
    "xVal",
    "yVal",
    "bubbleSize",
    "bubble3D",
    "extLst",
];
const RADAR_SERIES_ORDER: &[&str] = &[
    "idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "cat", "val", "extLst",
];

/// The schema position of a child of a `kind` plot, or `None` when the child is not allowed there.
pub(super) fn plot_child_rank(kind: Kind, local: &str) -> Option<usize> {
    let order = match kind {
        Kind::Column | Kind::Bar => BAR_PLOT_ORDER,
        Kind::Line => LINE_PLOT_ORDER,
        Kind::Area => AREA_PLOT_ORDER,
        Kind::Pie => PIE_PLOT_ORDER,
        Kind::Doughnut => DOUGHNUT_PLOT_ORDER,
        Kind::Scatter => SCATTER_PLOT_ORDER,
        Kind::Bubble => BUBBLE_PLOT_ORDER,
        Kind::Radar => RADAR_PLOT_ORDER,
    };
    order.iter().position(|name| *name == local)
}

/// The schema position of a child of a `kind` series, or `None` when the child is not allowed there.
pub(super) fn series_child_rank(kind: Kind, local: &str) -> Option<usize> {
    let order = match kind {
        Kind::Column | Kind::Bar => BAR_SERIES_ORDER,
        Kind::Line => LINE_SERIES_ORDER,
        Kind::Area => AREA_SERIES_ORDER,
        Kind::Pie => PIE_SERIES_ORDER,
        Kind::Doughnut => DOUGHNUT_SERIES_ORDER,
        Kind::Scatter => SCATTER_SERIES_ORDER,
        Kind::Bubble => BUBBLE_SERIES_ORDER,
        Kind::Radar => RADAR_SERIES_ORDER,
    };
    order.iter().position(|name| *name == local)
}

fn series_extra_local(local: &str) -> bool {
    matches!(
        local,
        "idx" | "order" | "tx" | "cat" | "val" | "xVal" | "yVal" | "bubbleSize"
    )
}

/// Whether an old series carries styling the new `kind` cannot hold and the edit must drop.
pub(super) fn series_style_dropped(kind: Kind, old: &super::tree::Element<'_>) -> bool {
    old.children.iter().any(|child| {
        if child.in_chart_namespace() {
            !series_extra_local(child.local()) && series_child_rank(kind, child.local()).is_none()
        } else {
            true
        }
    })
}

/// Whether an old series carries any styling at all.
pub(super) fn series_has_style(old: &super::tree::Element<'_>) -> bool {
    old.children.iter().any(|child| {
        if child.in_chart_namespace() {
            !series_extra_local(child.local())
        } else {
            true
        }
    })
}

/// A `<c:numCache>` or `<c:numLit>` element's point list.
fn numeric_points(names: &Names, element: &str, points: &[Option<f64>]) -> String {
    let mut out = format!(
        "<{}><{}>General</{}><{} val=\"{}\"/>",
        names.c(element),
        names.c("formatCode"),
        names.c("formatCode"),
        names.c("ptCount"),
        points.len()
    );
    for (index, value) in points.iter().enumerate() {
        if let Some(value) = value {
            let _ = write!(
                out,
                "<{} idx=\"{index}\"><{}>{}</{}></{}>",
                names.c("pt"),
                names.c("v"),
                js_number(*value),
                names.c("v"),
                names.c("pt")
            );
        }
    }
    let _ = write!(out, "</{}>", names.c(element));
    out
}

/// A `<c:val>`-like element holding a source's reference or literal points.
fn numeric(names: &Names, tag: &str, source: &NumSource) -> String {
    let name = names.c(tag);
    match source {
        NumSource::Ref { formula, cache } => format!(
            "<{name}><{}><{}>{}</{}>{}</{}></{name}>",
            names.c("numRef"),
            names.c("f"),
            xml_escape(formula),
            names.c("f"),
            numeric_points(names, "numCache", cache),
            names.c("numRef")
        ),
        NumSource::Literal(points) => format!(
            "<{name}>{}</{name}>",
            numeric_points(names, "numLit", points)
        ),
    }
}

/// A `<c:cat>` element holding category labels, keeping a numeric reference numeric.
fn categorical(names: &Names, source: &StrSource) -> String {
    let points = |element: &str, points: &[Option<String>]| {
        let mut out = format!(
            "<{}><{} val=\"{}\"/>",
            names.c(element),
            names.c("ptCount"),
            points.len()
        );
        for (index, value) in points.iter().enumerate() {
            if let Some(value) = value {
                let _ = write!(
                    out,
                    "<{} idx=\"{index}\"><{}>{}</{}></{}>",
                    names.c("pt"),
                    names.c("v"),
                    escaped_x_string(value),
                    names.c("v"),
                    names.c("pt")
                );
            }
        }
        let _ = write!(out, "</{}>", names.c(element));
        out
    };
    match source {
        StrSource::Ref { formula, cache } => format!(
            "<{}><{}><{}>{}</{}>{}</{}></{}>",
            names.c("cat"),
            names.c("strRef"),
            names.c("f"),
            xml_escape(formula),
            names.c("f"),
            points("strCache", cache),
            names.c("strRef"),
            names.c("cat")
        ),
        StrSource::Literal(cache) => format!(
            "<{}>{}</{}>",
            names.c("cat"),
            points("strLit", cache),
            names.c("cat")
        ),
    }
}

/// The numeric points a label cache states, when every stated label is numeric.
fn numeric_points_from_labels(labels: &[Option<String>]) -> Option<Vec<Option<f64>>> {
    let mut points = Vec::with_capacity(labels.len());
    for label in labels {
        match label {
            None => points.push(None),
            Some(text) => points.push(Some(
                text.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())?,
            )),
        }
    }
    Some(points)
}

/// A category element whose cache stays numeric when the old `cat` child was numeric.
fn categorical_keeping_numeric(names: &Names, source: &StrSource, old_numeric: bool) -> String {
    if old_numeric {
        let numeric = match source {
            StrSource::Ref { formula, cache } => numeric_points_from_labels(cache).map(|points| {
                format!(
                    "<{}><{}><{}>{}</{}>{}</{}></{}>",
                    names.c("cat"),
                    names.c("numRef"),
                    names.c("f"),
                    xml_escape(formula),
                    names.c("f"),
                    numeric_points(names, "numCache", &points),
                    names.c("numRef"),
                    names.c("cat")
                )
            }),
            StrSource::Literal(cache) => numeric_points_from_labels(cache).map(|points| {
                format!(
                    "<{}>{}</{}>",
                    names.c("cat"),
                    numeric_points(names, "numLit", &points),
                    names.c("cat")
                )
            }),
        };
        if let Some(xml) = numeric {
            return xml;
        }
    }
    categorical(names, source)
}

/// A series' name element.
fn series_name(names: &Names, source: &TextSource) -> String {
    match source {
        TextSource::Ref { formula, cache } => {
            let cached = cache.as_ref().map_or_else(String::new, |name| {
                format!(
                    "<{}><{} val=\"1\"/><{} idx=\"0\"><{}>{}</{}></{}></{}>",
                    names.c("strCache"),
                    names.c("ptCount"),
                    names.c("pt"),
                    names.c("v"),
                    escaped_x_string(name),
                    names.c("v"),
                    names.c("pt"),
                    names.c("strCache")
                )
            });
            format!(
                "<{}><{}><{}>{}</{}>{}</{}></{}>",
                names.c("tx"),
                names.c("strRef"),
                names.c("f"),
                xml_escape(formula),
                names.c("f"),
                cached,
                names.c("strRef"),
                names.c("tx")
            )
        }
        TextSource::Literal(name) => format!(
            "<{}><{}>{}</{}></{}>",
            names.c("tx"),
            names.c("v"),
            escaped_x_string(name),
            names.c("v"),
            names.c("tx")
        ),
    }
}

/// The data children one series carries under `kind`, each with its local name.
fn series_data(
    names: &Names,
    kind: Kind,
    series: &SeriesData,
    old_cat_numeric: bool,
) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    match kind {
        Kind::Scatter | Kind::Bubble => {
            if let Some(x) = &series.x {
                out.push(("xVal", numeric(names, "xVal", x)));
            }
            if let Some(values) = &series.values {
                out.push(("yVal", numeric(names, "yVal", values)));
            }
            if kind == Kind::Bubble
                && let Some(sizes) = &series.sizes
            {
                out.push(("bubbleSize", numeric(names, "bubbleSize", sizes)));
            }
        }
        _ => {
            if let Some(categories) = &series.categories {
                out.push((
                    "cat",
                    categorical_keeping_numeric(names, categories, old_cat_numeric),
                ));
            }
            if let Some(values) = &series.values {
                out.push(("val", numeric(names, "val", values)));
            }
        }
    }
    out
}

/// One series of a classic plot, carrying the compatible extra children of `old` around its data
/// in the schema's order, and keeping the old name when the replacement names none.
pub(super) fn series_element(
    names: &Names,
    xml_text: &str,
    index: usize,
    kind: Kind,
    series: &SeriesData,
    old: Option<&super::tree::Element<'_>>,
) -> String {
    let mut items: Vec<(usize, usize, String)> = Vec::new();
    let mut sequence = 0usize;
    let mut push = |rank: usize, xml: String| {
        items.push((rank, sequence, xml));
        sequence += 1;
    };
    push(
        series_child_rank(kind, "idx").unwrap_or(0),
        format!("<{} val=\"{index}\"/>", names.c("idx")),
    );
    push(
        series_child_rank(kind, "order").unwrap_or(1),
        format!("<{} val=\"{index}\"/>", names.c("order")),
    );
    if let Some(name) = &series.name {
        push(
            series_child_rank(kind, "tx").unwrap_or(2),
            series_name(names, name),
        );
    } else if let Some(old) = old
        && let Some(tx) = old.child("tx")
    {
        push(
            series_child_rank(kind, "tx").unwrap_or(2),
            xml_text[tx.start..tx.end].to_string(),
        );
    }
    if let Some(old) = old {
        for child in &old.children {
            if !child.in_chart_namespace()
                || series_extra_local(child.local())
                || series_child_rank(kind, child.local()).is_none()
            {
                continue;
            }
            let rank = series_child_rank(kind, child.local()).unwrap_or(usize::MAX);
            push(rank, xml_text[child.start..child.end].to_string());
        }
    }
    let old_cat_numeric = old
        .and_then(|old| old.child("cat"))
        .and_then(|cat| {
            let first = cat.children.iter().find(|child| {
                child.in_chart_namespace() && matches!(child.local(), "numRef" | "numLit")
            })?;
            if first.local() == "numLit" {
                return Some(true);
            }
            let old_formula = first.child("f").map(|f| f.text(xml_text));
            match &series.categories {
                Some(StrSource::Ref { formula, .. })
                    if old_formula.as_deref() == Some(formula.as_str()) =>
                {
                    Some(true)
                }
                _ => Some(false),
            }
        })
        .unwrap_or(false);
    for (local, xml) in series_data(names, kind, series, old_cat_numeric) {
        let rank = series_child_rank(kind, local).unwrap_or(usize::MAX);
        push(rank, xml);
    }
    items.sort_by_key(|(rank, sequence, _)| (*rank, *sequence));
    let mut out = format!("<{}>", names.c("ser"));
    for (_, _, xml) in items {
        out.push_str(&xml);
    }
    let _ = write!(out, "</{}>", names.c("ser"));
    out
}

/// The title element.
pub(super) fn title_xml(names: &Names, text: &str) -> String {
    let c = if names.chart.is_empty() {
        String::new()
    } else {
        format!("{}:", names.chart)
    };
    let a = if names.drawing.is_empty() {
        String::new()
    } else {
        format!("{}:", names.drawing)
    };
    format!(
        "<{c}title><{c}tx><{c}rich><{a}bodyPr/><{a}lstStyle/><{a}p><{a}r><{a}t>{}</{a}t></{a}r></{a}p></{c}rich></{c}tx><{c}overlay val=\"0\"/></{c}title>",
        escaped_x_string(text),
    )
}

/// The legend element.
pub(super) fn legend_xml(names: &Names) -> String {
    format!(
        "<{}><{} val=\"r\"/><{} val=\"0\"/></{}>",
        names.c("legend"),
        names.c("legendPos"),
        names.c("overlay"),
        names.c("legend")
    )
}

/// The local name of a kind's plot element.
fn plot_local(kind: Kind) -> &'static str {
    match kind {
        Kind::Column | Kind::Bar => "barChart",
        Kind::Line => "lineChart",
        Kind::Area => "areaChart",
        Kind::Pie => "pieChart",
        Kind::Doughnut => "doughnutChart",
        Kind::Scatter => "scatterChart",
        Kind::Bubble => "bubbleChart",
        Kind::Radar => "radarChart",
    }
}

/// The local name of an element's first open tag, for ordering an extra child.
fn element_local(xml_text: &str) -> &str {
    super::super::xml::tag_token_iter(xml_text)
        .next()
        .map_or("", |token| super::super::xml::local_of(token.name))
}

/// One plot element under `names`, with its schema-ordered children and any preserved extras.
pub(super) fn plot_xml(
    names: &Names,
    kind: Kind,
    grouping: Option<super::Grouping>,
    series: &[String],
    extras: &[String],
    ax_ids: [u64; 2],
) -> String {
    let grouped = |local: &str, value: &str| format!("<{} val=\"{value}\"/>", names.c(local));
    let mut items: Vec<(usize, usize, String)> = Vec::new();
    let mut sequence = 0usize;
    let mut push = |local: &str, xml: String| {
        let rank = plot_child_rank(kind, local).unwrap_or(usize::MAX);
        items.push((rank, sequence, xml));
        sequence += 1;
    };
    match kind {
        Kind::Column | Kind::Bar => {
            let direction = if kind == Kind::Bar { "bar" } else { "col" };
            push("barDir", grouped("barDir", direction));
            if let Some(grouping) = grouping {
                push("grouping", grouped("grouping", grouping.xml_for(kind)));
            }
            push("varyColors", grouped("varyColors", "0"));
        }
        Kind::Line | Kind::Area => {
            if let Some(grouping) = grouping {
                push("grouping", grouped("grouping", grouping.xml_for(kind)));
            }
            push("varyColors", grouped("varyColors", "0"));
        }
        Kind::Pie | Kind::Doughnut => {
            push("varyColors", grouped("varyColors", "1"));
        }
        Kind::Scatter => {
            push("scatterStyle", grouped("scatterStyle", "lineMarker"));
            push("varyColors", grouped("varyColors", "0"));
        }
        Kind::Bubble => {
            push("varyColors", grouped("varyColors", "0"));
        }
        Kind::Radar => {
            push("radarStyle", grouped("radarStyle", "marker"));
            push("varyColors", grouped("varyColors", "0"));
        }
    }
    for xml in series {
        push("ser", xml.clone());
    }
    match kind {
        Kind::Line => push("marker", grouped("marker", "1")),
        Kind::Pie | Kind::Doughnut => push("firstSliceAng", grouped("firstSliceAng", "0")),
        Kind::Bubble => push("bubbleScale", grouped("bubbleScale", "100")),
        _ => {}
    }
    if kind == Kind::Doughnut {
        push("holeSize", grouped("holeSize", "50"));
    }
    if !matches!(kind, Kind::Pie | Kind::Doughnut) {
        push("axId", grouped("axId", &ax_ids[0].to_string()));
        push("axId", grouped("axId", &ax_ids[1].to_string()));
    }
    for extra in extras {
        let local = element_local(extra);
        if local.is_empty() || plot_child_rank(kind, local).is_none() {
            continue;
        }
        let generated = matches!(
            (kind, local),
            (Kind::Line, "marker")
                | (Kind::Pie | Kind::Doughnut, "firstSliceAng")
                | (Kind::Doughnut, "holeSize")
                | (Kind::Scatter, "scatterStyle")
                | (Kind::Radar, "radarStyle")
                | (Kind::Bubble, "bubbleScale")
        );
        if generated {
            continue;
        }
        push(local, extra.clone());
    }
    items.sort_by_key(|(rank, sequence, _)| (*rank, *sequence));
    let mut out = format!("<{}>", names.c(plot_local(kind)));
    for (_, _, xml) in items {
        out.push_str(&xml);
    }
    let _ = write!(out, "</{}>", names.c(plot_local(kind)));
    out
}

/// The plot element for `content` under `names`, without its axes.
fn plot_element(names: &Names, content: &ChartContent) -> String {
    let series: Vec<String> = content
        .series
        .iter()
        .enumerate()
        .map(|(index, series)| series_element(names, "", index, content.kind, series, None))
        .collect();
    let grouping = content.kind.takes_grouping().then_some(content.grouping);
    plot_xml(names, content.kind, grouping, &series, &[], [1001, 1002])
}

/// One axis pair for `kind` under the stated axis ids.
pub(super) fn axes_with_ids(names: &Names, kind: Kind, first_id: u64, second_id: u64) -> String {
    if matches!(kind, Kind::Pie | Kind::Doughnut) {
        return String::new();
    }
    let cross = |id: u64| format!("<{} val=\"{id}\"/>", names.c("crossAx"));
    let cat = |id: u64, crossing: u64, pos: &str| {
        format!(
            "<{}><{} val=\"{id}\"/><{}><{} val=\"minMax\"/></{}><{} val=\"0\"/><{} val=\"{pos}\"/><{} val=\"nextTo\"/>{}</{}>",
            names.c("catAx"),
            names.c("axId"),
            names.c("scaling"),
            names.c("orientation"),
            names.c("scaling"),
            names.c("delete"),
            names.c("axPos"),
            names.c("tickLblPos"),
            cross(crossing),
            names.c("catAx")
        )
    };
    let val = |id: u64, crossing: u64, pos: &str| {
        format!(
            "<{}><{} val=\"{id}\"/><{}><{} val=\"minMax\"/></{}><{} val=\"0\"/><{} val=\"{pos}\"/><{}/><{} val=\"nextTo\"/>{}</{}>",
            names.c("valAx"),
            names.c("axId"),
            names.c("scaling"),
            names.c("orientation"),
            names.c("scaling"),
            names.c("delete"),
            names.c("axPos"),
            names.c("majorGridlines"),
            names.c("tickLblPos"),
            cross(crossing),
            names.c("valAx")
        )
    };
    match kind {
        Kind::Bar => format!(
            "{}{}",
            cat(first_id, second_id, "l"),
            val(second_id, first_id, "b")
        ),
        Kind::Scatter | Kind::Bubble => format!(
            "{}{}",
            val(first_id, second_id, "b"),
            val(second_id, first_id, "l")
        ),
        _ => format!(
            "{}{}",
            cat(first_id, second_id, "b"),
            val(second_id, first_id, "l")
        ),
    }
}

/// The plot and its axes under `names`.
fn plot_and_axes(names: &Names, content: &ChartContent) -> String {
    let plot = plot_element(names, content);
    let axes = axes_with_ids(names, content.kind, 1001, 1002);
    format!("{plot}{axes}")
}

/// The chart space a created chart part holds, in `dialect`.
pub(crate) fn build_chart_space(content: &ChartContent, dialect: super::super::Dialect) -> String {
    let names = Names {
        chart: "c".to_string(),
        drawing: "a".to_string(),
        drawing_uri: dialect.uri("a").to_string(),
    };
    let chart_title = content
        .title
        .as_deref()
        .map_or_else(String::new, |text| title_xml(&names, text));
    let auto_title_deleted = if content.title.is_some() { "0" } else { "1" };
    let legend = if content.legend {
        legend_xml(&names)
    } else {
        String::new()
    };
    let plot = plot_and_axes(&names, content);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><c:chartSpace xmlns:c=\"{}\" xmlns:a=\"{}\" xmlns:r=\"{}\"><c:chart>{chart_title}<c:autoTitleDeleted val=\"{auto_title_deleted}\"/><c:plotArea><c:layout/>{plot}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>",
        dialect.uri("c"),
        dialect.uri("a"),
        dialect.uri("r"),
    )
}
