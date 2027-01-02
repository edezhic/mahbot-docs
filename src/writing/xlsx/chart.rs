//! Chart creation, change and removal on a worksheet, and the cache recompute a chart call
//! schedules for the sheet values the whole call leaves behind.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::super::opc::{
    self, NamespaceUse, add_relationship, relationships, remove_override, with_namespaces_charged,
    with_override, without_relationships,
};
use super::super::{
    Dialect, Editor, edit_text, interpolated, js_round, quoted, quoted_name, stringified,
};
use super::sheets::ensure_drawing;
use super::{
    Rect, WorkbookSheet, cell_address, ensure_unprotected, grid_rect, listed_sheet_names,
    workbook_sheet_list,
};
use crate::formula::{Computed, Spill, Value as FormulaValue};
use crate::number::js_number;
use crate::operation::Failure;
use crate::package::family::{
    CHART_CONTENT_TYPE, CONTENT_TYPES, REL_BASE, REL_CHART, REL_CHART_EX, REL_CHARTSHEET,
    REL_DRAWING, REL_WORKSHEET, XLSX_CHARTS_PREFIX,
    XLSX_CHARTSHEETS_PREFIX as CHARTSHEETS_DIRECTORY,
};
use crate::package::rels::Relationship;
use crate::support::{
    column_letters, escaped_x_string_attribute, part_directory, rels_part_for, resolve_part,
};
use crate::vocabulary::{
    chart_default_cell, chart_default_height_points, chart_default_legend,
    chart_default_width_points, dimension_points, vocabulary,
};
use crate::writing::chart::{
    ChartChange, ChartContent, GROUPING_KEY, Grouping, Kind, LiteralValue, NumSource, SERIES_KEY,
    SeriesData, SeriesRequest, SourceInput, StrSource, TITLE_KEY, TextSource, TitleChange,
    anchor_name, build_chart_space, capped_chart_parts, chart_label, chart_missing_failure,
    chart_number, chart_part_count, edit_chart_space, existing_kind_failure, next_chart_part,
    parse_chart_name, parse_chart_part, parse_grouping, parse_header_flag, parse_kind,
    parse_legend, parse_series_list, parse_source, referencing_parts, replace_series_data,
    request_chart_name, requested_chart_label, reserve_chart_name, validate_series_count,
    validate_series_data,
};
use crate::writing::xml::{self, TagKind};

/// One worksheet or chart sheet a chart operation names.
struct HostSheet {
    name: String,
    part: String,
    sheets: Vec<WorkbookSheet>,
    chart_sheet: bool,
}

/// One chart reference on a sheet: its chart part and the anchor name it states.
#[derive(Clone)]
struct ChartSite {
    chart_part: String,
    name: Option<String>,
}

/// The chart sites a sheet holds in reading order, with the unique chart parts the reading numbers.
struct SheetScan {
    sites: Vec<ChartSite>,
    unique: Vec<usize>,
}

impl SheetScan {
    fn new(sites: Vec<ChartSite>) -> Self {
        let mut seen: HashSet<String> = HashSet::new();
        let mut unique: Vec<usize> = Vec::new();
        for (index, site) in sites.iter().enumerate() {
            if seen.insert(site.chart_part.clone()) {
                unique.push(index);
            }
        }
        Self { sites, unique }
    }

    fn label(at: usize, site: &ChartSite) -> String {
        chart_label(at, site.name.as_deref())
    }

    /// The label of the numbered chart `site` is, or its own quoted name when the scan no longer
    /// matches.
    fn label_of(&self, site: &ChartSite) -> String {
        self.unique
            .iter()
            .position(|&index| self.sites[index].chart_part == site.chart_part)
            .map_or_else(|| quoted_name(&site.chart_part), |at| Self::label(at, site))
    }

    fn select(&self, value: Option<&Value>, host: &HostSheet) -> Result<ChartSite, Failure> {
        let where_label = format!("sheet {}", quoted_name(&host.name));
        let missing = |value: Option<&Value>| {
            let labels: Vec<String> = self
                .unique
                .iter()
                .enumerate()
                .map(|(at, &index)| Self::label(at, &self.sites[index]))
                .collect();
            chart_missing_failure(value, &labels, &where_label)
        };
        let Some(value) = value.filter(|value| !value.is_null()) else {
            return Err(missing(None));
        };
        match value {
            Value::Number(_) => {
                let Some(ordinal) = chart_number(Some(value)).filter(|number| *number >= 1) else {
                    return Err(missing(Some(value)));
                };
                let found = usize::try_from(ordinal)
                    .ok()
                    .and_then(|ordinal| self.unique.get(ordinal.saturating_sub(1)).copied());
                match found {
                    Some(index) => Ok(self.sites[index].clone()),
                    None => Err(missing(Some(value))),
                }
            }
            Value::String(text) => {
                let wanted = request_chart_name(text);
                wanted
                    .and_then(|wanted| {
                        self.unique
                            .iter()
                            .map(|&index| &self.sites[index])
                            .find(|site| site.name.as_deref() == Some(wanted.as_str()))
                            .cloned()
                    })
                    .ok_or_else(|| missing(Some(value)))
            }
            other => Err(missing(Some(other))),
        }
    }
}

fn ensure_not_chart_sheet(host: &HostSheet, chart_value: Option<&Value>) -> Result<(), Failure> {
    if !host.chart_sheet {
        return Ok(());
    }
    Err(Failure::usage(vocabulary().marks.format(
        "edit_chart_whole_sheet",
        &[
            ("chart", &requested_chart_label(chart_value)),
            ("sheet", &quoted_name(&host.name)),
        ],
    )))
}

// ── sheet and chart resolution ─────────────────────────────────────────────────────────────────

fn resolve_host(editor: &mut Editor, name: Option<&str>) -> Result<HostSheet, Failure> {
    let marks = &vocabulary().marks;
    let super::SheetList { sheets, .. } = workbook_sheet_list(editor)?;
    let wanted = name.map(str::to_lowercase);
    let index = wanted.and_then(|wanted| {
        sheets
            .iter()
            .position(|sheet| sheet.name.to_lowercase() == wanted)
    });
    let Some(index) = index else {
        let listed = listed_sheet_names(sheets.iter().map(|sheet| sheet.name.as_str()));
        let shown_name =
            name.map_or_else(|| marks.get("edit_absent_value").to_string(), quoted_name);
        return Err(Failure::usage(marks.format(
            "edit_sheet_missing",
            &[("name", &shown_name), ("sheets", &listed)],
        )));
    };
    let entry = sheets[index].clone();
    let chart_sheet = entry.part.starts_with(CHARTSHEETS_DIRECTORY)
        || entry
            .rel_type
            .as_ref()
            .is_some_and(|kind| kind.ends_with(REL_CHARTSHEET));
    if !chart_sheet
        && entry
            .rel_type
            .as_ref()
            .is_some_and(|kind| !kind.ends_with(REL_WORKSHEET))
    {
        return Err(Failure::usage(marks.format(
            "edit_sheet_not_worksheet",
            &[("name", &quoted_name(&entry.name))],
        )));
    }
    if !chart_sheet && !editor.holds(&entry.part) {
        return Err(Failure::usage(if entry.named {
            marks.format(
                "edit_sheet_part_missing",
                &[("name", &quoted_name(&entry.name)), ("part", &entry.part)],
            )
        } else {
            marks.format(
                "edit_sheet_no_part",
                &[("name", &quoted_name(&entry.name)), ("part", &entry.part)],
            )
        }));
    }
    Ok(HostSheet {
        name: entry.name,
        part: entry.part,
        sheets,
        chart_sheet,
    })
}

/// The chart sites a sheet draws, in reading order: its direct chart relationships first, then the
/// chart references of its drawings in document order.
fn scan_sheet_charts(editor: &mut Editor, sheet_part: &str) -> Result<SheetScan, Failure> {
    let sheet_rels_text = editor.read(&rels_part_for(sheet_part))?.unwrap_or_default();
    let sheet_rels = relationships(&sheet_rels_text);
    let base = part_directory(sheet_part);
    let mut sites: Vec<ChartSite> = Vec::new();
    for relation in &sheet_rels {
        if relation.external {
            continue;
        }
        if relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX) {
            let target = resolve_part(base, &relation.target);
            sites.push(ChartSite {
                chart_part: target,
                name: None,
            });
        }
    }
    let mut seen_drawings: HashSet<String> = HashSet::new();
    for relation in &sheet_rels {
        if relation.external || !relation.kind.ends_with(REL_DRAWING) {
            continue;
        }
        let drawing_part = resolve_part(base, &relation.target);
        if !seen_drawings.insert(drawing_part.clone()) || !editor.holds(&drawing_part) {
            continue;
        }
        let drawing_xml = editor.read(&drawing_part)?.unwrap_or_default();
        let rels_text = editor
            .read(&rels_part_for(&drawing_part))?
            .unwrap_or_default();
        let drawing_rels = relationships(&rels_text);
        for reference in drawing_chart_refs(&drawing_xml, &drawing_rels, &drawing_part) {
            sites.push(ChartSite {
                chart_part: reference.chart_part,
                name: reference.name,
            });
        }
    }
    let capped = capped_chart_parts(editor, XLSX_CHARTS_PREFIX);
    sites.retain(|site| !capped.contains(&site.chart_part));
    Ok(SheetScan::new(sites))
}

/// One chart reference a drawing anchors: the chart part it names, the relationship it uses, its
/// anchor name and the top child span that holds it.
struct DrawingChartRef {
    chart_part: String,
    rel_id: String,
    name: Option<String>,
    start: usize,
    end: usize,
}

/// Every chart reference a drawing's XML names through its relationships, in document order.
fn drawing_chart_refs(
    drawing_xml: &str,
    drawing_rels: &[Relationship],
    drawing_part: &str,
) -> Vec<DrawingChartRef> {
    let top = drawing_top_children(drawing_xml);
    let chart_starts = xml::chart_element_starts(drawing_xml);
    let mut rels_by_id: HashMap<&str, &Relationship> = HashMap::new();
    for relation in drawing_rels {
        rels_by_id.entry(relation.id.as_str()).or_insert(relation);
    }
    let base = part_directory(drawing_part);
    let mut out = Vec::new();
    let mut anchor: Option<String> = None;
    let Ok(mut walk) = xml::ScopeWalk::of_layers(&[]) else {
        return out;
    };
    for token in xml::tag_token_iter(drawing_xml) {
        if matches!(token.kind, TagKind::Close) {
            walk.leave();
            continue;
        }
        let local = xml::local_of(token.name);
        let open = &drawing_xml[token.start..token.end];
        if walk.enter(xml::namespace_layer(open)).is_err() {
            break;
        }
        let prefix = token.name.split_once(':').map_or("", |(prefix, _)| prefix);
        let namespace = walk.uri(prefix).and_then(crate::names::name_of);
        if xml::is_anchor_local(local) {
            anchor = None;
        } else if crate::support::anchor_name_element(local, namespace) {
            anchor = xml::attribute_value(open, "name").and_then(anchor_name);
        } else if local == "chart" && chart_starts.binary_search(&token.start).is_ok() {
            let relation = xml::attribute_in_namespace(open, &walk, "id", "r")
                .and_then(|id| rels_by_id.get(id.as_str()).copied())
                .filter(|relation| {
                    !relation.external
                        && (relation.kind.ends_with(REL_CHART)
                            || relation.kind.ends_with(REL_CHART_EX))
                });
            if let Some(relation) = relation {
                let chart_part = resolve_part(base, &relation.target);
                let at = top.partition_point(|(start, _, _)| *start <= token.start);
                let span = at
                    .checked_sub(1)
                    .map(|index| &top[index])
                    .filter(|(_, end, _)| token.start < *end)
                    .map_or((token.start, token.end), |(start, end, _)| (*start, *end));
                out.push(DrawingChartRef {
                    chart_part,
                    rel_id: relation.id.clone(),
                    name: anchor.clone(),
                    start: span.0,
                    end: span.1,
                });
            }
        }
        if matches!(token.kind, TagKind::Empty) {
            walk.leave();
        }
    }
    out
}

/// The direct children of a drawing's `wsDr` root, as `(start, end, name)` byte spans.
fn drawing_top_children(xml_text: &str) -> Vec<(usize, usize, String)> {
    let Some(root) = xml::first_local_element(xml_text, "wsDr") else {
        return Vec::new();
    };
    let mut body_start = None;
    let mut body_end = None;
    for token in xml::tag_token_iter(&root.text) {
        match token.kind {
            TagKind::Empty if xml::local_of(token.name) == "wsDr" => return Vec::new(),
            TagKind::Open if xml::local_of(token.name) == "wsDr" && body_start.is_none() => {
                body_start = Some(root.start.saturating_add(token.end));
            }
            TagKind::Close if xml::local_of(token.name) == "wsDr" => {
                body_end = Some(root.start.saturating_add(token.start));
            }
            _ => {}
        }
    }
    let (Some(body_start), Some(body_end)) = (body_start, body_end) else {
        return Vec::new();
    };
    if body_start > body_end || body_end > xml_text.len() {
        return Vec::new();
    }
    xml::any_element_spans(&xml_text[body_start..body_end])
        .into_iter()
        .map(|(start, end, name)| (body_start + start, body_start + end, name))
        .collect()
}

/// Every chart anchor name the workbook's sheets print, in reading order.
fn drawing_names(editor: &mut Editor) -> Result<Vec<String>, Failure> {
    let super::SheetList { sheets, .. } = workbook_sheet_list(editor)?;
    let mut names: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for entry in &sheets {
        let scan = scan_sheet_charts(editor, &entry.part)?;
        for &index in &scan.unique {
            if let Some(name) = scan.sites[index].name.as_ref()
                && seen.insert(name.clone())
            {
                names.push(name.clone());
            }
        }
    }
    Ok(names)
}

// ── range locations and cell values ────────────────────────────────────────────────────────────

struct Located {
    sheet_name: String,
    rect: Rect,
    formula: String,
}

fn range_formula(sheet: &str, rect: &Rect) -> String {
    let qualifier = super::refs::sheet_qualifier(sheet);
    let first = format!("${}${}", column_letters(rect.first_column), rect.first_row);
    if rect.first_column == rect.last_column && rect.first_row == rect.last_row {
        format!("{qualifier}!{first}")
    } else {
        format!(
            "{qualifier}!{first}:${}${}",
            column_letters(rect.last_column),
            rect.last_row
        )
    }
}

fn locate_range(text: &str, host: &HostSheet) -> Result<Located, Failure> {
    let marks = &vocabulary().marks;
    let trimmed = text.trim();
    let (sheet_name, range_text) = match trimmed.rsplit_once('!') {
        Some((head, tail)) => {
            let name = super::refs::unquote_sheet(head);
            let canonical = if name.eq_ignore_ascii_case(&host.name) {
                host.name.clone()
            } else if let Some(found) = host
                .sheets
                .iter()
                .find(|sheet| sheet.name.eq_ignore_ascii_case(&name))
            {
                found.name.clone()
            } else {
                let listed =
                    listed_sheet_names(host.sheets.iter().map(|sheet| sheet.name.as_str()));
                return Err(Failure::usage(marks.format(
                    "edit_sheet_missing",
                    &[("name", &quoted_name(&name)), ("sheets", &listed)],
                )));
            };
            (canonical, tail.trim())
        }
        None => (host.name.clone(), trimmed),
    };
    let cleaned = range_text.replace('$', "");
    let rect = grid_rect(Some(&Value::String(cleaned))).map_err(Failure::usage)?;
    let formula = range_formula(&sheet_name, &rect);
    Ok(Located {
        sheet_name,
        rect,
        formula,
    })
}

fn parse_ref_formula(formula: &str, host: Option<&str>) -> Option<(String, Rect)> {
    let trimmed = formula.trim().trim_start_matches('=');
    let (sheet_name, range_text) = match trimmed.rsplit_once('!') {
        Some((head, tail)) => (super::refs::unquote_sheet(head), tail.trim()),
        None => (host?.to_string(), trimmed),
    };
    let cleaned = range_text.replace('$', "");
    let rect = grid_rect(Some(&Value::String(cleaned))).ok()?;
    Some((sheet_name, rect))
}

fn rect_cell_count(rect: &Rect) -> usize {
    let rows = rect
        .last_row
        .saturating_sub(rect.first_row)
        .saturating_add(1);
    let columns = rect
        .last_column
        .saturating_sub(rect.first_column)
        .saturating_add(1);
    usize::try_from(rows.saturating_mul(columns as u64)).unwrap_or(usize::MAX)
}

fn cell_position(column: usize, row: u64) -> Option<(u32, u32)> {
    let column = u32::try_from(column.checked_add(1)?).ok()?;
    let row = u32::try_from(row).ok()?;
    Some((column, row))
}

/// One sheet's fallback cell values, by `(column, row)`, both 1-based.
type SheetCells = HashMap<(u32, u32), FormulaValue>;

/// The cell values of the workbook a chart resolves its references against: the formula
/// computation, with the worksheet parts' own stated values when the computation holds no cell
/// (a workbook that states no formula reads no cell into its model).
struct ValueBook {
    computed: Computed,
    fallback: HashMap<String, SheetCells>,
}

impl ValueBook {
    fn new(editor: &mut Editor, formula: &crate::FormulaInput) -> Result<Self, Failure> {
        let computed = editor.computed(formula)?;
        let needs_fallback =
            computed.failed || computed.sheets.iter().all(|sheet| sheet.cells.is_empty());
        let fallback = if needs_fallback {
            load_fallback_values(editor)?
        } else {
            HashMap::new()
        };
        Ok(Self { computed, fallback })
    }

    fn has_sheet(&self, sheet_name: &str) -> bool {
        self.computed.sheet(sheet_name).is_some()
            || self.fallback.contains_key(&sheet_name.to_lowercase())
    }

    fn value(&self, sheet_name: &str, column: usize, row: u64) -> FormulaValue {
        let Some((column, row)) = cell_position(column, row) else {
            return FormulaValue::Empty;
        };
        if let Some(sheet) = self.computed.sheet(sheet_name) {
            let value = sheet
                .cell(column, row)
                .and_then(|cell| cell.value.clone().or_else(|| cell.stated.clone()));
            if let Some(value) = value {
                if let Some(spill) = sheet.spill(column, row) {
                    return Spill::shown(Some(spill), &value).clone();
                }
                return value;
            }
            for spill in &sheet.spills {
                let Some((first_column, first_row, last_column, last_row)) = spill.filled else {
                    continue;
                };
                if column < first_column
                    || column > last_column
                    || row < first_row
                    || row > last_row
                {
                    continue;
                }
                if let Some(anchor) = sheet.cell(spill.anchor.0, spill.anchor.1)
                    && let Some(FormulaValue::Array(array)) = &anchor.value
                {
                    return Spill::element(array, (first_column, first_row), (column, row)).clone();
                }
            }
        }
        if let Some(values) = self.fallback.get(&sheet_name.to_lowercase())
            && let Some(value) = values.get(&(column, row))
        {
            return value.clone();
        }
        FormulaValue::Empty
    }

    fn range_labels(&self, sheet_name: &str, rect: &Rect) -> Vec<Option<String>> {
        let mut out = Vec::with_capacity(rect_cell_count(rect));
        for row in rect.first_row..=rect.last_row {
            for column in rect.first_column..=rect.last_column {
                out.push(formula_label(&self.value(sheet_name, column, row)));
            }
        }
        out
    }

    fn range_numbers(&self, sheet_name: &str, rect: &Rect) -> Vec<Option<f64>> {
        let mut out = Vec::with_capacity(rect_cell_count(rect));
        for row in rect.first_row..=rect.last_row {
            for column in rect.first_column..=rect.last_column {
                out.push(formula_number(&self.value(sheet_name, column, row)));
            }
        }
        out
    }
}

/// The value book, built only when a source asks for a sheet range.
struct LazyBook<'a> {
    editor: &'a mut Editor,
    formula: &'a crate::FormulaInput,
    book: Option<ValueBook>,
}

impl<'a> LazyBook<'a> {
    fn new(editor: &'a mut Editor, formula: &'a crate::FormulaInput) -> Self {
        Self {
            editor,
            formula,
            book: None,
        }
    }

    fn get(&mut self) -> Result<&ValueBook, Failure> {
        let Self {
            book,
            editor,
            formula,
        } = self;
        if let Some(book) = book {
            Ok(book)
        } else {
            let made = ValueBook::new(editor, formula)?;
            Ok(book.insert(made))
        }
    }

    fn made(&self) -> bool {
        self.book.is_some()
    }
}

fn load_fallback_values(editor: &mut Editor) -> Result<HashMap<String, SheetCells>, Failure> {
    let shared = super::cell::workbook_shared_strings(editor)?;
    let super::SheetList { sheets, .. } = workbook_sheet_list(editor)?;
    let outer = xml::ScopeChain::default();
    let mut out: HashMap<String, SheetCells> = HashMap::new();
    for sheet in &sheets {
        let Some(text) = editor.read_skippable(&sheet.part)? else {
            continue;
        };
        let root_prefix = xml::root_prefix(&text);
        let rows = match super::sheet_rows(&text, &sheet.part) {
            Ok(rows) => rows,
            Err(failure) if failure.is_usage() => continue,
            Err(failure) => return Err(failure),
        };
        let mut cells: SheetCells = HashMap::new();
        for row in rows {
            let Some(row_number) = u32::try_from(row.number).ok() else {
                continue;
            };
            let row_cells = match super::row_cells(&row, &sheet.part) {
                Ok(cells) => cells,
                Err(failure) if failure.is_usage() => continue,
                Err(failure) => return Err(failure),
            };
            for cell in row_cells {
                let Some(column) = u32::try_from(cell.column.saturating_add(1)).ok() else {
                    continue;
                };
                let value = match super::cell::scalar(&cell.xml, &shared, &outer, &root_prefix)
                    .map_err(|_| super::part_too_deep(&sheet.part))?
                {
                    super::cell::Scalar::Empty => FormulaValue::Empty,
                    super::cell::Scalar::Number(number) => FormulaValue::Number(number),
                    super::cell::Scalar::Text(text) => {
                        if text.is_empty() {
                            FormulaValue::Empty
                        } else {
                            FormulaValue::Text(text)
                        }
                    }
                    super::cell::Scalar::Bool(flag) => FormulaValue::Bool(flag),
                    super::cell::Scalar::Error(text) => FormulaValue::Error(
                        crate::formula::Error::from_literal(&text)
                            .unwrap_or(crate::formula::Error::Value),
                    ),
                };
                if !matches!(value, FormulaValue::Empty) {
                    cells.insert((column, row_number), value);
                }
            }
        }
        out.insert(sheet.name.to_lowercase(), cells);
    }
    Ok(out)
}

fn formula_number(value: &FormulaValue) -> Option<f64> {
    match value {
        FormulaValue::Number(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

fn formula_label(value: &FormulaValue) -> Option<String> {
    match value {
        FormulaValue::Number(number) => Some(js_number(*number)),
        FormulaValue::Text(text) => Some(text.clone()),
        _ => None,
    }
}

fn literal_number(value: &LiteralValue) -> Option<f64> {
    match value {
        LiteralValue::Number(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

fn literal_label(value: &LiteralValue) -> Option<String> {
    match value {
        LiteralValue::Number(number) => Some(js_number(*number)),
        LiteralValue::Text(text) => Some(text.clone()),
        LiteralValue::Bool(flag) => Some(flag.to_string()),
        LiteralValue::Empty => None,
    }
}

/// A range source located on its sheet, refused when it holds more points than a chart carries.
fn resolve_range(text: &str, role: &str, host: &HostSheet) -> Result<Located, Failure> {
    let located = locate_range(text, host)?;
    let count = rect_cell_count(&located.rect);
    let max = vocabulary().limits.chart_points_max;
    if count > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_points_count",
            &[
                ("role", role),
                ("count", &count.to_string()),
                ("max", &max.to_string()),
            ],
        )));
    }
    Ok(located)
}

fn resolve_labels(
    input: &SourceInput,
    role: &str,
    host: &HostSheet,
    book: &mut LazyBook<'_>,
) -> Result<StrSource, Failure> {
    match input {
        SourceInput::Literal(values) => Ok(StrSource::Literal(
            values.iter().map(literal_label).collect(),
        )),
        SourceInput::Range(text) => {
            let located = resolve_range(text, role, host)?;
            let cache = book.get()?.range_labels(&located.sheet_name, &located.rect);
            Ok(StrSource::Ref {
                formula: located.formula,
                cache,
            })
        }
    }
}

fn resolve_numeric(
    input: &SourceInput,
    role: &str,
    host: &HostSheet,
    book: &mut LazyBook<'_>,
) -> Result<NumSource, Failure> {
    match input {
        SourceInput::Literal(values) => Ok(NumSource::Literal(
            values.iter().map(literal_number).collect(),
        )),
        SourceInput::Range(text) => {
            let located = resolve_range(text, role, host)?;
            let cache = book
                .get()?
                .range_numbers(&located.sheet_name, &located.rect);
            Ok(NumSource::Ref {
                formula: located.formula,
                cache,
            })
        }
    }
}

// ── series building and validation ─────────────────────────────────────────────────────────────

#[expect(
    clippy::too_many_lines,
    reason = "a range is located, its columns grouped and its sources cached in one arm"
)]
fn series_from_range(
    kind: Kind,
    range: &str,
    header_row: bool,
    header_column: bool,
    host: &HostSheet,
    book: &mut LazyBook<'_>,
) -> Result<Vec<SeriesData>, Failure> {
    let marks = &vocabulary().marks;
    let located = locate_range(range, host)?;
    let rect = located.rect;
    let first_row = if header_row {
        rect.first_row.saturating_add(1)
    } else {
        rect.first_row
    };
    if first_row > rect.last_row {
        return Err(Failure::usage(
            marks.format("edit_chart_range_empty", &[("range", &quoted(range))]),
        ));
    }
    let row_count = usize::try_from(rect.last_row - first_row + 1).unwrap_or(usize::MAX);
    let max_points = vocabulary().limits.chart_points_max;
    if row_count > max_points {
        return Err(Failure::usage(marks.format(
            "edit_chart_points_count",
            &[
                ("role", "values"),
                ("count", &row_count.to_string()),
                ("max", &max_points.to_string()),
            ],
        )));
    }
    let value_start = if header_column {
        rect.first_column.saturating_add(1)
    } else {
        rect.first_column
    };
    let value_columns = if value_start > rect.last_column {
        0
    } else {
        rect.last_column
            .saturating_sub(value_start)
            .saturating_add(1)
    };
    if kind.uses_sizes() && value_columns % 2 != 0 {
        return Err(Failure::usage(marks.format(
            "edit_chart_range_bubble",
            &[("count", &value_columns.to_string())],
        )));
    }
    let columns: Vec<(usize, Option<usize>)> = if kind.uses_sizes() {
        (0..value_columns / 2)
            .map(|at| {
                let value = value_start.saturating_add(at.saturating_mul(2));
                (value, Some(value.saturating_add(1)))
            })
            .collect()
    } else {
        (0..value_columns)
            .map(|at| (value_start.saturating_add(at), None))
            .collect()
    };
    validate_series_count(kind, columns.len())?;
    let category_rect = Rect {
        first_row,
        last_row: rect.last_row,
        first_column: rect.first_column,
        last_column: rect.first_column,
    };
    let category_formula = range_formula(&located.sheet_name, &category_rect);
    let categories = if kind.uses_x() {
        None
    } else if header_column {
        Some(StrSource::Ref {
            formula: category_formula.clone(),
            cache: book
                .get()?
                .range_labels(&located.sheet_name, &category_rect),
        })
    } else {
        Some(StrSource::Literal(
            (1..=row_count).map(|row| Some(row.to_string())).collect(),
        ))
    };
    let x_source = if kind.uses_x() {
        Some(if header_column {
            NumSource::Ref {
                formula: category_formula,
                cache: book
                    .get()?
                    .range_numbers(&located.sheet_name, &category_rect),
            }
        } else {
            NumSource::Literal(
                (1..=row_count)
                    .map(|row| Some(f64::from(u32::try_from(row).unwrap_or(u32::MAX))))
                    .collect(),
            )
        })
    } else {
        None
    };
    let mut series: Vec<SeriesData> = Vec::with_capacity(columns.len());
    for (value_column, size_column) in columns {
        let name = if header_row {
            let cell_rect = Rect {
                first_row: rect.first_row,
                last_row: rect.first_row,
                first_column: value_column,
                last_column: value_column,
            };
            let cache = book
                .get()?
                .range_labels(&located.sheet_name, &cell_rect)
                .into_iter()
                .next()
                .flatten();
            Some(TextSource::Ref {
                formula: range_formula(&located.sheet_name, &cell_rect),
                cache,
            })
        } else {
            None
        };
        let value_rect = Rect {
            first_row,
            last_row: rect.last_row,
            first_column: value_column,
            last_column: value_column,
        };
        let values = NumSource::Ref {
            formula: range_formula(&located.sheet_name, &value_rect),
            cache: book.get()?.range_numbers(&located.sheet_name, &value_rect),
        };
        let sizes = if let Some(column) = size_column {
            let size_rect = Rect {
                first_row,
                last_row: rect.last_row,
                first_column: column,
                last_column: column,
            };
            Some(NumSource::Ref {
                formula: range_formula(&located.sheet_name, &size_rect),
                cache: book.get()?.range_numbers(&located.sheet_name, &size_rect),
            })
        } else {
            None
        };
        series.push(SeriesData {
            name,
            categories: categories.clone(),
            values: Some(values),
            x: x_source.clone(),
            sizes,
        });
    }
    validate_series_data(kind, &series)?;
    Ok(series)
}

fn chart_series(
    edit: &Value,
    kind: Kind,
    host: &HostSheet,
    book: &mut LazyBook<'_>,
) -> Result<Vec<SeriesData>, Failure> {
    let marks = &vocabulary().marks;
    let range_present = edit.get("range").is_some_and(|value| !value.is_null());
    let categories_present = edit.get("categories").is_some_and(|value| !value.is_null());
    let series_present = edit.get(SERIES_KEY).is_some_and(|value| !value.is_null());
    if range_present && (categories_present || series_present) {
        return Err(Failure::usage(
            marks.get("edit_chart_data_both").to_string(),
        ));
    }
    if !range_present && !categories_present && !series_present {
        return Err(Failure::usage(
            marks.get("edit_chart_data_missing").to_string(),
        ));
    }
    if range_present {
        let Some(Value::String(range)) = edit.get("range").filter(|value| !value.is_null()) else {
            return Err(Failure::usage(marks.format(
                "edit_chart_source_shape",
                &[
                    ("what", "range"),
                    ("value", &stringified(edit.get("range"))),
                ],
            )));
        };
        let header_row = parse_header_flag(edit.get("header_row"))?;
        let header_column = parse_header_flag(edit.get("header_column"))?;
        return series_from_range(kind, range, header_row, header_column, host, book);
    }
    let needs_categories = !kind.uses_x();
    if !needs_categories && categories_present {
        return Err(Failure::usage(marks.format(
            "edit_chart_categories_unexpected",
            &[
                ("kind", kind.as_str()),
                ("value", &stringified(edit.get("categories"))),
            ],
        )));
    }
    if (needs_categories && !categories_present) || !series_present {
        return Err(Failure::usage(
            marks.get("edit_chart_data_missing").to_string(),
        ));
    }
    let categories = if needs_categories {
        let input = parse_source(edit.get("categories"), "categories", true)?;
        Some(resolve_labels(&input, "categories", host, book)?)
    } else {
        None
    };
    let requests: Vec<SeriesRequest> = parse_series_list(edit.get(SERIES_KEY), true)?;
    let mut series: Vec<SeriesData> = Vec::with_capacity(requests.len());
    for request in requests {
        let name = request.name.map(TextSource::Literal);
        let values = match &request.values {
            Some(input) => Some(resolve_numeric(input, "values", host, book)?),
            None => None,
        };
        let x = match &request.x {
            Some(input) => Some(resolve_numeric(input, "x values", host, book)?),
            None => None,
        };
        let sizes = match &request.sizes {
            Some(input) => Some(resolve_numeric(input, "sizes", host, book)?),
            None => None,
        };
        series.push(SeriesData {
            name,
            categories: categories.clone(),
            values,
            x,
            sizes,
        });
    }
    validate_series_data(kind, &series)?;
    Ok(series)
}

// ── chart part writing and placement ───────────────────────────────────────────────────────────

fn chart_side(
    value: Option<&Value>,
    default: f64,
    span: &crate::vocabulary::Span,
) -> Result<f64, Failure> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(default);
    };
    if let Some(points) = value
        .as_f64()
        .filter(|points| super::super::in_span(*points, span))
    {
        return Ok(points);
    }
    Err(Failure::usage(vocabulary().marks.format(
        "edit_chart_side_span",
        &[
            ("bounds", &super::super::span_bounds(span)),
            ("side", &interpolated(Some(value))),
        ],
    )))
}

fn add_anchor(
    editor: &mut Editor,
    drawing_part: &str,
    name: &str,
    address: (usize, u64),
    cx: &str,
    cy: &str,
    rel_id: &str,
) -> Result<(), Failure> {
    let existing = editor.read(drawing_part)?.unwrap_or_default();
    let shape_id = xml::next_shape_id(&existing, "xdr");
    let dialect = Dialect::of(&existing);
    let chart_uri = dialect.uri("c");
    let requests = [
        ("xdr", dialect.uri("xdr")),
        ("r", dialect.uri("r")),
        ("a", dialect.uri("a")),
        ("c", chart_uri),
    ];
    let (namespaced, prefixes) = with_namespaces_charged(editor, &existing, "xdr:wsDr", &requests)?;
    let [xdr, rel, a, c]: [NamespaceUse; 4] = prefixes.try_into().map_err(|_| Failure::engine())?;
    let declarations = format!(
        "{}{}{}{}",
        xdr.declaration(),
        rel.declaration(),
        a.declaration(),
        c.declaration()
    );
    let (column, row) = address;
    let escaped_name = escaped_x_string_attribute(name);
    let anchor = format!(
        "<{x}:oneCellAnchor{declarations}><{x}:from><{x}:col>{column}</{x}:col><{x}:colOff>0</{x}:colOff><{x}:row>{row}</{x}:row><{x}:rowOff>0</{x}:rowOff></{x}:from><{x}:ext cx=\"{cx}\" cy=\"{cy}\"/><{x}:graphicFrame macro=\"\"><{x}:nvGraphicFramePr><{x}:cNvPr id=\"{shape_id}\" name=\"{escaped_name}\"/><{x}:cNvGraphicFramePr><{a}:graphicFrameLocks noGrp=\"1\"/></{x}:cNvGraphicFramePr></{x}:nvGraphicFramePr><{x}:xfrm><{a}:off x=\"0\" y=\"0\"/><{a}:ext cx=\"{cx}\" cy=\"{cy}\"/></{x}:xfrm><{a}:graphic><{a}:graphicData uri=\"{chart_uri}\"><{c}:chart {rel}:id=\"{rel_id}\"/></{a}:graphicData></{a}:graphic></{x}:graphicFrame><{x}:clientData/></{x}:oneCellAnchor>",
        x = xdr.prefix(),
        a = a.prefix(),
        c = c.prefix(),
        rel = rel.prefix(),
        declarations = declarations,
        column = column,
        row = row,
        cx = cx,
        cy = cy,
        shape_id = shape_id,
        escaped_name = escaped_name,
        chart_uri = chart_uri,
        rel_id = rel_id,
    );
    if let Some(root) = xml::tag_token_iter(&namespaced)
        .find(|token| matches!(token.kind, TagKind::Empty) && xml::local_of(token.name) == "wsDr")
    {
        let open = &namespaced[root.start..root.end];
        let open_head = open
            .trim_end()
            .strip_suffix("/>")
            .map_or(open, str::trim_end);
        let written = format!(
            "{}{open_head}>{anchor}</{}>{}",
            &namespaced[..root.start],
            root.name,
            &namespaced[root.end..]
        );
        editor.rewrite(drawing_part, &existing, &written);
        return Ok(());
    }
    let close = xml::tag_token_iter(&namespaced)
        .filter(|token| matches!(token.kind, TagKind::Close) && xml::local_of(token.name) == "wsDr")
        .last()
        .map(|token| token.start);
    let Some(close) = close else {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_drawing_no_close", &[("part", drawing_part)]),
        ));
    };
    let written = xml::replace_span(&namespaced, (close, close), &anchor);
    editor.rewrite(drawing_part, &existing, &written);
    Ok(())
}

pub(super) fn add_chart(
    editor: &mut Editor,
    edit: &Value,
    formula: &crate::FormulaInput,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let host = resolve_host(editor, edit.get("sheet").and_then(Value::as_str))?;
    if host.chart_sheet {
        return Err(Failure::usage(marks.format(
            "edit_sheet_is_chart",
            &[("name", &quoted_name(&host.name))],
        )));
    }
    let cell_value = edit
        .get("cell")
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or_else(|| Value::String(chart_default_cell().clone()));
    let address = cell_address(Some(&cell_value), "cell")?;
    let span = *dimension_points();
    let width_default = f64::from(u32::try_from(*chart_default_width_points()).unwrap_or(u32::MAX));
    let height_default =
        f64::from(u32::try_from(*chart_default_height_points()).unwrap_or(u32::MAX));
    let width = chart_side(edit.get("width"), width_default, &span)?;
    let height = chart_side(edit.get("height"), height_default, &span)?;
    let cx = js_number(js_round(width * 12_700.0).max(1.0));
    let cy = js_number(js_round(height * 12_700.0).max(1.0));
    let sheet_xml = editor.read(&host.part)?.unwrap_or_default();
    let dialect = Dialect::of(&sheet_xml);
    ensure_unprotected(&sheet_xml, &host.name)?;
    let kind = parse_kind(edit.get("kind"))?;
    let grouping = parse_grouping(edit.get(GROUPING_KEY), kind)?.unwrap_or(Grouping::Clustered);
    let title = match edit.get(TITLE_KEY).filter(|value| !value.is_null()) {
        None => None,
        Some(value) => Some(edit_text(Some(value), TITLE_KEY)?),
    };
    let legend = parse_legend(edit.get("legend"))?.unwrap_or(*chart_default_legend());
    let stated_name = parse_chart_name(edit.get("name"))?;
    let existing_parts = chart_part_count(editor, XLSX_CHARTS_PREFIX);
    let max_parts = vocabulary().limits.chart_parts_max;
    if existing_parts.saturating_add(1) > max_parts {
        return Err(Failure::usage(marks.format(
            "edit_chart_parts_count",
            &[
                ("count", &existing_parts.saturating_add(1).to_string()),
                ("max", &max_parts.to_string()),
            ],
        )));
    }
    let existing_names = drawing_names(editor)?;
    let chart_name = reserve_chart_name(stated_name, &existing_names)?;
    let chart_part = next_chart_part(editor, XLSX_CHARTS_PREFIX)?;
    let mut values = LazyBook::new(editor, formula);
    let series = chart_series(edit, kind, &host, &mut values)?;
    let computed = values.made();
    drop(values);
    let content = ChartContent {
        kind,
        grouping,
        title,
        legend,
        series,
    };
    editor.part_edit(CONTENT_TYPES, |types| {
        with_override(types, &chart_part, CHART_CONTENT_TYPE)
    })?;
    editor.add(&chart_part, build_chart_space(&content, dialect))?;
    let drawing_part = ensure_drawing(
        editor,
        &host.name,
        &host.part,
        &sheet_xml,
        "edit_chart_no_drawing",
    )?;
    let relationship = add_relationship(
        editor,
        &drawing_part,
        &format!("{REL_BASE}{REL_CHART}"),
        &chart_part,
    )?;
    add_anchor(
        editor,
        &drawing_part,
        &chart_name,
        (address.column, address.row.saturating_sub(1)),
        &cx,
        &cy,
        &relationship.id,
    )?;
    editor.schedule_chart_cache(&chart_part, true, false);
    if computed {
        editor.mark_computed_current();
    }
    Ok(())
}

// ── chart change ───────────────────────────────────────────────────────────────────────────────

pub(super) fn edit_chart(
    editor: &mut Editor,
    edit: &Value,
    formula: &crate::FormulaInput,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let host = resolve_host(editor, edit.get("sheet").and_then(Value::as_str))?;
    let chart_value = edit.get("chart");
    ensure_not_chart_sheet(&host, chart_value)?;
    let sheet_xml = editor.read(&host.part)?.unwrap_or_default();
    ensure_unprotected(&sheet_xml, &host.name)?;
    let scan = scan_sheet_charts(editor, &host.part)?;
    let site = scan.select(chart_value, &host)?;
    let label = scan.label_of(&site);
    let chart_part = site.chart_part.clone();
    let xml_text = editor.read(&chart_part)?.unwrap_or_default();
    let chart = parse_chart_part(&xml_text, &chart_part)?;
    if chart.kind().is_none() {
        return Err(existing_kind_failure(&label, chart.kind_word()));
    }
    let kind_requested = if edit.get("kind").is_some_and(|value| !value.is_null()) {
        Some(parse_kind(edit.get("kind"))?)
    } else {
        None
    };
    let grouping_requested = edit.get(GROUPING_KEY).is_some_and(|value| !value.is_null());
    let title_change = match edit.get(TITLE_KEY) {
        None => TitleChange::Unchanged,
        Some(Value::Null) => TitleChange::Remove,
        Some(value) => TitleChange::Set(edit_text(Some(value), TITLE_KEY)?),
    };
    let legend_change = parse_legend(edit.get("legend"))?;
    let data_present = edit.get("range").is_some_and(|value| !value.is_null())
        || edit.get("categories").is_some_and(|value| !value.is_null())
        || edit.get(SERIES_KEY).is_some_and(|value| !value.is_null());
    let kind_changed = kind_requested.is_some() && kind_requested != chart.kind();
    if chart.plots() > 1 && (kind_changed || data_present || grouping_requested) {
        return Err(Failure::usage(
            marks.format("edit_chart_combo", &[("chart", &label)]),
        ));
    }
    let effective_kind = kind_requested.or(chart.kind());
    let grouping_change = if grouping_requested {
        let kind = effective_kind.ok_or_else(Failure::engine)?;
        parse_grouping(edit.get(GROUPING_KEY), kind)?
    } else {
        None
    };
    let mut computed = false;
    let series_change = if data_present {
        let kind = effective_kind.ok_or_else(Failure::engine)?;
        let mut values = LazyBook::new(editor, formula);
        let series = chart_series(edit, kind, &host, &mut values)?;
        computed = values.made();
        drop(values);
        Some(series)
    } else {
        None
    };
    let force_refresh = kind_changed && !data_present;
    let change = ChartChange {
        kind: kind_requested,
        grouping: grouping_change,
        title: title_change,
        legend: legend_change,
        series: series_change,
    };
    let edited = edit_chart_space(&xml_text, &chart_part, chart, &change)?;
    for loss in &edited.losses {
        editor.note_for(&chart_part, loss.clone(), true);
    }
    if edited.changed {
        editor.rewrite(&chart_part, &xml_text, &edited.xml);
    }
    editor.schedule_chart_cache(&chart_part, data_present, force_refresh);
    if computed {
        editor.mark_computed_current();
    }
    Ok(())
}

// ── chart removal ──────────────────────────────────────────────────────────────────────────────

fn detach_sheet_drawing(
    editor: &mut Editor,
    host: &HostSheet,
    sheet_xml: &str,
    drawing_part: &str,
) -> Result<(), Failure> {
    let rels_part = rels_part_for(&host.part);
    let rels_text = editor.read(&rels_part)?;
    let drawing_ids: HashSet<String> = rels_text.as_deref().map_or_else(HashSet::new, |text| {
        relationships(text)
            .into_iter()
            .filter(|relation| {
                !relation.external
                    && relation.kind.ends_with(REL_DRAWING)
                    && resolve_part(part_directory(&host.part), &relation.target) == drawing_part
            })
            .map(|relation| relation.id)
            .collect()
    });
    if let Some(rels_text) = &rels_text
        && !drawing_ids.is_empty()
    {
        let updated =
            without_relationships(rels_text, |relation| drawing_ids.contains(&relation.id));
        opc::store_relationships(editor, &rels_part, rels_text, &updated);
    }
    let prefix = xml::root_prefix(sheet_xml);
    if let Some(child) = xml::root_child_in_scope(sheet_xml, "drawing", "spreadsheetml", &prefix) {
        let open = xml::open_tag_of(&child.text, "drawing");
        if let Some(id) = drawing_relationship_id(open, sheet_xml)
            && drawing_ids.contains(&id)
        {
            let updated = xml::replace_span(sheet_xml, (child.start, child.end), "");
            editor.rewrite(&host.part, sheet_xml, &updated);
        }
    }
    Ok(())
}

/// The relationship id a sheet's `drawing` element states.
fn drawing_relationship_id(open: &str, sheet_xml: &str) -> Option<String> {
    let root_layer = xml::root_open_layer(sheet_xml);
    let mut walk = xml::ScopeWalk::of_layers(&[root_layer]).ok()?;
    walk.enter(xml::namespace_layer(open)).ok()?;
    xml::attribute_in_namespace(open, &walk, "id", "r")
}

fn quoted_locations(
    editor: &mut Editor,
    host: &HostSheet,
    owners: &[String],
) -> Result<Vec<String>, Failure> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |name: &str| {
        let quoted = quoted_name(name);
        if seen.insert(quoted.clone()) {
            out.push(quoted);
        }
    };
    if owners.is_empty() {
        return Ok(out);
    }
    let mut locations: HashMap<String, String> = HashMap::new();
    for sheet in &host.sheets {
        locations.insert(sheet.part.clone(), sheet.name.clone());
        let rels_text = editor
            .read(&rels_part_for(&sheet.part))?
            .unwrap_or_default();
        for relation in relationships(&rels_text) {
            if relation.external || !relation.kind.ends_with(REL_DRAWING) {
                continue;
            }
            let target = resolve_part(part_directory(&sheet.part), &relation.target);
            locations
                .entry(target)
                .or_insert_with(|| sheet.name.clone());
        }
    }
    for owner in owners {
        let name = locations.get(owner).map_or(owner.as_str(), String::as_str);
        push(name);
    }
    Ok(out)
}

fn remove_chart_part(editor: &mut Editor, chart_part: &str) -> Result<(), Failure> {
    let chart_rels_part = rels_part_for(chart_part);
    let rels_text = editor.read(&chart_rels_part)?.unwrap_or_default();
    let mut side_parts: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for relation in relationships(&rels_text) {
        if relation.external {
            continue;
        }
        let target = resolve_part(part_directory(chart_part), &relation.target);
        if target != chart_part && seen.insert(target.clone()) {
            side_parts.push(target);
        }
    }
    editor.remove(chart_part);
    editor.remove(&chart_rels_part);
    remove_override(editor, chart_part)?;
    for side in side_parts {
        if !editor.holds(&side) {
            continue;
        }
        let exclude = vec![rels_part_for(&side), chart_rels_part.clone()];
        if referencing_parts(editor, &side, &exclude)?.is_empty() {
            editor.remove(&side);
            editor.remove(&rels_part_for(&side));
            remove_override(editor, &side)?;
        }
    }
    Ok(())
}

fn remove_or_note(
    editor: &mut Editor,
    chart_part: &str,
    chart_display: &str,
    locations: &[String],
) -> Result<(), Failure> {
    if locations.is_empty() {
        remove_chart_part(editor, chart_part)
    } else {
        editor.note_for(
            chart_part,
            vocabulary().marks.format(
                "edit_chart_shared",
                &[("chart", chart_display), ("where", &locations.join(", "))],
            ),
            false,
        );
        Ok(())
    }
}

/// Remove the charts and drawings a deleted sheet owns, keeping any another sheet shares.
pub(super) fn delete_sheet_charts(editor: &mut Editor, deleted_part: &str) -> Result<(), Failure> {
    let sheet_rels_part = rels_part_for(deleted_part);
    let rels_text = editor.read(&sheet_rels_part)?.unwrap_or_default();
    let base = part_directory(deleted_part);
    let mut drawings: Vec<String> = Vec::new();
    let mut charts: Vec<String> = Vec::new();
    let mut seen_drawings: HashSet<String> = HashSet::new();
    let mut seen_charts: HashSet<String> = HashSet::new();
    for relation in relationships(&rels_text) {
        if relation.external {
            continue;
        }
        let target = resolve_part(base, &relation.target);
        if relation.kind.ends_with(REL_DRAWING) && seen_drawings.insert(target.clone()) {
            drawings.push(target);
        } else if (relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX))
            && seen_charts.insert(target.clone())
        {
            charts.push(target);
        }
    }
    for drawing in &drawings {
        if !editor.holds(drawing) {
            continue;
        }
        let drawing_base = part_directory(drawing);
        let drawing_rels = editor.read(&rels_part_for(drawing))?.unwrap_or_default();
        for relation in relationships(&drawing_rels) {
            if relation.external {
                continue;
            }
            let target = resolve_part(drawing_base, &relation.target);
            if (relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX))
                && seen_charts.insert(target.clone())
            {
                charts.push(target);
            }
        }
        let owners = referencing_parts(editor, drawing, std::slice::from_ref(&sheet_rels_part))?;
        if owners.is_empty() {
            editor.remove(drawing);
            editor.remove(&rels_part_for(drawing));
            remove_override(editor, drawing)?;
        }
    }
    for chart in charts {
        if !editor.holds(&chart) {
            continue;
        }
        let owners = referencing_parts(editor, &chart, std::slice::from_ref(&sheet_rels_part))?;
        if owners.is_empty() {
            remove_chart_part(editor, &chart)?;
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "one chart's anchor is detached and its parts kept or removed in one arm"
)]
pub(super) fn remove_chart(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let host = resolve_host(editor, edit.get("sheet").and_then(Value::as_str))?;
    let chart_value = edit.get("chart");
    ensure_not_chart_sheet(&host, chart_value)?;
    let mut sheet_xml = editor.read(&host.part)?.unwrap_or_default();
    ensure_unprotected(&sheet_xml, &host.name)?;
    let scan = scan_sheet_charts(editor, &host.part)?;
    let site = scan.select(chart_value, &host)?;
    let chart_display = scan.label_of(&site);
    let chart_part = site.chart_part.clone();
    let mut removed_any = false;

    let sheet_rels_part = rels_part_for(&host.part);
    let mut sheet_rels_text = editor.read(&sheet_rels_part)?.unwrap_or_default();
    let base = part_directory(&host.part);
    let updated = without_relationships(&sheet_rels_text, |relation| {
        !relation.external
            && (relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX))
            && resolve_part(base, &relation.target) == chart_part
    });
    if updated != sheet_rels_text {
        opc::store_relationships(editor, &sheet_rels_part, &sheet_rels_text, &updated);
        sheet_rels_text = updated;
        removed_any = true;
    }

    let mut drawing_parts: Vec<String> = Vec::new();
    let mut seen_drawings: HashSet<String> = HashSet::new();
    for relation in relationships(&sheet_rels_text) {
        if relation.external || !relation.kind.ends_with(REL_DRAWING) {
            continue;
        }
        let drawing_part = resolve_part(part_directory(&host.part), &relation.target);
        if seen_drawings.insert(drawing_part.clone()) {
            drawing_parts.push(drawing_part);
        }
    }
    for drawing_part in drawing_parts {
        if !editor.holds(&drawing_part) {
            continue;
        }
        let drawing_xml = editor.read(&drawing_part)?.unwrap_or_default();
        let drawing_rels_part = rels_part_for(&drawing_part);
        let drawing_rels_held = editor.read(&drawing_rels_part)?;
        let drawing_rels_text = drawing_rels_held.as_deref().unwrap_or_default();
        let drawing_rels = relationships(drawing_rels_text);
        let references = drawing_chart_refs(&drawing_xml, &drawing_rels, &drawing_part);
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut remaining_ids: HashSet<String> = HashSet::new();
        for reference in &references {
            let valid = reference.start <= reference.end && reference.end <= drawing_xml.len();
            if reference.chart_part == chart_part && valid {
                spans.push((reference.start, reference.end));
            } else {
                remaining_ids.insert(reference.rel_id.clone());
            }
        }
        if spans.is_empty() {
            continue;
        }
        spans.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
        for (start, end) in spans {
            if let Some(last) = merged.last_mut()
                && start < last.1
            {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        let mut new_xml = String::with_capacity(drawing_xml.len());
        let mut cursor = 0usize;
        for (start, end) in merged {
            if start < cursor {
                continue;
            }
            new_xml.push_str(&drawing_xml[cursor..start]);
            cursor = end;
        }
        new_xml.push_str(&drawing_xml[cursor..]);
        editor.rewrite(&drawing_part, &drawing_xml, &new_xml);
        removed_any = true;
        if let Some(rels_text) = drawing_rels_held {
            let base = part_directory(&drawing_part);
            let updated = without_relationships(&rels_text, |relation| {
                !relation.external
                    && (relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX))
                    && resolve_part(base, &relation.target) == chart_part
                    && !remaining_ids.contains(&relation.id)
            });
            if updated != rels_text {
                opc::store_relationships(editor, &drawing_rels_part, &rels_text, &updated);
            }
        }
        let children = drawing_top_children(&new_xml);
        let has_content = children
            .iter()
            .any(|(_, _, name)| xml::local_of(name) != "extLst");
        if !has_content {
            detach_sheet_drawing(editor, &host, &sheet_xml, &drawing_part)?;
            sheet_xml = editor.read(&host.part)?.unwrap_or_default();
            let other_owners = referencing_parts(
                editor,
                &drawing_part,
                &[drawing_rels_part, sheet_rels_part.clone()],
            )?;
            if other_owners.is_empty() {
                editor.remove(&drawing_part);
                editor.remove(&rels_part_for(&drawing_part));
                remove_override(editor, &drawing_part)?;
            }
        }
    }
    let owners = referencing_parts(editor, &chart_part, &[])?;
    if !removed_any && owners.is_empty() {
        return Ok(());
    }
    let locations = quoted_locations(editor, &host, &owners)?;
    remove_or_note(editor, &chart_part, &chart_display, &locations)?;
    Ok(())
}

// ── cache recompute after the call ─────────────────────────────────────────────────────────────

/// The sheet a chart part is drawn on: the sheet whose relationships name the part directly or
/// through a drawing.
fn host_sheet(editor: &mut Editor, chart_part: &str) -> Result<Option<String>, Failure> {
    let super::SheetList { sheets, .. } = workbook_sheet_list(editor)?;
    for sheet in &sheets {
        let rels_text = editor
            .read(&rels_part_for(&sheet.part))?
            .unwrap_or_default();
        for relation in relationships(&rels_text) {
            if relation.external {
                continue;
            }
            let target = resolve_part(part_directory(&sheet.part), &relation.target);
            if target == chart_part
                && (relation.kind.ends_with(REL_CHART) || relation.kind.ends_with(REL_CHART_EX))
            {
                return Ok(Some(sheet.name.clone()));
            }
            if relation.kind.ends_with(REL_DRAWING) {
                let drawing_part = target;
                let drawing_rels = editor
                    .read(&rels_part_for(&drawing_part))?
                    .unwrap_or_default();
                for drawing_relation in relationships(&drawing_rels) {
                    if drawing_relation.external {
                        continue;
                    }
                    if (drawing_relation.kind.ends_with(REL_CHART)
                        || drawing_relation.kind.ends_with(REL_CHART_EX))
                        && resolve_part(part_directory(&drawing_part), &drawing_relation.target)
                            == chart_part
                    {
                        return Ok(Some(sheet.name.clone()));
                    }
                }
            }
        }
    }
    Ok(None)
}

/// Why a chart reference cannot be resolved against the workbook.
enum ReferenceLoss {
    Unresolved,
    Oversize,
}

/// Resolve one chart reference's formula against the workbook's values and sheet names.
fn reference_target(
    formula: &str,
    host: Option<&str>,
    book: &ValueBook,
) -> Result<(String, Rect), ReferenceLoss> {
    let Some((sheet, rect)) = parse_ref_formula(formula, host) else {
        return Err(ReferenceLoss::Unresolved);
    };
    if !book.has_sheet(&sheet) {
        return Err(ReferenceLoss::Unresolved);
    }
    if rect_cell_count(&rect) > vocabulary().limits.chart_points_max {
        return Err(ReferenceLoss::Oversize);
    }
    Ok((sheet, rect))
}

fn recompute_name(
    source: Option<TextSource>,
    host: Option<&str>,
    book: &ValueBook,
    oversize_feature: &'static str,
) -> (Option<TextSource>, Option<&'static str>) {
    match source {
        None => (None, None),
        Some(TextSource::Literal(text)) => (Some(TextSource::Literal(text)), None),
        Some(TextSource::Ref { formula, .. }) => {
            let (updated, loss) = match reference_target(&formula, host, book) {
                Ok((sheet, rect)) => (
                    formula_label(&book.value(&sheet, rect.first_column, rect.first_row)),
                    None,
                ),
                Err(ReferenceLoss::Unresolved) => (None, Some("edit_chart_loss_reference")),
                Err(ReferenceLoss::Oversize) => (None, Some(oversize_feature)),
            };
            (
                Some(TextSource::Ref {
                    formula,
                    cache: updated,
                }),
                loss,
            )
        }
    }
}

fn recompute_categories(
    source: Option<StrSource>,
    host: Option<&str>,
    book: &ValueBook,
    oversize_feature: &'static str,
) -> (Option<StrSource>, Option<&'static str>) {
    match source {
        None => (None, None),
        Some(StrSource::Literal(values)) => (Some(StrSource::Literal(values)), None),
        Some(StrSource::Ref { formula, .. }) => {
            let (updated, loss) = match reference_target(&formula, host, book) {
                Ok((sheet, rect)) => (book.range_labels(&sheet, &rect), None),
                Err(ReferenceLoss::Unresolved) => (Vec::new(), Some("edit_chart_loss_reference")),
                Err(ReferenceLoss::Oversize) => (Vec::new(), Some(oversize_feature)),
            };
            (
                Some(StrSource::Ref {
                    formula,
                    cache: updated,
                }),
                loss,
            )
        }
    }
}

fn recompute_numbers(
    source: Option<NumSource>,
    host: Option<&str>,
    book: &ValueBook,
    oversize_feature: &'static str,
) -> (Option<NumSource>, Option<&'static str>) {
    match source {
        None => (None, None),
        Some(NumSource::Literal(values)) => (Some(NumSource::Literal(values)), None),
        Some(NumSource::Ref { formula, .. }) => {
            let (updated, loss) = match reference_target(&formula, host, book) {
                Ok((sheet, rect)) => (book.range_numbers(&sheet, &rect), None),
                Err(ReferenceLoss::Unresolved) => (Vec::new(), Some("edit_chart_loss_reference")),
                Err(ReferenceLoss::Oversize) => (Vec::new(), Some(oversize_feature)),
            };
            (
                Some(NumSource::Ref {
                    formula,
                    cache: updated,
                }),
                loss,
            )
        }
    }
}

fn recompute_series(
    series: SeriesData,
    host: Option<&str>,
    book: &ValueBook,
) -> (SeriesData, Vec<&'static str>) {
    let mut losses = Vec::new();
    let (name, name_loss) = recompute_name(series.name, host, book, "edit_kind_chart_series");
    if let Some(loss) = name_loss {
        losses.push(loss);
    }
    let (categories, category_loss) =
        recompute_categories(series.categories, host, book, "edit_kind_chart_series");
    if let Some(loss) = category_loss {
        losses.push(loss);
    }
    let (values, value_loss) =
        recompute_numbers(series.values, host, book, "edit_kind_chart_series");
    if let Some(loss) = value_loss {
        losses.push(loss);
    }
    let (x, x_loss) = recompute_numbers(series.x, host, book, "edit_chart_loss_x_values");
    if let Some(loss) = x_loss {
        losses.push(loss);
    }
    let (sizes, size_loss) = recompute_numbers(series.sizes, host, book, "edit_chart_loss_sizes");
    if let Some(loss) = size_loss {
        losses.push(loss);
    }
    (
        SeriesData {
            name,
            categories,
            values,
            x,
            sizes,
        },
        losses,
    )
}

pub(super) fn recompute_caches(
    editor: &mut Editor,
    formula: &crate::FormulaInput,
    parts: &[String],
) -> Result<(), Failure> {
    if parts.is_empty() {
        return Ok(());
    }
    let marks = &vocabulary().marks;
    let mut noted: HashSet<&'static str> = HashSet::new();
    let mut book: Option<ValueBook> = None;
    for part in parts {
        if !editor.holds(part) {
            continue;
        }
        let host = host_sheet(editor, part)?;
        editor.part_edit_with(part, |text, editor| {
            let chart = parse_chart_part(text, part)?;
            if !chart.has_references() {
                return Ok(text.to_string());
            }
            let book = if let Some(book) = book.as_mut() {
                book
            } else {
                let made = ValueBook::new(editor, formula)?;
                book.insert(made)
            };
            let mut feature_losses: Vec<&'static str> = Vec::new();
            let series: Vec<SeriesData> = chart
                .series()
                .iter()
                .cloned()
                .map(|series| {
                    let (rebuilt, losses) = recompute_series(series, host.as_deref(), book);
                    feature_losses.extend(losses);
                    rebuilt
                })
                .collect();
            for feature in feature_losses {
                if noted.insert(feature) {
                    editor.note(
                        marks.format("edit_chart_loss", &[("feature", marks.get(feature))]),
                        true,
                    );
                }
            }
            replace_series_data(text, part, chart, &series)
        })?;
    }
    Ok(())
}
