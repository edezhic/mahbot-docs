//! Pivot table creation, change and removal on a worksheet.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::Value;

use super::super::opc::{
    self, add_relationship, fresh_relationship_part, relationship_type, with_override,
    without_relationships,
};
use super::super::package::CONTENT_TYPES;
use super::super::xml;
use super::super::{
    Editor, edit_text, interpolated, js_number, quoted, quoted_name, refuse_unknown_properties,
    stringified,
};
use super::styles;
use super::{
    Rect, SheetRef, SheetRow, cell_address, clear_cells_in_rect, column_number, edit_cell_rect,
    emptied_cell, ensure_sheet_unprotected, grid_rect, insert_rows, rect_label, rects_overlap,
    reference_rect, row_cells, row_number, sheet_rows, style_of, workbook_sheet_list,
};
use crate::formula::{Computed, Error, SheetComputed, Value as CellValue};
use crate::operation::Failure;
use crate::package::family::{
    PIVOT_CACHE_DEFINITION_CONTENT_TYPE, PIVOT_CACHE_RECORDS_CONTENT_TYPE,
    PIVOT_TABLE_CONTENT_TYPE, REL_BASE, REL_PIVOT_CACHE_DEFINITION, REL_PIVOT_CACHE_RECORDS,
    REL_PIVOT_TABLE, WORKBOOK_PART as WORKBOOK, WORKBOOK_RELS_PART as WORKBOOK_RELS, XLSX_BASE,
    XLSX_PIVOT_CACHE_PREFIX, XLSX_PIVOT_TABLES_PREFIX,
};
use crate::pivot::{
    Aggregation, LabelMatch, ParsedCache, ParsedPivot, PivotParts, aggregation_mark_key,
    aggregation_xml, default_aggregation, parse_cache, parse_pivot_table, pivot_effective_name,
    pivot_name_of, recompute_reasons, selected_label, selected_labels, selection_text,
};
use crate::support::{
    column_letters, escaped_x_string_attribute, part_directory, rels_part_for, resolve_part,
    sentence_value,
};
use crate::vocabulary::{
    pivot_aggregations, pivot_cache_version, pivot_default_cell, pivot_name_prefix, vocabulary,
};

/// Every name in a list, each quoted, or the vocabulary's own word for an empty list.
fn name_list(names: &[String]) -> String {
    let marks = &vocabulary().marks;
    if names.is_empty() {
        marks.get("list_none").to_string()
    } else {
        names
            .iter()
            .map(|name| quoted_name(name))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The display text a source value carries.
fn display_text(value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Number(number) => js_number(*number),
        CellValue::Text(text) => text.clone(),
        CellValue::Bool(flag) => flag.to_string(),
        CellValue::Error(error) => error.literal().to_string(),
        CellValue::Array(array) => display_text(array.get(1, 1)),
    }
}

/// The label a pivot groups and filters by, folded as a reading prints it.
fn record_label(value: &CellValue) -> String {
    sentence_value(display_text(value))
}

// ── reading a pivot part and its cache ────────────────────────────────────────────────────────

struct PivotCache {
    part: String,
    records: Option<String>,
    parsed: ParsedCache,
}

fn read_pivot_info(editor: &mut Editor, part: &str) -> Result<Option<ParsedPivot>, Failure> {
    let Some(text) = editor.scan(part)? else {
        return Ok(None);
    };
    let mut parsed = parse_pivot_table(text.as_bytes());
    if !editor.is_text(part) {
        parsed.readable = false;
        parsed.malformed = true;
    }
    Ok(Some(parsed))
}

/// The editor's view of the parts a pivot cache's resolution reads, with the workbook cache entries
/// when a caller already holds them.
struct EditorParts<'a> {
    editor: &'a mut Editor,
    entries: Option<&'a [(String, String)]>,
}

impl PivotParts for EditorParts<'_> {
    type Error = Failure;

    fn relationships(
        &mut self,
        part: &str,
    ) -> Result<Vec<crate::package::rels::Relationship>, Failure> {
        if !self.editor.is_text(part) {
            return Ok(Vec::new());
        }
        let text = self.editor.read(part)?.unwrap_or_default();
        Ok(opc::relationships(&text))
    }

    fn workbook_cache_target(&mut self, cache_id: &str) -> Result<Option<String>, Failure> {
        if let Some(entries) = self.entries {
            return Ok(entries
                .iter()
                .find(|(id, _)| id == cache_id)
                .map(|(_, target)| target.clone()));
        }
        Ok(workbook_pivot_cache_entries(self.editor)?
            .into_iter()
            .find(|(id, _)| id == cache_id)
            .map(|(_, target)| target))
    }

    fn holds(&mut self, part: &str) -> bool {
        self.editor.holds(part)
    }
}

fn resolve_cache_part(
    editor: &mut Editor,
    pivot_part: &str,
    cache_id: Option<&str>,
) -> Result<Option<String>, Failure> {
    crate::pivot::resolve_cache_part(
        &mut EditorParts {
            editor,
            entries: None,
        },
        pivot_part,
        cache_id,
    )
}

fn resolve_records_part(
    editor: &mut Editor,
    cache_part: &str,
    cache_id: Option<&str>,
) -> Result<Option<String>, Failure> {
    crate::pivot::resolve_records_part(
        &mut EditorParts {
            editor,
            entries: None,
        },
        cache_part,
        cache_id,
    )
}

/// The rectangle a pivot table's own location states.
fn pivot_location(info: &ParsedPivot) -> Option<Rect> {
    info.location
        .as_deref()
        .and_then(|reference| reference_rect(reference.trim()))
}

/// The cache a pivot part names: its part, its readable definition when the engine can read it,
/// and the source sheet the definition states even when it cannot.
struct LoadedCache {
    part: Option<String>,
    cache: Option<PivotCache>,
    sheet: Option<String>,
}

fn load_cache_for(
    editor: &mut Editor,
    pivot_part: &str,
    info: &ParsedPivot,
) -> Result<LoadedCache, Failure> {
    let Some(cache_part) = resolve_cache_part(editor, pivot_part, info.cache_id.as_deref())? else {
        return Ok(LoadedCache {
            part: None,
            cache: None,
            sheet: None,
        });
    };
    let Some(xml_text) = editor.scan(&cache_part)? else {
        return Ok(LoadedCache {
            part: Some(cache_part),
            cache: None,
            sheet: None,
        });
    };
    let parsed = if editor.is_text(&cache_part) {
        parse_cache(xml_text.as_bytes())
    } else {
        ParsedCache::default()
    };
    let sheet = parsed.sheet.clone();
    if !parsed.readable {
        return Ok(LoadedCache {
            part: Some(cache_part),
            cache: None,
            sheet,
        });
    }
    let records = resolve_records_part(editor, &cache_part, info.cache_id.as_deref())?;
    Ok(LoadedCache {
        part: Some(cache_part.clone()),
        cache: Some(PivotCache {
            part: cache_part,
            records,
            parsed,
        }),
        sheet,
    })
}

fn sheet_pivot_parts(editor: &mut Editor, sheet_part: &str) -> Result<Vec<String>, Failure> {
    let rels_part = rels_part_for(sheet_part);
    let Some(rels_text) = editor.read(&rels_part)? else {
        return Ok(Vec::new());
    };
    let base = part_directory(sheet_part);
    let mut parts = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for relation in opc::relationships(&rels_text) {
        if relation.external || !relation.kind.ends_with(REL_PIVOT_TABLE) {
            continue;
        }
        let part = resolve_part(base, &relation.target);
        if part.starts_with(XLSX_PIVOT_TABLES_PREFIX) && seen.insert(part.clone()) {
            parts.push(part);
        }
    }
    Ok(parts)
}

fn collect_owned_pivots(
    editor: &mut Editor,
    sheet_name: &str,
    sheet_part: &str,
) -> Result<Vec<OwnedPivot>, Failure> {
    let mut out = Vec::new();
    for part in sheet_pivot_parts(editor, sheet_part)? {
        let info = read_pivot_info(editor, &part)?.unwrap_or_default();
        let LoadedCache {
            part: cache_part,
            cache,
            sheet: cache_sheet,
        } = load_cache_for(editor, &part, &info)?;
        out.push(OwnedPivot {
            sheet_name: sheet_name.to_string(),
            sheet_part: sheet_part.to_string(),
            part,
            info,
            cache_part,
            cache,
            cache_sheet,
        });
    }
    Ok(out)
}

struct OwnedPivot {
    sheet_name: String,
    sheet_part: String,
    part: String,
    info: ParsedPivot,
    cache_part: Option<String>,
    cache: Option<PivotCache>,
    cache_sheet: Option<String>,
}

impl OwnedPivot {
    /// The name the pivot answers by, derived from its part when it states none.
    fn name(&self) -> String {
        pivot_name_of(&self.part, &self.info)
    }
}

// ── the requested field layout ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
struct ValueSpec {
    field: String,
    aggregation: Aggregation,
}

/// The aggregation the vocabulary lists first, as an enum value.
fn default_aggregation_value() -> Aggregation {
    Aggregation::parse(&default_aggregation()).unwrap_or(Aggregation::Sum)
}

#[derive(Clone, Debug)]
struct FilterSpec {
    field: String,
    items: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
struct LayoutSpec {
    rows: Vec<String>,
    columns: Vec<String>,
    values: Vec<ValueSpec>,
    filters: Vec<FilterSpec>,
}

#[derive(Clone, Debug)]
struct RenderValue {
    field_idx: usize,
    field_name: String,
    aggregation: Aggregation,
    style: Option<usize>,
}

#[derive(Clone, Debug)]
struct RenderFilter {
    field_idx: usize,
    field_name: String,
    selected: Option<Vec<String>>,
}

struct RenderLayout {
    rows: Vec<usize>,
    columns: Vec<usize>,
    values: Vec<RenderValue>,
    filters: Vec<RenderFilter>,
}

fn parse_field_list(value: Option<&Value>, mark_key: &str) -> Result<Vec<String>, Failure> {
    let marks = &vocabulary().marks;
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item.as_str() {
                    Some(name) => out.push(name.to_string()),
                    None => {
                        return Err(Failure::usage(
                            marks.format(mark_key, &[("value", &stringified(value))]),
                        ));
                    }
                }
            }
            Ok(out)
        }
        Some(other) => Err(Failure::usage(
            marks.format(mark_key, &[("value", &stringified(Some(other)))]),
        )),
    }
}

fn parse_value_list(value: Option<&Value>) -> Result<Vec<ValueSpec>, Failure> {
    let marks = &vocabulary().marks;
    let default = default_aggregation_value();
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Value::Object(map) = item else {
                    return Err(Failure::usage(marks.format(
                        "edit_pivot_value_shape",
                        &[("value", &stringified(Some(item)))],
                    )));
                };
                refuse_unknown_properties(map, &["field", "aggregation"], "pivot value")?;
                let Some(field) = map.get("field").and_then(Value::as_str) else {
                    return Err(Failure::usage(marks.format(
                        "edit_pivot_value_shape",
                        &[("value", &stringified(Some(item)))],
                    )));
                };
                let aggregation = match map.get("aggregation").filter(|value| !value.is_null()) {
                    None => default,
                    Some(Value::String(raw)) => match Aggregation::parse(raw) {
                        Some(aggregation) => aggregation,
                        None => {
                            return Err(Failure::usage(marks.format(
                                "edit_pivot_aggregation_unknown",
                                &[
                                    ("aggregation", &quoted(raw)),
                                    ("aggregations", &pivot_aggregations().join(", ")),
                                ],
                            )));
                        }
                    },
                    Some(other) => {
                        return Err(Failure::usage(marks.format(
                            "edit_pivot_aggregation_unknown",
                            &[
                                ("aggregation", &stringified(Some(other))),
                                ("aggregations", &pivot_aggregations().join(", ")),
                            ],
                        )));
                    }
                };
                out.push(ValueSpec {
                    field: field.to_string(),
                    aggregation,
                });
            }
            Ok(out)
        }
        Some(other) => Err(Failure::usage(marks.format(
            "edit_pivot_values_list",
            &[("value", &stringified(Some(other)))],
        ))),
    }
}

fn parse_filter_list(value: Option<&Value>) -> Result<Vec<FilterSpec>, Failure> {
    let marks = &vocabulary().marks;
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::String(field) => out.push(FilterSpec {
                        field: field.clone(),
                        items: None,
                    }),
                    Value::Object(map) => {
                        refuse_unknown_properties(map, &["field", "items"], "pivot filter")?;
                        let Some(field) = map.get("field").and_then(Value::as_str) else {
                            return Err(Failure::usage(marks.format(
                                "edit_pivot_filter_shape",
                                &[("value", &stringified(Some(item)))],
                            )));
                        };
                        let selected = match map.get("items").filter(|value| !value.is_null()) {
                            None => None,
                            Some(Value::Array(list)) => {
                                let max = vocabulary().limits.pivot_selection_items_max;
                                let count = list.len();
                                if count > max {
                                    return Err(Failure::usage(marks.format(
                                        "edit_pivot_selection_max",
                                        &[("max", &max.to_string()), ("count", &count.to_string())],
                                    )));
                                }
                                let mut values = Vec::with_capacity(list.len());
                                for entry in list {
                                    values.push(super::super::scalar_text(
                                        entry,
                                        "a pivot filter item",
                                    )?);
                                }
                                Some(values)
                            }
                            Some(other) => {
                                return Err(Failure::usage(marks.format(
                                    "edit_pivot_items_shape",
                                    &[("value", &stringified(Some(other)))],
                                )));
                            }
                        };
                        out.push(FilterSpec {
                            field: field.to_string(),
                            items: selected,
                        });
                    }
                    other => {
                        return Err(Failure::usage(marks.format(
                            "edit_pivot_filter_shape",
                            &[("value", &stringified(Some(other)))],
                        )));
                    }
                }
            }
            Ok(out)
        }
        Some(other) => Err(Failure::usage(marks.format(
            "edit_pivot_filters_list",
            &[("value", &stringified(Some(other)))],
        ))),
    }
}

fn parse_layout_request(edit: &Value, require_layout: bool) -> Result<LayoutSpec, Failure> {
    let marks = &vocabulary().marks;
    if require_layout {
        for key in ["rows", "columns", "values"] {
            if edit.get(key).is_none_or(Value::is_null) {
                return Err(Failure::usage(
                    marks.get("edit_pivot_layout_missing").to_string(),
                ));
            }
        }
    }
    let rows = parse_field_list(edit.get("rows"), "edit_pivot_rows_list")?;
    let columns = parse_field_list(edit.get("columns"), "edit_pivot_columns_list")?;
    let values = parse_value_list(edit.get("values"))?;
    let filters = parse_filter_list(edit.get("filters"))?;
    let count = rows.len() + columns.len() + values.len() + filters.len();
    let max = vocabulary().limits.pivot_fields_max;
    if count > max {
        return Err(Failure::usage(marks.format(
            "edit_pivot_fields_max",
            &[("max", &max.to_string()), ("count", &count.to_string())],
        )));
    }
    if rows.is_empty() && columns.is_empty() && values.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_pivot_fields_none").to_string(),
        ));
    }
    Ok(LayoutSpec {
        rows,
        columns,
        values,
        filters,
    })
}

// ── the source range and its values ───────────────────────────────────────────────────────────

struct SourceSheet {
    name: String,
    part: String,
    rect: Rect,
    label: String,
}

struct SourceData {
    fields: Vec<String>,
    records: Vec<Vec<CellValue>>,
}

fn split_source(text: &str) -> (Option<String>, String) {
    let trimmed = text.trim();
    if trimmed.starts_with('\'') {
        let mut closing = None;
        let mut iter = trimmed.char_indices().peekable();
        iter.next();
        while let Some((index, character)) = iter.next() {
            if character == '\'' {
                if iter.peek().is_some_and(|(_, next)| *next == '\'') {
                    iter.next();
                } else {
                    closing = Some(index);
                    break;
                }
            }
        }
        if let Some(index) = closing {
            let qualifier = &trimmed[..=index];
            let rest = trimmed[index + 1..].trim_start();
            if let Some(range) = rest.strip_prefix('!') {
                return (
                    Some(super::refs::unquote_sheet(qualifier)),
                    range.trim().to_string(),
                );
            }
            return (None, trimmed.to_string());
        }
    }
    if let Some(at) = trimmed.rfind('!') {
        let qualifier = trimmed[..at].trim();
        let range = trimmed[at + 1..].trim();
        let sheet = if qualifier.starts_with('\'') {
            super::refs::unquote_sheet(qualifier)
        } else {
            qualifier.to_string()
        };
        return (Some(sheet), range.to_string());
    }
    (None, trimmed.to_string())
}

fn parse_source_spec(
    editor: &mut Editor,
    default_sheet: &SheetRef,
    value: Option<&Value>,
) -> Result<SourceSheet, Failure> {
    let marks = &vocabulary().marks;
    let Some(raw) = value.and_then(Value::as_str).map(str::trim) else {
        return Err(Failure::usage(
            marks.get("edit_pivot_source_missing").to_string(),
        ));
    };
    if raw.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_pivot_source_missing").to_string(),
        ));
    }
    let (sheet_name, range_text) = split_source(raw);
    if sheet_name
        .as_deref()
        .is_some_and(|name| name.trim().is_empty())
    {
        return Err(Failure::usage(
            marks.get("edit_pivot_source_missing").to_string(),
        ));
    }
    let (name, part) = match sheet_name.as_deref() {
        Some(name) => {
            let resolved = super::sheet_part(editor, Some(name))?;
            (resolved.name, resolved.part)
        }
        None => (default_sheet.name.clone(), default_sheet.part.clone()),
    };
    let cleaned = range_text.replace('$', "");
    let rect = grid_rect(Some(&Value::String(cleaned))).map_err(Failure::usage)?;
    let label = rect_label(&rect);
    Ok(SourceSheet {
        name,
        part,
        rect,
        label,
    })
}

fn check_source_limits(rect: &Rect, label: &str) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let records = rect.last_row.saturating_sub(rect.first_row);
    let max_records = vocabulary().limits.pivot_records_max;
    if records > u64::try_from(max_records).unwrap_or(u64::MAX) {
        return Err(Failure::usage(marks.format(
            "edit_pivot_records_max",
            &[
                ("range", label),
                ("count", &records.to_string()),
                ("max", &max_records.to_string()),
            ],
        )));
    }
    let columns = rect
        .last_column
        .saturating_sub(rect.first_column)
        .saturating_add(1);
    let rows = rect
        .last_row
        .saturating_sub(rect.first_row)
        .saturating_add(1);
    let cells = u64::try_from(columns)
        .unwrap_or(u64::MAX)
        .saturating_mul(rows);
    let max_cells = vocabulary().limits.pivot_source_cells_max;
    if cells > u64::try_from(max_cells).unwrap_or(u64::MAX) {
        return Err(Failure::usage(marks.format(
            "edit_pivot_source_cells_max",
            &[
                ("range", label),
                ("count", &cells.to_string()),
                ("max", &max_cells.to_string()),
            ],
        )));
    }
    Ok(())
}

fn computed_cell(sheet: Option<&SheetComputed>, column: usize, row: u64) -> CellValue {
    let Some(sheet) = sheet else {
        return CellValue::Empty;
    };
    let Ok(column_one) = u32::try_from(column.saturating_add(1)) else {
        return CellValue::Empty;
    };
    let Ok(row_one) = u32::try_from(row) else {
        return CellValue::Empty;
    };
    if let Some(cell) = sheet.cell(column_one, row_one) {
        // A formula the engine could not compute is a value that is not a number, whatever the file
        // cached for it: a count counts it and numeric aggregates leave it out.
        if cell.uncomputed.is_some() {
            return CellValue::Text(cell.formula.clone().unwrap_or_default());
        }
        if let Some(value) = cell.value.clone().or_else(|| cell.stated.clone()) {
            return crate::formula::Spill::shown(sheet.spill(column_one, row_one), &value)
                .scalar()
                .clone();
        }
    }
    for spill in &sheet.spills {
        let Some((first_column, first_row, last_column, last_row)) = spill.filled else {
            continue;
        };
        if column_one < first_column
            || column_one > last_column
            || row_one < first_row
            || row_one > last_row
        {
            continue;
        }
        if let Some(anchor) = sheet.cell(spill.anchor.0, spill.anchor.1)
            && let Some(CellValue::Array(array)) = &anchor.value
        {
            return crate::formula::Spill::element(
                array,
                (first_column, first_row),
                (column_one, row_one),
            )
            .scalar()
            .clone();
        }
    }
    CellValue::Empty
}

fn load_raw_cells(
    editor: &mut Editor,
    sheet_part: &str,
    rect: &Rect,
) -> Result<HashMap<(u64, usize), CellValue>, Failure> {
    let xml_text = editor.read(sheet_part)?.unwrap_or_default();
    let mut cells = HashMap::new();
    if xml_text.is_empty() {
        return Ok(cells);
    }
    let shared = super::cell::workbook_shared_strings(editor)?;
    let root_prefix = xml::root_prefix(&xml_text);
    let outer = xml::ScopeChain::default();
    for row in sheet_rows(&xml_text, sheet_part)? {
        if row.number < rect.first_row || row.number > rect.last_row {
            continue;
        }
        for cell in row_cells(&row, sheet_part)? {
            if cell.column < rect.first_column || cell.column > rect.last_column {
                continue;
            }
            let value = match super::cell::scalar(&cell.xml, &shared, &outer, &root_prefix)
                .map_err(|_| super::part_too_deep(sheet_part))?
            {
                super::cell::Scalar::Empty => CellValue::Empty,
                super::cell::Scalar::Number(number) => CellValue::Number(number),
                super::cell::Scalar::Text(text) => CellValue::Text(text),
                super::cell::Scalar::Bool(flag) => CellValue::Bool(flag),
                super::cell::Scalar::Error(text) => {
                    CellValue::Error(Error::from_literal(&text).unwrap_or(Error::Value))
                }
            };
            cells.insert((row.number, cell.column), value);
        }
    }
    Ok(cells)
}

fn load_source(
    editor: &mut Editor,
    computed: &Computed,
    sheet: &SourceSheet,
    given_fields: Option<&[String]>,
) -> Result<SourceData, Failure> {
    check_source_limits(&sheet.rect, &sheet.label)?;
    let computed_sheet = computed.sheet(&sheet.name);
    let raw = if computed_sheet.is_none_or(|computed| computed.cells.is_empty()) {
        Some(load_raw_cells(editor, &sheet.part, &sheet.rect)?)
    } else {
        None
    };
    let resolve = |column: usize, row: u64| {
        let value = computed_cell(computed_sheet, column, row);
        if matches!(value, CellValue::Empty) {
            raw.as_ref()
                .and_then(|cells| cells.get(&(row, column)).cloned())
                .unwrap_or(CellValue::Empty)
        } else {
            value
        }
    };
    let columns = sheet
        .rect
        .last_column
        .saturating_sub(sheet.rect.first_column)
        .saturating_add(1);
    let fields: Vec<String> = match given_fields {
        Some(fields) if !fields.is_empty() => fields.to_vec(),
        _ => (0..columns)
            .map(|offset| {
                let column = sheet.rect.first_column.saturating_add(offset);
                record_label(&resolve(column, sheet.rect.first_row))
            })
            .collect(),
    };
    let mut records = Vec::new();
    let mut row = sheet.rect.first_row.saturating_add(1);
    while row <= sheet.rect.last_row {
        let mut values = Vec::with_capacity(columns);
        for offset in 0..columns {
            let column = sheet.rect.first_column.saturating_add(offset);
            values.push(resolve(column, row));
        }
        records.push(values);
        row = row.saturating_add(1);
        if row == 0 {
            break;
        }
    }
    Ok(SourceData { fields, records })
}

fn distinct_values(records: &[Vec<CellValue>], field_idx: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for record in records {
        let Some(value) = record.get(field_idx) else {
            continue;
        };
        if matches!(value, CellValue::Empty) {
            continue;
        }
        let text = record_label(value);
        if seen.insert(text.clone()) {
            out.push(text);
        }
    }
    out
}

fn resolve_layout_for_source(
    layout: &LayoutSpec,
    source: &SourceData,
    source_sheet: &SourceSheet,
) -> Result<RenderLayout, Failure> {
    let marks = &vocabulary().marks;
    let fields = &source.fields;
    let find = |name: &str| fields.iter().position(|field| field == name);
    let missing = |name: &str| {
        Failure::usage(marks.format(
            "edit_pivot_field_unknown",
            &[
                ("range", &source_sheet.label),
                ("field", &quoted_name(name)),
                ("fields", &name_list(fields)),
            ],
        ))
    };
    let mut rows = Vec::with_capacity(layout.rows.len());
    for name in &layout.rows {
        rows.push(find(name).ok_or_else(|| missing(name))?);
    }
    let mut columns = Vec::with_capacity(layout.columns.len());
    for name in &layout.columns {
        columns.push(find(name).ok_or_else(|| missing(name))?);
    }
    let mut values = Vec::with_capacity(layout.values.len());
    for value in &layout.values {
        let field_idx = find(&value.field).ok_or_else(|| missing(&value.field))?;
        values.push(RenderValue {
            field_idx,
            field_name: fields
                .get(field_idx)
                .cloned()
                .unwrap_or_else(|| value.field.clone()),
            aggregation: value.aggregation,
            style: None,
        });
    }
    let mut filters = Vec::with_capacity(layout.filters.len());
    for filter in &layout.filters {
        let field_idx = find(&filter.field).ok_or_else(|| missing(&filter.field))?;
        let selected = match &filter.items {
            None => None,
            Some(items) => {
                let available = distinct_values(&source.records, field_idx);
                let shown_available = selection_text(available.iter().cloned());
                let mut chosen = Vec::with_capacity(items.len());
                for item in items {
                    let wanted = sentence_value(item.clone());
                    match selected_label(&available, &wanted) {
                        LabelMatch::Found(label) => chosen.push(label),
                        LabelMatch::Ambiguous => {
                            return Err(Failure::usage(marks.format(
                                "edit_pivot_item_ambiguous",
                                &[
                                    ("field", &quoted_name(&filter.field)),
                                    ("item", &quoted_name(item)),
                                    ("items", &shown_available),
                                ],
                            )));
                        }
                        LabelMatch::Unknown => {
                            return Err(Failure::usage(marks.format(
                                "edit_pivot_item_unknown",
                                &[
                                    ("field", &quoted_name(&filter.field)),
                                    ("item", &quoted_name(item)),
                                    ("items", &shown_available),
                                ],
                            )));
                        }
                    }
                }
                Some(chosen)
            }
        };
        filters.push(RenderFilter {
            field_idx,
            field_name: fields
                .get(field_idx)
                .cloned()
                .unwrap_or_else(|| filter.field.clone()),
            selected,
        });
    }
    Ok(RenderLayout {
        rows,
        columns,
        values,
        filters,
    })
}

// ── the displayed grid ────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
struct OutCell {
    value: CellValue,
    style: Option<usize>,
}

impl OutCell {
    fn empty() -> Self {
        Self {
            value: CellValue::Empty,
            style: None,
        }
    }

    fn text(text: String) -> Self {
        if text.is_empty() {
            Self::empty()
        } else {
            Self {
                value: CellValue::Text(text),
                style: None,
            }
        }
    }
}

struct DisplayGrid {
    cells: Vec<Vec<OutCell>>,
    first_header_row: usize,
    first_data_row: usize,
    first_data_col: usize,
}

impl DisplayGrid {
    fn width(&self) -> usize {
        self.cells.first().map_or(1, Vec::len)
    }

    fn height(&self) -> usize {
        self.cells.len().max(1)
    }
}

fn aggregate(
    records: &[Vec<CellValue>],
    indices: &[usize],
    field_idx: usize,
    aggregation: Aggregation,
) -> CellValue {
    for &record_idx in indices {
        if let Some(CellValue::Error(error)) = records
            .get(record_idx)
            .and_then(|record| record.get(field_idx))
        {
            return CellValue::Error(*error);
        }
    }
    let mut numbers: Vec<f64> = Vec::new();
    let mut nonempty = 0usize;
    for &record_idx in indices {
        let value = records
            .get(record_idx)
            .and_then(|record| record.get(field_idx))
            .cloned()
            .unwrap_or(CellValue::Empty);
        if !matches!(value, CellValue::Empty) {
            nonempty = nonempty.saturating_add(1);
        }
        if let CellValue::Number(number) = value {
            numbers.push(number);
        }
    }
    let count_u32 = u32::try_from(nonempty).unwrap_or(u32::MAX);
    let numbers_u32 = u32::try_from(numbers.len()).unwrap_or(u32::MAX);
    let answer = match aggregation {
        Aggregation::Sum => CellValue::Number(numbers.iter().sum()),
        Aggregation::Count => CellValue::Number(f64::from(count_u32)),
        Aggregation::CountNumbers => CellValue::Number(f64::from(numbers_u32)),
        Aggregation::Average => {
            if numbers.is_empty() {
                CellValue::Error(Error::Div0)
            } else {
                CellValue::Number(numbers.iter().sum::<f64>() / f64::from(numbers_u32))
            }
        }
        Aggregation::Minimum => {
            CellValue::Number(numbers.iter().copied().reduce(f64::min).unwrap_or(0.0))
        }
        Aggregation::Maximum => {
            CellValue::Number(numbers.iter().copied().reduce(f64::max).unwrap_or(0.0))
        }
        Aggregation::Product => {
            if numbers.is_empty() {
                CellValue::Number(0.0)
            } else {
                CellValue::Number(numbers.iter().product())
            }
        }
    };
    answer.sanitized()
}

fn keyed_records(
    records: &[Vec<CellValue>],
    filtered: &[usize],
    fields: &[usize],
) -> (Vec<Vec<String>>, Vec<usize>) {
    if fields.is_empty() {
        return (vec![Vec::new()], vec![0; filtered.len()]);
    }
    let mut raw_keys: Vec<Vec<String>> = Vec::new();
    let mut positions: HashMap<Vec<String>, usize> = HashMap::new();
    let mut raw_indices = Vec::with_capacity(filtered.len());
    for &record_idx in filtered {
        let record = records.get(record_idx);
        let key: Vec<String> = fields
            .iter()
            .map(|&field| {
                record
                    .and_then(|row| row.get(field))
                    .map(display_text)
                    .unwrap_or_default()
            })
            .collect();
        let index = if let Some(&index) = positions.get(&key) {
            index
        } else {
            let index = raw_keys.len();
            raw_keys.push(key.clone());
            positions.insert(key, index);
            index
        };
        raw_indices.push(index);
    }
    let mut ranks: Vec<Vec<usize>> = Vec::with_capacity(raw_keys.len());
    {
        let mut prefix_rank: HashMap<Vec<&str>, usize> = HashMap::new();
        for key in &raw_keys {
            let mut rank = Vec::with_capacity(key.len());
            for level in 0..key.len() {
                let prefix: Vec<&str> = key[..=level].iter().map(String::as_str).collect();
                let next = prefix_rank.len();
                rank.push(*prefix_rank.entry(prefix).or_insert(next));
            }
            ranks.push(rank);
        }
    }
    let mut order: Vec<usize> = (0..raw_keys.len()).collect();
    order.sort_by_key(|&index| &ranks[index]);
    let mut remap = vec![0usize; raw_keys.len()];
    let mut keys = Vec::with_capacity(raw_keys.len());
    for (new_index, &old_index) in order.iter().enumerate() {
        remap[old_index] = new_index;
        keys.push(raw_keys[old_index].clone());
    }
    let indices = raw_indices.into_iter().map(|old| remap[old]).collect();
    (keys, indices)
}

/// Refuse a displayed grid whose cells would exceed the vocabulary's bound.
fn check_display_size(count: usize) -> Result<(), Failure> {
    let max = vocabulary().limits.pivot_display_cells_max;
    if count > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_pivot_display_cells_max",
            &[("count", &count.to_string()), ("max", &max.to_string())],
        )));
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "the displayed grid, its headers, groups and grand totals are laid out in one pass"
)]
fn render_display(source: &SourceData, layout: &RenderLayout) -> Result<DisplayGrid, Failure> {
    let marks = &vocabulary().marks;
    let selected_sets: Vec<Option<HashSet<&str>>> = layout
        .filters
        .iter()
        .map(|filter| {
            filter
                .selected
                .as_ref()
                .map(|selected| selected.iter().map(String::as_str).collect())
        })
        .collect();
    let filtered: Vec<usize> = source
        .records
        .iter()
        .enumerate()
        .filter_map(|(record_idx, record)| {
            for (filter, selected) in layout.filters.iter().zip(&selected_sets) {
                if let Some(selected) = selected {
                    let text = record
                        .get(filter.field_idx)
                        .map(record_label)
                        .unwrap_or_default();
                    if !selected.contains(text.as_str()) {
                        return None;
                    }
                }
            }
            Some(record_idx)
        })
        .collect();
    let (rowkeys, row_of) = keyed_records(&source.records, &filtered, &layout.rows);
    let (colkeys, col_of) = keyed_records(&source.records, &filtered, &layout.columns);
    let rows_n = rowkeys.len();
    let cols_n = colkeys.len();
    let values_n = layout.values.len();
    check_display_size(rows_n.saturating_mul(cols_n))?;
    let mut groups: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); cols_n]; rows_n];
    let mut row_all: Vec<Vec<usize>> = vec![Vec::new(); rows_n];
    let mut col_all: Vec<Vec<usize>> = vec![Vec::new(); cols_n];
    let mut all: Vec<usize> = Vec::new();
    for (position, &record_idx) in filtered.iter().enumerate() {
        let row_idx = row_of[position];
        let col_idx = col_of[position];
        groups[row_idx][col_idx].push(record_idx);
        row_all[row_idx].push(record_idx);
        col_all[col_idx].push(record_idx);
        all.push(record_idx);
    }
    let page_rows = layout.filters.len();
    let first_header_row = page_rows.saturating_add(usize::from(page_rows > 0));
    let header_rows = if layout.columns.is_empty() {
        1
    } else {
        layout.columns.len().saturating_add(1)
    };
    let first_data_row = first_header_row.saturating_add(header_rows);
    let first_data_col = layout.rows.len();
    let data_cols = cols_n.saturating_mul(values_n);
    let grand_cols = if layout.columns.is_empty() {
        0
    } else {
        values_n
    };
    let mut width = first_data_col
        .saturating_add(data_cols)
        .saturating_add(grand_cols)
        .max(1);
    if layout
        .filters
        .iter()
        .any(|filter| filter.selected.is_some())
    {
        width = width.max(2);
    }
    let grand_row = usize::from(!layout.rows.is_empty());
    let height = first_data_row
        .saturating_add(rows_n)
        .saturating_add(grand_row)
        .max(1);
    check_display_size(height.saturating_mul(width))?;
    let mut cells = vec![vec![OutCell::empty(); width]; height];
    for (index, filter) in layout.filters.iter().enumerate() {
        if width > 0 {
            cells[index][0] = OutCell::text(filter.field_name.clone());
        }
        if width > 1
            && let Some(selected) = &filter.selected
        {
            cells[index][1] = OutCell::text(selected.join(", "));
        }
    }
    let value_header = |value: &RenderValue| {
        let word = marks.get(&aggregation_mark_key(value.aggregation.as_str()));
        marks.format(
            "pivot_value_item",
            &[("field", &value.field_name), ("aggregation", word)],
        )
    };
    let grand_total = marks.get("edit_pivot_grand_total");
    if layout.columns.is_empty() {
        let header_row = first_header_row;
        for (column, &field_idx) in layout.rows.iter().enumerate() {
            if column < width {
                cells[header_row][column] =
                    OutCell::text(source.fields.get(field_idx).cloned().unwrap_or_default());
            }
        }
        for (value_idx, value) in layout.values.iter().enumerate() {
            let column = first_data_col.saturating_add(value_idx);
            if column < width {
                cells[header_row][column] = OutCell::text(value_header(value));
            }
        }
    } else {
        for (level, _) in layout.columns.iter().enumerate() {
            for (col_idx, key) in colkeys.iter().enumerate() {
                let item = key.get(level).cloned().unwrap_or_default();
                if item.is_empty() {
                    continue;
                }
                for value_idx in 0..values_n {
                    let column = first_data_col
                        .saturating_add(col_idx.saturating_mul(values_n))
                        .saturating_add(value_idx);
                    if column < width {
                        cells[first_header_row.saturating_add(level)][column] =
                            OutCell::text(item.clone());
                    }
                }
            }
        }
        let header_row = first_header_row.saturating_add(layout.columns.len());
        if header_row < height {
            for (column, &field_idx) in layout.rows.iter().enumerate() {
                if column < width {
                    cells[header_row][column] =
                        OutCell::text(source.fields.get(field_idx).cloned().unwrap_or_default());
                }
            }
            for col_idx in 0..cols_n {
                for (value_idx, value) in layout.values.iter().enumerate() {
                    let column = first_data_col
                        .saturating_add(col_idx.saturating_mul(values_n))
                        .saturating_add(value_idx);
                    if column < width {
                        cells[header_row][column] = OutCell::text(value_header(value));
                    }
                }
            }
            for value_idx in 0..values_n {
                let column = first_data_col
                    .saturating_add(data_cols)
                    .saturating_add(value_idx);
                if column < width {
                    cells[header_row][column] = OutCell::text(grand_total.to_string());
                }
            }
        }
    }
    for (row_idx, key) in rowkeys.iter().enumerate() {
        let row = first_data_row.saturating_add(row_idx);
        if row >= height {
            break;
        }
        for column in 0..layout.rows.len() {
            if column < width && column < key.len() {
                cells[row][column] = OutCell::text(key[column].clone());
            }
        }
        for (col_idx, group) in groups[row_idx].iter().enumerate() {
            for (value_idx, value) in layout.values.iter().enumerate() {
                let column = first_data_col
                    .saturating_add(col_idx.saturating_mul(values_n))
                    .saturating_add(value_idx);
                if column < width {
                    let answer =
                        aggregate(&source.records, group, value.field_idx, value.aggregation);
                    cells[row][column] = OutCell {
                        value: answer,
                        style: value.style,
                    };
                }
            }
        }
        if !layout.columns.is_empty() {
            for (value_idx, value) in layout.values.iter().enumerate() {
                let column = first_data_col
                    .saturating_add(data_cols)
                    .saturating_add(value_idx);
                if column < width {
                    let answer = aggregate(
                        &source.records,
                        &row_all[row_idx],
                        value.field_idx,
                        value.aggregation,
                    );
                    cells[row][column] = OutCell {
                        value: answer,
                        style: value.style,
                    };
                }
            }
        }
    }
    if !layout.rows.is_empty() {
        let row = first_data_row.saturating_add(rows_n);
        if row < height {
            cells[row][0] = OutCell::text(grand_total.to_string());
            for (col_idx, indices) in col_all.iter().enumerate() {
                for (value_idx, value) in layout.values.iter().enumerate() {
                    let column = first_data_col
                        .saturating_add(col_idx.saturating_mul(values_n))
                        .saturating_add(value_idx);
                    if column < width {
                        let answer =
                            aggregate(&source.records, indices, value.field_idx, value.aggregation);
                        cells[row][column] = OutCell {
                            value: answer,
                            style: value.style,
                        };
                    }
                }
            }
            if !layout.columns.is_empty() {
                for (value_idx, value) in layout.values.iter().enumerate() {
                    let column = first_data_col
                        .saturating_add(data_cols)
                        .saturating_add(value_idx);
                    if column < width {
                        let answer =
                            aggregate(&source.records, &all, value.field_idx, value.aggregation);
                        cells[row][column] = OutCell {
                            value: answer,
                            style: value.style,
                        };
                    }
                }
            }
        }
    }
    Ok(DisplayGrid {
        cells,
        first_header_row,
        first_data_row,
        first_data_col,
    })
}

// ── carrying a source cell's number format onto the aggregates ───────────────────────────────

struct StyleRuntime {
    slot: Option<String>,
    loaded: bool,
    name: String,
    before: String,
    after: String,
}

impl StyleRuntime {
    fn new() -> Self {
        Self {
            slot: None,
            loaded: false,
            name: String::new(),
            before: String::new(),
            after: String::new(),
        }
    }

    fn load(&mut self, editor: &mut Editor) -> Result<(), Failure> {
        if self.loaded {
            return Ok(());
        }
        let (name, content) = styles::styles_source(editor, &mut self.slot)?;
        self.name = name;
        self.before = content.clone();
        self.after = content;
        self.loaded = true;
        Ok(())
    }

    fn finish(self, editor: &mut Editor) -> Result<(), Failure> {
        if self.loaded && self.before != self.after {
            styles::commit_styles(editor, &self.name, &self.before, &self.after)?;
        }
        Ok(())
    }

    fn num_fmt_at(&self, style_index: usize) -> Option<String> {
        let xfs = cell_xfs(&self.after);
        let xf = xfs.get(style_index)?;
        let open = xml::open_of_local(xf, "xf");
        let id = xml::attribute_value(open, "numFmtId")?;
        let id = xml::decoded_x_string(id);
        if id.is_empty() || id.as_ref() == "0" {
            None
        } else {
            Some(id.into_owned())
        }
    }

    fn carry(&mut self, num_fmt_id: &str) -> Result<usize, Failure> {
        let xfs = cell_xfs(&self.after);
        if let Some(index) = xfs.iter().position(|xf| xf_matches_default(xf, num_fmt_id)) {
            return Ok(index);
        }
        let entry = format!(
            r#"<xf numFmtId="{}" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
            escaped_x_string_attribute(num_fmt_id)
        );
        let found = xml::writable_element(&self.after, "cellXfs", "the styles part")?;
        let Some(span) = found else {
            let default = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#;
            let element = format!(r#"<cellXfs count="2">{default}{entry}</cellXfs>"#);
            let inserted = styles::insert_styles_child(&self.after, "cellXfs", &element)?;
            self.after = inserted;
            return Ok(1);
        };
        let Some(parts) = xml::element_parts_local(&span.text, "cellXfs") else {
            return Err(Failure::engine());
        };
        let index = xfs.len();
        let new_text = if xfs.is_empty() {
            let default = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#;
            let open = xml::set_xml_attribute(&parts.open, "count", Some("2"));
            format!("{open}{default}{entry}</cellXfs>")
        } else {
            let count = xfs.len().saturating_add(1);
            let open = xml::set_xml_attribute(&parts.open, "count", Some(&count.to_string()));
            format!("{open}{}{entry}</cellXfs>", parts.body)
        };
        self.after = format!(
            "{}{new_text}{}",
            &self.after[..span.start],
            &self.after[span.end..]
        );
        Ok(index)
    }
}

fn cell_xfs(styles: &str) -> Vec<String> {
    let Some((start, end)) = root_child_span(styles, "cellXfs") else {
        return Vec::new();
    };
    let block = &styles[start..end];
    let outer_layers = [xml::root_open_layer(styles)];
    let prefix = xml::root_prefix(styles);
    xml::child_element_spans_in_scope(block, "cellXfs", "xf", &outer_layers, SPREADSHEET, &prefix)
        .into_iter()
        .map(|(start, end)| block[start..end].to_string())
        .collect()
}

fn xf_matches_default(xf: &str, num_fmt_id: &str) -> bool {
    let open = xml::open_of_local(xf, "xf");
    let mut number_format = None;
    let mut apply = None;
    for (attribute, raw) in xml::attributes(open) {
        let local = attribute.rsplit(':').next().unwrap_or(attribute.as_str());
        let value = xml::decoded_x_string(&raw);
        match local {
            "numFmtId" => number_format = Some(value.into_owned()),
            "fontId" | "fillId" | "borderId" | "xfId" => {
                if value.as_ref() != "0" {
                    return false;
                }
            }
            "applyNumberFormat" => apply = Some(value.into_owned()),
            _ => return false,
        }
    }
    if number_format.as_deref() != Some(num_fmt_id) {
        return false;
    }
    if !matches!(apply.as_deref(), None | Some("1" | "true")) {
        return false;
    }
    xml::element_parts_local(xf, "xf").is_some_and(|parts| parts.body.trim().is_empty())
}

fn carry_source_styles(
    editor: &mut Editor,
    runtime: &mut StyleRuntime,
    sheet_part: &str,
    rect: &Rect,
    value_columns: &[usize],
) -> Result<Vec<Option<usize>>, Failure> {
    let mut candidates: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for &column in value_columns {
        candidates.entry(column).or_default();
    }
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let sheet_xml = editor.read(sheet_part)?.unwrap_or_default();
    if !sheet_xml.is_empty() {
        let rows = sheet_rows(&sheet_xml, sheet_part)?;
        for row in rows {
            if row.number <= rect.first_row || row.number > rect.last_row {
                continue;
            }
            for cell in row_cells(&row, sheet_part)? {
                if cell.column < rect.first_column || cell.column > rect.last_column {
                    continue;
                }
                let offset = cell.column.saturating_sub(rect.first_column);
                if let Some(slot) = candidates.get_mut(&offset)
                    && let Some(style) = style_of(&cell.xml)
                {
                    slot.push(style);
                }
            }
        }
    }
    if candidates.values().all(Vec::is_empty) {
        return Ok(vec![None; value_columns.len()]);
    }
    runtime.load(editor)?;
    let mut formats: Vec<Option<String>> = Vec::with_capacity(value_columns.len());
    for &column in value_columns {
        let format = candidates
            .get(&column)
            .into_iter()
            .flatten()
            .filter_map(|style| style.parse::<usize>().ok())
            .find_map(|index| runtime.num_fmt_at(index));
        formats.push(format);
    }
    let mut result = Vec::with_capacity(value_columns.len());
    for format in formats {
        match format {
            Some(id) => result.push(Some(runtime.carry(&id)?)),
            None => result.push(None),
        }
    }
    Ok(result)
}

// ── writing displayed cells back into the worksheet ───────────────────────────────────────────

fn out_cell_xml(
    reference: &str,
    value: &CellValue,
    style: Option<usize>,
    prefix: &str,
) -> Option<String> {
    let style_attr = style.map_or_else(String::new, |index| format!(" s=\"{index}\""));
    let scalar = match value {
        CellValue::Empty => return None,
        CellValue::Number(number) => super::CellScalar::Number(js_number(*number)),
        CellValue::Text(text) => super::CellScalar::Text(text),
        CellValue::Bool(flag) => super::CellScalar::Bool(*flag),
        CellValue::Error(error) => super::CellScalar::Error(error.literal()),
        CellValue::Array(array) => {
            return out_cell_xml(reference, array.get(1, 1), style, prefix);
        }
    };
    Some(xml::qualify_elements(
        prefix,
        &super::scalar_cell_xml(reference, &style_attr, &scalar),
    ))
}

fn apply_grid_row(
    row: &SheetRow,
    cells: &[super::SheetCell],
    desired: &BTreeMap<usize, String>,
    rect: &Rect,
) -> (String, bool) {
    if cells.is_empty() {
        let mut added = String::new();
        for column in rect.first_column..=rect.last_column {
            if let Some(cell) = desired.get(&column) {
                added.push_str(cell);
            }
        }
        if added.is_empty() {
            return (row.xml.clone(), false);
        }
        let Some(parts) = xml::element_parts_local(&row.xml, super::ROW) else {
            return (row.xml.clone(), false);
        };
        let name = xml::first_tag_name(&row.xml).unwrap_or(super::ROW);
        return (
            format!("{}{}{added}</{name}>", parts.open, parts.body),
            true,
        );
    }
    let mut out = String::with_capacity(row.xml.len());
    let mut copied = 0usize;
    let mut next_target = rect.first_column;
    let mut changed = false;
    for found in cells {
        let mut column = next_target;
        while column <= rect.last_column && column < found.column {
            if let Some(cell) = desired.get(&column) {
                out.push_str(&row.xml[copied..found.start]);
                out.push_str(cell);
                copied = found.start;
                changed = true;
            }
            column = column.saturating_add(1);
        }
        next_target = next_target.max(column);
        if found.column >= rect.first_column && found.column <= rect.last_column {
            out.push_str(&row.xml[copied..found.start]);
            let replacement = match desired.get(&found.column) {
                Some(cell) => cell.clone(),
                None => emptied_cell(&found.xml),
            };
            if replacement != found.xml {
                changed = true;
            }
            out.push_str(&replacement);
            copied = found.end;
            if next_target <= found.column {
                next_target = found.column.saturating_add(1);
            }
        }
    }
    let close = xml::element_edges_local(&row.xml, super::ROW)
        .and_then(|edges| edges.close)
        .unwrap_or(row.xml.len());
    if next_target <= rect.last_column {
        out.push_str(&row.xml[copied..close]);
        copied = close;
        for column in next_target..=rect.last_column {
            if let Some(cell) = desired.get(&column) {
                out.push_str(cell);
                changed = true;
            }
        }
    }
    if !changed {
        return (row.xml.clone(), false);
    }
    out.push_str(&row.xml[copied..]);
    (out, changed)
}

fn apply_grid(
    sheet: &str,
    part: &str,
    rect: &Rect,
    grid: &DisplayGrid,
) -> Result<(String, bool), Failure> {
    let prefix = xml::root_prefix(sheet);
    let rows = sheet_rows(sheet, part)?;
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    let mut present = BTreeSet::new();
    let mut changed = false;
    for row in &rows {
        present.insert(row.number);
        if row.number < rect.first_row || row.number > rect.last_row {
            continue;
        }
        let offset =
            usize::try_from(row.number.saturating_sub(rect.first_row)).unwrap_or(usize::MAX);
        if offset >= grid.cells.len() {
            continue;
        }
        let mut desired = BTreeMap::new();
        let grid_row = &grid.cells[offset];
        for column in rect.first_column..=rect.last_column {
            let column_offset = column.saturating_sub(rect.first_column);
            let Some(cell) = grid_row.get(column_offset) else {
                continue;
            };
            if matches!(cell.value, CellValue::Empty) {
                continue;
            }
            let reference = format!("{}{}", column_letters(column), row.number);
            if let Some(cell_xml) = out_cell_xml(&reference, &cell.value, cell.style, &prefix) {
                desired.insert(column, cell_xml);
            }
        }
        let cells = row_cells(row, part)?;
        let (built, row_changed) = apply_grid_row(row, &cells, &desired, rect);
        if row_changed {
            out.push_str(&sheet[copied..row.start]);
            out.push_str(&built);
            copied = row.end;
            changed = true;
        }
    }
    out.push_str(&sheet[copied..]);
    let row_name = xml::qualified_local(&prefix, super::ROW);
    let mut missing: Vec<(u64, String)> = Vec::new();
    for number in rect.first_row..=rect.last_row {
        if present.contains(&number) {
            continue;
        }
        let offset = usize::try_from(number.saturating_sub(rect.first_row)).unwrap_or(usize::MAX);
        if offset >= grid.cells.len() {
            continue;
        }
        let grid_row = &grid.cells[offset];
        let mut cells_xml = String::new();
        for column in rect.first_column..=rect.last_column {
            let column_offset = column.saturating_sub(rect.first_column);
            let Some(cell) = grid_row.get(column_offset) else {
                continue;
            };
            if matches!(cell.value, CellValue::Empty) {
                continue;
            }
            let reference = format!("{}{number}", column_letters(column));
            if let Some(cell_xml) = out_cell_xml(&reference, &cell.value, cell.style, &prefix) {
                cells_xml.push_str(&cell_xml);
            }
        }
        if cells_xml.is_empty() {
            continue;
        }
        missing.push((
            number,
            format!("<{row_name} r=\"{number}\">{cells_xml}</{row_name}>"),
        ));
        changed = true;
    }
    let written = if missing.is_empty() {
        out
    } else {
        insert_rows(&out, &missing, part)?
    };
    let widened = super::widen_dimension_rect(&written, rect, part)?.unwrap_or(written);
    let changed = changed || widened != sheet;
    Ok((widened, changed))
}

fn clear_sheet_rect(
    editor: &mut Editor,
    sheet_part: &str,
    sheet_name: &str,
    rect: &Rect,
) -> Result<bool, Failure> {
    let mut any = false;
    super::sheet_edit(editor, sheet_part, sheet_name, |xml_text, editor| {
        let rows = sheet_rows(xml_text, sheet_part)?;
        let (cleared, cleared_any) = clear_cells_in_rect(xml_text, &rows, rect, sheet_part)?;
        any = cleared_any;
        if cleared_any {
            editor.mark_display_changed();
        }
        Ok(cleared)
    })?;
    Ok(any)
}

fn apply_pivot_display(
    editor: &mut Editor,
    sheet_part: &str,
    sheet_name: &str,
    old_rect: Option<&Rect>,
    new_rect: &Rect,
    grid: &DisplayGrid,
) -> Result<(), Failure> {
    super::sheet_edit(editor, sheet_part, sheet_name, |xml_text, editor| {
        let (cleared, cleared_any) = if let Some(old_rect) = old_rect {
            let rows = sheet_rows(xml_text, sheet_part)?;
            clear_cells_in_rect(xml_text, &rows, old_rect, sheet_part)?
        } else {
            (xml_text.to_string(), false)
        };
        let (written, wrote) = apply_grid(&cleared, sheet_part, new_rect, grid)?;
        if cleared_any || wrote {
            editor.mark_cells();
        }
        Ok(written)
    })
}

fn display_rect(
    anchor_row: u64,
    anchor_column: usize,
    grid: &DisplayGrid,
) -> Result<Rect, Failure> {
    let marks = &vocabulary().marks;
    let height = u64::try_from(grid.height()).unwrap_or(u64::MAX);
    let width = grid.width();
    let last_row = anchor_row.saturating_add(height.saturating_sub(1));
    let last_column = anchor_column.saturating_add(width.saturating_sub(1));
    let row_max = super::sheet_row_max();
    if anchor_row < 1 || last_row > row_max {
        return Err(Failure::usage(marks.format(
            "edit_address_row",
            &[
                ("what", "a pivot table"),
                ("value", &format!("{anchor_row}")),
                ("max", &row_max.to_string()),
            ],
        )));
    }
    let column_max = super::sheet_column_max();
    if anchor_column >= column_max || last_column >= column_max {
        return Err(Failure::usage(marks.format(
            "edit_address_column",
            &[
                ("what", "a pivot table"),
                ("value", &column_letters(anchor_column)),
                ("last", &super::last_column_name()),
            ],
        )));
    }
    Ok(Rect {
        first_row: anchor_row,
        last_row,
        first_column: anchor_column,
        last_column,
    })
}

fn old_outside_new(old: &Rect, new: &Rect) -> Vec<Rect> {
    let mut out = Vec::new();
    if old.last_row > new.last_row {
        let first_row = old.first_row.max(new.last_row.saturating_add(1));
        if first_row <= old.last_row {
            out.push(Rect {
                first_row,
                last_row: old.last_row,
                first_column: old.first_column,
                last_column: old.last_column,
            });
        }
    }
    if old.last_column > new.last_column {
        let first_column = old.first_column.max(new.last_column.saturating_add(1));
        let last_row = old.last_row.min(new.last_row);
        if first_column <= old.last_column && old.first_row <= last_row {
            out.push(Rect {
                first_row: old.first_row,
                last_row,
                first_column,
                last_column: old.last_column,
            });
        }
    }
    out
}

fn cell_children<'a>(cell: &'a str, child: &str) -> Vec<&'a str> {
    let Some(name) = xml::first_tag_name(cell) else {
        return Vec::new();
    };
    let local = xml::local_of(name);
    let prefix = xml::root_prefix(cell);
    xml::child_element_spans_in_scope(cell, local, child, &[], SPREADSHEET, &prefix)
        .into_iter()
        .map(|(start, end)| &cell[start..end])
        .collect()
}

fn cell_holds_value(cell: &str) -> bool {
    if !cell_children(cell, "f").is_empty() {
        return true;
    }
    if let Some(value) = cell_children(cell, "v").first()
        && xml::element_body_text(value, "v").is_some_and(|text| !text.is_empty())
    {
        return true;
    }
    if let Some(inline) = cell_children(cell, "is").first() {
        for found in cell_children(inline, "t") {
            if xml::element_body_text(found, "t").is_some_and(|text| !text.is_empty()) {
                return true;
            }
        }
    }
    false
}

fn union_rect(current: Option<Rect>, other: Rect) -> Rect {
    match current {
        Some(existing) => Rect {
            first_row: existing.first_row.min(other.first_row),
            last_row: existing.last_row.max(other.last_row),
            first_column: existing.first_column.min(other.first_column),
            last_column: existing.last_column.max(other.last_column),
        },
        None => other,
    }
}

fn occupied_in_sheet(sheet_xml: &str, sheet_part: &str, rect: &Rect) -> Result<bool, Failure> {
    if sheet_xml.is_empty() {
        return Ok(false);
    }
    for row in sheet_rows(sheet_xml, sheet_part)? {
        if row.number < rect.first_row || row.number > rect.last_row {
            continue;
        }
        for cell in row_cells(&row, sheet_part)? {
            if cell.column >= rect.first_column
                && cell.column <= rect.last_column
                && cell_holds_value(&cell.xml)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn growth_occupied(
    editor: &mut Editor,
    sheet_part: &str,
    old_rect: &Rect,
    new_rect: &Rect,
) -> Result<Option<Rect>, Failure> {
    let sheet_xml = editor.read(sheet_part)?.unwrap_or_default();
    if sheet_xml.is_empty() {
        return Ok(None);
    }
    let mut bound = None;
    for row in sheet_rows(&sheet_xml, sheet_part)? {
        if row.number < new_rect.first_row || row.number > new_rect.last_row {
            continue;
        }
        for cell in row_cells(&row, sheet_part)? {
            if cell.column < new_rect.first_column || cell.column > new_rect.last_column {
                continue;
            }
            let inside_old = row.number >= old_rect.first_row
                && row.number <= old_rect.last_row
                && cell.column >= old_rect.first_column
                && cell.column <= old_rect.last_column;
            if inside_old {
                continue;
            }
            if cell_holds_value(&cell.xml) {
                let point = Rect {
                    first_row: row.number,
                    last_row: row.number,
                    first_column: cell.column,
                    last_column: cell.column,
                };
                bound = Some(union_rect(bound, point));
            }
        }
    }
    Ok(bound)
}

// ── pivot and cache part text ────────────────────────────────────────────────────────────────

/// The schema order of a pivot table definition's children.
const PIVOT_TABLE_ORDER: &[&str] = &[
    "location",
    "pivotFields",
    "rowFields",
    "rowItems",
    "colFields",
    "colItems",
    "pageFields",
    "pageItems",
    "dataFields",
    "formats",
    "chartFormats",
    "pivotHierarchies",
    "filters",
    "pivotTableStyleInfo",
    "extLst",
];

/// The schema order of a pivot cache definition's children.
const CACHE_DEFINITION_ORDER: &[&str] = &[
    "cacheSource",
    "cacheFields",
    "cacheHierarchies",
    "kpis",
    "tupleCache",
    "calculatedItems",
    "calculatedMembers",
    "dimensions",
    "measureGroups",
    "maps",
    "extLst",
];

/// The spreadsheet namespace name a scoped walk matches.
const SPREADSHEET: &str = "spreadsheetml";

fn axis_for(layout: &RenderLayout, index: usize) -> Option<&'static str> {
    if layout.rows.contains(&index) {
        Some("axisRow")
    } else if layout.columns.contains(&index) {
        Some("axisCol")
    } else if layout
        .filters
        .iter()
        .any(|filter| filter.field_idx == index)
    {
        Some("axisPage")
    } else {
        None
    }
}

fn location_raw(rect: &Rect, grid: &DisplayGrid) -> String {
    format!(
        r#"<location ref="{}" firstHeaderRow="{}" firstDataRow="{}" firstDataCol="{}"/>"#,
        rect_label(rect),
        grid.first_header_row,
        grid.first_data_row,
        grid.first_data_col,
    )
}

fn update_location(element: &str, rect: &Rect, grid: &DisplayGrid) -> String {
    let element = xml::set_xml_attribute(element, "ref", Some(&rect_label(rect)));
    let element = xml::set_xml_attribute(
        &element,
        "firstHeaderRow",
        Some(&grid.first_header_row.to_string()),
    );
    let element = xml::set_xml_attribute(
        &element,
        "firstDataRow",
        Some(&grid.first_data_row.to_string()),
    );
    xml::set_xml_attribute(
        &element,
        "firstDataCol",
        Some(&grid.first_data_col.to_string()),
    )
}

/// One item of a cache field's shared items: its record XML and the label a filter compares.
struct SharedItem {
    xml: String,
    label: String,
}

#[expect(
    clippy::format_push_string,
    reason = "a pivot field's item list is assembled from its children"
)]
fn items_xml_for(labels: &[SharedItem], hidden: impl Fn(&str) -> bool) -> String {
    let mut body = String::new();
    for (index, item) in labels.iter().enumerate() {
        let hidden = if hidden(item.label.as_str()) {
            r#" h="1""#
        } else {
            ""
        };
        body.push_str(&format!(r#"<item x="{index}"{hidden}/>"#));
    }
    format!(r#"<items count="{}">{body}</items>"#, labels.len())
}

fn items_xml(selected: &[String], labels: &[SharedItem]) -> String {
    let selected: HashSet<&str> = selected.iter().map(String::as_str).collect();
    items_xml_for(labels, |label| !selected.contains(label))
}

fn items_xml_hiding(hidden: &HashSet<String>, labels: &[SharedItem]) -> String {
    items_xml_for(labels, |label| hidden.contains(label))
}

/// The labels hidden by the existing `items` child of `element` in the spreadsheet namespace,
/// mapped through the cache's previous shared-item labels; `None` when the element states no such
/// child.
fn existing_hidden_labels(
    element: &str,
    previous: &[String],
    outer_layers: &[Vec<(String, String)>],
    prefix: &str,
) -> Option<HashSet<String>> {
    let spans = xml::child_element_spans_in_scope(
        element,
        "pivotField",
        "items",
        outer_layers,
        SPREADSHEET,
        prefix,
    );
    let &(start, end) = spans.first()?;
    let items = &element[start..end];
    let mut items_outer = outer_layers.to_vec();
    items_outer.push(xml::namespace_layer(xml::open_of_local(
        element,
        "pivotField",
    )));
    let mut hidden = HashSet::new();
    for (item_start, item_end) in
        xml::child_element_spans_in_scope(items, "items", "item", &items_outer, SPREADSHEET, prefix)
    {
        let open = xml::open_of_local(&items[item_start..item_end], "item");
        if xml::attribute_value(open, "h") == Some("1")
            && let Some(index) =
                xml::attribute_value(open, "x").and_then(|x| x.trim().parse::<usize>().ok())
            && let Some(label) = previous.get(index)
        {
            hidden.insert(label.clone());
        }
    }
    Some(hidden)
}

fn pivot_field_xml(
    axis: Option<&str>,
    selected: Option<&[String]>,
    labels: &[SharedItem],
) -> String {
    let Some(selected) = selected else {
        return match axis {
            Some(axis) => format!(r#"<pivotField axis="{axis}" defaultSubtotal="0" showAll="0"/>"#),
            None => r#"<pivotField defaultSubtotal="0" showAll="0"/>"#.to_string(),
        };
    };
    let axis_attr = axis.map_or_else(String::new, |axis| format!(r#" axis="{axis}""#));
    format!(
        r#"<pivotField{axis_attr} defaultSubtotal="0" showAll="0" multipleItemSelectionAllowed="1">{}</pivotField>"#,
        items_xml(selected, labels)
    )
}

fn filter_selected(layout: &RenderLayout, index: usize) -> Option<&[String]> {
    layout
        .filters
        .iter()
        .find(|filter| filter.field_idx == index)
        .and_then(|filter| filter.selected.as_deref())
}

fn pivot_fields_raw(
    fields: &[String],
    layout: &RenderLayout,
    shared: &[Vec<SharedItem>],
) -> String {
    let mut body = String::new();
    for index in 0..fields.len() {
        let labels = shared.get(index).map(Vec::as_slice).unwrap_or_default();
        body.push_str(&pivot_field_xml(
            axis_for(layout, index),
            filter_selected(layout, index),
            labels,
        ));
    }
    format!(
        r#"<pivotFields count="{}">{body}</pivotFields>"#,
        fields.len()
    )
}

#[expect(
    clippy::format_push_string,
    reason = "a pivot part fragment is assembled from its children"
)]
fn index_fields_raw(container: &str, fields: &[usize]) -> String {
    let mut body = String::new();
    for field in fields {
        body.push_str(&format!(r#"<field x="{field}"/>"#));
    }
    format!(
        r#"<{container} count="{}">{body}</{container}>"#,
        fields.len()
    )
}

#[expect(
    clippy::format_push_string,
    reason = "a pivot part fragment is assembled from its children"
)]
fn page_fields_raw(filters: &[RenderFilter]) -> String {
    let mut body = String::new();
    for filter in filters {
        body.push_str(&format!(r#"<pageField fld="{}"/>"#, filter.field_idx));
    }
    format!(
        r#"<pageFields count="{}">{body}</pageFields>"#,
        filters.len()
    )
}

fn value_display_name(field_name: &str, aggregation: Aggregation) -> String {
    let marks = &vocabulary().marks;
    let word = marks.get(&aggregation_mark_key(aggregation.as_str()));
    marks.format(
        "pivot_value_item",
        &[("field", field_name), ("aggregation", word)],
    )
}

#[expect(
    clippy::format_push_string,
    reason = "a pivot part fragment is assembled from its children"
)]
fn data_fields_raw(values: &[RenderValue]) -> String {
    let mut body = String::new();
    for value in values {
        let display = value_display_name(&value.field_name, value.aggregation);
        let subtotal = aggregation_xml(value.aggregation.as_str());
        body.push_str(&format!(
            r#"<dataField name="{}" fld="{}" baseField="0" baseItem="0" subtotal="{}"/>"#,
            escaped_x_string_attribute(&display),
            value.field_idx,
            escaped_x_string_attribute(&subtotal),
        ));
    }
    format!(
        r#"<dataFields count="{}">{body}</dataFields>"#,
        values.len()
    )
}

fn shared_items_raw(items: &[SharedItem]) -> String {
    if items.is_empty() {
        "<sharedItems/>".to_string()
    } else {
        let body: String = items.iter().map(|item| item.xml.as_str()).collect();
        format!(
            r#"<sharedItems count="{}">{body}</sharedItems>"#,
            items.len()
        )
    }
}

fn cache_field_raw(field: &str, items: &[SharedItem]) -> String {
    format!(
        r#"<cacheField name="{}" numFmtId="0">{}</cacheField>"#,
        escaped_x_string_attribute(field),
        shared_items_raw(items),
    )
}

fn cache_fields_raw(fields: &[String], shared: &[Vec<SharedItem>]) -> String {
    let body: String = fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let items = shared.get(index).map(Vec::as_slice).unwrap_or_default();
            cache_field_raw(field, items)
        })
        .collect();
    format!(
        r#"<cacheFields count="{}">{body}</cacheFields>"#,
        fields.len()
    )
}

fn qualify(prefix: &str, raw: &str) -> String {
    xml::qualify_elements(prefix, raw)
}

#[expect(
    clippy::format_push_string,
    clippy::too_many_arguments,
    reason = "a pivot table definition is assembled from many small elements"
)]
fn build_pivot_table_xml(
    ns: &str,
    name: &str,
    cache_id: &str,
    fields: &[String],
    layout: &RenderLayout,
    shared: &[Vec<SharedItem>],
    rect: &Rect,
    grid: &DisplayGrid,
) -> String {
    let version = pivot_cache_version();
    let mut out = String::new();
    out.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    out.push_str(&format!(
        r#"<pivotTableDefinition xmlns="{ns}" name="{}" cacheId="{}" createdVersion="{}" updatedVersion="{}">"#,
        escaped_x_string_attribute(name),
        escaped_x_string_attribute(cache_id),
        escaped_x_string_attribute(version),
        escaped_x_string_attribute(version),
    ));
    out.push_str(&location_raw(rect, grid));
    out.push_str(&pivot_fields_raw(fields, layout, shared));
    if !layout.rows.is_empty() {
        out.push_str(&index_fields_raw("rowFields", &layout.rows));
    }
    if !layout.columns.is_empty() {
        out.push_str(&index_fields_raw("colFields", &layout.columns));
    }
    if !layout.filters.is_empty() {
        out.push_str(&page_fields_raw(&layout.filters));
    }
    if !layout.values.is_empty() {
        out.push_str(&data_fields_raw(&layout.values));
    }
    out.push_str("</pivotTableDefinition>");
    out
}

fn record_value_xml(value: &CellValue) -> String {
    match value {
        CellValue::Empty => "<m/>".to_string(),
        CellValue::Number(number) => format!(r#"<n v="{}"/>"#, js_number(*number)),
        CellValue::Text(text) => {
            format!(r#"<s v="{}"/>"#, escaped_x_string_attribute(text))
        }
        CellValue::Bool(flag) => format!(r#"<b v="{}"/>"#, u8::from(*flag)),
        CellValue::Error(error) => format!(r#"<e v="{}"/>"#, error.literal()),
        CellValue::Array(array) => record_value_xml(array.get(1, 1)),
    }
}

fn shared_items_for(records: &[Vec<CellValue>], field_count: usize) -> Vec<Vec<SharedItem>> {
    let mut shared: Vec<Vec<SharedItem>> = (0..field_count).map(|_| Vec::new()).collect();
    let mut seen: Vec<HashSet<String>> = vec![HashSet::new(); field_count];
    for record in records {
        for (field, value) in record.iter().enumerate().take(field_count) {
            if matches!(value, CellValue::Empty) {
                continue;
            }
            let xml = record_value_xml(value);
            if seen[field].insert(xml.clone()) {
                shared[field].push(SharedItem {
                    xml,
                    label: record_label(value),
                });
            }
        }
    }
    shared
}

fn build_cache_definition_xml(
    ns: &str,
    sheet_name: &str,
    reference: &str,
    fields: &[String],
    records: &[Vec<CellValue>],
    shared: &[Vec<SharedItem>],
) -> String {
    let version = pivot_cache_version();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheDefinition xmlns="{ns}" recordCount="{}" createdVersion="{}" refreshedVersion="{}" refreshOnLoad="0"><cacheSource type="worksheet"><worksheetSource ref="{}" sheet="{}"/></cacheSource>{}</pivotCacheDefinition>"#,
        records.len(),
        escaped_x_string_attribute(version),
        escaped_x_string_attribute(version),
        escaped_x_string_attribute(reference),
        escaped_x_string_attribute(sheet_name),
        cache_fields_raw(fields, shared),
    )
}

fn records_body_raw(records: &[Vec<CellValue>], shared: &[Vec<SharedItem>]) -> String {
    if records.is_empty() {
        return String::new();
    }
    let index: Vec<HashMap<&str, usize>> = shared
        .iter()
        .map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(at, item)| (item.xml.as_str(), at))
                .collect()
        })
        .collect();
    let mut body = String::new();
    for record in records {
        body.push_str("<r>");
        for (field, value) in record.iter().enumerate() {
            let item = record_value_xml(value);
            if matches!(value, CellValue::Empty) {
                body.push_str(&item);
            } else if let Some(&at) = index.get(field).and_then(|map| map.get(item.as_str())) {
                body.push_str(r#"<x v=""#);
                body.push_str(&at.to_string());
                body.push_str(r#""/>"#);
            } else {
                body.push_str(&item);
            }
        }
        body.push_str("</r>");
    }
    body
}

fn build_records_xml(ns: &str, records: &[Vec<CellValue>], shared: &[Vec<SharedItem>]) -> String {
    let body = records_body_raw(records, shared);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheRecords xmlns="{ns}" count="{}">{body}</pivotCacheRecords>"#,
        records.len()
    )
}

// ── surgical rewrite of existing pivot parts ──────────────────────────────────────────────────

/// The direct child `child` of `xml_text`'s root in the spreadsheet namespace, as a byte span.
fn root_child_span(xml_text: &str, child: &str) -> Option<(usize, usize)> {
    let prefix = xml::root_namespace_prefix(xml_text, SPREADSHEET)?;
    xml::root_child_in_scope(xml_text, child, SPREADSHEET, &prefix)
        .map(|span| (span.start, span.end))
}

/// `xml_text` with its root open tag replaced by `open`, or unchanged when it already reads so.
fn replace_root_open(xml_text: &str, root: &xml::RootElement<'_>, open: &str) -> String {
    if open == root.edges.open {
        return xml_text.to_string();
    }
    let root_start = root.edges.body_start.saturating_sub(root.edges.open.len());
    xml::replace_span(
        xml_text,
        (root_start, root_start.saturating_add(root.edges.open.len())),
        open,
    )
}

/// `xml_text` with its root child `child` replaced by `element`, or inserted in schema order when
/// absent; a self-closing root is opened first.
fn upsert_root_child(xml_text: &str, child: &str, order: &[&str], element: &str) -> String {
    let expanded = xml::paired_root(xml_text);
    let source = expanded.as_deref().unwrap_or(xml_text);
    if let Some((start, end)) = root_child_span(source, child) {
        return xml::replace_span(source, (start, end), element);
    }
    let Some(root) = xml::root_element(source) else {
        return source.to_string();
    };
    let Some(close) = root.edges.close else {
        return source.to_string();
    };
    let body = &source[root.edges.body_start..close];
    let new_body = xml::insert_ordered_child(body, child, element, order);
    xml::replace_span(source, (root.edges.body_start, close), &new_body)
}

fn remove_root_child(xml_text: &str, child: &str) -> String {
    let Some((start, end)) = root_child_span(xml_text, child) else {
        return xml_text.to_string();
    };
    xml::replace_span(xml_text, (start, end), "")
}

/// The `<pivotCache>` children of a workbook's `<pivotCaches>` block, as spans within `block`.
fn workbook_pivot_cache_spans(workbook: &str, block: &str) -> Vec<(usize, usize)> {
    let outer_layers = [xml::root_open_layer(workbook)];
    let prefix = xml::root_prefix(workbook);
    xml::child_element_spans_in_scope(
        block,
        "pivotCaches",
        "pivotCache",
        &outer_layers,
        SPREADSHEET,
        &prefix,
    )
}

/// The direct children of `container` outside the spreadsheet-namespace `skip_local` element, kept
/// raw in order.
fn container_extras(
    container: &str,
    local: &str,
    skip_local: &str,
    outer_layers: &[Vec<(String, String)>],
    prefix: &str,
) -> String {
    xml::direct_children_except_in_scope(
        container,
        local,
        skip_local,
        outer_layers,
        SPREADSHEET,
        prefix,
    )
    .into_iter()
    .map(|(start, end)| &container[start..end])
    .collect()
}

fn wrap_container(container: &str, local: &str, prefix: &str, count: usize, body: &str) -> String {
    if let Some(parts) = xml::element_parts_local(container, local) {
        let open = xml::set_xml_attribute(&parts.open, "count", Some(&count.to_string()));
        let name = xml::first_tag_name(container).unwrap_or(local);
        format!("{open}{body}</{name}>")
    } else {
        let name = xml::qualified_local(prefix, local);
        format!(r#"<{name} count="{count}">{body}</{name}>"#)
    }
}

fn existing_by_attribute(
    container: &str,
    container_local: &str,
    child_local: &str,
    attribute: &str,
    outer_layers: &[Vec<(String, String)>],
    prefix: &str,
) -> Vec<(String, String)> {
    xml::child_element_spans_in_scope(
        container,
        container_local,
        child_local,
        outer_layers,
        SPREADSHEET,
        prefix,
    )
    .into_iter()
    .map(|(start, end)| {
        let element = &container[start..end];
        let value = xml::attribute_value(xml::open_of_local(element, child_local), attribute)
            .unwrap_or_default()
            .to_string();
        (value, element.to_string())
    })
    .collect()
}

/// The cache-field labels a pivot field rewrite reads and writes, and the XML scope they live in.
struct FieldScope<'a> {
    labels: &'a [SharedItem],
    previous: &'a [String],
    outer_layers: &'a [Vec<(String, String)>],
    prefix: &'a str,
}

/// The pivot field element in container, with an existing items child kept in schema order.
fn pivot_field_from_existing(
    element: &str,
    axis: Option<&str>,
    selected: Option<&[String]>,
    clear_selection: bool,
    scope: &FieldScope<'_>,
) -> String {
    let open = xml::open_of_local(element, "pivotField");
    let old_axis = xml::attribute_value(open, "axis").map(str::to_string);
    let mut updated = element.to_string();
    if axis.is_some() && xml::attribute_value(open, "defaultSubtotal").is_none() {
        updated = xml::set_xml_attribute(&updated, "defaultSubtotal", Some("0"));
    }
    updated = xml::set_xml_attribute(&updated, "axis", axis);
    let was_page = old_axis.as_deref() == Some("axisPage");
    let old_hidden =
        existing_hidden_labels(&updated, scope.previous, scope.outer_layers, scope.prefix);
    if let Some(selected) = selected {
        updated = xml::set_xml_attribute(&updated, "multipleItemSelectionAllowed", Some("1"));
        updated = replace_or_remove_child(
            &updated,
            "items",
            Some(items_xml(selected, scope.labels)),
            scope.outer_layers,
            scope.prefix,
        );
    } else if was_page || axis == Some("axisPage") || clear_selection {
        updated = xml::set_xml_attribute(&updated, "multipleItemSelectionAllowed", None);
        updated =
            replace_or_remove_child(&updated, "items", None, scope.outer_layers, scope.prefix);
    } else if let Some(hidden) = old_hidden {
        updated = replace_or_remove_child(
            &updated,
            "items",
            (!scope.labels.is_empty()).then(|| items_xml_hiding(&hidden, scope.labels)),
            scope.outer_layers,
            scope.prefix,
        );
    }
    updated
}

fn replace_or_remove_child(
    element: &str,
    child: &str,
    replacement: Option<String>,
    outer_layers: &[Vec<(String, String)>],
    prefix: &str,
) -> String {
    let spans = xml::child_element_spans_in_scope(
        element,
        "pivotField",
        child,
        outer_layers,
        SPREADSHEET,
        prefix,
    );
    if let Some(&(start, end)) = spans.first() {
        return xml::replace_span(element, (start, end), replacement.as_deref().unwrap_or(""));
    }
    let Some(new) = replacement else {
        return element.to_string();
    };
    xml::append_child_element(element, "pivotField", &new).unwrap_or_else(|| element.to_string())
}

/// The labels and page-field membership an existing pivot table states for the field rewrite.
struct ExistingLayout<'a> {
    labels: &'a [Vec<String>],
    page_fields: HashSet<usize>,
}

/// The page-field indices an existing pivot table states, read before its fields are rewritten.
fn existing_page_field_indices(xml_text: &str) -> HashSet<usize> {
    let Some((start, end)) = root_child_span(xml_text, "pageFields") else {
        return HashSet::new();
    };
    let container = &xml_text[start..end];
    let spans = container_child_spans(xml_text, "pageFields", "pageField", container);
    spans
        .into_iter()
        .filter_map(|(start, end)| {
            let open = xml::open_of_local(&container[start..end], "pageField");
            xml::attribute_value(open, "fld").and_then(|value| value.trim().parse::<usize>().ok())
        })
        .collect()
}

fn existing_layout<'a>(xml_text: &str, labels: &'a [Vec<String>]) -> ExistingLayout<'a> {
    ExistingLayout {
        labels,
        page_fields: existing_page_field_indices(xml_text),
    }
}

fn rewrite_pivot_fields(
    container: &str,
    fields: &[String],
    layout: &RenderLayout,
    shared: &[Vec<SharedItem>],
    existing_layout: &ExistingLayout<'_>,
    prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> String {
    let existing = xml::child_element_spans_in_scope(
        container,
        "pivotFields",
        "pivotField",
        outer_layers,
        SPREADSHEET,
        prefix,
    );
    let mut field_outer = outer_layers.to_vec();
    field_outer.push(xml::namespace_layer(xml::open_of_local(
        container,
        "pivotFields",
    )));
    let mut body = String::new();
    let mut kept = 0usize;
    for (index, _) in fields.iter().enumerate() {
        let axis = axis_for(layout, index);
        let labels = shared.get(index).map(Vec::as_slice).unwrap_or_default();
        let selected = filter_selected(layout, index);
        let clear_selection = selected.is_none()
            && (layout
                .filters
                .iter()
                .any(|filter| filter.field_idx == index)
                || existing_layout.page_fields.contains(&index));
        let scope = FieldScope {
            labels,
            previous: existing_layout
                .labels
                .get(index)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            outer_layers: &field_outer,
            prefix,
        };
        let element = if let Some(&(start, end)) = existing.get(index) {
            pivot_field_from_existing(
                &container[start..end],
                axis,
                selected,
                clear_selection,
                &scope,
            )
        } else {
            qualify(prefix, &pivot_field_xml(axis, selected, labels))
        };
        body.push_str(&element);
        kept += 1;
    }
    body.push_str(&container_extras(
        container,
        "pivotFields",
        "pivotField",
        outer_layers,
        prefix,
    ));
    wrap_container(container, "pivotFields", prefix, kept, &body)
}

fn rewrite_index_container(
    container: &str,
    local: &str,
    fields: &[usize],
    prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> String {
    let existing = existing_by_attribute(container, local, "field", "x", outer_layers, prefix);
    let mut body = String::new();
    for field in fields {
        let key = field.to_string();
        let element = existing.iter().find(|(x, _)| *x == key).map_or_else(
            || qualify(prefix, &format!(r#"<field x="{field}"/>"#)),
            |(_, element)| element.clone(),
        );
        body.push_str(&element);
    }
    body.push_str(&container_extras(
        container,
        local,
        "field",
        outer_layers,
        prefix,
    ));
    wrap_container(container, local, prefix, fields.len(), &body)
}

fn rewrite_page_fields(
    container: &str,
    filters: &[RenderFilter],
    prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> String {
    let existing = existing_by_attribute(
        container,
        "pageFields",
        "pageField",
        "fld",
        outer_layers,
        prefix,
    );
    let mut body = String::new();
    for filter in filters {
        let key = filter.field_idx.to_string();
        let element = existing.iter().find(|(fld, _)| *fld == key).map_or_else(
            || {
                qualify(
                    prefix,
                    &format!(r#"<pageField fld="{}"/>"#, filter.field_idx),
                )
            },
            |(_, element)| {
                let element = xml::set_xml_attribute(element, "selectedItems", None);
                xml::set_xml_attribute(&element, "item", None)
            },
        );
        body.push_str(&element);
    }
    body.push_str(&container_extras(
        container,
        "pageFields",
        "pageField",
        outer_layers,
        prefix,
    ));
    wrap_container(container, "pageFields", prefix, filters.len(), &body)
}

fn rewrite_data_fields(
    container: &str,
    values: &[RenderValue],
    prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> String {
    let existing = existing_by_attribute(
        container,
        "dataFields",
        "dataField",
        "fld",
        outer_layers,
        prefix,
    );
    let mut body = String::new();
    let mut used = vec![false; existing.len()];
    for (position, value) in values.iter().enumerate() {
        let display = value_display_name(&value.field_name, value.aggregation);
        let subtotal = aggregation_xml(value.aggregation.as_str());
        let key = value.field_idx.to_string();
        let chosen = existing
            .iter()
            .enumerate()
            .find(|(at, (fld, _))| !used[*at] && *fld == key && *at == position)
            .or_else(|| {
                existing
                    .iter()
                    .enumerate()
                    .find(|(at, (fld, _))| !used[*at] && *fld == key)
            })
            .map(|(at, _)| at);
        let element = match chosen {
            Some(at) => {
                used[at] = true;
                let element = &existing[at].1;
                let element = xml::set_xml_attribute(
                    element,
                    "name",
                    Some(&escaped_x_string_attribute(&display)),
                );
                let element =
                    xml::set_xml_attribute(&element, "fld", Some(&value.field_idx.to_string()));
                xml::set_xml_attribute(
                    &element,
                    "subtotal",
                    Some(&escaped_x_string_attribute(&subtotal)),
                )
            }
            None => qualify(
                prefix,
                &format!(
                    r#"<dataField name="{}" fld="{}" baseField="0" baseItem="0" subtotal="{}"/>"#,
                    escaped_x_string_attribute(&display),
                    value.field_idx,
                    escaped_x_string_attribute(&subtotal),
                ),
            ),
        };
        body.push_str(&element);
    }
    body.push_str(&container_extras(
        container,
        "dataFields",
        "dataField",
        outer_layers,
        prefix,
    ));
    wrap_container(container, "dataFields", prefix, values.len(), &body)
}

fn rewrite_pivot_table_xml(
    xml_text: &str,
    fields: &[String],
    layout: &RenderLayout,
    shared: &[Vec<SharedItem>],
    previous: &[Vec<String>],
    rect: &Rect,
    grid: &DisplayGrid,
) -> String {
    let Some(root) = xml::root_element(xml_text) else {
        return xml_text.to_string();
    };
    let prefix = root
        .name
        .rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    let root_layer = xml::namespace_layer(root.edges.open);
    let outer_layers = [root_layer];
    let version = pivot_cache_version();
    let mut open = root.edges.open.to_string();
    if xml::attribute_value(&open, "createdVersion").is_none() {
        open = xml::set_xml_attribute(&open, "createdVersion", Some(version.as_str()));
    }
    if xml::attribute_value(&open, "updatedVersion").is_none() {
        open = xml::set_xml_attribute(&open, "updatedVersion", Some(version.as_str()));
    }
    let mut text = replace_root_open(xml_text, &root, &open);
    let location = match root_child_span(&text, "location") {
        Some((start, end)) => update_location(&text[start..end], rect, grid),
        None => qualify(&prefix, &location_raw(rect, grid)),
    };
    text = upsert_root_child(&text, "location", PIVOT_TABLE_ORDER, &location);
    let existing_layout = existing_layout(xml_text, previous);
    let pivot_fields = match root_child_span(&text, "pivotFields") {
        Some((start, end)) => rewrite_pivot_fields(
            &text[start..end],
            fields,
            layout,
            shared,
            &existing_layout,
            &prefix,
            &outer_layers,
        ),
        None => qualify(&prefix, &pivot_fields_raw(fields, layout, shared)),
    };
    text = upsert_root_child(&text, "pivotFields", PIVOT_TABLE_ORDER, &pivot_fields);
    for (name, fields_list) in [("rowFields", &layout.rows), ("colFields", &layout.columns)] {
        if fields_list.is_empty() {
            text = remove_root_child(&text, name);
        } else {
            let container = match root_child_span(&text, name) {
                Some((start, end)) => rewrite_index_container(
                    &text[start..end],
                    name,
                    fields_list,
                    &prefix,
                    &outer_layers,
                ),
                None => qualify(&prefix, &index_fields_raw(name, fields_list)),
            };
            text = upsert_root_child(&text, name, PIVOT_TABLE_ORDER, &container);
        }
    }
    if layout.filters.is_empty() {
        text = remove_root_child(&text, "pageFields");
    } else {
        let container = match root_child_span(&text, "pageFields") {
            Some((start, end)) => {
                rewrite_page_fields(&text[start..end], &layout.filters, &prefix, &outer_layers)
            }
            None => qualify(&prefix, &page_fields_raw(&layout.filters)),
        };
        text = upsert_root_child(&text, "pageFields", PIVOT_TABLE_ORDER, &container);
    }
    if layout.values.is_empty() {
        text = remove_root_child(&text, "dataFields");
    } else {
        let container = match root_child_span(&text, "dataFields") {
            Some((start, end)) => {
                rewrite_data_fields(&text[start..end], &layout.values, &prefix, &outer_layers)
            }
            None => qualify(&prefix, &data_fields_raw(&layout.values)),
        };
        text = upsert_root_child(&text, "dataFields", PIVOT_TABLE_ORDER, &container);
    }
    text
}

fn rewrite_cache_field(
    element: &str,
    items: &[SharedItem],
    prefix: &str,
    outer_layers: &[Vec<(String, String)>],
) -> String {
    let shared = qualify(prefix, &shared_items_raw(items));
    let spans = xml::child_element_spans_in_scope(
        element,
        "cacheField",
        "sharedItems",
        outer_layers,
        SPREADSHEET,
        prefix,
    );
    if let Some(&(start, end)) = spans.first() {
        return xml::replace_span(element, (start, end), &shared);
    }
    let Some(edges) = xml::element_edges_local(element, "cacheField") else {
        return element.to_string();
    };
    if edges.self_closing {
        return xml::append_child_element(element, "cacheField", &shared)
            .unwrap_or_else(|| element.to_string());
    }
    xml::replace_span(element, (edges.body_start, edges.body_start), &shared)
}

fn rewrite_cache_fields(
    container: &str,
    fields: &[String],
    shared: &[Vec<SharedItem>],
    prefix: &str,
    root_layer: &[(String, String)],
) -> String {
    let outer_layers = [root_layer.to_vec()];
    let field_layers = [
        root_layer.to_vec(),
        xml::namespace_layer(xml::open_of_local(container, "cacheFields")),
    ];
    let spans = xml::child_element_spans_in_scope(
        container,
        "cacheFields",
        "cacheField",
        &outer_layers,
        SPREADSHEET,
        prefix,
    );
    let mut body = String::new();
    for (index, field) in fields.iter().enumerate() {
        let items = shared.get(index).map(Vec::as_slice).unwrap_or_default();
        let element = if let Some(&(start, end)) = spans.get(index) {
            rewrite_cache_field(&container[start..end], items, prefix, &field_layers)
        } else {
            qualify(prefix, &cache_field_raw(field, items))
        };
        body.push_str(&element);
    }
    body.push_str(&container_extras(
        container,
        "cacheFields",
        "cacheField",
        &outer_layers,
        prefix,
    ));
    wrap_container(container, "cacheFields", prefix, fields.len(), &body)
}

fn rewrite_cache_definition_xml(
    xml_text: &str,
    fields: &[String],
    record_count: usize,
    shared: &[Vec<SharedItem>],
) -> String {
    let Some(root) = xml::root_element(xml_text) else {
        return xml_text.to_string();
    };
    let prefix = root
        .name
        .rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    let root_layer = xml::namespace_layer(root.edges.open);
    let mut text = match root_child_span(xml_text, "cacheFields") {
        Some((start, end)) => {
            let container =
                rewrite_cache_fields(&xml_text[start..end], fields, shared, &prefix, &root_layer);
            upsert_root_child(xml_text, "cacheFields", CACHE_DEFINITION_ORDER, &container)
        }
        None => upsert_root_child(
            xml_text,
            "cacheFields",
            CACHE_DEFINITION_ORDER,
            &qualify(&prefix, &cache_fields_raw(fields, shared)),
        ),
    };
    if let Some(root) = xml::root_element(&text) {
        let open = xml::set_xml_attribute(
            root.edges.open,
            "recordCount",
            Some(&record_count.to_string()),
        );
        text = replace_root_open(&text, &root, &open);
    }
    text
}

fn rewrite_records_xml(
    xml_text: &str,
    records: &[Vec<CellValue>],
    shared: &[Vec<SharedItem>],
) -> String {
    let expanded = xml::paired_root(xml_text);
    let source = expanded.as_deref().unwrap_or(xml_text);
    let Some(root) = xml::root_element(source) else {
        return source.to_string();
    };
    let Some(close) = root.edges.close else {
        return source.to_string();
    };
    let root_start = root.edges.body_start.saturating_sub(root.edges.open.len());
    let close_end = source[close..]
        .find('>')
        .map_or(source.len(), |at| close + at + 1);
    let prefix = root
        .name
        .rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    let body = qualify(&prefix, &records_body_raw(records, shared));
    let element = &source[root_start..close_end];
    let extras: String = xml::direct_children_except_in_scope(
        element,
        xml::local_of(root.name),
        "r",
        &[],
        SPREADSHEET,
        &prefix,
    )
    .into_iter()
    .map(|(start, end)| &element[start..end])
    .collect();
    let open = xml::set_xml_attribute(root.edges.open, "count", Some(&records.len().to_string()));
    let replacement = format!("{open}{body}{extras}</{}>", root.name);
    xml::replace_span(source, (root_start, close_end), &replacement)
}

// ── workbook, relationship and content-type bookkeeping ──────────────────────────────────────

fn insert_workbook_child(workbook: &str, name: &str, element: &str) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let Some(root) = xml::root_element(workbook) else {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", name)]),
        ));
    };
    let order = super::refresh::WORKBOOK_ORDER;
    let Some(at) = order.iter().position(|candidate| *candidate == name) else {
        return Err(Failure::internal(
            marks.format("edit_worksheet_order", &[("name", name)]),
        ));
    };
    for later in &order[at.saturating_add(1)..] {
        if let Some(found) = xml::root_child_in_scope(
            workbook,
            later,
            "spreadsheetml",
            &xml::root_prefix(workbook),
        ) {
            return Ok(format!(
                "{}{element}{}",
                &workbook[..found.start],
                &workbook[found.start..]
            ));
        }
    }
    let Some(close) = root.edges.close else {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", name)]),
        ));
    };
    if root.edges.self_closing {
        let start = root.edges.body_start.saturating_sub(root.edges.open.len());
        let opened = xml::open_to_paired(root.edges.open);
        return Ok(format!(
            "{}{opened}{element}</{}>{}",
            &workbook[..start],
            root.name,
            &workbook[close..]
        ));
    }
    Ok(format!(
        "{}{element}{}",
        &workbook[..close],
        &workbook[close..]
    ))
}

fn add_workbook_pivot_cache(
    editor: &mut Editor,
    cache_id: &str,
    rel_id: &str,
) -> Result<(), Failure> {
    editor.part_edit_with(WORKBOOK, |workbook, editor| {
        let (namespaced, rel_prefix) =
            opc::with_relationship_namespace_charged(editor, workbook, "workbook")?;
        let prefix = xml::root_prefix(&namespaced);
        let raw_child = format!(
            r#"<pivotCache cacheId="{}" {rel_prefix}:id="{}"/>"#,
            escaped_x_string_attribute(cache_id),
            escaped_x_string_attribute(rel_id),
        );
        let root_prefix = xml::root_prefix(&namespaced);
        if let Some(block) =
            xml::root_child_in_scope(&namespaced, "pivotCaches", "spreadsheetml", &root_prefix)
        {
            let existing = workbook_pivot_cache_spans(&namespaced, &block.text).len();
            let child = xml::qualify_elements(&prefix, &raw_child);
            let Some(parts) = xml::element_parts_local(&block.text, "pivotCaches") else {
                return Err(Failure::engine());
            };
            let count = existing.saturating_add(1);
            let open = xml::set_xml_attribute(&parts.open, "count", Some(&count.to_string()));
            let name = xml::first_tag_name(&block.text).unwrap_or("pivotCaches");
            let updated = format!("{open}{}{child}</{name}>", parts.body);
            return Ok(format!(
                "{}{updated}{}",
                &namespaced[..block.start],
                &namespaced[block.end..]
            ));
        }
        let raw = format!(r#"<pivotCaches count="1">{raw_child}</pivotCaches>"#);
        let element = xml::qualify_elements(&prefix, &raw);
        insert_workbook_child(&namespaced, "pivotCaches", &element)
    })
}

/// Every workbook `pivotCaches` entry as `(cacheId, cache definition part)`, in stated order.
fn workbook_pivot_cache_entries(editor: &mut Editor) -> Result<Vec<(String, String)>, Failure> {
    let workbook = editor.read(WORKBOOK)?.unwrap_or_default();
    let workbook_rels_text = editor.read(WORKBOOK_RELS)?.unwrap_or_default();
    let workbook_rels: HashMap<String, String> = opc::relationships(&workbook_rels_text)
        .into_iter()
        .map(|relation| (relation.id, relation.target))
        .collect();
    let Some(block) = xml::root_child_in_scope(
        &workbook,
        "pivotCaches",
        "spreadsheetml",
        &xml::root_prefix(&workbook),
    ) else {
        return Ok(Vec::new());
    };
    let layers = [
        xml::root_open_layer(&workbook),
        xml::namespace_layer(xml::open_of_local(&block.text, "pivotCaches")),
    ];
    let mut entries = Vec::new();
    for (start, end) in workbook_pivot_cache_spans(&workbook, &block.text) {
        let element = &block.text[start..end];
        let open = xml::open_of_local(element, "pivotCache");
        if let Some(cache_id) = xml::attribute_value(open, "cacheId")
            && let Some(id) = xml::relationship_id_in_layers(open, &layers)
            && let Some(target) = workbook_rels.get(&id)
        {
            entries.push((cache_id.to_string(), resolve_part(XLSX_BASE, target)));
        }
    }
    Ok(entries)
}

fn workbook_cache_rel_ids(editor: &mut Editor, cache_part: &str) -> Result<Vec<String>, Failure> {
    let rels_text = editor.read(WORKBOOK_RELS)?.unwrap_or_default();
    Ok(opc::relationships(&rels_text)
        .into_iter()
        .filter(|relation| {
            !relation.external
                && relation.kind.ends_with(REL_PIVOT_CACHE_DEFINITION)
                && resolve_part(XLSX_BASE, &relation.target) == cache_part
        })
        .map(|relation| relation.id)
        .collect())
}

fn remove_workbook_pivot_cache_entry(
    editor: &mut Editor,
    cache_id: Option<&str>,
    rel_ids: &HashSet<String>,
) -> Result<(), Failure> {
    editor.part_edit(WORKBOOK, |workbook| {
        let root_prefix = xml::root_prefix(workbook);
        let Some(block) =
            xml::root_child_in_scope(workbook, "pivotCaches", "spreadsheetml", &root_prefix)
        else {
            return Ok(workbook.to_string());
        };
        let mut removals: Vec<(usize, usize)> = Vec::new();
        let spans = workbook_pivot_cache_spans(workbook, &block.text);
        let layers = [
            xml::root_open_layer(workbook),
            xml::namespace_layer(xml::open_of_local(&block.text, "pivotCaches")),
        ];
        for &(start, end) in &spans {
            let element = &block.text[start..end];
            let open = xml::open_of_local(element, "pivotCache");
            let matches_id =
                cache_id.is_some_and(|id| xml::attribute_value(open, "cacheId") == Some(id));
            let matches_rel = xml::relationship_id_in_layers(open, &layers)
                .is_some_and(|id| rel_ids.contains(&id));
            if matches_id || matches_rel {
                removals.push((start, end));
            }
        }
        if removals.is_empty() {
            return Ok(workbook.to_string());
        }
        let mut rebuilt = block.text.clone();
        for (start, end) in removals.iter().rev() {
            rebuilt.replace_range(*start..*end, "");
        }
        let remaining = spans.len().saturating_sub(removals.len());
        let replacement = if remaining == 0 {
            String::new()
        } else {
            let open = xml::open_of_local(&rebuilt, "pivotCaches");
            let updated = xml::set_xml_attribute(open, "count", Some(&remaining.to_string()));
            xml::replace_span(&rebuilt, (0, open.len()), &updated)
        };
        Ok(xml::replace_span(
            workbook,
            (block.start, block.end),
            &replacement,
        ))
    })
}

fn remove_cache_artifacts(
    editor: &mut Editor,
    cache_part: &str,
    cache_id: Option<&str>,
    records: Option<String>,
) -> Result<Vec<String>, Failure> {
    let rel_ids: HashSet<String> = workbook_cache_rel_ids(editor, cache_part)?
        .into_iter()
        .collect();
    if !rel_ids.is_empty()
        && let Some(rels_text) = editor.read(WORKBOOK_RELS)?
    {
        let updated = without_relationships(&rels_text, |relation| rel_ids.contains(&relation.id));
        opc::store_relationships(editor, WORKBOOK_RELS, &rels_text, &updated);
    }
    remove_workbook_pivot_cache_entry(editor, cache_id, &rel_ids)?;
    let records = match records {
        Some(records) => Some(records),
        None => resolve_records_part(editor, cache_part, cache_id)?,
    };
    editor.remove(cache_part);
    editor.remove(&rels_part_for(cache_part));
    let mut removed = vec![cache_part.to_string()];
    if let Some(records) = records {
        editor.remove(&records);
        editor.remove(&rels_part_for(&records));
        removed.push(records);
    }
    Ok(removed)
}

fn remove_sheet_pivot_relation(
    editor: &mut Editor,
    sheet_part: &str,
    pivot_part: &str,
) -> Result<(), Failure> {
    let rels_part = rels_part_for(sheet_part);
    let Some(rels_text) = editor.read(&rels_part)? else {
        return Ok(());
    };
    let base = part_directory(sheet_part);
    let updated = without_relationships(&rels_text, |relation| {
        !relation.external
            && relation.kind.ends_with(REL_PIVOT_TABLE)
            && resolve_part(base, &relation.target) == pivot_part
    });
    opc::store_relationships(editor, &rels_part, &rels_text, &updated);
    Ok(())
}

fn pivot_owner_map(editor: &mut Editor) -> Result<HashMap<String, (String, String)>, Failure> {
    let list = workbook_sheet_list(editor)?;
    let mut owners = HashMap::new();
    for sheet in &list.sheets {
        for part in sheet_pivot_parts(editor, &sheet.part)? {
            owners
                .entry(part)
                .or_insert_with(|| (sheet.name.clone(), sheet.part.clone()));
        }
    }
    Ok(owners)
}

/// Every pivot table part the workbook's sheet relationships name, then any other pivot table
/// part the package holds, each once.
fn discovered_pivot_parts(editor: &mut Editor) -> Result<Vec<String>, Failure> {
    let mut parts = Vec::new();
    let mut seen = HashSet::new();
    let list = workbook_sheet_list(editor)?;
    for sheet in &list.sheets {
        for part in sheet_pivot_parts(editor, &sheet.part)? {
            if seen.insert(part.clone()) {
                parts.push(part);
            }
        }
    }
    for part in editor.part_names() {
        if super::PIVOT_TABLE_PART.is_match(&part) && seen.insert(part.clone()) {
            parts.push(part);
        }
    }
    Ok(parts)
}

fn pivot_metas(
    editor: &mut Editor,
    discovered: &[String],
) -> Result<Vec<(String, String, Option<String>)>, Failure> {
    let mut metas = Vec::with_capacity(discovered.len());
    for part in discovered {
        let info = read_pivot_info(editor, part)?;
        let name = info.as_ref().map_or_else(
            || pivot_effective_name(part, None),
            |parsed| pivot_name_of(part, parsed),
        );
        let cache_id = info.as_ref().and_then(|parsed| parsed.cache_id.clone());
        metas.push((part.clone(), name, cache_id));
    }
    Ok(metas)
}

fn other_pivots_sharing_cache(
    editor: &mut Editor,
    cache_part: &str,
    exclude_part: &str,
) -> Result<Vec<String>, Failure> {
    let mut names = Vec::new();
    let mut listed = HashSet::new();
    for part in discovered_pivot_parts(editor)? {
        if part == exclude_part {
            continue;
        }
        let Some(info) = read_pivot_info(editor, &part)? else {
            continue;
        };
        let resolved = resolve_cache_part(editor, &part, info.cache_id.as_deref())?;
        if resolved.as_deref() == Some(cache_part) {
            let name = pivot_name_of(&part, &info);
            if listed.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

fn pivot_reasons(
    info: &ParsedPivot,
    cache: Option<&PivotCache>,
    sheet_names: &[String],
) -> Vec<&'static str> {
    let empty = ParsedCache::default();
    recompute_reasons(
        info,
        cache.map_or(&empty, |cache| &cache.parsed),
        cache.is_some_and(|cache| cache.records.is_some()),
        sheet_names,
    )
}

// ── names, numbers and anchors ────────────────────────────────────────────────────────────────

fn first_free_number(used: &BTreeSet<u64>) -> u64 {
    let mut number = 1u64;
    while used.contains(&number) {
        number = number.saturating_add(1);
    }
    number
}

fn parse_anchor(value: Option<&Value>) -> Result<(u64, usize), Failure> {
    let marks = &vocabulary().marks;
    let text = match value.filter(|value| !value.is_null()) {
        None => pivot_default_cell().clone(),
        Some(Value::String(text)) if !text.trim().is_empty() => text.trim().to_string(),
        Some(_) => {
            return Err(Failure::usage(
                marks.get("edit_pivot_default_cell").to_string(),
            ));
        }
    };
    let address = cell_address(Some(&Value::String(text)), "cell")?;
    Ok((address.row, address.column))
}

fn resolve_new_pivot_name(edit: &Value, existing: &[String]) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    if let Some(value) = edit.get("name").filter(|value| !value.is_null()) {
        let name = edit_text(Some(value), "a pivot table name")?;
        if name.trim().is_empty() {
            return Err(Failure::usage(
                marks.get("edit_pivot_name_empty").to_string(),
            ));
        }
        let name = sentence_value(name.trim().to_owned());
        let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
        if existing_set.contains(name.as_str()) {
            return Err(Failure::usage(marks.format(
                "edit_pivot_name_duplicate",
                &[
                    ("name", &quoted_name(&name)),
                    ("names", &name_list(existing)),
                ],
            )));
        }
        return Ok(name);
    }
    let prefix = pivot_name_prefix();
    let mut used = BTreeSet::new();
    let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
    for name in existing {
        if let Some(rest) = name.strip_prefix(prefix.as_str())
            && let Ok(number) = rest.parse::<u64>()
        {
            used.insert(number);
        }
    }
    let mut number = first_free_number(&used);
    loop {
        let candidate = format!("{prefix}{number}");
        if !existing_set.contains(candidate.as_str()) {
            return Ok(candidate);
        }
        number = number.saturating_add(1);
    }
}

fn used_cache_ids(
    editor: &mut Editor,
    metas: &[(String, String, Option<String>)],
) -> Result<BTreeSet<u64>, Failure> {
    let mut used = BTreeSet::new();
    for (_, _, cache_id) in metas {
        if let Some(cache_id) = cache_id
            && let Ok(number) = cache_id.trim().parse::<u64>()
        {
            used.insert(number);
        }
    }
    if let Some(workbook) = editor.read(WORKBOOK)?
        && let Some(block) = xml::root_child_in_scope(
            &workbook,
            "pivotCaches",
            "spreadsheetml",
            &xml::root_prefix(&workbook),
        )
    {
        for (start, end) in workbook_pivot_cache_spans(&workbook, &block.text) {
            let element = &block.text[start..end];
            let open = xml::open_of_local(element, "pivotCache");
            if let Some(raw) = xml::attribute_value(open, "cacheId")
                && let Ok(number) = raw.trim().parse::<u64>()
            {
                used.insert(number);
            }
        }
    }
    let prefix = format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheDefinition");
    for name in editor.part_names() {
        if let Some(rest) = name
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".xml"))
            && !rest.is_empty()
            && rest.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(number) = rest.parse::<u64>()
        {
            used.insert(number);
        }
    }
    Ok(used)
}

fn used_pivot_part_numbers(
    editor: &mut Editor,
    discovered: &[String],
) -> Result<BTreeSet<u64>, Failure> {
    let prefixes = [
        format!("{XLSX_PIVOT_TABLES_PREFIX}pivotTable"),
        format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheDefinition"),
        format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheRecords"),
    ];
    let held = editor.part_names();
    let referenced = opc::relationship_targets(editor)?;
    let mut used = BTreeSet::new();
    for name in held
        .iter()
        .map(String::as_str)
        .chain(discovered.iter().map(String::as_str))
        .chain(referenced.iter().map(String::as_str))
    {
        for prefix in &prefixes {
            if let Some(rest) = name
                .strip_prefix(prefix.as_str())
                .and_then(|rest| rest.strip_suffix(".xml"))
                && !rest.is_empty()
                && rest.bytes().all(|byte| byte.is_ascii_digit())
                && let Ok(number) = rest.parse::<u64>()
            {
                used.insert(number);
            }
        }
    }
    Ok(used)
}

/// The pivot table `requested` names on a sheet, or the refusal listing the sheet's pivots.
fn select_owned_pivot(
    editor: &mut Editor,
    target_name: &str,
    target_part: &str,
    requested: Option<&Value>,
) -> Result<OwnedPivot, Failure> {
    let marks = &vocabulary().marks;
    let mut owned = collect_owned_pivots(editor, target_name, target_part)?;
    let names: Vec<String> = owned.iter().map(OwnedPivot::name).collect();
    let requested_text = requested
        .and_then(Value::as_str)
        .map(|text| sentence_value(text.trim().to_owned()));
    let Some(index) = requested_text
        .as_deref()
        .and_then(|text| owned.iter().position(|pivot| pivot.name() == text))
    else {
        let pivot_label = match requested {
            Some(Value::String(text)) => quoted_name(text),
            other => stringified(other),
        };
        let where_label = format!("sheet {}", quoted_name(target_name));
        return Err(Failure::usage(marks.format(
            "edit_pivot_missing",
            &[
                ("pivot", &pivot_label),
                ("where", &where_label),
                ("names", &name_list(&names)),
            ],
        )));
    };
    Ok(owned.remove(index))
}

/// Carry the source styles onto `layout`'s value columns and render its displayed grid.
fn styled_display(
    editor: &mut Editor,
    runtime: &mut StyleRuntime,
    source: &SourceData,
    source_sheet: &SourceSheet,
    layout: &mut RenderLayout,
) -> Result<DisplayGrid, Failure> {
    let value_columns: Vec<usize> = layout.values.iter().map(|value| value.field_idx).collect();
    let styles = carry_source_styles(
        editor,
        runtime,
        &source_sheet.part,
        &source_sheet.rect,
        &value_columns,
    )?;
    for (value, style) in layout.values.iter_mut().zip(styles) {
        value.style = style;
    }
    render_display(source, layout)
}

/// Render `layout` over `source` and place it at `(row, column)`, committing its styles.
fn render_display_at(
    editor: &mut Editor,
    runtime: &mut StyleRuntime,
    source: &SourceData,
    source_sheet: &SourceSheet,
    layout: &mut RenderLayout,
    at: (u64, usize),
) -> Result<(DisplayGrid, Rect), Failure> {
    let display = styled_display(editor, runtime, source, source_sheet, layout)?;
    let rect = display_rect(at.0, at.1, &display)?;
    Ok((display, rect))
}

/// Refuse a displayed area that would grow into cells holding values.
fn check_growth(
    editor: &mut Editor,
    sheet_part: &str,
    old_rect: &Rect,
    new_rect: &Rect,
    pivot_name: &str,
) -> Result<(), Failure> {
    let Some(bound) = growth_occupied(editor, sheet_part, old_rect, new_rect)? else {
        return Ok(());
    };
    Err(Failure::usage(vocabulary().marks.format(
        "edit_pivot_grow_occupied",
        &[
            ("name", &quoted_name(pivot_name)),
            ("cells", &rect_label(&bound)),
        ],
    )))
}

/// Name each old display rectangle the new area no longer covers.
fn note_shrink(editor: &mut Editor, pivot_name: &str, old_rect: &Rect, new_rect: &Rect) {
    for rectangle in old_outside_new(old_rect, new_rect) {
        editor.note(
            vocabulary().marks.format(
                "edit_pivot_shrink_cleared",
                &[
                    ("name", &quoted_name(pivot_name)),
                    ("range", &rect_label(&rectangle)),
                ],
            ),
            false,
        );
    }
}

/// The cache source sheet a pivot cache definitions reads, resolved from its parsed source.
fn cache_source_sheet(editor: &mut Editor, parsed: &ParsedCache) -> Result<SourceSheet, Failure> {
    let sheet_name = parsed.sheet.clone().unwrap_or_default();
    let reference = parsed
        .reference
        .clone()
        .unwrap_or_default()
        .replace('$', "");
    let rect = grid_rect(Some(&Value::String(reference))).map_err(Failure::usage)?;
    let resolved = super::sheet_part(editor, Some(sheet_name.trim()))?;
    Ok(SourceSheet {
        name: resolved.name,
        part: resolved.part,
        rect,
        label: rect_label(&rect),
    })
}

/// Write a pivot cache's records and definition from the source's current values, rewriting an
/// existing part in place so its unmodelled content survives.
fn write_pivot_cache(
    editor: &mut Editor,
    cache: &PivotCache,
    source_sheet: &SourceSheet,
    fields: &[String],
    records: &[Vec<CellValue>],
    shared: &[Vec<SharedItem>],
) -> Result<(), Failure> {
    let ns = editor.part_dialect(&cache.part)?.uri("spreadsheetml");
    if let Some(records_part) = &cache.records {
        if editor.holds(records_part) {
            editor.part_edit(records_part, |text| {
                Ok(rewrite_records_xml(text, records, shared))
            })?;
        } else {
            editor.add(records_part, build_records_xml(ns, records, shared))?;
        }
    }
    if editor.holds(&cache.part) {
        editor.part_edit(&cache.part, |text| {
            Ok(rewrite_cache_definition_xml(
                text,
                fields,
                records.len(),
                shared,
            ))
        })?;
    } else {
        editor.add(
            &cache.part,
            build_cache_definition_xml(
                ns,
                &source_sheet.name,
                &rect_label(&source_sheet.rect),
                fields,
                records,
                shared,
            ),
        )?;
    }
    Ok(())
}

// ── add_pivot ────────────────────────────────────────────────────────────────────────────────

#[expect(
    clippy::too_many_lines,
    reason = "a created pivot validates, renders, writes its three parts and links them in one pass"
)]
pub(super) fn add_pivot(
    editor: &mut Editor,
    edit: &Value,
    formula: &crate::FormulaInput,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let target = super::sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let target_name = target.name.clone();
    let target_part = target.part.clone();
    ensure_sheet_unprotected(editor, &target_part, &target_name)?;
    let anchor = parse_anchor(edit.get("cell"))?;
    let source_sheet = parse_source_spec(editor, &target, edit.get("source"))?;
    let layout_spec = parse_layout_request(edit, false)?;
    let discovered = discovered_pivot_parts(editor)?;
    let metas = pivot_metas(editor, &discovered)?;
    let count = metas.len().saturating_add(1);
    let max_tables = vocabulary().limits.pivot_tables_max;
    if count > max_tables {
        return Err(Failure::usage(marks.format(
            "edit_pivot_tables_max",
            &[
                ("count", &count.to_string()),
                ("max", &max_tables.to_string()),
            ],
        )));
    }
    let existing_names: Vec<String> = metas.iter().map(|(_, name, _)| name.clone()).collect();
    let name = resolve_new_pivot_name(edit, &existing_names)?;
    let cache_id = first_free_number(&used_cache_ids(editor, &metas)?);
    let part_number = first_free_number(&used_pivot_part_numbers(editor, &discovered)?);
    let pivot_part = format!("{XLSX_PIVOT_TABLES_PREFIX}pivotTable{part_number}.xml");
    let cache_part = format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheDefinition{part_number}.xml");
    let records_part = format!("{XLSX_PIVOT_CACHE_PREFIX}pivotCacheRecords{part_number}.xml");
    let cache_id_text = cache_id.to_string();
    let target_xml = editor.read(&target_part)?.unwrap_or_default();
    let anchor_rect = Rect {
        first_row: anchor.0,
        last_row: anchor.0,
        first_column: anchor.1,
        last_column: anchor.1,
    };
    if occupied_in_sheet(&target_xml, &target_part, &anchor_rect)? {
        return Err(Failure::usage(marks.format(
            "edit_pivot_display_occupied",
            &[("cells", &rect_label(&anchor_rect))],
        )));
    }
    let computed = editor.computed(formula)?;
    let source = load_source(editor, &computed, &source_sheet, None)?;
    let mut render_layout = resolve_layout_for_source(&layout_spec, &source, &source_sheet)?;
    let mut runtime = StyleRuntime::new();
    let (display, rect) = render_display_at(
        editor,
        &mut runtime,
        &source,
        &source_sheet,
        &mut render_layout,
        anchor,
    )?;
    if occupied_in_sheet(&target_xml, &target_part, &rect)? {
        return Err(Failure::usage(marks.format(
            "edit_pivot_display_occupied",
            &[("cells", &rect_label(&rect))],
        )));
    }
    runtime.finish(editor)?;
    let ns = editor.part_dialect(&target_part)?.uri("spreadsheetml");
    let shared = shared_items_for(&source.records, source.fields.len());
    let pivot_xml = build_pivot_table_xml(
        ns,
        &name,
        &cache_id_text,
        &source.fields,
        &render_layout,
        &shared,
        &rect,
        &display,
    );
    let cache_xml = build_cache_definition_xml(
        ns,
        &source_sheet.name,
        &source_sheet.label,
        &source.fields,
        &source.records,
        &shared,
    );
    let records_xml = build_records_xml(ns, &source.records, &shared);
    let cache_rel_type = relationship_type(
        editor,
        &pivot_part,
        &format!("{REL_BASE}{REL_PIVOT_CACHE_DEFINITION}"),
    )?;
    let (pivot_rels, _) =
        fresh_relationship_part(&pivot_xml, &pivot_part, &cache_rel_type, &cache_part);
    let records_rel_type = relationship_type(
        editor,
        &cache_part,
        &format!("{REL_BASE}{REL_PIVOT_CACHE_RECORDS}"),
    )?;
    let (cache_rels, _) =
        fresh_relationship_part(&cache_xml, &cache_part, &records_rel_type, &records_part);
    editor.add(&pivot_part, pivot_xml)?;
    editor.add(&cache_part, cache_xml)?;
    editor.add(&records_part, records_xml)?;
    editor.add(&rels_part_for(&pivot_part), pivot_rels)?;
    editor.add(&rels_part_for(&cache_part), cache_rels)?;
    add_relationship(
        editor,
        &target_part,
        &format!("{REL_BASE}{REL_PIVOT_TABLE}"),
        &pivot_part,
    )?;
    editor.part_edit(CONTENT_TYPES, |types| {
        let types = with_override(types, &pivot_part, PIVOT_TABLE_CONTENT_TYPE)?;
        let types = with_override(&types, &cache_part, PIVOT_CACHE_DEFINITION_CONTENT_TYPE)?;
        with_override(&types, &records_part, PIVOT_CACHE_RECORDS_CONTENT_TYPE)
    })?;
    let workbook_relation = add_relationship(
        editor,
        WORKBOOK,
        &format!("{REL_BASE}{REL_PIVOT_CACHE_DEFINITION}"),
        &cache_part,
    )?;
    add_workbook_pivot_cache(editor, &cache_id_text, &workbook_relation.id)?;
    apply_pivot_display(editor, &target_part, &target_name, None, &rect, &display)?;
    editor.schedule_pivot_recompute(&pivot_part);
    editor.mark_cells();
    Ok(())
}

// ── edit_pivot ────────────────────────────────────────────────────────────────────────────────

pub(super) fn edit_pivot(
    editor: &mut Editor,
    edit: &Value,
    formula: &crate::FormulaInput,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let target = super::sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let target_name = target.name.clone();
    let target_part = target.part.clone();
    let sheet_names: Vec<String> = target
        .sheets
        .iter()
        .map(|sheet| sheet.name.clone())
        .collect();
    ensure_sheet_unprotected(editor, &target_part, &target_name)?;
    let pivot = select_owned_pivot(editor, &target_name, &target_part, edit.get("pivot"))?;
    let reasons = pivot_reasons(&pivot.info, pivot.cache.as_ref(), &sheet_names);
    if !reasons.is_empty() {
        let features: Vec<String> = reasons
            .iter()
            .map(|key| marks.get(key).to_string())
            .collect();
        let pivot_name = pivot.name();
        return Err(Failure::usage(marks.format(
            "edit_pivot_unsupported",
            &[
                ("name", &quoted_name(&pivot_name)),
                ("features", &features.join(", ")),
            ],
        )));
    }
    let layout_spec = parse_layout_request(edit, true)?;
    let cache = pivot.cache.as_ref().ok_or_else(Failure::engine)?;
    let source_sheet = cache_source_sheet(editor, &cache.parsed)?;
    let computed = editor.computed(formula)?;
    let source = load_source(editor, &computed, &source_sheet, Some(&cache.parsed.fields))?;
    let mut render_layout = resolve_layout_for_source(&layout_spec, &source, &source_sheet)?;
    let old_rect = pivot_location(&pivot.info).ok_or_else(Failure::engine)?;
    let mut runtime = StyleRuntime::new();
    let (display, new_rect) = render_display_at(
        editor,
        &mut runtime,
        &source,
        &source_sheet,
        &mut render_layout,
        (old_rect.first_row, old_rect.first_column),
    )?;
    let pivot_name = pivot.name();
    check_growth(editor, &target_part, &old_rect, &new_rect, &pivot_name)?;
    runtime.finish(editor)?;
    note_shrink(editor, &pivot_name, &old_rect, &new_rect);
    apply_pivot_display(
        editor,
        &target_part,
        &target_name,
        Some(&old_rect),
        &new_rect,
        &display,
    )?;
    let shared = shared_items_for(&source.records, source.fields.len());
    editor.part_edit(&pivot.part, |text| {
        Ok(rewrite_pivot_table_xml(
            text,
            &source.fields,
            &render_layout,
            &shared,
            &cache.parsed.shared_items,
            &new_rect,
            &display,
        ))
    })?;
    write_pivot_cache(
        editor,
        cache,
        &source_sheet,
        &source.fields,
        &source.records,
        &shared,
    )?;
    editor.schedule_pivot_recompute(&pivot.part);
    editor.mark_cells();
    Ok(())
}

// ── remove_pivot ─────────────────────────────────────────────────────────────────────────────

pub(super) fn remove_pivot(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let target = super::sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let target_name = target.name.clone();
    let target_part = target.part.clone();
    ensure_sheet_unprotected(editor, &target_part, &target_name)?;
    let pivot = select_owned_pivot(editor, &target_name, &target_part, edit.get("pivot"))?;
    if let Some(rect) = pivot_location(&pivot.info) {
        clear_sheet_rect(editor, &target_part, &target_name, &rect)?;
    }
    remove_sheet_pivot_relation(editor, &target_part, &pivot.part)?;
    editor.remove(&pivot.part);
    editor.remove(&rels_part_for(&pivot.part));
    let mut overrides = vec![pivot.part.clone()];
    if let Some(cache_part) = &pivot.cache_part {
        let others = other_pivots_sharing_cache(editor, cache_part, &pivot.part)?;
        if others.is_empty() {
            let records = pivot.cache.as_ref().and_then(|cache| cache.records.clone());
            let removed = remove_cache_artifacts(
                editor,
                cache_part,
                pivot.info.cache_id.as_deref(),
                records,
            )?;
            overrides.extend(removed);
        } else {
            editor.note_for(
                cache_part,
                marks.format(
                    "edit_pivot_cache_shared",
                    &[("pivots", &name_list(&others))],
                ),
                false,
            );
        }
    } else if let Some(cache_id) = pivot.info.cache_id.as_deref() {
        remove_workbook_pivot_cache_entry(editor, Some(cache_id), &HashSet::new())?;
    }
    opc::remove_overrides(editor, &overrides)?;
    Ok(())
}

// ── recompute ────────────────────────────────────────────────────────────────────────────────

fn layout_from_pivot(info: &ParsedPivot, cache: &ParsedCache) -> Option<RenderLayout> {
    let fields = &cache.fields;
    let mut rows = Vec::with_capacity(info.rows.len());
    for &index in &info.rows {
        fields.get(index)?;
        rows.push(index);
    }
    let mut columns = Vec::with_capacity(info.columns.len());
    for &index in &info.columns {
        fields.get(index)?;
        columns.push(index);
    }
    let mut values = Vec::with_capacity(info.data.len());
    for data in &info.data {
        let index = data.field?;
        let name = fields.get(index)?.clone();
        values.push(RenderValue {
            field_idx: index,
            field_name: name,
            aggregation: Aggregation::parse(&data.aggregation)
                .unwrap_or_else(default_aggregation_value),
            style: None,
        });
    }
    let mut filters = Vec::with_capacity(info.pages.len());
    for page in &info.pages {
        let index = page.field?;
        let name = fields.get(index)?.clone();
        filters.push(RenderFilter {
            field_idx: index,
            field_name: name,
            selected: selected_labels(cache, page),
        });
    }
    Some(RenderLayout {
        rows,
        columns,
        values,
        filters,
    })
}

fn rewrite_pivot_location(xml_text: &str, rect: &Rect, grid: &DisplayGrid) -> String {
    let Some((start, end)) = root_child_span(xml_text, "location") else {
        return xml_text.to_string();
    };
    let updated = update_location(&xml_text[start..end], rect, grid);
    xml::replace_span(xml_text, (start, end), &updated)
}

pub(super) fn recompute(
    editor: &mut Editor,
    formula: &crate::FormulaInput,
    parts: &[String],
) -> Result<(), Failure> {
    let owners = pivot_owner_map(editor)?;
    let sheet_names: Vec<String> = workbook_sheet_list(editor)?
        .sheets
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    let mut runtime = StyleRuntime::new();
    for part in parts {
        if !editor.holds(part) {
            continue;
        }
        let Some(info) = read_pivot_info(editor, part)? else {
            continue;
        };
        let cache = load_cache_for(editor, part, &info)?.cache;
        let name = pivot_name_of(part, &info);
        let Some(cache) = cache else {
            let reasons = pivot_reasons(&info, None, &sheet_names);
            note_recompute_skipped(editor, &name, &reasons);
            continue;
        };
        let reasons = pivot_reasons(&info, Some(&cache), &sheet_names);
        if !reasons.is_empty() {
            note_recompute_skipped(editor, &name, &reasons);
            continue;
        }
        let fields = cache.parsed.fields.clone();
        let (Some((mut layout, old_rect)), Some((owner_sheet_name, owner_sheet_part))) = (
            layout_from_pivot(&info, &cache.parsed).zip(pivot_location(&info)),
            owners.get(part),
        ) else {
            note_recompute_skipped(editor, &name, &["pivot_reason_part"]);
            continue;
        };
        let Ok(source_sheet) = cache_source_sheet(editor, &cache.parsed) else {
            note_recompute_skipped(editor, &name, &["pivot_reason_source_sheet"]);
            continue;
        };
        let computed = editor.computed(formula)?;
        let source = load_source(editor, &computed, &source_sheet, Some(&fields))?;
        let (display, new_rect) = render_display_at(
            editor,
            &mut runtime,
            &source,
            &source_sheet,
            &mut layout,
            (old_rect.first_row, old_rect.first_column),
        )?;
        check_growth(editor, owner_sheet_part, &old_rect, &new_rect, &name)?;
        note_shrink(editor, &name, &old_rect, &new_rect);
        apply_pivot_display(
            editor,
            owner_sheet_part,
            owner_sheet_name,
            Some(&old_rect),
            &new_rect,
            &display,
        )?;
        let shared = shared_items_for(&source.records, fields.len());
        let previous = cache.parsed.shared_items.clone();
        editor.part_edit(part, |text| {
            let located = rewrite_pivot_location(text, &new_rect, &display);
            Ok(rewrite_pivot_fields_only(
                &located, &fields, &layout, &shared, &previous,
            ))
        })?;
        write_pivot_cache(
            editor,
            &cache,
            &source_sheet,
            &fields,
            &source.records,
            &shared,
        )?;
    }
    runtime.finish(editor)?;
    Ok(())
}

/// Record that a scheduled pivot table could not be recomputed, naming the reasons.
fn note_recompute_skipped(editor: &mut Editor, name: &str, reasons: &[&str]) {
    let marks = &vocabulary().marks;
    let features: Vec<String> = reasons
        .iter()
        .map(|key| marks.get(key).to_string())
        .collect();
    editor.note(
        marks.format(
            "edit_pivot_recompute_skipped",
            &[
                ("name", &quoted_name(name)),
                ("reason", &features.join(", ")),
            ],
        ),
        true,
    );
}

/// Refresh an existing pivot table's field items against rebuilt shared items, leaving every other
/// child unchanged.
fn rewrite_pivot_fields_only(
    xml_text: &str,
    fields: &[String],
    layout: &RenderLayout,
    shared: &[Vec<SharedItem>],
    previous: &[Vec<String>],
) -> String {
    let Some(root) = xml::root_element(xml_text) else {
        return xml_text.to_string();
    };
    let prefix = root
        .name
        .rsplit_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_string());
    let outer_layers = [xml::namespace_layer(root.edges.open)];
    let Some((start, end)) = root_child_span(xml_text, "pivotFields") else {
        return xml_text.to_string();
    };
    let existing_layout = existing_layout(xml_text, previous);
    let container = &xml_text[start..end];
    let rewritten = rewrite_pivot_fields(
        container,
        fields,
        layout,
        shared,
        &existing_layout,
        &prefix,
        &outer_layers,
    );
    xml::replace_span(xml_text, (start, end), &rewritten)
}

// ── the display guard ────────────────────────────────────────────────────────────────────────

enum GuardTarget {
    Rect(Rect),
    Rects(Vec<(Rect, String)>),
    Column(usize),
    Row(u64),
    InsertRow(u64),
    DeleteRow(u64),
    InsertColumn(usize),
    DeleteColumn(usize),
}

fn guard_target(operation: &str, edit: &Value) -> Option<(GuardTarget, String)> {
    match operation {
        "insert_row" | "delete_row" => {
            let row = row_number(edit.get(super::ROW)).ok()?;
            let label = interpolated(edit.get(super::ROW));
            let target = if operation == "insert_row" {
                GuardTarget::InsertRow(row)
            } else {
                GuardTarget::DeleteRow(row)
            };
            Some((target, label))
        }
        "insert_column" | "delete_column" => {
            let number = column_number(edit.get(super::COLUMN)).ok()?;
            let column = usize::try_from(number.saturating_sub(1)).ok()?;
            let label = edit
                .get(super::COLUMN)
                .and_then(Value::as_str)
                .map_or_else(|| column_letters(column), str::to_string);
            let target = if operation == "insert_column" {
                GuardTarget::InsertColumn(column)
            } else {
                GuardTarget::DeleteColumn(column)
            };
            Some((target, label))
        }
        "set_cell" | "clear_cell" => {
            let rect = edit_cell_rect(edit.get("cell")).ok()?;
            let label = edit
                .get("cell")
                .and_then(Value::as_str)
                .map_or_else(|| rect_label(&rect), str::to_string);
            Some((GuardTarget::Rect(rect), label))
        }
        "merge_cells" | "unmerge_cells" => {
            let rect = grid_rect(edit.get("range")).ok()?;
            let label = edit
                .get("range")
                .and_then(Value::as_str)
                .map_or_else(|| rect_label(&rect), str::to_string);
            Some((GuardTarget::Rect(rect), label))
        }
        "add_conditional_format"
        | "edit_conditional_format"
        | "remove_conditional_format"
        | "add_validation"
        | "edit_validation"
        | "remove_validation" => {
            let ranges = super::rules::rule_ranges(edit.get("range")).ok()?;
            Some((GuardTarget::Rects(ranges), String::new()))
        }
        "add_image" | "add_comment" | "edit_comment" | "remove_comment" => {
            let rect = edit_cell_rect(edit.get("cell")).ok()?;
            let label = edit
                .get("cell")
                .and_then(Value::as_str)
                .map_or_else(|| rect_label(&rect), str::to_string);
            Some((GuardTarget::Rect(rect), label))
        }
        "format_cells" => {
            let targets: Vec<&str> = ["range", super::COLUMN, super::ROW]
                .into_iter()
                .filter(|key| edit.get(*key).is_some_and(|value| !value.is_null()))
                .collect();
            if targets.len() != 1 {
                return None;
            }
            match targets[0] {
                "range" => {
                    let rect = grid_rect(edit.get("range")).ok()?;
                    let label = edit
                        .get("range")
                        .and_then(Value::as_str)
                        .map_or_else(|| rect_label(&rect), str::to_string);
                    Some((GuardTarget::Rect(rect), label))
                }
                super::COLUMN => {
                    let number = column_number(edit.get(super::COLUMN)).ok()?;
                    let column = usize::try_from(number.saturating_sub(1)).ok()?;
                    let label = edit
                        .get(super::COLUMN)
                        .and_then(Value::as_str)
                        .map_or_else(|| column_letters(column), str::to_string);
                    Some((GuardTarget::Column(column), label))
                }
                _ => {
                    let row = row_number(edit.get(super::ROW)).ok()?;
                    Some((GuardTarget::Row(row), interpolated(edit.get(super::ROW))))
                }
            }
        }
        _ => None,
    }
}

pub(super) fn refuse_edit_inside_display(
    editor: &mut Editor,
    sheet: &str,
    operation: &str,
    edit: &Value,
) -> Result<(), Failure> {
    let Some((target, label)) = guard_target(operation, edit) else {
        return Ok(());
    };
    let Ok(target_sheet) = super::sheet_part(editor, Some(sheet)) else {
        return Ok(());
    };
    for part in sheet_pivot_parts(editor, &target_sheet.part)? {
        let Some(info) = read_pivot_info(editor, &part)? else {
            continue;
        };
        let Some(rect) = pivot_location(&info) else {
            continue;
        };
        let name = pivot_name_of(&part, &info);
        if info.rows.is_empty() && info.columns.is_empty() && info.data.is_empty() {
            continue;
        }
        let (inside, cell_label) = match &target {
            GuardTarget::Rect(candidate) => (rects_overlap(candidate, &rect), label.clone()),
            GuardTarget::Rects(ranges) => ranges
                .iter()
                .find(|(candidate, _)| rects_overlap(candidate, &rect))
                .map_or((false, String::new()), |(_, label)| (true, label.clone())),
            GuardTarget::Column(column) => (
                *column >= rect.first_column && *column <= rect.last_column,
                label.clone(),
            ),
            GuardTarget::Row(row) => (
                *row >= rect.first_row && *row <= rect.last_row,
                label.clone(),
            ),
            GuardTarget::InsertRow(row) => (
                *row > rect.first_row && *row <= rect.last_row,
                format!("{}{row}", column_letters(rect.first_column)),
            ),
            GuardTarget::DeleteRow(row) => (
                *row >= rect.first_row && *row <= rect.last_row,
                format!("{}{row}", column_letters(rect.first_column)),
            ),
            GuardTarget::InsertColumn(column) => (
                *column > rect.first_column && *column <= rect.last_column,
                format!("{}{}", column_letters(*column), rect.first_row),
            ),
            GuardTarget::DeleteColumn(column) => (
                *column >= rect.first_column && *column <= rect.last_column,
                format!("{}{}", column_letters(*column), rect.first_row),
            ),
        };
        if inside {
            return Err(Failure::usage(vocabulary().marks.format(
                "edit_pivot_inside_display",
                &[
                    ("cell", &cell_label),
                    ("range", &rect_label(&rect)),
                    ("name", &quoted_name(&name)),
                ],
            )));
        }
    }
    Ok(())
}

// ── sheet deletion ───────────────────────────────────────────────────────────────────────────

/// Remove a pivot table part, its relationships and its content-type override.
fn retire_pivot(editor: &mut Editor, pivot: &OwnedPivot, override_parts: &mut Vec<String>) {
    editor.remove(&pivot.part);
    editor.remove(&rels_part_for(&pivot.part));
    override_parts.push(pivot.part.clone());
}

#[expect(
    clippy::too_many_lines,
    reason = "a deleted sheet removes its own pivots and every surviving pivot sourced from it, keeping shared caches"
)]
pub(super) fn on_sheet_deleted(
    editor: &mut Editor,
    sheet_name: &str,
    sheet_part: &str,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let deleted = collect_owned_pivots(editor, sheet_name, sheet_part)?;
    let list = workbook_sheet_list(editor)?;
    let mut surviving = Vec::new();
    for sheet in &list.sheets {
        surviving.extend(collect_owned_pivots(editor, &sheet.name, &sheet.part)?);
    }
    let sourced_here = |pivot: &OwnedPivot| {
        pivot
            .cache_sheet
            .as_deref()
            .map(str::trim)
            .is_some_and(|source| source.eq_ignore_ascii_case(sheet_name))
    };
    let mut removals: Vec<(&OwnedPivot, bool)> = deleted.iter().map(|p| (p, true)).collect();
    removals.extend(
        surviving
            .iter()
            .filter(|p| sourced_here(p))
            .map(|p| (p, false)),
    );
    let removed_parts: HashSet<&str> = removals.iter().map(|(p, _)| p.part.as_str()).collect();
    let mut kept_by_cache: HashMap<String, Vec<String>> = HashMap::new();
    let mut kept_seen: HashMap<String, HashSet<String>> = HashMap::new();
    for pivot in &surviving {
        if removed_parts.contains(pivot.part.as_str()) {
            continue;
        }
        if let Some(cache_part) = &pivot.cache_part {
            let name = pivot.name();
            if kept_seen
                .entry(cache_part.clone())
                .or_default()
                .insert(name.clone())
            {
                kept_by_cache
                    .entry(cache_part.clone())
                    .or_default()
                    .push(name);
            }
        }
    }
    let mut removed_caches: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    let mut orphan_cache_ids: BTreeSet<String> = BTreeSet::new();
    let mut override_parts: Vec<String> = Vec::new();
    let mut removed_any = false;
    for (pivot, own_sheet) in &removals {
        let name = pivot.name();
        if *own_sheet {
            editor.note(
                marks.format(
                    "edit_pivot_sheet_deleted",
                    &[
                        ("name", &quoted_name(&name)),
                        ("sheet", &quoted_name(sheet_name)),
                    ],
                ),
                false,
            );
        } else {
            let range_label = pivot_location(&pivot.info)
                .as_ref()
                .map(rect_label)
                .or_else(|| pivot.info.location.clone())
                .unwrap_or_default();
            editor.note(
                marks.format(
                    "edit_pivot_source_deleted",
                    &[
                        ("name", &quoted_name(&name)),
                        ("sheet", &quoted_name(&pivot.sheet_name)),
                        ("source", &quoted_name(sheet_name)),
                        ("range", &range_label),
                    ],
                ),
                true,
            );
            if let Some(rect) = pivot_location(&pivot.info) {
                clear_sheet_rect(editor, &pivot.sheet_part, &pivot.sheet_name, &rect)?;
            }
            remove_sheet_pivot_relation(editor, &pivot.sheet_part, &pivot.part)?;
        }
        retire_pivot(editor, pivot, &mut override_parts);
        if let Some(cache_part) = &pivot.cache_part {
            removed_caches.entry(cache_part.clone()).or_insert_with(|| {
                (
                    pivot.info.cache_id.clone(),
                    pivot.cache.as_ref().and_then(|cache| cache.records.clone()),
                )
            });
        } else if let Some(cache_id) = pivot.info.cache_id.as_ref() {
            orphan_cache_ids.insert(cache_id.clone());
        }
        removed_any = true;
    }
    for (cache_part, (cache_id, records)) in removed_caches {
        if kept_by_cache
            .get(&cache_part)
            .is_some_and(|names| !names.is_empty())
        {
            continue;
        }
        let removed = remove_cache_artifacts(editor, &cache_part, cache_id.as_deref(), records)?;
        override_parts.extend(removed);
        removed_any = true;
    }
    for cache_id in orphan_cache_ids {
        remove_workbook_pivot_cache_entry(editor, Some(&cache_id), &HashSet::new())?;
        removed_any = true;
    }
    if removed_any {
        opc::remove_overrides(editor, &override_parts)?;
        editor.mark_cells();
    }
    Ok(())
}

// ── shifts through a pivot's source range ──────────────────────────────────────────────────────

/// Whether a shift inserts or removes an index at zero-based position `at`: a cache field, a cache
/// record, or an index a pivot layout or a cache record names.
#[derive(Clone, Copy)]
enum IndexShift {
    Insert(usize),
    Remove(usize),
}

/// The cache field change a column shift works on the source `sheet!reference` names.
fn column_field_shift(
    edit: &super::refs::Edit<'_>,
    sheet: &str,
    reference: &str,
) -> Option<IndexShift> {
    let super::refs::Edit::Shift {
        sheet: target,
        axis,
        at,
        delta,
    } = edit
    else {
        return None;
    };
    if *axis != super::COLUMN || !target.eq_ignore_ascii_case(sheet) {
        return None;
    }
    let rect = reference_rect(reference.trim())?;
    let at = usize::try_from(*at).ok()?.checked_sub(1)?;
    match *delta {
        1 if at > rect.first_column && at <= rect.last_column => {
            Some(IndexShift::Insert(at.checked_sub(rect.first_column)?))
        }
        -1 if at >= rect.first_column && at <= rect.last_column => {
            Some(IndexShift::Remove(at.checked_sub(rect.first_column)?))
        }
        _ => None,
    }
}

/// The cache record change a row shift works on the source `sheet!reference` names. Records hold
/// the source's data rows; the range's first row is the header.
fn row_record_shift(
    edit: &super::refs::Edit<'_>,
    sheet: &str,
    reference: &str,
) -> Option<IndexShift> {
    let super::refs::Edit::Shift {
        sheet: target,
        axis,
        at,
        delta,
    } = edit
    else {
        return None;
    };
    if *axis != super::ROW || !target.eq_ignore_ascii_case(sheet) {
        return None;
    }
    let rect = reference_rect(reference.trim())?;
    let offset = usize::try_from((*at).saturating_sub(rect.first_row).saturating_sub(1)).ok()?;
    match *delta {
        1 if *at > rect.first_row && *at <= rect.last_row => Some(IndexShift::Insert(offset)),
        -1 if *at >= rect.first_row && *at <= rect.last_row => Some(IndexShift::Remove(offset)),
        _ => None,
    }
}

fn shifted_field_index(index: usize, shift: IndexShift) -> Option<usize> {
    match shift {
        IndexShift::Insert(at) => Some(if index >= at {
            index.saturating_add(1)
        } else {
            index
        }),
        IndexShift::Remove(at) => match index.cmp(&at) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(index - 1),
            std::cmp::Ordering::Less => Some(index),
        },
    }
}

/// A base-field index names a real field or the saturated value meaning no field at all, which a
/// shift keeps as it stands instead of moving it into a field.
fn shifted_base_field_index(index: usize, shift: IndexShift) -> Option<usize> {
    if index == usize::MAX {
        Some(index)
    } else {
        shifted_field_index(index, shift)
    }
}

fn container_child_spans(
    text: &str,
    container_local: &str,
    child_local: &str,
    container: &str,
) -> Vec<(usize, usize)> {
    let outer_layers = [xml::root_open_layer(text)];
    let prefix = xml::root_prefix(text);
    xml::child_element_spans_in_scope(
        container,
        container_local,
        child_local,
        &outer_layers,
        SPREADSHEET,
        &prefix,
    )
}

fn insert_child_element(
    container: &str,
    container_local: &str,
    spans: &[(usize, usize)],
    new_child: &str,
    index: usize,
) -> String {
    if let Some(&(start, _)) = spans.get(index) {
        return xml::replace_span(container, (start, start), new_child);
    }
    if let Some(&(_, end)) = spans.last() {
        return xml::replace_span(container, (end, end), new_child);
    }
    xml::append_child_element(container, container_local, new_child)
        .unwrap_or_else(|| container.to_string())
}

/// Insert or remove one child at the shift's index, keeping the container's `count` truthful.
/// `None` when a removal names a child the container does not hold.
fn shift_child_span(
    container: &str,
    container_local: &str,
    spans: &[(usize, usize)],
    shift: IndexShift,
    new_child: impl FnOnce() -> String,
) -> Option<String> {
    match shift {
        IndexShift::Insert(at) => {
            let child = new_child();
            let inserted = insert_child_element(container, container_local, spans, &child, at);
            Some(xml::set_count_if_present(
                &inserted,
                container_local,
                spans.len().saturating_add(1),
            ))
        }
        IndexShift::Remove(at) => {
            let &(child_start, child_end) = spans.get(at)?;
            let removed = xml::replace_span(container, (child_start, child_end), "");
            Some(xml::set_count_if_present(
                &removed,
                container_local,
                spans.len().saturating_sub(1),
            ))
        }
    }
}

/// Insert or remove one child of a root container at the shift's index, keeping its `count`
/// truthful.
fn shift_container_child(
    text: &str,
    container_local: &str,
    child_local: &str,
    shift: IndexShift,
    new_child: impl Fn(&str) -> String,
) -> String {
    let Some((start, end)) = root_child_span(text, container_local) else {
        return text.to_string();
    };
    let container = &text[start..end];
    let spans = container_child_spans(text, container_local, child_local, container);
    let prefix = xml::root_prefix(text);
    let Some(updated) = shift_child_span(container, container_local, &spans, shift, || {
        new_child(&prefix)
    }) else {
        return text.to_string();
    };
    xml::replace_span(text, (start, end), &updated)
}

/// Insert or remove one cache field at the shift's index and keep `cacheFields/@count` truthful.
fn shift_cache_definition(text: &str, shift: IndexShift) -> String {
    shift_container_child(text, "cacheFields", "cacheField", shift, |prefix| {
        qualify(
            prefix,
            r#"<cacheField name="" numFmtId="0"><sharedItems/></cacheField>"#,
        )
    })
}

fn record_value_spans(
    record: &str,
    root_layer: &[(String, String)],
    prefix: &str,
) -> Vec<(usize, usize)> {
    let outer_layers = [root_layer.to_vec()];
    let mut spans = Vec::new();
    for local in ["m", "n", "s", "b", "e", "d", "x"] {
        spans.extend(xml::child_element_spans_in_scope(
            record,
            "r",
            local,
            &outer_layers,
            SPREADSHEET,
            prefix,
        ));
    }
    spans.sort_unstable();
    spans
}

fn shift_record(
    record: &str,
    shift: IndexShift,
    prefix: &str,
    root_layer: &[(String, String)],
) -> String {
    let Some(edges) = xml::element_edges_local(record, "r") else {
        return record.to_string();
    };
    if edges.close.is_none() {
        return record.to_string();
    }
    if edges.self_closing {
        let IndexShift::Insert(_) = shift else {
            return record.to_string();
        };
        let blank = qualify(prefix, "<m/>");
        let open = xml::open_to_paired(edges.open);
        let name = xml::qualified_name(record);
        return format!("{open}{blank}</{name}>");
    }
    let spans = record_value_spans(record, root_layer, prefix);
    match shift {
        IndexShift::Insert(at) => {
            let at = at.min(spans.len());
            let position = spans
                .get(at)
                .map(|(start, _)| *start)
                .or_else(|| spans.last().map(|(_, end)| *end))
                .unwrap_or(edges.body_start);
            let blank = qualify(prefix, "<m/>");
            xml::replace_span(record, (position, position), &blank)
        }
        IndexShift::Remove(at) => {
            let Some(&(start, end)) = spans.get(at) else {
                return record.to_string();
            };
            xml::replace_span(record, (start, end), "")
        }
    }
}

/// Insert or remove one record at the shift's index, keeping `count` truthful.
fn shift_records_rows(
    root_text: &str,
    spans: &[(usize, usize)],
    shift: IndexShift,
    fields: usize,
    prefix: &str,
) -> String {
    shift_child_span(root_text, "pivotCacheRecords", spans, shift, || {
        let blanks = "<m/>".repeat(fields);
        qualify(prefix, &format!("<r>{blanks}</r>"))
    })
    .unwrap_or_else(|| root_text.to_string())
}

/// Move a cache records part with the shift: every record's values for a field shift, or the
/// records themselves for a row shift.
fn shift_cache_records(text: &str, shift: CacheShift) -> String {
    let expanded = xml::paired_root(text);
    let source = expanded.as_deref().unwrap_or(text);
    let Some(prefix) = xml::root_namespace_prefix(source, SPREADSHEET) else {
        return text.to_string();
    };
    let Some(root) = xml::root_element(source) else {
        return text.to_string();
    };
    if xml::local_of(root.name) != "pivotCacheRecords" {
        return text.to_string();
    }
    let Some(close) = root.edges.close else {
        return text.to_string();
    };
    let root_start = root.edges.body_start.saturating_sub(root.edges.open.len());
    let Some(close_end) = source[close..].find('>').map(|at| close + at + 1) else {
        return text.to_string();
    };
    let root_text = &source[root_start..close_end];
    let root_layer = xml::namespace_layer(xml::open_of_local(root_text, "pivotCacheRecords"));
    let spans = container_child_spans(root_text, "pivotCacheRecords", "r", root_text);
    let new_root = match shift {
        CacheShift::Fields(field_shift) => {
            xml::replace_children(root_text, "pivotCacheRecords", &spans, &mut |record| {
                Some(shift_record(record, field_shift, &prefix, &root_layer))
            })
        }
        CacheShift::Rows { shift, fields } => {
            shift_records_rows(root_text, &spans, shift, fields, &prefix)
        }
    };
    if new_root == root_text {
        return text.to_string();
    }
    xml::replace_span(source, (root_start, close_end), &new_root)
}

/// Keep a cache definition's `recordCount` truthful after a row shift adds or removes a source row.
fn shift_cache_definition_record_count(text: &str, shift: IndexShift) -> String {
    let Some(root) = xml::root_element(text) else {
        return text.to_string();
    };
    let Some(current) = xml::attribute_value(root.edges.open, "recordCount")
        .and_then(|value| value.trim().parse::<usize>().ok())
    else {
        return text.to_string();
    };
    let next = match shift {
        IndexShift::Insert(_) => current.saturating_add(1),
        IndexShift::Remove(_) => current.saturating_sub(1),
    };
    if next == current {
        return text.to_string();
    }
    let open = xml::set_xml_attribute(root.edges.open, "recordCount", Some(&next.to_string()));
    replace_root_open(text, &root, &open)
}

fn shift_indexed_container(
    text: &str,
    container_local: &str,
    child_local: &str,
    attribute: &str,
    base_attribute: Option<&str>,
    shift: IndexShift,
) -> String {
    let Some((start, end)) = root_child_span(text, container_local) else {
        return text.to_string();
    };
    let container = &text[start..end];
    let spans = container_child_spans(text, container_local, child_local, container);
    let mut kept = 0usize;
    let updated = xml::replace_children(container, container_local, &spans, &mut |element| {
        let open = xml::open_of_local(element, child_local);
        let index = xml::attribute_value(open, attribute)
            .and_then(|value| value.trim().parse::<usize>().ok());
        let Some(next) = index.and_then(|index| shifted_field_index(index, shift)) else {
            if index.is_some() {
                return None;
            }
            kept += 1;
            return Some(element.to_string());
        };
        let mut updated = element.to_string();
        if Some(next) != index {
            updated = xml::set_xml_attribute(&updated, attribute, Some(&next.to_string()));
        }
        if let Some(base_attribute) = base_attribute
            && let Some(base) = xml::attribute_value(open, base_attribute)
                .and_then(|value| value.trim().parse::<usize>().ok())
            && (base > 0
                || xml::attribute_value(open, "baseItem")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .is_some_and(|item| item != 0))
        {
            match shifted_base_field_index(base, shift) {
                Some(base_next) if base_next != base => {
                    updated = xml::set_xml_attribute(
                        &updated,
                        base_attribute,
                        Some(&base_next.to_string()),
                    );
                }
                Some(_) => {}
                None => {
                    updated = xml::set_xml_attribute(&updated, base_attribute, Some("0"));
                    updated = xml::set_xml_attribute(&updated, "baseItem", Some("0"));
                }
            }
        }
        kept += 1;
        Some(updated)
    });
    if updated == container {
        return text.to_string();
    }
    let updated = xml::set_count_if_present(&updated, container_local, kept);
    xml::replace_span(text, (start, end), &updated)
}

fn shift_pivot_field_container(text: &str, shift: IndexShift) -> String {
    shift_container_child(text, "pivotFields", "pivotField", shift, |prefix| {
        qualify(prefix, r#"<pivotField defaultSubtotal="0" showAll="0"/>"#)
    })
}

fn shift_pivot_table_fields(text: &str, shift: IndexShift) -> String {
    let text = shift_indexed_container(text, "rowFields", "field", "x", None, shift);
    let text = shift_indexed_container(&text, "colFields", "field", "x", None, shift);
    let text = shift_indexed_container(&text, "pageFields", "pageField", "fld", None, shift);
    let text = shift_indexed_container(
        &text,
        "dataFields",
        "dataField",
        "fld",
        Some("baseField"),
        shift,
    );
    shift_pivot_field_container(&text, shift)
}

/// What a shift does to a cache definition and its records: move the fields, or add or remove a
/// record.
#[derive(Clone, Copy)]
enum CacheShift {
    Fields(IndexShift),
    Rows { shift: IndexShift, fields: usize },
}

/// The cache definitions a row or column shift moves, each with its change and its text.
fn shifted_caches(
    editor: &mut Editor,
    edit: &super::refs::Edit<'_>,
    axis: &str,
) -> Result<Vec<(String, CacheShift, String)>, Failure> {
    let mut shifted = Vec::new();
    for part in editor.part_names() {
        if !super::PIVOT_CACHE_DEFINITION_PART.is_match(&part) || !editor.is_text(&part) {
            continue;
        }
        let Some(text) = editor.read(&part)? else {
            continue;
        };
        let parsed = parse_cache(text.as_bytes());
        if !parsed.readable {
            continue;
        }
        let Some((sheet, reference)) = crate::pivot::worksheet_source(&parsed) else {
            continue;
        };
        let change = if axis == super::COLUMN {
            column_field_shift(edit, sheet, reference)
                .map(CacheShift::Fields)
                .filter(|_| {
                    parsed.fields.len() == crate::pivot::reference_columns(reference).unwrap_or(0)
                })
        } else {
            row_record_shift(edit, sheet, reference).map(|shift| CacheShift::Rows {
                shift,
                fields: parsed.fields.len(),
            })
        };
        let Some(change) = change else {
            continue;
        };
        shifted.push((part, change, text));
    }
    Ok(shifted)
}

/// Keep pivot caches, their records and layout field indices consistent when a row or column shift
/// enters or leaves a pivot's source range, so the pivot stays recomputable.
pub(super) fn maintain_shifted_caches(
    editor: &mut Editor,
    edit: &super::refs::Edit<'_>,
) -> Result<(), Failure> {
    let super::refs::Edit::Shift { axis, .. } = edit else {
        return Ok(());
    };
    if *axis != super::COLUMN && *axis != super::ROW {
        return Ok(());
    }
    let shifted = shifted_caches(editor, edit, axis)?;
    if shifted.is_empty() {
        return Ok(());
    }
    let entries = workbook_pivot_cache_entries(editor)?;
    let shifted_parts: HashSet<String> = shifted.iter().map(|(part, _, _)| part.clone()).collect();
    let mut tables_by_cache: HashMap<String, Vec<(String, String)>> = HashMap::new();
    if shifted
        .iter()
        .any(|(_, change, _)| matches!(change, CacheShift::Fields(_)))
    {
        for part in editor.part_names() {
            if !super::PIVOT_TABLE_PART.is_match(&part) || !editor.is_text(&part) {
                continue;
            }
            let Some(text) = editor.read(&part)? else {
                continue;
            };
            let info = parse_pivot_table(text.as_bytes());
            if !info.readable {
                continue;
            }
            let cache_part = {
                let mut parts = EditorParts {
                    editor,
                    entries: Some(&entries),
                };
                crate::pivot::resolve_cache_part(&mut parts, &part, info.cache_id.as_deref())?
            };
            let Some(cache) = cache_part else {
                continue;
            };
            if !shifted_parts.contains(&cache) {
                continue;
            }
            tables_by_cache.entry(cache).or_default().push((part, text));
        }
    }
    for (cache_part, change, text) in shifted {
        let cache_id = entries
            .iter()
            .find(|(_, target)| target == &cache_part)
            .map(|(id, _)| id.clone());
        let records = match resolve_records_part(editor, &cache_part, cache_id.as_deref())? {
            Some(records_part) if editor.is_text(&records_part) => editor
                .scan(&records_part)?
                .map(|records| (records_part, records)),
            _ => None,
        };
        let records_update = records.and_then(|(records_part, records)| {
            let updated = shift_cache_records(&records, change);
            (updated != records).then_some((records_part, records, updated))
        });
        let records_changed = records_update.is_some();
        let updated = match change {
            CacheShift::Fields(shift) => shift_cache_definition(&text, shift),
            CacheShift::Rows { shift, .. } if records_changed => {
                shift_cache_definition_record_count(&text, shift)
            }
            CacheShift::Rows { .. } => text.clone(),
        };
        if updated != text {
            editor.rewrite(&cache_part, &text, &updated);
            editor.mark_content();
        }
        if let Some((records_part, records, updated)) = records_update {
            editor.rewrite(&records_part, &records, &updated);
            editor.mark_content();
        }
        if let CacheShift::Fields(shift) = change {
            for (table_part, table_text) in tables_by_cache.get(&cache_part).into_iter().flatten() {
                let updated = shift_pivot_table_fields(table_text, shift);
                if updated != *table_text {
                    editor.rewrite(table_part, table_text, &updated);
                    editor.mark_content();
                }
            }
        }
    }
    Ok(())
}
