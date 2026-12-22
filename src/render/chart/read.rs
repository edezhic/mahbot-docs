//! Reading a chart part into the neutral model the chart drawer lays out.
//!
//! The reading is structural: it walks the chart space, its plots, axes and series, keeping the
//! cached points each series states and the paint it states for itself. What the drawer cannot draw
//! is recorded as a feature note rather than silently dropped; the caller turns those notes into
//! the page's own sentences.

use std::collections::BTreeMap;

use super::Notes;
use crate::render::page::{Colour, Fill, Ink, Stroke};
use crate::render::shape::{self, Issue, paint, truthy};
use crate::render::xml::Node;
use crate::vocabulary::vocabulary;

/// A chart space read from its part.
pub(super) struct Chart {
    pub(super) title: Option<String>,
    pub(super) title_style: Option<LabelStyle>,
    /// The chart area's fill: white when the chart states none.
    pub(super) area_fill: Fill,
    pub(super) plot_fill: Option<Fill>,
    pub(super) legend: Option<Legend>,
    pub(super) plots: Vec<Plot>,
    pub(super) axes: Vec<Axis>,
    pub(super) palette: Vec<Ink>,
    pub(super) any_value_ref: bool,
    pub(super) any_value_points: bool,
}

impl Chart {
    /// Whether every value the chart states lives only in an attached workbook.
    pub(super) fn workbook_only(&self) -> bool {
        self.any_value_ref && !self.any_value_points
    }
}

/// The chart's legend: where it stands and whether it overlays the plot.
pub(super) struct Legend {
    pub(super) pos: LegendPos,
    pub(super) overlay: bool,
    pub(super) style: Option<LabelStyle>,
}

/// Where a legend stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LegendPos {
    Right,
    Left,
    Top,
    Bottom,
    TopRight,
}

/// One plot of the plot area.
pub(super) struct Plot {
    pub(super) kind: PlotKind,
    pub(super) axis_ids: Vec<u32>,
    pub(super) series: Vec<Series>,
    pub(super) gap_width: f64,
    pub(super) overlap: f64,
    pub(super) scatter_style: String,
    pub(super) radar_style: String,
    pub(super) hole_size: f64,
    pub(super) first_slice_ang: f64,
    pub(super) vary_colors: bool,
}

/// The kind of a plot, with the 3-D variants drawn as their flat kind.
#[derive(Clone, Copy)]
pub(super) enum PlotKind {
    Bar {
        horizontal: bool,
        grouping: Grouping,
    },
    Line {
        grouping: Grouping,
    },
    Area {
        grouping: Grouping,
    },
    Pie,
    Doughnut,
    OfPie(OfPieKind),
    Scatter,
    Bubble,
    Radar,
    Stock,
    Surface,
}

/// How a bar, line or area plot arranges its series.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Grouping {
    Clustered,
    Stacked,
    PercentStacked,
}

/// Which secondary plot an of-pie chart states.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OfPieKind {
    Pie,
    Bar,
}

/// One series of a plot.
pub(super) struct Series {
    pub(super) name: Option<String>,
    pub(super) categories: Vec<Option<String>>,
    pub(super) values: Vec<Option<f64>>,
    pub(super) x_values: Vec<Option<f64>>,
    pub(super) y_values: Vec<Option<f64>>,
    pub(super) bubble_sizes: Vec<Option<f64>>,
    pub(super) fill: Option<Fill>,
    pub(super) stroke: Option<Stroke>,
    pub(super) marker: Option<Marker>,
    pub(super) labels: Option<LabelSpec>,
    pub(super) points: BTreeMap<usize, PointStyle>,
    pub(super) smooth: bool,
    pub(super) explosion: Option<f64>,
}

/// A series marker's symbol, size and paint.
#[derive(Clone)]
pub(super) struct Marker {
    pub(super) symbol: MarkerSymbol,
    pub(super) size: f64,
    pub(super) fill: Option<Fill>,
    pub(super) stroke: Option<Stroke>,
}

/// The marker shapes a chart can state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkerSymbol {
    Circle,
    Square,
    Diamond,
    Triangle,
    X,
    Star,
    Dot,
    Plus,
    Dash,
    None,
}

/// One point's own paint and explosion.
#[derive(Default, Clone)]
pub(super) struct PointStyle {
    pub(super) fill: Option<Fill>,
    pub(super) stroke: Option<Stroke>,
    pub(super) explosion: Option<f64>,
}

/// The flags a data-label block states.
#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the flags are the label block's own independent switches"
)]
pub(super) struct LabelFlags {
    pub(super) show_val: bool,
    pub(super) show_cat: bool,
    pub(super) show_ser: bool,
    pub(super) show_percent: bool,
    pub(super) show_legend_key: bool,
    pub(super) separator: String,
    pub(super) present: bool,
    pub(super) position: LabelPos,
    pub(super) style: Option<LabelStyle>,
    pub(super) format: bool,
}

impl Default for LabelFlags {
    fn default() -> Self {
        Self {
            show_val: false,
            show_cat: false,
            show_ser: false,
            show_percent: false,
            show_legend_key: false,
            separator: ", ".to_string(),
            present: false,
            position: LabelPos::Auto,
            style: None,
            format: false,
        }
    }
}

/// Where a data label stands relative to its point or bar.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum LabelPos {
    Center,
    InsideEnd,
    InsideBase,
    OutsideEnd,
    Above,
    Below,
    Left,
    Right,
    BestFit,
    #[default]
    Auto,
}

/// A text style a chart's `c:txPr` states.
#[derive(Clone, Default)]
pub(super) struct LabelStyle {
    pub(super) size: Option<f64>,
    pub(super) bold: Option<bool>,
    pub(super) colour: Option<Colour>,
}

/// One point's data-label override.
#[derive(Clone, Default)]
pub(super) struct PointLabel {
    pub(super) delete: bool,
    pub(super) flags: Option<LabelFlags>,
    pub(super) custom_text: Option<String>,
}

/// A series' data-label block.
#[derive(Clone, Default)]
pub(super) struct LabelSpec {
    pub(super) flags: LabelFlags,
    pub(super) per_point: BTreeMap<usize, PointLabel>,
    pub(super) present: bool,
}

/// One axis of the plot area.
pub(super) struct Axis {
    pub(super) id: u32,
    pub(super) kind: AxisKind,
    pub(super) pos: Option<AxisPos>,
    pub(super) title: Option<String>,
    pub(super) title_style: Option<LabelStyle>,
    pub(super) min: Option<f64>,
    pub(super) max: Option<f64>,
    pub(super) log_base: Option<f64>,
    pub(super) reversed: bool,
    pub(super) major_grid: Option<Stroke>,
    pub(super) minor_grid: Option<Stroke>,
    pub(super) hidden: bool,
    pub(super) tick_labels: TickLabels,
    pub(super) major_unit: Option<f64>,
    pub(super) line: Option<Stroke>,
}

/// What an axis measures.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AxisKind {
    Category,
    Value,
    Date,
    Series,
}

/// Which side of the plot an axis stands on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AxisPos {
    Bottom,
    Top,
    Left,
    Right,
}

/// Where an axis puts its tick labels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TickLabels {
    NextTo,
    High,
    Low,
    None,
}

/// What the series of a chart state about where their values live.
#[derive(Default)]
struct DataState {
    any_ref: bool,
    any_points: bool,
    any_uncached_series: bool,
}

/// The cache a value container holds, and whether it is reached through a reference. A reference
/// with no cache is still a reference: its values live in the workbook, not in the chart part.
fn value_cache(node: &Node) -> Option<(bool, Option<&Node>)> {
    if let Some(cache) = node.child("c:numCache").or_else(|| node.child("c:numLit")) {
        return Some((false, Some(cache)));
    }
    let reference = node.child("c:numRef").or_else(|| node.child("c:strRef"))?;
    let cache = reference
        .child("c:numCache")
        .or_else(|| reference.child("c:numLit"))
        .or_else(|| reference.child("c:strCache"));
    Some((true, cache))
}

/// Read one chart space, recording the features it states and the drawer does not draw.
pub(super) fn read_chart(root: &Node, context: &paint::Context<'_>, notes: &mut Notes) -> Chart {
    let palette = palette(context);
    let chart = root.child("c:chart");
    let title = chart.and_then(read_title);
    let title_style = chart
        .and_then(|chart| chart.child("c:title"))
        .and_then(|title| read_title_style(title, context));
    let area_fill = match sp_pr_fill(root.child("c:spPr"), context, notes) {
        Some(fill) => fill,
        None => Fill::Solid(Ink::opaque([1.0, 1.0, 1.0])),
    };
    let plot_area = chart.and_then(|chart| chart.child("c:plotArea"));
    let plot_fill = plot_area.and_then(|area| sp_pr_fill(area.child("c:spPr"), context, notes));
    let legend = chart
        .and_then(|chart| chart.child("c:legend"))
        .map(|node| read_legend(node, context));
    let external_data = root.child("c:externalData").is_some()
        || chart.is_some_and(|chart| chart.child("c:externalData").is_some());
    if plot_area.is_some_and(|area| area.child("c:dTable").is_some()) {
        notes.feature(vocabulary().render.chart_features.data_table.clone());
    }
    let mut axes = Vec::new();
    let mut plots = Vec::new();
    let mut state = DataState::default();
    if let Some(area) = plot_area {
        let max_axes = vocabulary().render.chart_draw_axes_max;
        let axis_nodes: Vec<&Node> = area
            .children
            .iter()
            .filter(|child| {
                matches!(
                    child.name.as_str(),
                    "c:catAx" | "c:valAx" | "c:dateAx" | "c:serAx"
                )
            })
            .collect();
        if axis_nodes.len() > max_axes {
            notes.feature(super::feature_max(
                &vocabulary().render.chart_features.axes,
                max_axes,
            ));
        }
        for child in axis_nodes.into_iter().take(max_axes) {
            axes.push(read_axis(child, context, notes));
        }
        let max_plots = vocabulary().render.chart_draw_plots_max;
        let max_series = vocabulary().render.chart_draw_series_max;
        let max_points = vocabulary().render.chart_draw_points_max;
        let plot_nodes: Vec<&Node> = area
            .children
            .iter()
            .filter(|child| is_plot(child.name.as_str()))
            .collect();
        if plot_nodes.len() > max_plots {
            notes.feature(super::feature_max(
                &vocabulary().render.chart_features.plots,
                max_plots,
            ));
        }
        for node in plot_nodes.into_iter().take(max_plots) {
            if let Some(plot) = read_plot(node, context, notes, &mut state, max_series, max_points)
            {
                plots.push(plot);
            }
        }
    }
    let any_value_ref =
        state.any_ref || (external_data && plots.iter().any(|plot| !plot.series.is_empty()));
    let chart = Chart {
        title,
        title_style,
        area_fill,
        plot_fill,
        legend,
        plots,
        axes,
        palette,
        any_value_ref,
        any_value_points: state.any_points,
    };
    if state.any_uncached_series && !chart.workbook_only() {
        notes.feature(vocabulary().render.chart_features.workbook_values.clone());
    }
    if chart.plots.is_empty() {
        notes.feature(vocabulary().render.chart_features.plot.clone());
    }
    chart
}

/// The default series colours: the theme's six accents, or the Office defaults when the theme
/// states none.
fn palette(context: &paint::Context<'_>) -> Vec<Ink> {
    let fallbacks: [[f64; 3]; 6] = [
        [0.266_667, 0.447_059, 0.768_627],
        [0.929_412, 0.490_196, 0.192_157],
        [0.647_059, 0.647_059, 0.647_059],
        [1.0, 0.752_941, 0.0],
        [0.356_863, 0.607_843, 0.835_294],
        [0.439_216, 0.678_431, 0.278_431],
    ];
    (0..6)
        .map(|index| {
            let slot = format!("accent{}", index + 1);
            context
                .theme
                .colours
                .get(&slot)
                .map_or_else(|| Ink::opaque(fallbacks[index]), Ink::opaque)
        })
        .collect()
}

/// Whether `name` is a plot element, including the 3-D variants drawn flat.
fn is_plot(name: &str) -> bool {
    matches!(
        name,
        "c:barChart"
            | "c:bar3DChart"
            | "c:lineChart"
            | "c:line3DChart"
            | "c:areaChart"
            | "c:area3DChart"
            | "c:pieChart"
            | "c:pie3DChart"
            | "c:doughnutChart"
            | "c:ofPieChart"
            | "c:scatterChart"
            | "c:bubbleChart"
            | "c:radarChart"
            | "c:stockChart"
            | "c:surfaceChart"
            | "c:surface3DChart"
    )
}

/// Read one plot element.
#[expect(
    clippy::too_many_lines,
    reason = "one plot's kind, options, labels and series are read together"
)]
fn read_plot(
    node: &Node,
    context: &paint::Context<'_>,
    notes: &mut Notes,
    state: &mut DataState,
    max_series: usize,
    max_points: usize,
) -> Option<Plot> {
    let (kind, three_d) = match node.name.as_str() {
        "c:barChart" | "c:bar3DChart" => (
            PlotKind::Bar {
                horizontal: node
                    .child("c:barDir")
                    .and_then(|node| node.attribute("val"))
                    == Some("bar"),
                grouping: read_grouping(node),
            },
            node.name == "c:bar3DChart",
        ),
        "c:lineChart" | "c:line3DChart" => (
            PlotKind::Line {
                grouping: read_grouping(node),
            },
            node.name == "c:line3DChart",
        ),
        "c:areaChart" | "c:area3DChart" => (
            PlotKind::Area {
                grouping: read_grouping(node),
            },
            node.name == "c:area3DChart",
        ),
        "c:pieChart" | "c:pie3DChart" => (PlotKind::Pie, node.name == "c:pie3DChart"),
        "c:doughnutChart" => (PlotKind::Doughnut, false),
        "c:ofPieChart" => {
            let of_pie = match node
                .child("c:ofPieType")
                .and_then(|node| node.attribute("val"))
            {
                Some("bar") => OfPieKind::Bar,
                _ => OfPieKind::Pie,
            };
            (PlotKind::OfPie(of_pie), false)
        }
        "c:scatterChart" => (PlotKind::Scatter, false),
        "c:bubbleChart" => (PlotKind::Bubble, false),
        "c:radarChart" => (PlotKind::Radar, false),
        "c:stockChart" => (PlotKind::Stock, false),
        "c:surfaceChart" | "c:surface3DChart" => {
            (PlotKind::Surface, node.name == "c:surface3DChart")
        }
        _ => return None,
    };
    if three_d {
        notes.three_d = true;
    }
    let pie_like = matches!(
        kind,
        PlotKind::Pie | PlotKind::Doughnut | PlotKind::OfPie(_)
    );
    let vary_colors = node.child("c:varyColors").map_or(pie_like, flag);
    match kind {
        PlotKind::Stock => notes.feature(vocabulary().render.chart_features.stock.clone()),
        PlotKind::Surface => notes.feature(vocabulary().render.chart_features.surface.clone()),
        _ => {}
    }
    let plot_labels = node.child("c:dLbls").map(|node| read_dlbls(node, context));
    let plot_marker = read_marker(node.child("c:marker"), context, notes);
    let max_axes = vocabulary().render.chart_draw_axes_max;
    let mut axis_ids = Vec::new();
    for id in node.children_named("c:axId") {
        if axis_ids.len() >= max_axes {
            notes.feature(super::feature_max(
                &vocabulary().render.chart_features.axes,
                max_axes,
            ));
            break;
        }
        if let Some(id) = val_u32(id) {
            axis_ids.push(id);
        }
    }
    let series_nodes: Vec<&Node> = node.children_named("c:ser").collect();
    if series_nodes.len() > max_series {
        notes.feature(super::feature_max(
            &vocabulary().render.chart_features.series,
            max_series,
        ));
    }
    let series = series_nodes
        .into_iter()
        .take(max_series)
        .map(|node| {
            let mut series = read_series(node, context, notes, state, max_points);
            if series.marker.is_none() {
                series.marker.clone_from(&plot_marker);
            }
            series.labels = merge_labels(plot_labels.as_ref(), series.labels);
            series
        })
        .collect();
    let grouping = match kind {
        PlotKind::Bar { grouping, .. }
        | PlotKind::Line { grouping }
        | PlotKind::Area { grouping } => grouping,
        _ => Grouping::Clustered,
    };
    let default_overlap = if matches!(grouping, Grouping::Stacked | Grouping::PercentStacked) {
        100.0
    } else {
        0.0
    };
    let gap_width = node.child("c:gapWidth").and_then(val_f64).unwrap_or(150.0);
    let overlap = node
        .child("c:overlap")
        .and_then(val_f64)
        .unwrap_or(default_overlap);
    let scatter_style = node
        .child("c:scatterStyle")
        .and_then(|node| node.attribute("val"))
        .unwrap_or("marker")
        .to_string();
    let radar_style = node
        .child("c:radarStyle")
        .and_then(|node| node.attribute("val"))
        .unwrap_or("standard")
        .to_string();
    let hole_size = node.child("c:holeSize").and_then(val_f64).unwrap_or(50.0);
    let first_slice_ang = node
        .child("c:firstSliceAng")
        .and_then(val_f64)
        .unwrap_or(0.0);
    Some(Plot {
        kind,
        axis_ids,
        series,
        gap_width,
        overlap,
        scatter_style,
        radar_style,
        hole_size,
        first_slice_ang,
        vary_colors,
    })
}

/// Read a plot's grouping, treating `standard` as clustered.
fn read_grouping(node: &Node) -> Grouping {
    match node
        .child("c:grouping")
        .and_then(|node| node.attribute("val"))
    {
        Some("stacked") => Grouping::Stacked,
        Some("percentStacked") => Grouping::PercentStacked,
        _ => Grouping::Clustered,
    }
}

/// Read the legend position, overlay flag and text style.
fn read_legend(node: &Node, context: &paint::Context<'_>) -> Legend {
    let pos = match node
        .child("c:legendPos")
        .and_then(|node| node.attribute("val"))
    {
        Some("l") => LegendPos::Left,
        Some("t") => LegendPos::Top,
        Some("b") => LegendPos::Bottom,
        Some("tr") => LegendPos::TopRight,
        _ => LegendPos::Right,
    };
    let overlay = node.child("c:overlay").is_some_and(flag);
    let style = read_tx_pr(node.child("c:txPr"), context);
    Legend {
        pos,
        overlay,
        style,
    }
}

/// Read one series.
fn read_series(
    node: &Node,
    context: &paint::Context<'_>,
    notes: &mut Notes,
    state: &mut DataState,
    max_points: usize,
) -> Series {
    let mut uncached = false;
    let values = read_numeric(node.child("c:val"), notes, state, max_points, &mut uncached);
    let x_values = read_numeric(
        node.child("c:xVal"),
        notes,
        state,
        max_points,
        &mut uncached,
    );
    let y_values = read_numeric(
        node.child("c:yVal"),
        notes,
        state,
        max_points,
        &mut uncached,
    );
    let bubble_sizes = read_numeric(
        node.child("c:bubbleSize"),
        notes,
        state,
        max_points,
        &mut uncached,
    );
    if uncached {
        state.any_uncached_series = true;
    }
    let categories = read_categories(node.child("c:cat"), notes, max_points);
    let sp_pr = node.child("c:spPr");
    let fill = sp_pr_fill(sp_pr, context, notes);
    let stroke = sp_pr_stroke(sp_pr, context, notes);
    let marker = read_marker(node.child("c:marker"), context, notes);
    let labels = read_labels(node, context);
    let mut points = BTreeMap::new();
    for point in node.children_named("c:dPt") {
        let index = point.child("c:idx").and_then(val_usize).unwrap_or_default();
        let sp_pr = point.child("c:spPr");
        let fill = sp_pr_fill(sp_pr, context, notes);
        let stroke = sp_pr_stroke(sp_pr, context, notes);
        let explosion = point.child("c:explosion").and_then(val_f64);
        points.insert(
            index,
            PointStyle {
                fill,
                stroke,
                explosion,
            },
        );
    }
    if node.child("c:trendline").is_some() {
        notes.feature(vocabulary().render.chart_features.trendline.clone());
    }
    if node.child("c:errBars").is_some() {
        notes.feature(vocabulary().render.chart_features.error_bars.clone());
    }
    let smooth = node.child("c:smooth").is_some_and(flag);
    if smooth {
        notes.feature(vocabulary().render.chart_features.smooth.clone());
    }
    Series {
        name: read_series_name(node),
        categories,
        values,
        x_values,
        y_values,
        bubble_sizes,
        fill,
        stroke,
        marker,
        labels,
        points,
        smooth,
        explosion: node.child("c:explosion").and_then(val_f64),
    }
}

/// Read a numeric value container: its reference, cache or literal points.
fn read_numeric(
    container: Option<&Node>,
    notes: &mut Notes,
    state: &mut DataState,
    max_points: usize,
    uncached: &mut bool,
) -> Vec<Option<f64>> {
    let Some(node) = container else {
        return Vec::new();
    };
    let Some((saw_ref, cache)) = value_cache(node) else {
        return Vec::new();
    };
    let Some(cache) = cache else {
        state.any_ref |= saw_ref;
        *uncached = true;
        return Vec::new();
    };
    let (saw_points, points) = if cache.name == "c:strCache" {
        let cached = read_points(cache, notes, max_points, string_point);
        let saw = !cached.is_empty();
        (
            saw,
            cached
                .into_iter()
                .map(|point| point.and_then(|text| text.trim().parse::<f64>().ok()))
                .collect(),
        )
    } else {
        let points = read_points(cache, notes, max_points, numeric_point);
        let saw = !points.is_empty();
        (saw, points)
    };
    state.any_ref |= saw_ref;
    state.any_points |= saw_points;
    if saw_ref && !saw_points {
        *uncached = true;
    }
    points
}

/// Read a cached element's points, keyed by their `idx` attribute.
fn read_points<T>(
    node: &Node,
    notes: &mut Notes,
    max_points: usize,
    parse: impl Fn(&Node) -> Option<T>,
) -> Vec<Option<T>> {
    let mut points: Vec<Option<T>> = Vec::new();
    for (seen, point) in node.children_named("c:pt").enumerate() {
        if seen >= max_points {
            notes.feature(super::feature_max(
                &vocabulary().render.chart_features.points,
                max_points,
            ));
            break;
        }
        let Some(index) = point.attribute("idx").and_then(parse_usize) else {
            continue;
        };
        if index >= max_points {
            notes.feature(super::feature_max(
                &vocabulary().render.chart_features.points,
                max_points,
            ));
            continue;
        }
        let value = parse(point);
        if points.len() <= index {
            points.resize_with(index + 1, || None);
        }
        points[index] = value;
    }
    points
}

/// A numeric point's finite value.
fn numeric_point(point: &Node) -> Option<f64> {
    point
        .child("c:v")
        .map(|value| value.text.trim())
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

/// A string point's trimmed value.
fn string_point(point: &Node) -> Option<String> {
    point
        .child("c:v")
        .map(|value| value.text.trim().to_string())
}

/// Read a category container's labels: string or numeric caches, literals or multi-level caches.
fn read_categories(
    container: Option<&Node>,
    notes: &mut Notes,
    max_points: usize,
) -> Vec<Option<String>> {
    let Some(node) = container else {
        return Vec::new();
    };
    if let Some(cache) = node.child("c:strCache").or_else(|| node.child("c:strLit")) {
        return read_points(cache, notes, max_points, string_point);
    }
    if let Some(multi) = node.child("c:multiLvlStrCache").or_else(|| {
        node.child("c:multiLvlStrRef")
            .and_then(|reference| reference.child("c:multiLvlStrCache"))
    }) {
        if let Some(level) = multi.child("c:lvl") {
            return read_points(level, notes, max_points, string_point);
        }
        return Vec::new();
    }
    if let Some(reference) = node.child("c:strRef").or_else(|| node.child("c:strLit")) {
        if let Some(cache) = reference
            .child("c:strCache")
            .or_else(|| reference.child("c:strLit"))
        {
            return read_points(cache, notes, max_points, string_point);
        }
        if let Some(cache) = reference
            .child("c:multiLvlStrCache")
            .and_then(|multi| multi.child("c:lvl"))
        {
            return read_points(cache, notes, max_points, string_point);
        }
    }
    if let Some(cache) = node.child("c:numCache").or_else(|| node.child("c:numLit")) {
        return read_points(cache, notes, max_points, numeric_point)
            .into_iter()
            .map(|point| point.map(super::format_number))
            .collect();
    }
    if let Some(reference) = node.child("c:numRef")
        && let Some(cache) = reference
            .child("c:numCache")
            .or_else(|| reference.child("c:numLit"))
    {
        return read_points(cache, notes, max_points, numeric_point)
            .into_iter()
            .map(|point| point.map(super::format_number))
            .collect();
    }
    Vec::new()
}

/// Read a series' name from its `c:tx`.
fn read_series_name(node: &Node) -> Option<String> {
    let tx = node.child("c:tx")?;
    if let Some(value) = tx.child("c:v") {
        let text = value.text.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(reference) = tx.child("c:strRef").or_else(|| tx.child("c:strLit"))
        && let Some(text) = first_str_point(reference)
    {
        return Some(text.to_string());
    }
    if tx.child("c:rich").is_some() {
        let text = text_from_tx(node)?;
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

/// The first non-empty string a `c:strRef` or `c:strLit` states, from its cache or directly.
fn first_str_point(reference: &Node) -> Option<&str> {
    let cache = if reference.name == "c:strLit" {
        reference
    } else {
        reference
            .child("c:strCache")
            .or_else(|| reference.child("c:strLit"))?
    };
    let point = cache.children_named("c:pt").next()?;
    let value = point.child("c:v")?;
    let text = value.text.trim();
    (!text.is_empty()).then_some(text)
}

/// Read a title's text: its rich runs or its string cache's first point.
fn read_title(node: &Node) -> Option<String> {
    let title = node.child("c:title")?;
    text_from_tx(title)
}

/// The text a `c:tx` child states: rich text, a string cache's first point, or a literal.
fn text_from_tx(node: &Node) -> Option<String> {
    let tx = node.child("c:tx")?;
    if let Some(rich) = tx.child("c:rich") {
        let text = rich_text(rich);
        let text = text.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(reference) = tx.child("c:strRef").or_else(|| tx.child("c:strLit"))
        && let Some(text) = first_str_point(reference)
    {
        return Some(text.to_string());
    }
    if let Some(value) = tx.child("c:v") {
        let text = value.text.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    None
}

/// Flatten rich text: each paragraph's `a:t` runs, paragraphs separated by a space.
fn rich_text(node: &Node) -> String {
    let paragraphs: Vec<&Node> = node.children_named("a:p").collect();
    if paragraphs.is_empty() {
        let mut text = String::new();
        collect_t(node, &mut text);
        return text;
    }
    let mut parts = Vec::new();
    for paragraph in paragraphs {
        let mut text = String::new();
        collect_t(paragraph, &mut text);
        let text = text.trim();
        if !text.is_empty() {
            parts.push(text.to_string());
        }
    }
    parts.join(" ")
}

/// Collect every `a:t` descendant's text.
fn collect_t(node: &Node, out: &mut String) {
    for child in &node.children {
        if child.name == "a:t" {
            out.push_str(&child.text);
        } else {
            collect_t(child, out);
        }
    }
}

/// Read a marker element.
fn read_marker(
    node: Option<&Node>,
    context: &paint::Context<'_>,
    notes: &mut Notes,
) -> Option<Marker> {
    let node = node?;
    let symbol = match node
        .child("c:symbol")
        .and_then(|symbol| symbol.attribute("val"))
    {
        Some("none") => MarkerSymbol::None,
        Some("square") => MarkerSymbol::Square,
        Some("diamond") => MarkerSymbol::Diamond,
        Some("triangle") => MarkerSymbol::Triangle,
        Some("x") => MarkerSymbol::X,
        Some("star") => MarkerSymbol::Star,
        Some("dot") => MarkerSymbol::Dot,
        Some("plus") => MarkerSymbol::Plus,
        Some("dash") => MarkerSymbol::Dash,
        _ => MarkerSymbol::Circle,
    };
    let size = node
        .child("c:size")
        .and_then(val_f64)
        .unwrap_or(5.0)
        .clamp(1.0, 72.0);
    let sp_pr = node.child("c:spPr");
    let fill = sp_pr_fill(sp_pr, context, notes);
    let stroke = sp_pr_stroke(sp_pr, context, notes);
    Some(Marker {
        symbol,
        size,
        fill,
        stroke,
    })
}

/// Read a series' data-label blocks, including any direct `c:dLbl` children.
fn read_labels(node: &Node, context: &paint::Context<'_>) -> Option<LabelSpec> {
    let d_lbls = node.child("c:dLbls");
    let direct: Vec<&Node> = node.children_named("c:dLbl").collect();
    if d_lbls.is_none() && direct.is_empty() {
        return None;
    }
    let mut spec = d_lbls
        .map(|node| read_dlbls(node, context))
        .unwrap_or_default();
    for label in direct {
        let (index, point) = read_point_label(label, context);
        spec.per_point.insert(index, point);
    }
    spec.present = spec.flags.present
        || spec.flags.position != LabelPos::Auto
        || spec.flags.style.is_some()
        || !spec.per_point.is_empty();
    spec.present.then_some(spec)
}

/// Merge a plot's default labels with a series' own labels.
fn merge_labels(plot: Option<&LabelSpec>, series: Option<LabelSpec>) -> Option<LabelSpec> {
    let (plot, series) = match (plot, series) {
        (None, None) => return None,
        (Some(plot), None) => {
            return Some(LabelSpec {
                flags: plot.flags.clone(),
                per_point: plot.per_point.clone(),
                present: plot.present,
            });
        }
        (None, Some(series)) => return Some(series),
        (Some(plot), Some(series)) => (plot, series),
    };
    let format = plot.flags.format || series.flags.format;
    let flags = if series.flags.present {
        let mut flags = series.flags;
        if flags.position == LabelPos::Auto {
            flags.position = plot.flags.position;
        }
        if flags.style.is_none() {
            flags.style.clone_from(&plot.flags.style);
        }
        flags.format = format;
        flags
    } else {
        let mut flags = plot.flags.clone();
        if series.flags.position != LabelPos::Auto {
            flags.position = series.flags.position;
        }
        if series.flags.style.is_some() {
            flags.style.clone_from(&series.flags.style);
        }
        flags.format = format;
        flags
    };
    let mut per_point = plot.per_point.clone();
    for (index, point) in series.per_point {
        per_point.insert(index, point);
    }
    let present = series.present || plot.present || !per_point.is_empty();
    Some(LabelSpec {
        flags,
        per_point,
        present,
    })
}

/// Read a `c:dLbls` block.
fn read_dlbls(node: &Node, context: &paint::Context<'_>) -> LabelSpec {
    let flags = read_label_flags(node, context);
    let mut per_point = BTreeMap::new();
    for label in node.children_named("c:dLbl") {
        let (index, point) = read_point_label(label, context);
        per_point.insert(index, point);
    }
    let present = flags.present || !per_point.is_empty();
    LabelSpec {
        flags,
        per_point,
        present,
    }
}

/// Read one `c:dLbl` override.
fn read_point_label(node: &Node, context: &paint::Context<'_>) -> (usize, PointLabel) {
    let index = node.child("c:idx").and_then(val_usize).unwrap_or_default();
    let delete = node.child("c:delete").is_some_and(flag);
    let flags = read_label_flags(node, context);
    let stated = flags.present || flags.position != LabelPos::Auto || flags.style.is_some();
    let flags = stated.then_some(flags);
    let custom_text = text_from_tx(node).filter(|text| !text.is_empty());
    (
        index,
        PointLabel {
            delete,
            flags,
            custom_text,
        },
    )
}

/// Read the label flags a `c:dLbls` or `c:dLbl` states.
fn read_label_flags(node: &Node, context: &paint::Context<'_>) -> LabelFlags {
    let format = node
        .child("c:numFmt")
        .and_then(|format| format.attribute("formatCode"))
        .map(str::trim)
        .is_some_and(|format| !format.is_empty() && !format.eq_ignore_ascii_case("general"));
    let show_val = node.child("c:showVal");
    let show_cat = node.child("c:showCatName");
    let show_ser = node.child("c:showSerName");
    let show_percent = node.child("c:showPercent");
    let show_legend_key = node.child("c:showLegendKey");
    let present = show_val.is_some()
        || show_cat.is_some()
        || show_ser.is_some()
        || show_percent.is_some()
        || show_legend_key.is_some();
    let separator = node.child("c:separator").map_or_else(
        || ", ".to_string(),
        |separator| {
            let text = separator.text.trim();
            if !text.is_empty() {
                return text.to_string();
            }
            separator.attribute("val").unwrap_or(", ").to_string()
        },
    );
    let position = match node
        .child("c:dLblPos")
        .and_then(|position| position.attribute("val"))
    {
        Some("ctr") => LabelPos::Center,
        Some("inEnd") => LabelPos::InsideEnd,
        Some("inBase") => LabelPos::InsideBase,
        Some("outEnd") => LabelPos::OutsideEnd,
        Some("t") => LabelPos::Above,
        Some("b") => LabelPos::Below,
        Some("l") => LabelPos::Left,
        Some("r") => LabelPos::Right,
        Some("bestFit") => LabelPos::BestFit,
        _ => LabelPos::Auto,
    };
    let style = read_tx_pr(node.child("c:txPr"), context);
    LabelFlags {
        show_val: show_val.is_some_and(flag),
        show_cat: show_cat.is_some_and(flag),
        show_ser: show_ser.is_some_and(flag),
        show_percent: show_percent.is_some_and(flag),
        show_legend_key: show_legend_key.is_some_and(flag),
        separator,
        present,
        position,
        style,
        format,
    }
}

/// Read a `c:txPr` text style: its size in points, bold flag and solid-fill colour.
fn read_tx_pr(node: Option<&Node>, context: &paint::Context<'_>) -> Option<LabelStyle> {
    let tx_pr = node?;
    let properties = tx_pr
        .child("a:p")
        .and_then(|paragraph| paragraph.child("a:pPr"))
        .and_then(|properties| properties.child("a:defRPr"))
        .or_else(|| tx_pr.find("a:rPr"))?;
    let style = style_of_properties(properties, context);
    style.stated().then_some(style)
}

/// The style a title states: its first rich run's properties, else its `c:txPr`.
fn read_title_style(title: &Node, context: &paint::Context<'_>) -> Option<LabelStyle> {
    if let Some(properties) = title
        .child("c:tx")
        .and_then(|tx| tx.child("c:rich"))
        .and_then(|rich| {
            rich.child("a:p").and_then(|paragraph| {
                paragraph
                    .child("a:r")
                    .and_then(|run| run.child("a:rPr"))
                    .or_else(|| {
                        paragraph
                            .child("a:pPr")
                            .and_then(|properties| properties.child("a:defRPr"))
                    })
            })
        })
    {
        let style = style_of_properties(properties, context);
        if style.stated() {
            return Some(style);
        }
    }
    read_tx_pr(title.child("c:txPr"), context)
}

/// The size, weight and colour a run-properties element states.
fn style_of_properties(properties: &Node, context: &paint::Context<'_>) -> LabelStyle {
    let size = properties
        .attribute("sz")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value / 100.0);
    let bold = properties.attribute("b").map(truthy);
    let colour = properties
        .child("a:solidFill")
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
        .and_then(|colour| {
            crate::render::colour::read(colour, context.theme.colours.scheme(), context.map, None)
        })
        .map(|ink| ink.colour);
    LabelStyle { size, bold, colour }
}

impl LabelStyle {
    /// Whether it states any of its properties.
    fn stated(&self) -> bool {
        self.size.is_some() || self.bold.is_some() || self.colour.is_some()
    }
}

/// Read one axis element.
fn read_axis(node: &Node, context: &paint::Context<'_>, notes: &mut Notes) -> Axis {
    let kind = match node.name.as_str() {
        "c:valAx" => AxisKind::Value,
        "c:dateAx" => AxisKind::Date,
        "c:serAx" => AxisKind::Series,
        _ => AxisKind::Category,
    };
    let pos = match node.child("c:axPos").and_then(|pos| pos.attribute("val")) {
        Some("b") => Some(AxisPos::Bottom),
        Some("t") => Some(AxisPos::Top),
        Some("l") => Some(AxisPos::Left),
        Some("r") => Some(AxisPos::Right),
        _ => None,
    };
    let scaling = node.child("c:scaling");
    let min = scaling
        .and_then(|scaling| scaling.child("c:min"))
        .and_then(val_f64);
    let max = scaling
        .and_then(|scaling| scaling.child("c:max"))
        .and_then(val_f64);
    let log_base = scaling
        .and_then(|scaling| scaling.child("c:logBase"))
        .and_then(val_f64);
    let reversed = scaling
        .and_then(|scaling| scaling.child("c:orientation"))
        .and_then(|orientation| orientation.attribute("val"))
        == Some("maxMin");
    let hidden = node.child("c:delete").is_some_and(flag);
    let tick_labels = match node
        .child("c:tickLblPos")
        .and_then(|pos| pos.attribute("val"))
    {
        Some("none") => TickLabels::None,
        Some("high") => TickLabels::High,
        Some("low") => TickLabels::Low,
        _ => TickLabels::NextTo,
    };
    Axis {
        id: node.child("c:axId").and_then(val_u32).unwrap_or_default(),
        kind,
        pos,
        title: read_title(node),
        title_style: node
            .child("c:title")
            .and_then(|title| read_title_style(title, context)),
        min,
        max,
        log_base,
        reversed,
        major_grid: element_stroke(
            node.child("c:majorGridlines"),
            context,
            Stroke::solid(Ink::opaque([0.82, 0.82, 0.82]), 0.5),
            notes,
        ),
        minor_grid: element_stroke(
            node.child("c:minorGridlines"),
            context,
            Stroke::solid(Ink::opaque([0.82, 0.82, 0.82]), 0.5),
            notes,
        ),
        hidden,
        tick_labels,
        major_unit: node.child("c:majorUnit").and_then(val_f64),
        line: element_stroke(
            Some(node),
            context,
            Stroke::solid(Ink::opaque([0.35, 0.35, 0.35]), 0.75),
            notes,
        ),
    }
}

/// Read an element's own line, defaulting to `default` when it states none.
fn element_stroke(
    node: Option<&Node>,
    context: &paint::Context<'_>,
    default: Stroke,
    notes: &mut Notes,
) -> Option<Stroke> {
    let node = node?;
    if let Some(sp_pr) = node.child("c:spPr") {
        if sp_pr.child("a:noFill").is_some() {
            return None;
        }
        if let Some(line) = sp_pr.child("a:ln") {
            if line.child("a:noFill").is_some() {
                return None;
            }
            let mut issues = Vec::new();
            let stroke = paint::stroke_element(line, context, &mut issues);
            note_outline_issues(&issues, notes);
            if let Some(stroke) = stroke {
                return Some(stroke);
            }
        }
    }
    Some(default)
}

/// Read the fill a `c:spPr` states, noting a fill the drawer cannot draw.
fn sp_pr_fill(
    sp_pr: Option<&Node>,
    context: &paint::Context<'_>,
    notes: &mut Notes,
) -> Option<Fill> {
    let sp_pr = sp_pr?;
    let fill = shape::fill_child(sp_pr)?;
    let mut issues = Vec::new();
    let mut read = paint::fill_element(fill, context, &mut issues);
    if read.picture.is_some() {
        notes.feature(vocabulary().render.chart_features.fill.clone());
        if matches!(read.fill, Fill::None) {
            read.fill = Fill::Solid(Ink::opaque([1.0, 1.0, 1.0]));
        }
    } else if fill.name == "a:pattFill" {
        notes.feature(vocabulary().render.chart_features.pattern_fill.clone());
        read.fill = Fill::Solid(paint::pattern_colour(fill, context));
    } else if issues.contains(&Issue::Fill) {
        notes.feature(vocabulary().render.chart_features.fill.clone());
    }
    Some(read.fill)
}

/// Read the line a `c:spPr` states, noting a line the drawer cannot draw.
fn sp_pr_stroke(
    sp_pr: Option<&Node>,
    context: &paint::Context<'_>,
    notes: &mut Notes,
) -> Option<Stroke> {
    let line = sp_pr?.child("a:ln")?;
    let mut issues = Vec::new();
    let stroke = paint::stroke_element(line, context, &mut issues);
    note_outline_issues(&issues, notes);
    stroke
}

/// Note a chart line the drawer could not draw as stated.
fn note_outline_issues(issues: &[Issue], notes: &mut Notes) {
    if issues.contains(&Issue::Outline) {
        notes.feature(vocabulary().render.chart_features.outline.clone());
    }
}

/// Whether a boolean attribute element states true: OOXML's `CT_Boolean` defaults to true when
/// `val` is absent.
fn flag(node: &Node) -> bool {
    node.attribute("val").is_none_or(truthy)
}

/// A `val` attribute parsed as a finite number.
fn val_f64(node: &Node) -> Option<f64> {
    node.attribute("val")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

/// A `val` attribute parsed as a `u32`.
fn val_u32(node: &Node) -> Option<u32> {
    node.attribute("val")
        .and_then(|value| value.trim().parse::<u32>().ok())
}

/// A `val` attribute parsed as a `usize`.
fn val_usize(node: &Node) -> Option<usize> {
    node.attribute("val").and_then(parse_usize)
}

/// A trimmed string parsed as a `usize`.
fn parse_usize(value: &str) -> Option<usize> {
    value.trim().parse::<usize>().ok()
}
