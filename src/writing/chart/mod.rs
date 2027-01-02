//! The classic 2-D chart parts the workbook and presentation writers share: its kinds, grouping,
//! series data, the part it is written as, and the edits a chart change applies to an existing
//! part.
//!
//! A chart's data is either a range on a worksheet or literal values. Editing replaces what the
//! change names — the kind, the grouping, the title, the legend or the series' data — and carries
//! every other byte of the part through; a change of kind rebuilds the plot and states every old
//! kind setting it drops.

mod build;
mod edit;
mod tree;
mod workbook;

pub(crate) use build::build_chart_space;
pub(crate) use edit::{
    ChartChange, TitleChange, edit_chart_space, parse_chart_part, replace_series_data,
};
pub(crate) use workbook::slide_chart_data;

use serde_json::Value;
use strum::{EnumIter, IntoEnumIterator, IntoStaticStr};

use super::{
    Editor, interpolated, quoted, quoted_name, refuse_unknown_properties, stringified, whole_number,
};
use crate::operation::Failure;
use crate::support::{is_rels_part, part_directory, rels_owner, resolve_part, sentence_value};
use crate::vocabulary::{chart_groupings, chart_kinds, chart_name_prefix, vocabulary};

/// The request keys chart content states.
pub(crate) const SERIES_KEY: &str = "series";
pub(crate) const TITLE_KEY: &str = "title";
pub(crate) const GROUPING_KEY: &str = "grouping";

/// Whether `name` is a numbered classic or extended chart part under `prefix`; one predicate for
/// both the reading's census and the writers' scans.
pub(crate) use crate::reading::ooxml::is_chart_part;

/// How many chart parts under `prefix` the package holds.
pub(crate) fn chart_part_count(editor: &Editor, prefix: &str) -> usize {
    editor
        .part_names()
        .iter()
        .filter(|name| is_chart_part(name, prefix))
        .count()
}

/// The chart parts under `prefix` past the reading's part bound: the reading leaves them out, so a
/// chart reference to one of them takes no number on either side.
pub(crate) fn capped_chart_parts(
    editor: &Editor,
    prefix: &str,
) -> std::collections::HashSet<String> {
    editor
        .part_names()
        .into_iter()
        .filter(|name| is_chart_part(name, prefix))
        .skip(vocabulary().limits.chart_parts_max)
        .collect()
}

/// The lowest free `<prefix>chartN.xml` name, skipping a name a dangling relationship targets so a
/// new chart never takes the place of one a document already refers to.
///
/// # Errors
///
/// The walk takes the call past its work budget.
pub(crate) fn next_chart_part(editor: &mut Editor, prefix: &str) -> Result<String, Failure> {
    let referenced = super::opc::relationship_targets(editor)?;
    let mut number = 1u64;
    loop {
        let candidate = format!("{prefix}chart{number}.xml");
        if !editor.holds(&candidate) && !referenced.contains(&candidate) {
            return Ok(candidate);
        }
        number = number.saturating_add(1);
    }
}

/// A classic 2-D chart kind the engine writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Kind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Bubble,
    Radar,
}

impl Kind {
    /// The kind a request word names.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        Self::iter().find(|kind| kind.as_str() == word)
    }

    /// The request word for this kind.
    pub(crate) fn as_str(self) -> &'static str {
        self.into()
    }

    /// Whether the kind takes a grouping at all.
    pub(crate) fn takes_grouping(self) -> bool {
        !matches!(
            self,
            Self::Pie | Self::Doughnut | Self::Scatter | Self::Bubble | Self::Radar
        )
    }

    /// Whether the kind plots a series' x values as a role of its own.
    pub(crate) fn uses_x(self) -> bool {
        matches!(self, Self::Scatter | Self::Bubble)
    }

    /// Whether the kind plots a series' bubble sizes.
    pub(crate) fn uses_sizes(self) -> bool {
        self == Self::Bubble
    }

    /// Whether the kind takes exactly one series.
    pub(crate) fn one_series(self) -> bool {
        matches!(self, Self::Pie | Self::Doughnut)
    }
}

/// The grouping a chart kind states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Grouping {
    Clustered,
    Stacked,
    PercentStacked,
}

impl Grouping {
    fn normalized(word: &str) -> String {
        word.trim()
            .to_ascii_lowercase()
            .replace("100%", "percent")
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect()
    }

    /// The vocabulary's groupings, each with its normalised spelling, built once.
    fn listed() -> &'static [(String, Self)] {
        static LISTED: std::sync::OnceLock<Vec<(String, Grouping)>> = std::sync::OnceLock::new();
        LISTED.get_or_init(|| {
            Self::iter()
                .filter(|grouping| {
                    chart_groupings()
                        .iter()
                        .any(|listed| listed == grouping.as_str())
                })
                .map(|grouping| (Self::normalized(grouping.as_str()), grouping))
                .collect()
        })
    }

    pub(crate) fn parse(word: &str) -> Option<Self> {
        let wanted = Self::normalized(word);
        Self::listed()
            .iter()
            .find(|(listed, _)| *listed == wanted)
            .map(|(_, grouping)| *grouping)
    }

    pub(crate) fn as_str(self) -> &'static str {
        self.into()
    }

    /// The `grouping` attribute the kind's plot states.
    pub(crate) fn xml_for(self, kind: Kind) -> &'static str {
        match (self, kind) {
            (Self::Clustered, Kind::Column | Kind::Bar) => "clustered",
            (Self::Clustered, _) => "standard",
            (Self::Stacked, _) => "stacked",
            (Self::PercentStacked, _) => "percentStacked",
        }
    }

    /// The grouping an XML `grouping` attribute states, mapped back for the classic plot kinds.
    pub(crate) fn from_xml(value: &str) -> Option<Self> {
        match value {
            "clustered" | "standard" => Some(Self::Clustered),
            "stacked" => Some(Self::Stacked),
            "percentStacked" => Some(Self::PercentStacked),
            _ => None,
        }
    }
}

/// One literal value a source states.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LiteralValue {
    Number(f64),
    Text(String),
    Bool(bool),
    Empty,
}

/// A data source as a request states it, before a workbook range is resolved to its values.
#[derive(Clone, Debug)]
pub(crate) enum SourceInput {
    Range(String),
    Literal(Vec<LiteralValue>),
}

/// One series as a request states it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SeriesRequest {
    pub name: Option<String>,
    pub values: Option<SourceInput>,
    pub x: Option<SourceInput>,
    pub sizes: Option<SourceInput>,
}

/// A series name source.
#[derive(Clone, Debug)]
pub(crate) enum TextSource {
    Ref {
        formula: String,
        cache: Option<String>,
    },
    Literal(String),
}

/// A category or string source.
#[derive(Clone, Debug)]
pub(crate) enum StrSource {
    Ref {
        formula: String,
        cache: Vec<Option<String>>,
    },
    Literal(Vec<Option<String>>),
}

/// A numeric source, which a series' values, x values or sizes hold.
#[derive(Clone, Debug)]
pub(crate) enum NumSource {
    Ref {
        formula: String,
        cache: Vec<Option<f64>>,
    },
    Literal(Vec<Option<f64>>),
}

/// One resolved series: its sources and the points each cache holds.
#[derive(Clone, Debug, Default)]
pub(crate) struct SeriesData {
    pub name: Option<TextSource>,
    pub categories: Option<StrSource>,
    pub values: Option<NumSource>,
    pub x: Option<NumSource>,
    pub sizes: Option<NumSource>,
}

/// A chart as it is built into a new part.
#[derive(Clone, Debug)]
pub(crate) struct ChartContent {
    pub kind: Kind,
    pub grouping: Grouping,
    pub title: Option<String>,
    pub legend: bool,
    pub series: Vec<SeriesData>,
}

/// The kinds a request names, as the vocabulary lists them, joined for a refusal.
fn kinds_listed() -> String {
    chart_kinds().join(", ")
}

/// A list of items as a refusal states it, naming the empty list through the vocabulary.
pub(crate) fn listed_items(items: &[String]) -> String {
    if items.is_empty() {
        vocabulary().marks.get("list_none").to_string()
    } else {
        items.join(", ")
    }
}

/// A whole non-negative number a chart address states.
#[expect(
    clippy::cast_precision_loss,
    reason = "u64::MAX's nearest double is above every chart count a document can state"
)]
pub(crate) fn chart_number(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    let number = value.as_f64()?;
    if !whole_number(value) || number < 0.0 || number >= u64::MAX as f64 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is a whole number the bound above keeps in range"
    )]
    Some(number as u64)
}

/// A request's chart selector as an anchor name compares: trimmed, folded as a reading prints it,
/// and empty when the selector names nothing.
pub(crate) fn request_chart_name(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| sentence_value(trimmed.to_owned()))
}

/// One chart's label: its number, and its quoted anchor name when it has one.
pub(crate) fn chart_label(at: usize, name: Option<&str>) -> String {
    let number = format!("#{}", at.saturating_add(1));
    match name.filter(|name| !name.is_empty()) {
        Some(name) => format!("{number} {}", quoted_name(name)),
        None => number,
    }
}

/// The requested chart identifier as a refusal spells it.
pub(crate) fn requested_chart_label(value: Option<&Value>) -> String {
    if let Some(number) = chart_number(value) {
        return format!("#{number}");
    }
    if let Some(name) = value.and_then(Value::as_str) {
        return quoted_name(name);
    }
    interpolated(value)
}

/// The refusal for a chart the host does not hold, naming the charts it does.
pub(crate) fn chart_missing_failure(
    value: Option<&Value>,
    labels: &[String],
    where_label: &str,
) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_chart_missing",
        &[
            ("chart", &requested_chart_label(value)),
            ("where", where_label),
            ("charts", &listed_items(labels)),
        ],
    ))
}

/// The refusal for an edit that names a chart whose existing kind is outside the classic 2-D set.
pub(crate) fn existing_kind_failure(chart: &str, kind_word: &str) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_chart_existing_kind",
        &[
            ("chart", chart),
            ("kind", kind_word),
            ("kinds", &kinds_listed()),
        ],
    ))
}

/// The groupings a request names, joined for a refusal.
fn groupings_listed() -> String {
    chart_groupings().join(", ")
}

/// Whether a chart kind word names a kind outside the classic 2-D set the engine writes, so its
/// refusal gives that reason rather than calling the word unknown.
fn out_of_scope(word: &str) -> bool {
    let lower = word.trim().to_ascii_lowercase();
    let normalized: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
    normalized.contains("3d")
        || normalized.contains("threed")
        || matches!(
            normalized.as_str(),
            "stock"
                | "surface"
                | "pieofpie"
                | "barofpie"
                | "ofpie"
                | "histogram"
                | "pareto"
                | "waterfall"
                | "boxwhisker"
                | "boxandwhisker"
                | "funnel"
                | "treemap"
                | "sunburst"
                | "chartex"
                | "extended"
                | "cylinder"
                | "cone"
                | "pyramid"
                | "regionmap"
        )
}

/// The kind a request states. An absent kind is its own refusal; a kind outside the classic 2-D
/// set names the kinds that exist and why it is refused.
pub(crate) fn parse_kind(value: Option<&Value>) -> Result<Kind, Failure> {
    let marks = &vocabulary().marks;
    let kinds = kinds_listed();
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Err(Failure::usage(
            marks.format("edit_chart_kind_missing", &[("kinds", &kinds)]),
        ));
    };
    let Some(word) = value.as_str() else {
        return Err(Failure::usage(marks.format(
            "edit_chart_kind_unknown",
            &[
                ("kind", &quoted(&interpolated(Some(value)))),
                ("kinds", &kinds),
            ],
        )));
    };
    if let Some(kind) = Kind::parse(word) {
        return Ok(kind);
    }
    let reason = if out_of_scope(word) {
        marks.get("edit_chart_reason_out_of_scope")
    } else {
        marks.get("edit_chart_reason_unknown")
    };
    Err(Failure::usage(marks.format(
        "edit_chart_kind_refused",
        &[
            ("kind", &quoted(word)),
            ("reason", reason),
            ("kinds", &kinds),
        ],
    )))
}

/// The grouping a request states, when one is stated, refused when the value is unknown or the
/// kind takes none.
pub(crate) fn parse_grouping(
    value: Option<&Value>,
    kind: Kind,
) -> Result<Option<Grouping>, Failure> {
    let marks = &vocabulary().marks;
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let Some((word, grouping)) = value
        .as_str()
        .and_then(|word| Grouping::parse(word).map(|grouping| (word, grouping)))
    else {
        return Err(Failure::usage(marks.format(
            "edit_chart_grouping_unknown",
            &[
                ("grouping", &quoted(&interpolated(Some(value)))),
                ("groupings", &groupings_listed()),
            ],
        )));
    };
    if !kind.takes_grouping() {
        return Err(Failure::usage(marks.format(
            "edit_chart_grouping_refused",
            &[
                ("kind", &quoted(kind.as_str())),
                ("grouping", &quoted(word)),
            ],
        )));
    }
    Ok(Some(grouping))
}

/// One series source: a list of literal values, or — where the family reads a worksheet range — an
/// A1 address string.
pub(crate) fn parse_source(
    value: Option<&Value>,
    what: &str,
    ranges: bool,
) -> Result<SourceInput, Failure> {
    if let Some(Value::String(range)) = value
        && ranges
    {
        return Ok(SourceInput::Range(range.clone()));
    }
    Ok(SourceInput::Literal(parse_literal_values(
        value, what, ranges,
    )?))
}

/// A source that holds only literal values, as a slide chart's does.
pub(crate) fn parse_literal_source(
    value: Option<&Value>,
    what: &str,
) -> Result<Vec<LiteralValue>, Failure> {
    parse_literal_values(value, what, false)
}

fn parse_literal_values(
    value: Option<&Value>,
    what: &str,
    ranges: bool,
) -> Result<Vec<LiteralValue>, Failure> {
    let marks = &vocabulary().marks;
    let mark = if ranges {
        "edit_chart_source_shape"
    } else {
        "edit_chart_source_list"
    };
    if let Some(Value::Array(items)) = value {
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            values.push(match item {
                Value::Number(number) => number
                    .as_f64()
                    .map_or(LiteralValue::Empty, LiteralValue::Number),
                Value::String(text) => LiteralValue::Text(text.clone()),
                Value::Bool(flag) => LiteralValue::Bool(*flag),
                Value::Null => LiteralValue::Empty,
                _ => {
                    return Err(Failure::usage(marks.format(
                        mark,
                        &[("what", what), ("value", &stringified(Some(item)))],
                    )));
                }
            });
        }
        return Ok(values);
    }
    Err(Failure::usage(marks.format(
        mark,
        &[("what", what), ("value", &stringified(value))],
    )))
}

/// The series a request states, each object read for its own fields.
pub(crate) fn parse_series_list(
    value: Option<&Value>,
    ranges: bool,
) -> Result<Vec<SeriesRequest>, Failure> {
    let marks = &vocabulary().marks;
    let Some(Value::Array(items)) = value.filter(|value| !value.is_null()) else {
        return Err(Failure::usage(marks.format(
            "edit_chart_series_list",
            &[("value", &stringified(value))],
        )));
    };
    let mut series = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let number = index + 1;
        let Some(object) = item.as_object() else {
            return Err(Failure::usage(marks.format(
                "edit_chart_series_object",
                &[
                    ("index", &number.to_string()),
                    ("value", &stringified(Some(item))),
                ],
            )));
        };
        refuse_unknown_properties(
            object,
            &["name", "values", "y", "x", "sizes"],
            &format!("series {number}"),
        )?;
        if object.get("values").is_some_and(|value| !value.is_null())
            && object.get("y").is_some_and(|value| !value.is_null())
        {
            return Err(Failure::usage(marks.format(
                "edit_chart_series_values_both",
                &[("index", &number.to_string())],
            )));
        }
        let name = match object.get("name").filter(|value| !value.is_null()) {
            None => None,
            Some(value) => Some(super::edit_text(Some(value), "name")?),
        };
        let source = |key: &str, what: &str| -> Result<Option<SourceInput>, Failure> {
            match object.get(key).filter(|value| !value.is_null()) {
                None => Ok(None),
                Some(value) => Ok(Some(parse_source(Some(value), what, ranges)?)),
            }
        };
        let values = match source("values", &format!("series {number} values"))? {
            Some(values) => Some(values),
            None => source("y", &format!("series {number} y values"))?,
        };
        series.push(SeriesRequest {
            name,
            values,
            x: source("x", &format!("series {number} x values"))?,
            sizes: source("sizes", &format!("series {number} sizes"))?,
        });
    }
    Ok(series)
}

/// A header-row or header-column flag, defaulting to false (the range holds data from its first
/// row and its first column).
pub(crate) fn parse_header_flag(value: Option<&Value>) -> Result<bool, Failure> {
    match value.filter(|value| !value.is_null()) {
        None => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_headers_boolean",
            &[("value", &stringified(value))],
        ))),
    }
}

/// The legend a request states: absent leaves it as it is; a boolean sets it.
pub(crate) fn parse_legend(value: Option<&Value>) -> Result<Option<bool>, Failure> {
    match value.filter(|value| !value.is_null()) {
        None => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(*flag)),
        Some(_) => Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_legend_boolean",
            &[("value", &stringified(value))],
        ))),
    }
}

fn str_source_len(source: &StrSource) -> usize {
    match source {
        StrSource::Ref { cache, .. } | StrSource::Literal(cache) => cache.len(),
    }
}

fn num_source_len(source: &NumSource) -> usize {
    match source {
        NumSource::Ref { cache, .. } | NumSource::Literal(cache) => cache.len(),
    }
}

fn series_length(index: &str, role: &str, count: usize, other: &str, expected: usize) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_chart_series_length",
        &[
            ("index", index),
            ("role", role),
            ("count", &count.to_string()),
            ("other", other),
            ("expected", &expected.to_string()),
        ],
    ))
}

/// Whether a role is stated and, when its length is known, how many points it holds.
#[derive(Clone, Copy, Default)]
struct Presence {
    present: bool,
    len: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct SeriesShape {
    x: Presence,
    values: Presence,
    sizes: Presence,
    categories: Presence,
}

fn num_presence(source: Option<&NumSource>) -> Presence {
    source.map_or(Presence::default(), |source| Presence {
        present: true,
        len: Some(num_source_len(source)),
    })
}

fn str_presence(source: Option<&StrSource>) -> Presence {
    source.map_or(Presence::default(), |source| Presence {
        present: true,
        len: Some(str_source_len(source)),
    })
}

fn request_presence(source: Option<&SourceInput>) -> Presence {
    match source {
        None => Presence::default(),
        Some(SourceInput::Literal(values)) => Presence {
            present: true,
            len: Some(values.len()),
        },
        Some(SourceInput::Range(_)) => Presence {
            present: true,
            len: None,
        },
    }
}

/// Validate a series count against the rules of `kind`: at least one, at most the bound, and
/// exactly one for a kind that takes one.
pub(crate) fn validate_series_count(kind: Kind, count: usize) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let kind_word = kind.as_str();
    if count == 0 {
        return Err(Failure::usage(
            marks.format("edit_chart_series_none", &[("kind", kind_word)]),
        ));
    }
    if kind.one_series() && count != 1 {
        return Err(Failure::usage(marks.format(
            "edit_chart_series_one",
            &[("kind", kind_word), ("count", &count.to_string())],
        )));
    }
    let max_series = vocabulary().limits.chart_series_max;
    if count > max_series {
        return Err(Failure::usage(marks.format(
            "edit_chart_series_count",
            &[
                ("count", &count.to_string()),
                ("max", &max_series.to_string()),
            ],
        )));
    }
    Ok(())
}

/// Validate a series list against the rules of `kind`: count, roles, point bounds and equal lengths.
fn validate_series_shapes(kind: Kind, shapes: &[SeriesShape]) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let kind_word = kind.as_str();
    validate_series_count(kind, shapes.len())?;
    let max_points = vocabulary().limits.chart_points_max;
    for (position, shape) in shapes.iter().enumerate() {
        let index = (position + 1).to_string();
        let missing = |role: &str| {
            Failure::usage(marks.format(
                "edit_chart_series_role_missing",
                &[("kind", kind_word), ("index", &index), ("role", role)],
            ))
        };
        let unexpected = |role: &str| {
            Failure::usage(marks.format(
                "edit_chart_series_role_unexpected",
                &[("kind", kind_word), ("index", &index), ("role", role)],
            ))
        };
        if kind.uses_x() {
            if !shape.x.present {
                return Err(missing("x values"));
            }
            if !shape.values.present {
                return Err(missing("values"));
            }
            if kind.uses_sizes() {
                if !shape.sizes.present {
                    return Err(missing("sizes"));
                }
            } else if shape.sizes.present {
                return Err(unexpected("sizes"));
            }
            if shape.categories.present {
                return Err(unexpected("categories"));
            }
        } else {
            if !shape.values.present {
                return Err(missing("values"));
            }
            if shape.x.present {
                return Err(unexpected("x values"));
            }
            if shape.sizes.present {
                return Err(unexpected("sizes"));
            }
        }
        for (role, presence) in [
            ("values", shape.values),
            ("x values", shape.x),
            ("sizes", shape.sizes),
            ("categories", shape.categories),
        ] {
            if let Some(count) = presence.len
                && count > max_points
            {
                return Err(Failure::usage(marks.format(
                    "edit_chart_points_count",
                    &[
                        ("role", role),
                        ("count", &count.to_string()),
                        ("max", &max_points.to_string()),
                    ],
                )));
            }
        }
        if shape.values.present
            && let Some(expected) = shape.values.len
        {
            if shape.x.present
                && let Some(count) = shape.x.len
                && count != expected
            {
                return Err(series_length(&index, "x values", count, "values", expected));
            }
            if shape.sizes.present
                && let Some(count) = shape.sizes.len
                && count != expected
            {
                return Err(series_length(&index, "sizes", count, "values", expected));
            }
            if shape.categories.present
                && let Some(count) = shape.categories.len
                && count != expected
            {
                return Err(series_length(
                    &index,
                    "values",
                    expected,
                    "categories",
                    count,
                ));
            }
        }
    }
    Ok(())
}

/// Validate resolved series against the rules of `kind`.
pub(crate) fn validate_series_data(kind: Kind, series: &[SeriesData]) -> Result<(), Failure> {
    if kind.uses_x() {
        let marks = &vocabulary().marks;
        for (position, data) in series.iter().enumerate() {
            let numeric = [data.values.as_ref(), data.x.as_ref(), data.sizes.as_ref()]
                .into_iter()
                .flatten()
                .all(num_source_has_number);
            if !numeric {
                return Err(Failure::usage(marks.format(
                    "edit_chart_series_no_numeric",
                    &[
                        ("kind", kind.as_str()),
                        ("index", &(position + 1).to_string()),
                    ],
                )));
            }
        }
    }
    let shapes: Vec<SeriesShape> = series
        .iter()
        .map(|data| SeriesShape {
            x: num_presence(data.x.as_ref()),
            values: num_presence(data.values.as_ref()),
            sizes: num_presence(data.sizes.as_ref()),
            categories: str_presence(data.categories.as_ref()),
        })
        .collect();
    validate_series_shapes(kind, &shapes)
}

fn num_source_has_number(source: &NumSource) -> bool {
    match source {
        NumSource::Ref { cache, .. } | NumSource::Literal(cache) => {
            cache.iter().flatten().next().is_some()
        }
    }
}

/// Validate requested series before they resolve against a slide chart's embedded workbook.
pub(crate) fn validate_series_requests(
    kind: Kind,
    categories: Option<&[LiteralValue]>,
    series: &[SeriesRequest],
) -> Result<(), Failure> {
    let category = Presence {
        present: categories.is_some(),
        len: categories.map(<[LiteralValue]>::len),
    };
    let shapes: Vec<SeriesShape> = series
        .iter()
        .map(|request| SeriesShape {
            x: request_presence(request.x.as_ref()),
            values: request_presence(request.values.as_ref()),
            sizes: request_presence(request.sizes.as_ref()),
            categories: if kind.uses_x() {
                Presence::default()
            } else {
                category
            },
        })
        .collect();
    validate_series_shapes(kind, &shapes)
}

/// An anchor name as a part's raw attribute states it, decoded the way a reading prints it.
pub(crate) fn anchor_name(raw: &str) -> Option<String> {
    anchor_name_text(&super::xml::xml_unescape(raw))
}

/// A request's chart name: trimmed, folded as a reading prints it, and refused when empty.
pub(crate) fn parse_chart_name(value: Option<&Value>) -> Result<Option<String>, Failure> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let text = super::edit_text(Some(value), "a chart name")?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_chart_name_empty").to_string(),
        ));
    }
    Ok(Some(crate::support::sentence_value(trimmed.to_owned())))
}

/// The anchor name a new chart takes: `stated` when given and unused, otherwise the smallest
/// generated name not in `existing`. A stated name already held by a chart is refused with the names
/// that exist.
pub(crate) fn reserve_chart_name(
    stated: Option<String>,
    existing: &[String],
) -> Result<String, Failure> {
    let existing_set: std::collections::HashSet<&str> =
        existing.iter().map(String::as_str).collect();
    let Some(name) = stated else {
        let prefix = chart_name_prefix();
        let mut number = 1u64;
        loop {
            let candidate = format!("{prefix}{number}");
            if !existing_set.contains(candidate.as_str()) {
                return Ok(candidate);
            }
            number = number.checked_add(1).ok_or_else(Failure::engine)?;
        }
    };
    if existing_set.contains(name.as_str()) {
        let names: Vec<String> = existing.iter().map(|name| quoted_name(name)).collect();
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_name_duplicate",
            &[("name", &quoted_name(&name)), ("names", &names.join(", "))],
        )));
    }
    Ok(name)
}

/// An anchor name whose XML entities are already undone, decoded the way a reading prints it.
pub(crate) fn anchor_name_text(text: &str) -> Option<String> {
    let decoded = crate::support::unescaped_x_string(text);
    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| crate::support::sentence_value(trimmed.to_owned()))
}

/// The parts holding a relationship resolving to `target`, excluding the relationship parts named
/// in `exclude`.
pub(crate) fn referencing_parts(
    editor: &mut Editor,
    target: &str,
    exclude: &[String],
) -> Result<Vec<String>, Failure> {
    let mut owners: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for rels_part in editor.part_names() {
        if !is_rels_part(&rels_part) || exclude.iter().any(|name| name == &rels_part) {
            continue;
        }
        let Some(text) = editor.scan(&rels_part)? else {
            continue;
        };
        let Some(owner) = rels_owner(&rels_part) else {
            continue;
        };
        let base = part_directory(&owner);
        let found = super::opc::relationships(&text)
            .iter()
            .any(|relation| !relation.external && resolve_part(base, &relation.target) == target);
        if found && seen.insert(owner.clone()) {
            owners.push(owner);
        }
    }
    Ok(owners)
}

/// Where a chart part's `c:externalData` sits, and where a new one belongs in schema order.
pub(crate) struct ExternalDataSpot {
    pub(crate) existing: Option<(usize, usize)>,
    pub(crate) insert_at: Option<usize>,
}

/// Find the chart namespace's `externalData` child of `xml_text`'s root and the schema position
/// a new one takes (before `printSettings`, `userShapes` or `extLst`).
pub(crate) fn external_data_spot(xml_text: &str, part: &str) -> Result<ExternalDataSpot, Failure> {
    let root = tree::parse(xml_text, part)?;
    let existing = root
        .child("externalData")
        .map(|child| (child.start, child.end));
    let insert_at = (!root.self_closing).then(|| {
        root.children
            .iter()
            .find(|child| {
                child.in_chart_namespace()
                    && matches!(child.local(), "printSettings" | "userShapes" | "extLst")
            })
            .map_or(root.body_end, |child| child.start)
    });
    Ok(ExternalDataSpot {
        existing,
        insert_at,
    })
}

#[cfg(test)]
mod tests {
    use super::{Grouping, Kind};
    use crate::vocabulary::{chart_groupings, chart_kinds};
    use strum::IntoEnumIterator;

    #[test]
    fn the_chart_enumerations_match_the_vocabulary() {
        let kinds: Vec<String> = Kind::iter().map(|kind| kind.as_str().to_owned()).collect();
        assert_eq!(&kinds, chart_kinds());
        let groupings: Vec<String> = Grouping::iter()
            .map(|grouping| grouping.as_str().to_owned())
            .collect();
        assert_eq!(&groupings, chart_groupings());
    }
}
