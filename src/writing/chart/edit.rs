//! Reading an existing chart part's content and changing what a chart change names.

use super::build::{self, Names};
use super::tree::{self, Edit, Element};
use super::{Grouping, Kind, NumSource, SeriesData, StrSource, TextSource, validate_series_data};
use crate::names::uri_in_namespace;
use crate::operation::Failure;
use crate::vocabulary::vocabulary;
use crate::writing::{Dialect, xml};

/// What a change does to the chart's title.
#[derive(Clone, Debug, Default)]
pub(crate) enum TitleChange {
    #[default]
    Unchanged,
    Set(String),
    Remove,
}

/// The changes one chart edit applies.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChartChange {
    pub kind: Option<Kind>,
    pub grouping: Option<Grouping>,
    pub title: TitleChange,
    pub legend: Option<bool>,
    pub series: Option<Vec<SeriesData>>,
}

/// A chart part's content as an edit reads it.
#[derive(Clone, Debug)]
pub(crate) struct ParsedChart {
    /// The classic kind the plot states, or `None` for a kind outside the classic set.
    pub kind: Option<Kind>,
    /// The plot element's own local name, which a refusal names an unsupported kind by.
    pub kind_word: String,
    /// The grouping the plot states, when it states one.
    pub grouping: Option<Grouping>,
    pub series: Vec<SeriesData>,
    /// How many plot elements the plot area carries: more than one is a combo chart.
    pub plots: usize,
}

/// The result of applying one change.
#[derive(Debug)]
pub(crate) struct ChartEdited {
    pub xml: String,
    pub losses: Vec<String>,
    pub changed: bool,
}

/// The chart prefix and drawing prefix and namespace URI a part's root declares.
fn names_for(root: &Element<'_>, xml_text: &str) -> Names {
    let chart: String = root
        .name
        .split_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    let root_layer = xml::namespace_layer(&xml_text[root.start..root.open_end]);
    let found = root_layer
        .iter()
        .rev()
        .find(|(prefix, uri)| !prefix.is_empty() && uri_in_namespace(uri, "a"))
        .map(|(prefix, uri)| (prefix.clone(), uri.clone()));
    let (drawing, drawing_uri) = found.unwrap_or_else(|| {
        let mut candidate = "a".to_string();
        let mut number = 1u64;
        while root_layer.iter().any(|(bound, _)| *bound == candidate) {
            candidate = format!("a{number}");
            number = number.saturating_add(1);
        }
        let uri = Dialect::of_uri(root.namespace_uri()).uri("a").to_string();
        (candidate, uri)
    });
    Names {
        chart,
        drawing,
        drawing_uri,
    }
}

/// Dense points from a cache's `c:pt` children, each's value read by `value`.
fn dense_points<T: Clone>(
    node: &Element<'_>,
    xml_text: &str,
    value: impl Fn(&Element<'_>) -> Option<T>,
) -> Vec<Option<T>> {
    let mut points: Vec<Option<T>> = Vec::new();
    for point in node.children_named("pt") {
        let Some(index) = point
            .attr(xml_text, "idx")
            .and_then(|value| value.parse::<usize>().ok())
        else {
            continue;
        };
        if index >= vocabulary().limits.chart_points_max {
            continue;
        }
        if points.len() <= index {
            points.resize(index.saturating_add(1), None);
        }
        points[index] = value(point);
    }
    points
}

/// Decode one `ST_Xstring` the way the reading prints it: trimmed, `_xHHHH_` escapes undone.
fn decoded_text(text: &str) -> String {
    crate::support::printed_x_string(text.trim())
}

/// Dense points from a `c:strCache`/`c:strLit` element's `c:pt` children.
fn text_points(node: &Element<'_>, xml_text: &str) -> Vec<Option<String>> {
    dense_points(node, xml_text, |point| {
        point
            .child("v")
            .map(|value| decoded_text(&value.text(xml_text)))
    })
}

/// Dense points from a `c:numCache`/`c:numLit` element's `c:pt` children.
fn number_points(node: &Element<'_>, xml_text: &str) -> Vec<Option<f64>> {
    dense_points(node, xml_text, |point| {
        point
            .child("v")
            .map(|value| value.text(xml_text))
            .and_then(|text| text.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
    })
}

/// The text points a numeric-or-string cache holds, as labels.
fn label_points(node: &Element<'_>, xml_text: &str) -> Vec<Option<String>> {
    let mut points = text_points(node, xml_text);
    if points.is_empty() {
        let numbered = number_points(node, xml_text);
        points = numbered
            .into_iter()
            .map(|value| value.map(crate::number::js_number))
            .collect();
    }
    points
}

/// One `c:strRef`/`c:numRef`/literal element's reference formula and points.
fn parse_named_str(node: &Element<'_>, xml_text: &str) -> Option<StrSource> {
    for child in &node.children {
        if !child.in_chart_namespace() {
            continue;
        }
        match child.local() {
            "strRef" | "numRef" => {
                let formula = child.child("f").map(|f| f.text(xml_text));
                let cache = child
                    .child("strCache")
                    .or_else(|| child.child("numCache"))
                    .map(|cache| label_points(cache, xml_text))
                    .unwrap_or_default();
                if let Some(formula) = formula {
                    return Some(StrSource::Ref { formula, cache });
                }
                return Some(StrSource::Literal(cache));
            }
            "strLit" | "numLit" => {
                return Some(StrSource::Literal(label_points(child, xml_text)));
            }
            _ => {}
        }
    }
    None
}

/// One numeric reference or literal element.
fn parse_named_num(node: &Element<'_>, xml_text: &str) -> Option<NumSource> {
    for child in &node.children {
        if !child.in_chart_namespace() {
            continue;
        }
        match child.local() {
            "numRef" | "strRef" => {
                let formula = child.child("f").map(|f| f.text(xml_text));
                let cache = child
                    .child("numCache")
                    .map(|cache| number_points(cache, xml_text))
                    .unwrap_or_default();
                if let Some(formula) = formula {
                    return Some(NumSource::Ref { formula, cache });
                }
                return Some(NumSource::Literal(cache));
            }
            "numLit" => {
                return Some(NumSource::Literal(number_points(child, xml_text)));
            }
            _ => {}
        }
    }
    None
}

/// A series' name source.
fn parse_name(node: &Element<'_>, xml_text: &str) -> Option<TextSource> {
    if let Some(value) = node.child("v") {
        let text = decoded_text(&value.text(xml_text));
        return (!text.is_empty()).then_some(TextSource::Literal(text));
    }
    for child in &node.children {
        if !child.in_chart_namespace() {
            continue;
        }
        match child.local() {
            "strRef" => {
                let formula = child.child("f").map(|f| f.text(xml_text));
                let cache = child
                    .child("strCache")
                    .map(|cache| text_points(cache, xml_text))
                    .and_then(|points| points.into_iter().next().flatten());
                if let Some(formula) = formula {
                    return Some(TextSource::Ref { formula, cache });
                }
            }
            "strLit" => {
                if let Some(text) = text_points(child, xml_text).into_iter().next().flatten() {
                    return Some(TextSource::Literal(text));
                }
            }
            _ => {}
        }
    }
    None
}

/// One series from its `c:ser` element.
fn parse_series(node: &Element<'_>, xml_text: &str) -> SeriesData {
    SeriesData {
        name: node.child("tx").and_then(|tx| parse_name(tx, xml_text)),
        categories: node
            .child("cat")
            .and_then(|cat| parse_named_str(cat, xml_text)),
        values: node
            .child("val")
            .or_else(|| node.child("yVal"))
            .and_then(|val| parse_named_num(val, xml_text)),
        x: node
            .child("xVal")
            .and_then(|x| parse_named_num(x, xml_text)),
        sizes: node
            .child("bubbleSize")
            .and_then(|sizes| parse_named_num(sizes, xml_text)),
    }
}

fn is_plot_local(local: &str) -> bool {
    matches!(
        local,
        "barChart"
            | "bar3DChart"
            | "lineChart"
            | "line3DChart"
            | "areaChart"
            | "area3DChart"
            | "pieChart"
            | "pie3DChart"
            | "doughnutChart"
            | "ofPieChart"
            | "scatterChart"
            | "bubbleChart"
            | "radarChart"
            | "stockChart"
            | "surfaceChart"
            | "surface3DChart"
    )
}

/// The chart's plot element, if any.
fn plot_of<'a, 'b>(root: &'b Element<'a>) -> Option<(&'b Element<'a>, &'b Element<'a>)> {
    let chart = root.child("chart")?;
    let plot_area = chart.child("plotArea")?;
    let plot = plot_area
        .children
        .iter()
        .find(|child| child.in_chart_namespace() && is_plot_local(child.local()))?;
    Some((plot_area, plot))
}

fn root_is_chartex(root: &Element<'_>) -> bool {
    root.namespace_uri()
        .is_some_and(|uri| uri_in_namespace(uri, "cx"))
}

/// The classic kind one plot element states, and the word a refusal names it by.
fn plot_kind(plot: &Element<'_>, xml_text: &str) -> (Option<Kind>, String) {
    let word = |kind: Kind| kind.as_str().to_string();
    match plot.local() {
        "barChart" => {
            let kind = if plot
                .child("barDir")
                .and_then(|child| child.attr(xml_text, "val"))
                .as_deref()
                == Some("bar")
            {
                Kind::Bar
            } else {
                Kind::Column
            };
            (Some(kind), word(kind))
        }
        "lineChart" => (Some(Kind::Line), word(Kind::Line)),
        "areaChart" => (Some(Kind::Area), word(Kind::Area)),
        "pieChart" => (Some(Kind::Pie), word(Kind::Pie)),
        "doughnutChart" => (Some(Kind::Doughnut), word(Kind::Doughnut)),
        "scatterChart" => (Some(Kind::Scatter), word(Kind::Scatter)),
        "bubbleChart" => (Some(Kind::Bubble), word(Kind::Bubble)),
        "radarChart" => (Some(Kind::Radar), word(Kind::Radar)),
        "bar3DChart" => {
            let word = if plot
                .child("barDir")
                .and_then(|child| child.attr(xml_text, "val"))
                .as_deref()
                == Some("bar")
            {
                "3-D bar"
            } else {
                "3-D column"
            };
            (None, word.to_string())
        }
        "line3DChart" => (None, "3-D line".to_string()),
        "area3DChart" => (None, "3-D area".to_string()),
        "pie3DChart" => (None, "3-D pie".to_string()),
        "ofPieChart" => {
            let word = if plot
                .child("ofPieType")
                .and_then(|child| child.attr(xml_text, "val"))
                .as_deref()
                == Some("bar")
            {
                "bar-of-pie"
            } else {
                "pie-of-pie"
            };
            (None, word.to_string())
        }
        "stockChart" => (None, "stock".to_string()),
        "surfaceChart" => (None, "surface".to_string()),
        "surface3DChart" => (None, "3-D surface".to_string()),
        _ => (None, "unknown".to_string()),
    }
}

/// Whether any point index in the part reaches or passes the vocabulary's point bound, which a
/// cache that large cannot be held for.
fn oversized_point(element: &Element<'_>, xml_text: &str) -> bool {
    let max = vocabulary().limits.chart_points_max;
    for child in &element.children {
        if child.in_chart_namespace()
            && child.local() == "pt"
            && child
                .attr(xml_text, "idx")
                .and_then(|value| value.parse::<usize>().ok())
                .is_some_and(|index| index >= max)
        {
            return true;
        }
        if oversized_point(child, xml_text) {
            return true;
        }
    }
    false
}

/// One chart part's parsed tree and content, so a change reads the part once.
pub(crate) struct ChartPart<'a> {
    root: Element<'a>,
    parsed: ParsedChart,
}

impl ChartPart<'_> {
    pub(crate) fn kind(&self) -> Option<Kind> {
        self.parsed.kind
    }

    pub(crate) fn kind_word(&self) -> &str {
        &self.parsed.kind_word
    }

    pub(crate) fn plots(&self) -> usize {
        self.parsed.plots
    }

    pub(crate) fn series(&self) -> &[SeriesData] {
        &self.parsed.series
    }

    /// Whether any series source is a reference the cache recompute needs sheet values for.
    pub(crate) fn has_references(&self) -> bool {
        self.parsed.series.iter().any(|series| {
            matches!(series.name, Some(TextSource::Ref { .. }))
                || matches!(series.categories, Some(StrSource::Ref { .. }))
                || matches!(series.values, Some(NumSource::Ref { .. }))
                || matches!(series.x, Some(NumSource::Ref { .. }))
                || matches!(series.sizes, Some(NumSource::Ref { .. }))
        })
    }
}

/// Read one chart part's tree and content in one parse.
pub(crate) fn parse_chart_part<'a>(
    xml_text: &'a str,
    part: &str,
) -> Result<ChartPart<'a>, Failure> {
    let root = tree::parse(xml_text, part)?;
    let parsed = parse_from_tree(&root, xml_text, part)?;
    Ok(ChartPart { root, parsed })
}

fn parse_from_tree(root: &Element<'_>, xml_text: &str, part: &str) -> Result<ParsedChart, Failure> {
    if oversized_point(root, xml_text) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_oversized",
            &[
                ("part", part),
                ("max", &vocabulary().limits.chart_points_max.to_string()),
            ],
        )));
    }
    if root_is_chartex(root) {
        return Ok(ParsedChart {
            kind: None,
            kind_word: "extended".to_string(),
            grouping: None,
            series: Vec::new(),
            plots: 0,
        });
    }
    root.child("chart").ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_unreadable", &[("part", part)]),
        )
    })?;
    if let Some((plot_area, plot)) = plot_of(root) {
        let (kind, kind_word) = plot_kind(plot, xml_text);
        let grouping = plot
            .child("grouping")
            .and_then(|grouping| grouping.attr(xml_text, "val"))
            .and_then(|value| Grouping::from_xml(&value));
        let series = plot
            .children_named("ser")
            .map(|series| parse_series(series, xml_text))
            .collect();
        let plots = plot_area
            .children
            .iter()
            .filter(|child| child.in_chart_namespace() && is_plot_local(child.local()))
            .count();
        Ok(ParsedChart {
            kind,
            kind_word,
            grouping,
            series,
            plots,
        })
    } else {
        Ok(ParsedChart {
            kind: None,
            kind_word: "unknown".to_string(),
            grouping: None,
            series: Vec::new(),
            plots: 0,
        })
    }
}

/// Convert a category source to a numeric source where one kind's categories stand in for
/// another's x values: numbers where every label is numeric, and ordinal positions where the
/// labels name categories rather than values.
#[expect(
    clippy::cast_precision_loss,
    reason = "a category position is far below 2^53"
)]
fn categories_to_num(source: &StrSource) -> NumSource {
    let parse = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    };
    let ordinal = |labels: &[Option<String>]| -> Option<Vec<Option<f64>>> {
        let any = labels.iter().any(Option::is_some);
        let numeric = labels.iter().flatten().all(|text| parse(text).is_some());
        (any && !numeric).then(|| {
            labels
                .iter()
                .enumerate()
                .map(|(index, label)| label.as_ref().map(|_| index.saturating_add(1) as f64))
                .collect()
        })
    };
    match source {
        StrSource::Ref { formula, cache } => {
            if let Some(points) = ordinal(cache) {
                return NumSource::Literal(points);
            }
            NumSource::Ref {
                formula: formula.clone(),
                cache: cache
                    .iter()
                    .map(|value| value.as_deref().and_then(parse))
                    .collect(),
            }
        }
        StrSource::Literal(values) => {
            if let Some(points) = ordinal(values) {
                return NumSource::Literal(points);
            }
            NumSource::Literal(
                values
                    .iter()
                    .map(|value| value.as_deref().and_then(parse))
                    .collect(),
            )
        }
    }
}

/// Convert a numeric source to a string source where a series' x values become categories.
fn num_to_categories(source: &NumSource) -> StrSource {
    let format = |value: f64| Some(crate::number::js_number(value));
    match source {
        NumSource::Ref { formula, cache } => StrSource::Ref {
            formula: formula.clone(),
            cache: cache.iter().map(|value| value.and_then(format)).collect(),
        },
        NumSource::Literal(values) => {
            StrSource::Literal(values.iter().map(|value| value.and_then(format)).collect())
        }
    }
}

/// Convert an existing series' roles for `new_kind`.
fn converted_series(series: &SeriesData, new_kind: Kind) -> SeriesData {
    let mut converted = SeriesData {
        name: series.name.clone(),
        ..SeriesData::default()
    };
    if new_kind.uses_x() {
        converted.x = series
            .x
            .clone()
            .or_else(|| series.categories.as_ref().map(categories_to_num));
        converted.values.clone_from(&series.values);
        converted.sizes = if new_kind.uses_sizes() {
            series.sizes.clone()
        } else {
            None
        };
    } else {
        converted.categories = series
            .categories
            .clone()
            .or_else(|| series.x.as_ref().map(num_to_categories));
        converted.values.clone_from(&series.values);
    }
    converted
}

fn is_axis(local: &str) -> bool {
    matches!(local, "catAx" | "valAx" | "dateAx" | "serAx")
}

fn axis_id(axis: &Element<'_>, xml_text: &str) -> Option<u64> {
    axis.child("axId")
        .and_then(|id| id.attr(xml_text, "val"))
        .and_then(|value| value.parse::<u64>().ok())
}

/// The axis ids an old plot's axes state, when they suit new kind's axis family.
fn old_axis_ids(kind: Kind, axes: &[&Element<'_>], xml_text: &str) -> Option<[u64; 2]> {
    let new_x = kind.uses_x();
    let old_has_category = axes
        .iter()
        .any(|axis| matches!(axis.local(), "catAx" | "dateAx" | "serAx"));
    if old_has_category == new_x || axes.len() != 2 {
        return None;
    }
    if new_x {
        let first = axis_id(axes[0], xml_text)?;
        let second = axis_id(axes[1], xml_text)?;
        Some([first, second])
    } else {
        let cat = axes
            .iter()
            .find(|axis| matches!(axis.local(), "catAx" | "dateAx" | "serAx"))?;
        let val = axes.iter().find(|axis| axis.local() == "valAx")?;
        Some([axis_id(cat, xml_text)?, axis_id(val, xml_text)?])
    }
}

/// The offset inside `plot` where a child of `rank` belongs.
fn plot_insertion(plot: &Element<'_>, kind: Kind, rank: usize) -> usize {
    plot.children
        .iter()
        .find(|child| {
            child.in_chart_namespace()
                && build::plot_child_rank(kind, child.local()).unwrap_or(usize::MAX) > rank
        })
        .map_or(plot.body_end, |child| child.start)
}

/// Record that a change dropped series styling the old kind carried.
fn push_series_style_loss(losses: &mut Vec<String>) {
    let marks = &vocabulary().marks;
    losses.push(marks.format(
        "edit_chart_loss",
        &[("feature", marks.get("edit_chart_loss_series_style"))],
    ));
}

/// Whether rebuilding the plot under `kind` with `count` series drops styling an old series carried.
fn series_style_dropped(kind: Kind, old_series: &[&Element<'_>], count: usize) -> bool {
    old_series.iter().enumerate().any(|(index, old)| {
        if index >= count {
            build::series_has_style(old)
        } else {
            build::series_style_dropped(kind, old)
        }
    })
}

/// Apply one change to a chart part.
#[expect(
    clippy::too_many_lines,
    reason = "kind change, series rebuild and title/legend edits share one parsed tree and edit list"
)]
pub(crate) fn edit_chart_space(
    xml_text: &str,
    part: &str,
    chart: ChartPart<'_>,
    change: &ChartChange,
) -> Result<ChartEdited, Failure> {
    let root = chart.root;
    let parsed = chart.parsed;
    let names = names_for(&root, xml_text);
    let marks = &vocabulary().marks;
    let Some(old_kind) = parsed.kind else {
        return Err(Failure::engine());
    };
    let mut edits: Vec<Edit> = Vec::new();
    let mut losses: Vec<String> = Vec::new();
    let new_kind = change.kind.unwrap_or(old_kind);
    let kind_changed = change.kind.is_some() && change.kind != parsed.kind;

    if change.series.is_some() || change.kind.is_some() || change.grouping.is_some() {
        let kind = new_kind;
        if let Some(grouping) = change.grouping
            && !kind.takes_grouping()
        {
            return Err(Failure::usage(marks.format(
                "edit_chart_grouping_refused",
                &[
                    ("kind", &crate::writing::quoted(kind.as_str())),
                    ("grouping", &crate::writing::quoted(grouping.as_str())),
                ],
            )));
        }
        let grouping = if kind.takes_grouping() {
            if kind_changed {
                change.grouping.unwrap_or(Grouping::Clustered)
            } else {
                change
                    .grouping
                    .or(parsed.grouping)
                    .unwrap_or(Grouping::Clustered)
            }
        } else {
            Grouping::Clustered
        };

        if kind_changed {
            if let Some(old_grouping) = parsed.grouping
                && old_kind.takes_grouping()
            {
                losses.push(marks.format(
                    "edit_chart_loss",
                    &[(
                        "feature",
                        &marks.format(
                            "edit_chart_loss_grouping",
                            &[("grouping", old_grouping.as_str())],
                        ),
                    )],
                ));
            }
            if old_kind.uses_x() && !kind.uses_x() {
                losses.push(marks.format(
                    "edit_chart_loss",
                    &[("feature", marks.get("edit_chart_loss_x_values"))],
                ));
            }
            if old_kind.uses_sizes() && !kind.uses_sizes() {
                losses.push(marks.format(
                    "edit_chart_loss",
                    &[("feature", marks.get("edit_chart_loss_sizes"))],
                ));
            }
        }
        let resolved_series: Option<Vec<SeriesData>> = match &change.series {
            Some(series) => Some(series.clone()),
            None if kind_changed => Some(
                parsed
                    .series
                    .iter()
                    .map(|series| converted_series(series, kind))
                    .collect(),
            ),
            None => None,
        };
        if let Some(series) = &resolved_series
            && (kind_changed || change.series.is_some())
        {
            validate_series_data(kind, series)?;
        }
        if kind_changed {
            let (plot_area, plot) = plot_of(&root).ok_or_else(|| {
                Failure::usage(
                    vocabulary()
                        .marks
                        .format("edit_chart_unreadable", &[("part", part)]),
                )
            })?;
            let old_series: Vec<&Element<'_>> = plot.children_named("ser").collect();
            let series = resolved_series.unwrap_or_default();
            if series_style_dropped(kind, &old_series, series.len()) {
                push_series_style_loss(&mut losses);
            }
            let mut rebuilt_series = Vec::with_capacity(series.len());
            for (index, data) in series.iter().enumerate() {
                let old = old_series.get(index).copied();
                rebuilt_series.push(build::series_element(
                    &names, xml_text, index, kind, data, old,
                ));
            }
            let mut plot_extras: Vec<String> = Vec::new();
            let mut plot_lost = false;
            for child in &plot.children {
                if !child.in_chart_namespace() {
                    plot_lost = true;
                    continue;
                }
                let local = child.local();
                if matches!(local, "barDir" | "grouping" | "varyColors" | "ser" | "axId") {
                    continue;
                }
                if build::plot_child_rank(kind, local).is_some() {
                    plot_extras.push(xml_text[child.start..child.end].to_string());
                } else {
                    plot_lost = true;
                }
            }
            if plot_lost {
                losses.push(marks.format(
                    "edit_chart_loss",
                    &[("feature", marks.get("edit_chart_loss_plot"))],
                ));
            }
            let old_axes: Vec<&Element<'_>> = plot_area
                .children
                .iter()
                .filter(|child| child.in_chart_namespace() && is_axis(child.local()))
                .collect();
            let axis_layout_same = (old_kind == Kind::Bar) == (kind == Kind::Bar);
            let kept_axes = (!matches!(kind, Kind::Pie | Kind::Doughnut) && axis_layout_same)
                .then(|| old_axis_ids(kind, &old_axes, xml_text))
                .flatten();
            let preserves_axes = kept_axes.is_some();
            let ax_ids = kept_axes.unwrap_or([1001, 1002]);
            let grouping = kind.takes_grouping().then_some(grouping);
            let generated = build::plot_xml(
                &names,
                kind,
                grouping,
                &rebuilt_series,
                &plot_extras,
                ax_ids,
            );
            edits.push(plot.replace(generated));
            if !preserves_axes {
                if !old_axes.is_empty() {
                    losses.push(marks.format(
                        "edit_chart_loss",
                        &[("feature", marks.get("edit_chart_loss_axes"))],
                    ));
                    for child in &old_axes {
                        edits.push(child.remove());
                    }
                }
                if !matches!(kind, Kind::Pie | Kind::Doughnut) {
                    let axis_xml = build::axes_with_ids(&names, kind, 1001, 1002);
                    edits.push(Edit {
                        start: plot.end,
                        end: plot.end,
                        text: axis_xml,
                    });
                }
            }
        } else {
            // Same kind: grouping and series changes are applied where they sit.
            if let Some(new_grouping) = change.grouping
                && parsed.grouping != Some(new_grouping)
                && let Some((_, plot)) = plot_of(&root)
            {
                let element = format!(
                    "<{} val=\"{}\"/>",
                    names.c("grouping"),
                    new_grouping.xml_for(kind)
                );
                if let Some(grouping) = plot.child("grouping") {
                    edits.push(grouping.replace(element));
                } else {
                    let rank = build::plot_child_rank(kind, "grouping").unwrap_or(usize::MAX);
                    let at = plot_insertion(plot, kind, rank);
                    edits.push(Edit {
                        start: at,
                        end: at,
                        text: element,
                    });
                }
            }
            if let Some(series) = resolved_series
                && let Some((_, plot)) = plot_of(&root)
            {
                let old_series: Vec<&Element<'_>> = plot.children_named("ser").collect();
                if series_style_dropped(kind, &old_series, series.len()) {
                    push_series_style_loss(&mut losses);
                }
                let rebuilt: String = series
                    .iter()
                    .enumerate()
                    .map(|(index, data)| {
                        let old = old_series.get(index).copied();
                        build::series_element(&names, xml_text, index, kind, data, old)
                    })
                    .collect();
                if let (Some(first), Some(last)) = (old_series.first(), old_series.last()) {
                    edits.push(Edit {
                        start: first.start,
                        end: last.end,
                        text: rebuilt,
                    });
                } else {
                    let rank = build::plot_child_rank(kind, "ser").unwrap_or(usize::MAX);
                    let at = plot_insertion(plot, kind, rank);
                    edits.push(Edit {
                        start: at,
                        end: at,
                        text: rebuilt,
                    });
                }
            }
        }
    }

    let chart = root.child("chart").ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_unreadable", &[("part", part)]),
        )
    })?;

    match &change.title {
        TitleChange::Unchanged => {}
        TitleChange::Set(text) => {
            ensure_drawing_namespace(&root, xml_text, &names, &mut edits);
            let element = build::title_xml(&names, text);
            let deleted = format!("<{} val=\"0\"/>", names.c("autoTitleDeleted"));
            if let Some(title) = chart.child("title") {
                edits.push(title.replace(element));
                if let Some(flag) = chart.child("autoTitleDeleted") {
                    edits.push(flag.replace(deleted));
                } else {
                    edits.push(Edit {
                        start: title.end,
                        end: title.end,
                        text: deleted,
                    });
                }
            } else if let Some(flag) = chart.child("autoTitleDeleted") {
                edits.push(flag.replace(format!("{element}{deleted}")));
            } else {
                edits.push(Edit {
                    start: chart.open_end,
                    end: chart.open_end,
                    text: format!("{element}{deleted}"),
                });
            }
        }
        TitleChange::Remove => {
            let marker = format!("<{} val=\"1\"/>", names.c("autoTitleDeleted"));
            let title = chart.child("title");
            let flag = chart.child("autoTitleDeleted");
            match (title, flag) {
                (Some(title), Some(flag)) => {
                    edits.push(title.remove());
                    edits.push(flag.replace(marker));
                }
                (Some(title), None) => {
                    edits.push(title.replace(marker));
                }
                (None, Some(flag)) => {
                    edits.push(flag.replace(marker));
                }
                (None, None) => {
                    edits.push(Edit {
                        start: chart.open_end,
                        end: chart.open_end,
                        text: marker,
                    });
                }
            }
        }
    }

    if let Some(show) = change.legend {
        if show {
            if chart.child("legend").is_none() {
                let at = chart
                    .child("plotArea")
                    .map_or(chart.open_end, |plot_area| plot_area.end);
                edits.push(Edit {
                    start: at,
                    end: at,
                    text: build::legend_xml(&names),
                });
            }
        } else if let Some(legend) = chart.child("legend") {
            edits.push(legend.remove());
        }
    }

    let out = tree::apply(xml_text, edits);
    losses.dedup();
    Ok(ChartEdited {
        changed: out != xml_text,
        xml: out,
        losses,
    })
}

/// Add the drawing namespace declaration to the root open tag when an element the edit inserts
/// spells its elements under that prefix and the part declares none.
fn ensure_drawing_namespace(
    root: &Element<'_>,
    xml_text: &str,
    names: &Names,
    edits: &mut Vec<Edit>,
) {
    if names.drawing.is_empty() {
        return;
    }
    let declared = xml::namespace_layer(&xml_text[root.start..root.open_end])
        .iter()
        .any(|(bound, uri)| bound == &names.drawing && uri == &names.drawing_uri);
    if declared {
        return;
    }
    let at = if root.self_closing {
        root.open_end.saturating_sub(2)
    } else {
        root.open_end.saturating_sub(1)
    };
    edits.push(Edit {
        start: at,
        end: at,
        text: format!(" xmlns:{}=\"{}\"", names.drawing, names.drawing_uri),
    });
}

/// Rewrite the series data of an existing chart part in place, keeping each series' other
/// children and the rest of the part byte for byte. Used for the cache computed after a call.
pub(crate) fn replace_series_data(
    xml_text: &str,
    part: &str,
    chart: ChartPart<'_>,
    series: &[SeriesData],
) -> Result<String, Failure> {
    let root = chart.root;
    let kind = chart.parsed.kind.ok_or_else(Failure::engine)?;
    let names = names_for(&root, xml_text);
    let (_, plot) = plot_of(&root).ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_unreadable", &[("part", part)]),
        )
    })?;
    let old_series: Vec<&Element<'_>> = plot.children_named("ser").collect();
    let mut edits = Vec::new();
    for (index, data) in series.iter().enumerate() {
        let Some(old) = old_series.get(index) else {
            break;
        };
        let element = build::series_element(&names, xml_text, index, kind, data, Some(old));
        edits.push(old.replace(element));
    }
    Ok(tree::apply(xml_text, edits))
}
