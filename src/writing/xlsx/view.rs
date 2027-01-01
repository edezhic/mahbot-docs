//! A sheet's view state: frozen and split panes, filters, and hidden rows and columns.
//!
//! These are view-only changes: they change what a person sees without changing the sheet's
//! content, so a protected sheet allows them and they raise no content note.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::Value;

use super::super::Editor;
use super::part_too_deep;
use super::{
    COL, COLUMN, Rect, col_entries, grid_rect, insert_rows, insert_worksheet_child, js_number,
    quoted, rect_label, reference_rect, relationships, row_cells, sheet_column_max, sheet_part,
    sheet_row_max, sheet_rows, sheet_view_edit, stringified,
};
use crate::formula::{self, Value as FormulaValue};
use crate::operation::Failure;
use crate::package::address::{Accept, column_value, parse_cell};
use crate::package::family::{REL_SHARED_STRINGS, REL_STYLES, REL_TABLE, SHARED_STRINGS_PART};
use crate::reading::ooxml;
use crate::support::{
    column_letters, escaped_x_string_attribute, is_true, one_line, part_directory, rels_part_for,
    resolve_part,
};
use crate::vocabulary::{vocabulary, xlsx_filter_operator};
use crate::writing::xml;
use crate::{FormulaInput, number, numfmt};

// ── panes ────────────────────────────────────────────────────────────────────────────────────

/// The cell a frozen pane starts at, from its split counts.
fn frozen_origin(rows: u64, columns: u64) -> String {
    format!(
        "{}{}",
        column_letters(usize::try_from(columns).unwrap_or(0)),
        rows.saturating_add(1)
    )
}

/// The `<pane>` element a freeze or split writes.
fn pane_element(rows: u64, columns: u64, cell: Option<&str>, split: Option<(f64, f64)>) -> String {
    let mut out = String::from("<pane");
    if let Some((x, y)) = split {
        if x != 0.0 {
            let _ = write!(out, " xSplit=\"{}\"", js_number(x));
        }
        if y != 0.0 {
            let _ = write!(out, " ySplit=\"{}\"", js_number(y));
        }
        if let Some(cell) = cell {
            let _ = write!(out, " topLeftCell=\"{}\"", escaped_x_string_attribute(cell));
        }
        out.push_str(" state=\"split\"/>");
        return out;
    }
    if columns > 0 {
        let _ = write!(out, " xSplit=\"{columns}\"");
    }
    if rows > 0 {
        let _ = write!(out, " ySplit=\"{rows}\"");
    }
    let origin = cell.map_or_else(|| frozen_origin(rows, columns), str::to_string);
    let _ = write!(
        out,
        " topLeftCell=\"{}\"",
        escaped_x_string_attribute(&origin)
    );
    let active = match (rows > 0, columns > 0) {
        (true, true) | (false, false) => "bottomRight",
        (true, false) => "bottomLeft",
        (false, true) => "topRight",
    };
    let _ = write!(out, " activePane=\"{active}\" state=\"frozen\"/>");
    out
}

/// Remove every `<pane>` element from a view.
fn without_pane(text: &str, outer_layers: &[Vec<(String, String)>], root_prefix: &str) -> String {
    xml::scoped_replace_elements_in(
        text,
        "spreadsheetml",
        root_prefix,
        outer_layers,
        |local, _| local == "pane",
        |_, _| Some(String::new()),
    )
}

/// One `<sheetView>` body with `pane` placed first, or only removed when `pane` is `None`.
fn with_pane_in_view(
    view: &str,
    pane: Option<&str>,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> String {
    if pane.is_none()
        && xml::scoped_element_spans_in(view, "pane", "spreadsheetml", root_prefix, outer_layers)
            .is_empty()
    {
        return view.to_string();
    }
    let expanded = xml::paired_root(view);
    let view = expanded.as_deref().unwrap_or(view);
    let cleaned = without_pane(view, outer_layers, root_prefix);
    let Some(parts) = xml::element_parts_local(&cleaned, "sheetView") else {
        return cleaned;
    };
    let next = match pane {
        Some(pane) => format!("{pane}{}", parts.body),
        None => parts.body.clone(),
    };
    let name = xml::first_tag_name(&parts.open).unwrap_or("sheetView");
    format!("{}{next}</{name}>", parts.open)
}

/// The sheet with its first view's pane replaced (or removed).
fn replace_pane(sheet: &str, pane: Option<&str>, part: &str) -> Result<String, Failure> {
    let prefix = xml::root_prefix(sheet);
    let pane = pane.map(|pane| xml::qualify_elements(&prefix, pane));
    xml::ensure_local_closed(sheet, "sheetViews", "the sheet part")?;
    xml::ensure_local_closed(sheet, "sheetView", "the sheet part")?;
    xml::ensure_local_closed(sheet, "pane", "the sheet part")?;
    if let Some(block) = xml::root_child_in_scope(sheet, "sheetViews", "spreadsheetml", &prefix) {
        let block_layers =
            xml::namespace_layers_at(sheet, block.start).map_err(|_| part_too_deep(part))?;
        let views = xml::child_element_spans_in_scope(
            &block.text,
            "sheetViews",
            "sheetView",
            &block_layers,
            "spreadsheetml",
            &prefix,
        );
        let updated_block = if let Some((view_start, view_end)) = views.first().copied() {
            let view_layers = xml::namespace_layers_at(sheet, block.start + view_start)
                .map_err(|_| part_too_deep(part))?;
            let next = with_pane_in_view(
                &block.text[view_start..view_end],
                pane.as_deref(),
                &view_layers,
                &prefix,
            );
            format!(
                "{}{next}{}",
                &block.text[..view_start],
                &block.text[view_end..]
            )
        } else if let Some(pane) = pane.as_deref() {
            let view_name = xml::qualified_local(&prefix, "sheetView");
            let element = format!("<{view_name} workbookViewId=\"0\">{pane}</{view_name}>");
            let block_name = xml::first_tag_name(&block.text).map_or_else(
                || xml::qualified_local(&prefix, "sheetViews"),
                str::to_string,
            );
            if let Some(parts) = xml::element_parts_local(&block.text, "sheetViews") {
                format!("{}{element}</{block_name}>", parts.open)
            } else {
                format!("<{block_name}>{element}</{block_name}>")
            }
        } else {
            block.text.clone()
        };
        if updated_block == block.text {
            return Ok(sheet.to_string());
        }
        return Ok(format!(
            "{}{updated_block}{}",
            &sheet[..block.start],
            &sheet[block.end..]
        ));
    }
    let Some(pane) = pane.as_deref() else {
        return Ok(sheet.to_string());
    };
    let element = xml::qualify_elements(
        &prefix,
        &format!("<sheetViews><sheetView workbookViewId=\"0\">{pane}</sheetView></sheetViews>"),
    );
    insert_worksheet_child(sheet, "sheetViews", &element)
}

/// `set_freeze`: a frozen pane stated by a cell or split counts, a split pane stated by twip
/// offsets, or removal when the freeze names the first cell or zero counts.
pub(super) fn set_freeze(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let shape = || Failure::usage(marks.get("edit_freeze_shape").to_string());
    let present = |key: &str| edit.get(key).is_some_and(|value| !value.is_null());
    let has_cell = present("cell");
    let has_counts = present("rows") || present("columns");
    let has_split = present("x_split") || present("y_split");
    let forms = usize::from(has_cell) + usize::from(has_counts) + usize::from(has_split);
    if forms == 0 || forms > 1 {
        return Err(shape());
    }
    if present("top_left_cell") && !has_split {
        return Err(shape());
    }
    let number = |key: &str| -> Result<Option<f64>, Failure> {
        match edit.get(key).filter(|value| !value.is_null()) {
            None => Ok(None),
            Some(value) => value
                .as_f64()
                .filter(|number| number.is_finite() && *number >= 0.0)
                .map(Some)
                .ok_or_else(shape),
        }
    };
    let pane = if has_split {
        let x = number("x_split")?.unwrap_or(0.0);
        let y = number("y_split")?.unwrap_or(0.0);
        let cell = if present("top_left_cell") {
            let address = super::cell_address(edit.get("top_left_cell"), "top_left_cell")?;
            Some(format!("{}{}", column_letters(address.column), address.row))
        } else {
            None
        };
        if x == 0.0 && y == 0.0 {
            None
        } else {
            Some(pane_element(0, 0, cell.as_deref(), Some((x, y))))
        }
    } else if has_cell {
        let address = super::cell_address(edit.get("cell"), "cell")?;
        let rows = address.row.saturating_sub(1);
        let columns = u64::try_from(address.column).unwrap_or(0);
        if rows == 0 && columns == 0 {
            None
        } else {
            let origin = format!("{}{}", column_letters(address.column), address.row);
            Some(pane_element(rows, columns, Some(&origin), None))
        }
    } else {
        let count = |key: &str| -> Result<u64, Failure> {
            match edit.get(key) {
                None | Some(Value::Null) => Ok(0),
                Some(value) => value.as_u64().ok_or_else(shape),
            }
        };
        let rows = count("rows")?;
        let columns = count("columns")?;
        if rows > sheet_row_max() || columns > u64::try_from(sheet_column_max()).unwrap_or(u64::MAX)
        {
            return Err(shape());
        }
        if rows == 0 && columns == 0 {
            None
        } else {
            Some(pane_element(rows, columns, None, None))
        }
    };
    sheet_view_edit(editor, &sheet.part, |sheet_text, _| {
        replace_pane(sheet_text, pane.as_deref(), &sheet.part)
    })
}

// ── hidden rows and columns ──────────────────────────────────────────────────────────────────

fn hidden_limit(mark_key: &str, count: usize, max: usize) -> Failure {
    Failure::usage(vocabulary().marks.format(
        mark_key,
        &[("count", &count.to_string()), ("max", &max.to_string())],
    ))
}

/// Sorted, disjoint closed ranges of line numbers a request names.
struct LineRanges(Vec<(u64, u64)>);

impl LineRanges {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn contains(&self, number: u64) -> bool {
        let index = self.0.partition_point(|&(_, high)| high < number);
        self.0
            .get(index)
            .is_some_and(|&(low, high)| low <= number && number <= high)
    }

    fn total(&self) -> u64 {
        self.0.iter().fold(0u64, |total, &(low, high)| {
            total.saturating_add(high.saturating_sub(low).saturating_add(1))
        })
    }

    fn check_limit(&self, limit: usize, mark_key: &'static str) -> Result<(), Failure> {
        let total = self.total();
        let max = u64::try_from(limit).unwrap_or(u64::MAX);
        if total > max {
            return Err(hidden_limit(
                mark_key,
                usize::try_from(total).unwrap_or(usize::MAX),
                limit,
            ));
        }
        Ok(())
    }

    fn expand(&self, limit: usize, mark_key: &'static str) -> Result<Vec<u64>, Failure> {
        self.check_limit(limit, mark_key)?;
        let mut out = Vec::with_capacity(usize::try_from(self.total()).unwrap_or(0));
        for &(low, high) in &self.0 {
            out.extend(low..=high);
        }
        Ok(out)
    }
}

fn push_token(
    token: &str,
    parse: &impl Fn(&str) -> Option<u64>,
    refuse: &impl Fn(&str) -> Failure,
) -> Result<(u64, u64), Failure> {
    let parts: Vec<&str> = token.split([':', '-']).collect();
    if parts.is_empty() || parts.len() > 2 {
        return Err(refuse(token));
    }
    let mut ends = Vec::new();
    for part in parts {
        ends.push(parse(part).ok_or_else(|| refuse(token))?);
    }
    Ok(if ends.len() == 1 {
        (ends[0], ends[0])
    } else {
        (ends[0].min(ends[1]), ends[0].max(ends[1]))
    })
}

/// Numbers named by a value: a number, a `"2-4"` or `"2:4"` range or a list of either.
fn line_ranges(
    value: Option<&Value>,
    parse: impl Fn(&str) -> Option<u64>,
    refuse: impl Fn(&str) -> Failure,
) -> Result<LineRanges, Failure> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let push_text = |text: &str, ranges: &mut Vec<(u64, u64)>| -> Result<(), Failure> {
        let mut seen = false;
        for token in text
            .split(',')
            .map(str::trim)
            .filter(|token| !token.is_empty())
        {
            seen = true;
            ranges.push(push_token(token, &parse, &refuse)?);
        }
        if !seen {
            return Err(refuse(text));
        }
        Ok(())
    };
    match value {
        None | Some(Value::Null) => {}
        Some(Value::Number(number)) => {
            if let Some(number) = number.as_u64() {
                ranges.push(push_token(&number.to_string(), &parse, &refuse)?);
            } else {
                return Err(refuse(&stringified(value)));
            }
        }
        Some(Value::String(text)) => push_text(text, &mut ranges)?,
        Some(Value::Array(items)) => {
            for item in items {
                match item {
                    Value::Number(n) if n.as_u64().is_some() => {
                        ranges.push(push_token(&n.to_string(), &parse, &refuse)?);
                    }
                    Value::String(text) => push_text(text, &mut ranges)?,
                    _ => return Err(refuse(&stringified(Some(item)))),
                }
            }
        }
        Some(other) => return Err(refuse(&stringified(Some(other)))),
    }
    ranges.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (low, high) in ranges {
        if let Some(last) = merged.last_mut()
            && low <= last.1.saturating_add(1)
        {
            last.1 = last.1.max(high);
            continue;
        }
        merged.push((low, high));
    }
    Ok(LineRanges(merged))
}

/// Rows named by a value.
fn row_ranges(value: Option<&Value>) -> Result<LineRanges, Failure> {
    let max = sheet_row_max();
    line_ranges(
        value,
        |part| {
            part.trim()
                .parse::<u64>()
                .ok()
                .filter(|number| (1..=max).contains(number))
        },
        |value| {
            Failure::usage(vocabulary().marks.format(
                "edit_row_number",
                &[("max", &max.to_string()), ("value", value)],
            ))
        },
    )
}

/// Columns named by a value.
fn column_ranges(value: Option<&Value>) -> Result<LineRanges, Failure> {
    let max = u64::try_from(sheet_column_max()).unwrap_or(u64::MAX);
    let last = column_letters(sheet_column_max().saturating_sub(1));
    line_ranges(
        value,
        |part| {
            let cleaned: String = part.trim().chars().filter(|c| *c != '$').collect();
            if cleaned.is_empty() || !cleaned.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            column_value(&cleaned.to_ascii_uppercase())
                .and_then(|column| u64::try_from(column.saturating_add(1)).ok())
                .filter(|number| (1..=max).contains(number))
        },
        |value| {
            Failure::usage(
                vocabulary()
                    .marks
                    .format("edit_column_letters", &[("last", &last), ("value", value)]),
            )
        },
    )
}

/// The hidden rows among `parsed`'s `<row hidden="1">` elements.
fn hidden_rows_of(parsed: &[super::SheetRow]) -> BTreeSet<u64> {
    parsed
        .iter()
        .filter(|row| {
            xml::attribute_value(xml::open_of_local(&row.xml, super::ROW), "hidden")
                .is_some_and(is_true)
        })
        .map(|row| row.number)
        .collect()
}

/// `element` with its `hidden` flag set to `hidden`, keeping its bytes when the flag already
/// states that.
fn set_hidden_flag(element: &str, local: &str, hidden: bool) -> String {
    let open = xml::open_of_local(element, local);
    let current = xml::attribute_value(open, "hidden").is_some_and(is_true);
    if current == hidden {
        element.to_string()
    } else if hidden {
        xml::set_xml_attribute(element, "hidden", Some("1"))
    } else {
        xml::set_xml_attribute(element, "hidden", None)
    }
}

/// A sheet with each row `change` answers `Some(true)` hidden, `Some(false)` shown and `None` left
/// alone, writing the `missing` rows as empty hidden rows.
fn write_row_hidden(
    sheet: &str,
    parsed: &[super::SheetRow],
    change: impl Fn(u64) -> Option<bool>,
    missing: &[u64],
    part: &str,
) -> Result<String, Failure> {
    let mut out = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    for row in parsed {
        let Some(hidden) = change(row.number) else {
            continue;
        };
        let updated = set_hidden_flag(&row.xml, super::ROW, hidden);
        if updated != row.xml {
            out.push_str(&sheet[copied..row.start]);
            out.push_str(&updated);
            copied = row.end;
        }
    }
    out.push_str(&sheet[copied..]);
    if missing.is_empty() {
        return Ok(out);
    }
    let row_name = xml::qualified_local(&xml::root_prefix(sheet), super::ROW);
    let elements: Vec<(u64, String)> = missing
        .iter()
        .map(|row| (*row, format!("<{row_name} r=\"{row}\" hidden=\"1\"/>")))
        .collect();
    insert_rows(&out, &elements, part)
}

/// Which columns a hidden-column edit selects.
#[derive(Clone, Copy)]
enum ColumnSelection<'a> {
    /// Selected ranges, hiding them and creating ranges for absent columns.
    Set(&'a LineRanges),
    /// A range list, clearing the existing ranges' hidden flag.
    Clear(&'a LineRanges),
}

/// A hidden range for every selected column no existing `<col>` entry covers.
fn add_missing_column(
    segments: &mut Vec<super::ColSegment>,
    entries: &[super::ColEntry],
    col: &str,
    low: u64,
    high: u64,
) {
    segments.push(super::ColSegment {
        min: low,
        max: high,
        text: format!("<{col} min=\"{low}\" max=\"{high}\" hidden=\"1\"/>"),
        source: super::col_insertion_source(entries, low),
    });
}

/// Split the sheet's column ranges at the named boundaries, then hide or unhide the selection.
fn set_columns_hidden(
    editor: &mut Editor,
    sheet: &str,
    selection: ColumnSelection<'_>,
) -> Result<String, Failure> {
    xml::ensure_local_closed(sheet, COL, "the sheet part")?;
    let entries = col_entries(sheet);
    let ranges = match &selection {
        ColumnSelection::Set(ranges) | ColumnSelection::Clear(ranges) => *ranges,
    };
    let mut bounds: BTreeSet<u64> = BTreeSet::new();
    for &(low, high) in &ranges.0 {
        bounds.insert(low);
        bounds.insert(high.saturating_add(1));
    }
    let (mut segments, preserved) = super::split_cols_charged(editor, &entries, &bounds)?;
    let mut changed = false;
    match &selection {
        ColumnSelection::Set(ranges) => {
            let col = xml::qualified_local(&xml::root_prefix(sheet), COL);
            for segment in &mut segments {
                if ranges.contains(segment.min) {
                    let next = set_hidden_flag(&segment.text, COL, true);
                    changed |= next != segment.text;
                    segment.text = next;
                }
            }
            let mut covered: Vec<(u64, u64)> = segments
                .iter()
                .filter(|segment| ranges.contains(segment.min))
                .map(|segment| (segment.min, segment.max))
                .collect();
            covered.sort_unstable();
            let mut cursor = 0usize;
            for &(low, high) in &ranges.0 {
                while cursor < covered.len() && covered[cursor].1 < low {
                    cursor += 1;
                }
                let mut at = low;
                let mut probe = cursor;
                while probe < covered.len() && covered[probe].0 <= high {
                    let (start, end) = covered[probe];
                    if start > at {
                        add_missing_column(&mut segments, &entries, &col, at, start - 1);
                        changed = true;
                    }
                    at = at.max(end.saturating_add(1));
                    if at > high {
                        break;
                    }
                    probe += 1;
                }
                if at <= high {
                    add_missing_column(&mut segments, &entries, &col, at, high);
                    changed = true;
                }
            }
        }
        ColumnSelection::Clear(ranges) => {
            for segment in &mut segments {
                if ranges.contains(segment.min) {
                    let next = set_hidden_flag(&segment.text, COL, false);
                    changed |= next != segment.text;
                    segment.text = next;
                }
            }
        }
    }
    if !changed {
        return Ok(sheet.to_string());
    }
    super::write_cols(sheet, &segments, &preserved, true)
}

/// `set_hidden`: hide or unhide rows or columns; hiding every row is refused.
pub(super) fn set_hidden(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let hidden = match edit.get("hidden") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => *flag,
        Some(other) => {
            return Err(Failure::usage(marks.format(
                "edit_toggle_boolean",
                &[("toggle", "hidden"), ("value", &stringified(Some(other)))],
            )));
        }
    };
    let limit = vocabulary().limits.xlsx_hidden_lines_max;
    let rows = row_ranges(edit.get("rows"))?;
    let columns = column_ranges(edit.get("columns"))?;
    if rows.is_empty() && columns.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_hidden_selection").to_string(),
        ));
    }
    let row_set: BTreeSet<u64> = if hidden {
        rows.expand(limit, "edit_hidden_rows_limit")?
            .into_iter()
            .collect()
    } else {
        BTreeSet::new()
    };
    if hidden {
        columns.check_limit(limit, "edit_hidden_columns_limit")?;
    }
    sheet_view_edit(editor, &sheet.part, |sheet_text, editor| {
        let parsed = sheet_rows(sheet_text, &sheet.part)?;
        if hidden && !row_set.is_empty() {
            let mut after = hidden_rows_of(&parsed);
            after.extend(row_set.iter().copied());
            let present: BTreeSet<u64> = parsed.iter().map(|row| row.number).collect();
            if !present.is_empty() && present.is_subset(&after) {
                return Err(Failure::usage(
                    marks.format("edit_hide_all_rows", &[("sheet", &quoted(&sheet.name))]),
                ));
            }
        }
        let mut next = sheet_text.to_string();
        if !rows.is_empty() {
            let present: BTreeSet<u64> = parsed.iter().map(|row| row.number).collect();
            let missing: Vec<u64> = if hidden {
                row_set
                    .iter()
                    .filter(|row| !present.contains(row))
                    .copied()
                    .collect()
            } else {
                Vec::new()
            };
            next = write_row_hidden(
                &next,
                &parsed,
                |row| {
                    let selected = if hidden {
                        row_set.contains(&row)
                    } else {
                        rows.contains(row)
                    };
                    selected.then_some(hidden)
                },
                &missing,
                &sheet.part,
            )?;
        }
        if !columns.is_empty() {
            let selection = if hidden {
                ColumnSelection::Set(&columns)
            } else {
                ColumnSelection::Clear(&columns)
            };
            next = set_columns_hidden(editor, &next, selection)?;
        }
        Ok(next)
    })
}

// ── filters ──────────────────────────────────────────────────────────────────────────────────

/// One column filter criterion.
#[derive(Clone, Debug)]
enum Criterion {
    Values {
        column: usize,
        values: Vec<String>,
        blank: bool,
    },
    Custom {
        column: usize,
        comparisons: Vec<(String, String)>,
        and: bool,
    },
    Top {
        column: usize,
        value: f64,
        percent: bool,
        bottom: bool,
    },
}

/// The scalar text a filter compares: strings as written, numbers in the engine's general form,
/// booleans as words and null as blank.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => number.as_f64().map(number::general),
        Value::Bool(flag) => Some(if *flag { "true" } else { "false" }.to_string()),
        _ => None,
    }
}

fn criterion_refusal(value: &Value) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_filter_criteria",
        &[("value", &stringified(Some(value)))],
    ))
}

fn criterion_column(value: Option<&Value>) -> Result<usize, Failure> {
    let Some(text) = value.and_then(Value::as_str) else {
        return Err(criterion_refusal(value.unwrap_or(&Value::Null)));
    };
    let cleaned: String = text.chars().filter(|c| *c != '$').collect();
    column_value(&cleaned.to_ascii_uppercase())
        .filter(|column| column.saturating_add(1) <= sheet_column_max())
        .ok_or_else(|| criterion_refusal(value.unwrap_or(&Value::Null)))
}

/// Parse one criterion object.
#[expect(
    clippy::too_many_lines,
    reason = "every filter criterion shape is bounded in one place"
)]
fn parse_criterion(value: &Value) -> Result<Criterion, Failure> {
    let Some(object) = value.as_object() else {
        return Err(criterion_refusal(value));
    };
    let column = criterion_column(object.get(COLUMN))?;
    if let Some(values) = object.get("values") {
        if !object
            .keys()
            .all(|key| matches!(key.as_str(), "column" | "values"))
        {
            return Err(criterion_refusal(value));
        }
        let Some(items) = values.as_array() else {
            return Err(criterion_refusal(value));
        };
        let mut out = Vec::new();
        let mut blank = false;
        for item in items {
            match item {
                Value::Null => blank = true,
                Value::String(text) if text.is_empty() => blank = true,
                _ => match scalar_text(item) {
                    Some(text) => out.push(text),
                    None => return Err(criterion_refusal(item)),
                },
            }
        }
        return Ok(Criterion::Values {
            column,
            values: out,
            blank,
        });
    }
    if object.contains_key("operator") {
        if !object.keys().all(|key| {
            matches!(
                key.as_str(),
                "column" | "operator" | "value" | "operator2" | "value2" | "and"
            )
        }) {
            return Err(criterion_refusal(value));
        }
        let Some(operator) = object
            .get("operator")
            .and_then(Value::as_str)
            .and_then(xlsx_filter_operator)
            .map(|(word, _)| word)
        else {
            return Err(criterion_refusal(value));
        };
        let Some(first) = object.get("value").and_then(scalar_text) else {
            return Err(criterion_refusal(value));
        };
        let mut pairs = vec![(operator.to_string(), first)];
        let second_operator = match object.get("operator2") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(
                xlsx_filter_operator(text)
                    .map(|(word, _)| word)
                    .ok_or_else(|| criterion_refusal(value))?,
            ),
            Some(_) => return Err(criterion_refusal(value)),
        };
        let second_value = match object.get("value2") {
            None | Some(Value::Null) => None,
            Some(item) => Some(scalar_text(item).ok_or_else(|| criterion_refusal(value))?),
        };
        match (second_operator, second_value) {
            (None, None) => {}
            (Some(operator), Some(value)) => pairs.push((operator.to_string(), value)),
            _ => return Err(criterion_refusal(value)),
        }
        let and = match object.get("and") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => return Err(criterion_refusal(value)),
        };
        return Ok(Criterion::Custom {
            column,
            comparisons: pairs,
            and,
        });
    }
    if let Some(top) = object.get("top") {
        if !object
            .keys()
            .all(|key| matches!(key.as_str(), "column" | "top" | "percent" | "bottom"))
        {
            return Err(criterion_refusal(value));
        }
        let percent = match object.get("percent") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => return Err(criterion_refusal(value)),
        };
        let bottom = match object.get("bottom") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => return Err(criterion_refusal(value)),
        };
        let Some(count) = top.as_f64().filter(|count| {
            count.is_finite()
                && if percent {
                    *count > 0.0 && *count <= 100.0
                } else {
                    *count >= 1.0 && count.fract() == 0.0
                }
        }) else {
            return Err(criterion_refusal(value));
        };
        return Ok(Criterion::Top {
            column,
            value: count,
            percent,
            bottom,
        });
    }
    Err(criterion_refusal(value))
}

/// The refusal a second criterion naming the same filter column owes.
fn duplicate_column(column: usize, rect: &Rect) -> Failure {
    let name = column_letters(column);
    Failure::usage(vocabulary().marks.format(
        "edit_filter_duplicate_column",
        &[("column", &name), ("range", &rect_label(rect))],
    ))
}

fn criterion_column_of(criterion: &Criterion) -> usize {
    match criterion {
        Criterion::Values { column, .. }
        | Criterion::Custom { column, .. }
        | Criterion::Top { column, .. } => *column,
    }
}

/// Parse the filter's `criteria` list, checking each criterion's shape and column name before any
/// table or sheet part is read.
fn parse_criteria(value: Option<&Value>) -> Result<Vec<Criterion>, Failure> {
    let marks = &vocabulary().marks;
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(parse_criterion).collect(),
        Some(other) => Err(Failure::usage(marks.format(
            "edit_filter_criteria",
            &[("value", &stringified(Some(other)))],
        ))),
    }
}

/// Check the parsed criteria's columns are inside `rect` and name distinct columns.
fn fit_criteria(criteria: Vec<Criterion>, rect: &Rect) -> Result<Vec<Criterion>, Failure> {
    let marks = &vocabulary().marks;
    let mut seen = HashSet::new();
    for criterion in &criteria {
        let column = criterion_column_of(criterion);
        if column < rect.first_column || column > rect.last_column {
            return Err(Failure::usage(marks.format(
                "edit_filter_column_outside",
                &[
                    (COLUMN, &column_letters(column)),
                    ("range", &rect_label(rect)),
                ],
            )));
        }
        if !seen.insert(column) {
            return Err(duplicate_column(column, rect));
        }
    }
    Ok(criteria)
}

/// The OOXML `filterColumn` children a criterion writes, under the part's own spreadsheetml
/// prefix.
fn criteria_xml(criteria: &[Criterion], rect: &Rect, prefix: &str) -> String {
    let q = |local: &str| xml::qualified_local(prefix, local);
    let mut out = String::new();
    for criterion in criteria {
        let (column, inner) = match criterion {
            Criterion::Values {
                column,
                values,
                blank,
            } => {
                let filters = q("filters");
                let mut inner = format!("<{filters}");
                if *blank {
                    inner.push_str(" blank=\"1\"");
                }
                inner.push('>');
                let filter = q("filter");
                for value in values {
                    let _ = write!(
                        inner,
                        "<{filter} val=\"{}\"/>",
                        escaped_x_string_attribute(value)
                    );
                }
                let _ = write!(inner, "</{filters}>");
                (column.saturating_sub(rect.first_column), inner)
            }
            Criterion::Custom {
                column,
                comparisons,
                and,
            } => {
                let custom_filters = q("customFilters");
                let mut inner = format!("<{custom_filters}");
                if comparisons.len() > 1 {
                    let _ = write!(inner, " and=\"{}\"", u8::from(*and));
                }
                inner.push('>');
                let custom_filter = q("customFilter");
                for (operator, value) in comparisons {
                    let _ = write!(
                        inner,
                        "<{custom_filter} operator=\"{operator}\" val=\"{}\"/>",
                        escaped_x_string_attribute(value)
                    );
                }
                let _ = write!(inner, "</{custom_filters}>");
                (column.saturating_sub(rect.first_column), inner)
            }
            Criterion::Top {
                column,
                value,
                percent,
                bottom,
            } => {
                let top10 = q("top10");
                (
                    column.saturating_sub(rect.first_column),
                    format!(
                        "<{top10} val=\"{}\" percent=\"{}\" top=\"{}\"/>",
                        js_number(*value),
                        u8::from(*percent),
                        u8::from(!*bottom)
                    ),
                )
            }
        };
        let filter_column = q("filterColumn");
        let _ = write!(
            out,
            "<{filter_column} colId=\"{column}\">{inner}</{filter_column}>"
        );
    }
    out
}

/// A table part on a sheet: its part name, name, range and its own relationships.
struct SheetTable {
    part: String,
    name: String,
    rect: Rect,
    data_rect: Rect,
    filter_rect: Rect,
}

/// The `table` field of a filter request: absent, or a table's name.
fn requested_table(edit: &Value) -> Result<Option<&str>, Failure> {
    match edit.get("table") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => Ok(Some(name.as_str())),
        Some(_) => Err(Failure::usage(
            vocabulary().marks.get("edit_filter_shape").to_string(),
        )),
    }
}

/// The sheet's table addressed by `name`, or the refusal naming it missing.
fn table_named(
    editor: &mut Editor,
    sheet_name: &str,
    sheet_part: &str,
    name: &str,
) -> Result<SheetTable, Failure> {
    sheet_tables(editor, sheet_part)?
        .into_iter()
        .find(|table| table.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| {
            Failure::usage(vocabulary().marks.format(
                "edit_filter_table_name_missing",
                &[("sheet", &quoted(sheet_name)), ("name", &quoted(name))],
            ))
        })
}

/// Every table part the sheet's relationships name.
fn sheet_tables(editor: &mut Editor, sheet_part: &str) -> Result<Vec<SheetTable>, Failure> {
    let rels_part = rels_part_for(sheet_part);
    let rels_text = editor.read(&rels_part)?.unwrap_or_default();
    let base = part_directory(sheet_part);
    let mut out = Vec::new();
    for rel in relationships(&rels_text) {
        if rel.external || !rel.kind.ends_with(REL_TABLE) {
            continue;
        }
        let part = resolve_part(base, &rel.target);
        let Some(text) = editor.read(&part)? else {
            continue;
        };
        xml::ensure_local_closed(&text, "table", "the table part")?;
        let Some(root) = xml::root_element(&text) else {
            continue;
        };
        if xml::local_of(root.name) != "table"
            || xml::root_namespace_prefix(&text, "spreadsheetml").is_none()
        {
            continue;
        }
        let open = root.edges.open;
        let Some(reference) = xml::attribute_value(open, "ref") else {
            continue;
        };
        let Some(rect) = reference_rect(reference) else {
            continue;
        };
        let name = |attribute: &str| {
            xml::attribute_value(open, attribute)
                .map(|raw| one_line(xml::xml_unescape(raw).trim().to_owned()))
                .filter(|name| !name.is_empty())
        };
        let name = name("displayName")
            .or_else(|| name("name"))
            .unwrap_or_default();
        let totals = xml::attribute_value(open, "totalsRowCount")
            .filter(|value| value.chars().all(|c| c.is_ascii_digit()))
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let data_rect = Rect {
            last_row: rect.last_row.saturating_sub(totals).max(rect.first_row),
            ..rect
        };
        let filter_rect = xml::root_child_in_scope(
            &text,
            "autoFilter",
            "spreadsheetml",
            &xml::root_prefix(&text),
        )
        .and_then(|filter| {
            let filter_open = xml::open_of_local(&filter.text, "autoFilter");
            xml::attribute_value(filter_open, "ref").and_then(reference_rect)
        })
        .unwrap_or(data_rect);
        out.push(SheetTable {
            part,
            name,
            rect,
            data_rect,
            filter_rect,
        });
    }
    Ok(out)
}

/// The part's root when it is a spreadsheetml `<table>`, after the table root and its
/// `autoFilter` element are guarded closed; `None` for a part that is not a table.
fn table_part_root(part: &str) -> Result<Option<xml::RootElement<'_>>, Failure> {
    xml::ensure_local_closed(part, "table", "the table part")?;
    let Some(root) = xml::root_element(part) else {
        return Ok(None);
    };
    if xml::local_of(root.name) != "table"
        || xml::root_namespace_prefix(part, "spreadsheetml").is_none()
    {
        return Ok(None);
    }
    xml::ensure_local_closed(part, "autoFilter", "the table part")?;
    Ok(Some(root))
}

/// Write an `<autoFilter>` element into a table part.
fn set_table_filter_xml(
    part: &str,
    rect: &Rect,
    criteria: &[Criterion],
) -> Result<Option<String>, Failure> {
    let Some(root) = table_part_root(part)? else {
        return Ok(None);
    };
    let prefix = xml::root_prefix(part);
    let existing = xml::root_child_in_scope(part, "autoFilter", "spreadsheetml", &prefix);
    let element = auto_filter_xml(
        existing.as_ref().map(|span| span.text.as_str()),
        &prefix,
        rect,
        criteria,
    );
    if let Some(existing) = existing {
        return Ok(Some(format!(
            "{}{element}{}",
            &part[..existing.start],
            &part[existing.end..]
        )));
    }
    if root.edges.self_closing {
        let open_start = root.edges.body_start.saturating_sub(root.edges.open.len());
        let opened = xml::open_to_paired(root.edges.open);
        return Ok(Some(format!(
            "{}{opened}{element}</{}>{}",
            &part[..open_start],
            root.name,
            &part[root.edges.body_start..]
        )));
    }
    Ok(Some(format!(
        "{}{element}{}",
        &part[..root.edges.body_start],
        &part[root.edges.body_start..]
    )))
}

/// Remove an `<autoFilter>` element from a table part.
fn without_auto_filter(part: &str) -> Result<String, Failure> {
    if table_part_root(part)?.is_none() {
        return Ok(part.to_string());
    }
    let Some(existing) =
        xml::root_child_in_scope(part, "autoFilter", "spreadsheetml", &xml::root_prefix(part))
    else {
        return Ok(part.to_string());
    };
    Ok(format!(
        "{}{}",
        &part[..existing.start],
        &part[existing.end..]
    ))
}

/// The text of `element`'s `<t>` runs in the spreadsheetml namespace, skipping phonetic `<rPh>`
/// runs. The walk stops silently at the vocabulary's element-depth bound.
fn run_text(element: &str, local: &str, outer: &xml::ScopeChain, root_prefix: &str) -> String {
    let Some(edges) = xml::element_edges_local(element, local) else {
        return String::new();
    };
    if edges.self_closing {
        return String::new();
    }
    let Some(close) = edges.close else {
        return String::new();
    };
    let mut text = String::new();
    let scope = outer.push(xml::namespace_layer(edges.open));
    collect_run_text(
        &element[edges.body_start..close],
        &scope,
        root_prefix,
        &mut text,
    );
    text
}

/// Walk `body` once, appending the text of every `<t>` run its matching `<r>` runs enclose. The walk
/// stops silently at the vocabulary's element-depth bound.
fn collect_run_text(body: &str, outer: &xml::ScopeChain, root_prefix: &str, out: &mut String) {
    let Ok(mut walk) = xml::ScopeWalk::of_chain(outer) else {
        return;
    };
    let mut ignored = 0usize;
    let mut skip_until = 0usize;
    for token in xml::tag_token_iter(body) {
        if token.start < skip_until {
            continue;
        }
        if matches!(token.kind, xml::TagKind::Close) {
            walk.leave();
            ignored = ignored.saturating_sub(1);
            continue;
        }
        let tag = &body[token.start..token.end];
        if ignored > 0 {
            if matches!(token.kind, xml::TagKind::Open) {
                if walk.enter(Vec::new()).is_err() {
                    return;
                }
                ignored += 1;
            } else if walk.check_depth().is_err() {
                return;
            }
            continue;
        }
        let empty = matches!(token.kind, xml::TagKind::Empty);
        if walk.enter(xml::namespace_layer(tag)).is_err() {
            return;
        }
        let local = xml::local_of(token.name);
        let matching = walk.matches(token.name, "spreadsheetml", root_prefix);
        if matching && local == "t" {
            let Some(end) = xml::element_end_from_open(body, &token) else {
                walk.leave();
                continue;
            };
            skip_until = end;
            if !empty
                && let Some(edges) = xml::element_edges_local(&body[token.start..end], local)
                && let Some(close) = edges.close
            {
                out.push_str(&xml::element_text(
                    &body[token.start + edges.body_start..token.start + close],
                ));
            }
            walk.leave();
            continue;
        }
        if empty {
            walk.leave();
        } else if !(matching && local == "r") {
            ignored += 1;
        }
    }
}

/// The number formats a filter reads to show a numeric cell the way the sheet does.
#[derive(Default)]
struct FilterFormats {
    formats: ooxml::Styles,
    date1904: bool,
}

impl FilterFormats {
    fn new(styles: &str, workbook: &str) -> Self {
        Self {
            formats: ooxml::Styles::from_styles_part(styles.as_bytes()),
            date1904: ooxml::workbook_date1904(workbook.as_bytes()),
        }
    }

    fn numeric_display(&self, value: f64, style: Option<&str>) -> String {
        let index = style.and_then(|style| style.parse::<usize>().ok());
        let (id, code) = self.formats.number_format(index);
        numfmt::general_or_display(value, id, code, self.date1904)
            .unwrap_or_else(|| number::general(value))
    }
}

/// What a filter compares and ranks a cell by: its displayed scalar text and its numeric value.
struct FilterCell {
    text: Option<String>,
    number: Option<f64>,
}

/// The scalar text and numeric value one cell shows for a filter.
#[expect(
    clippy::too_many_arguments,
    reason = "the cell, its scope, range, computation, shared strings, style, formats and root prefix are one filter value's inputs"
)]
fn cell_value(
    cell_xml: &str,
    outer: &xml::ScopeChain,
    reference: &str,
    computed: Option<&formula::SheetComputed>,
    shared: &[String],
    style: Option<&str>,
    formats: &FilterFormats,
    root_prefix: &str,
) -> Result<FilterCell, xml::TooDeep> {
    let blank = || FilterCell {
        text: None,
        number: None,
    };
    let xml_text = cell_xml;
    let open = xml::open_of_local(xml_text, "c");
    let kind = xml::attribute_value(open, "t").unwrap_or_default();
    let has_formula = xml::first_main_element_in(xml_text, "f", outer, root_prefix)?.is_some();
    let computed_cell = computed.and_then(|computed| {
        let address = parse_cell(reference, Accept::EDIT)?;
        let column = address
            .column
            .as_ref()
            .and_then(|part| column_value(part.text))?;
        let row = address
            .row
            .as_ref()
            .and_then(|part| part.text.parse::<u32>().ok())?;
        computed.cell(u32::try_from(column).unwrap_or(0).saturating_add(1), row)
    });
    if let Some(computed_cell) = computed_cell
        && (has_formula || computed_cell.spill || computed_cell.data_table)
    {
        if let Some(value) = &computed_cell.value {
            return Ok(formula_scalar(value, style, formats));
        }
        if let Some(value) = &computed_cell.stated {
            return Ok(formula_scalar(value, style, formats));
        }
    }
    if let Some(value) = xml::first_main_element_in(xml_text, "v", outer, root_prefix)? {
        let text = xml::element_text(
            &xml::element_parts_local(&value.text, "v")
                .map(|parts| parts.body)
                .unwrap_or_default(),
        )
        .into_owned();
        match kind {
            "s" => {
                let Some(index) = text.trim().parse::<usize>().ok() else {
                    return Ok(blank());
                };
                return Ok(FilterCell {
                    text: shared.get(index).cloned().filter(|text| !text.is_empty()),
                    number: None,
                });
            }
            "b" => {
                return Ok(FilterCell {
                    text: Some(if text.trim() == "1" { "true" } else { "false" }.to_string()),
                    number: None,
                });
            }
            "e" => {
                return Ok(FilterCell {
                    text: Some(text),
                    number: None,
                });
            }
            "str" => {
                return Ok(FilterCell {
                    text: Some(text).filter(|text| !text.is_empty()),
                    number: None,
                });
            }
            "inlineStr" => {}
            _ => {
                if let Ok(number) = text.trim().parse::<f64>() {
                    return Ok(FilterCell {
                        text: Some(formats.numeric_display(number, style)),
                        number: Some(number),
                    });
                }
                return Ok(FilterCell {
                    text: Some(text).filter(|text| !text.is_empty()),
                    number: None,
                });
            }
        }
    }
    if kind == "inlineStr" {
        let Some(is) = xml::first_main_element_in(xml_text, "is", outer, root_prefix)? else {
            return Ok(blank());
        };
        let cell_scope = outer.push(xml::namespace_layer(xml::open_of_local(xml_text, "c")));
        let text = one_line(run_text(&is.text, "is", &cell_scope, root_prefix));
        return Ok(FilterCell {
            text: (!text.is_empty()).then_some(text),
            number: None,
        });
    }
    Ok(blank())
}

/// A formula value as a filter reads it.
fn formula_scalar(
    value: &FormulaValue,
    style: Option<&str>,
    formats: &FilterFormats,
) -> FilterCell {
    match value.scalar() {
        FormulaValue::Number(number) => FilterCell {
            text: Some(formats.numeric_display(*number, style)),
            number: Some(*number),
        },
        FormulaValue::Text(text) => FilterCell {
            text: (!text.is_empty()).then(|| text.clone()),
            number: None,
        },
        FormulaValue::Bool(flag) => FilterCell {
            text: Some(if *flag { "true" } else { "false" }.to_string()),
            number: None,
        },
        FormulaValue::Error(error) => FilterCell {
            text: Some(error.literal().to_string()),
            number: None,
        },
        FormulaValue::Empty | FormulaValue::Array(_) => FilterCell {
            text: None,
            number: None,
        },
    }
}

/// The shared string table a workbook states, read for a filter's comparison of text cells.
fn shared_strings(editor: &mut Editor, part: &str) -> Result<Vec<String>, Failure> {
    let Some(text) = editor.read(part)? else {
        return Ok(Vec::new());
    };
    let root_prefix = xml::root_prefix(&text);
    let elements = xml::scoped_named_elements(
        &text,
        "si",
        "spreadsheetml",
        &root_prefix,
        &xml::ScopeChain::default(),
    )
    .map_err(|_| part_too_deep(part))?;
    Ok(elements
        .into_iter()
        .map(|element| {
            one_line(run_text(
                &text[element.start..element.end],
                "si",
                &element.scope,
                &root_prefix,
            ))
        })
        .collect())
}

/// Whether a cell's text satisfies one comparison, text compared without case.
fn compare_text(cell: &str, operator: &str, value: &str) -> bool {
    let numeric = cell
        .trim()
        .parse::<f64>()
        .ok()
        .zip(value.trim().parse::<f64>().ok());
    let left = cell.to_lowercase();
    let right = value.to_lowercase();
    let ordering = match numeric {
        Some((left, right)) => left.partial_cmp(&right),
        None => Some(left.cmp(&right)),
    };
    match operator {
        "equal" => match numeric {
            Some((left, right)) => number::same(left, right),
            None => left == right,
        },
        "notEqual" => match numeric {
            Some((left, right)) => !number::same(left, right),
            None => left != right,
        },
        "greaterThan" => ordering.is_some_and(std::cmp::Ordering::is_gt),
        "greaterThanOrEqual" => ordering.is_some_and(std::cmp::Ordering::is_ge),
        "lessThan" => ordering.is_some_and(std::cmp::Ordering::is_lt),
        "lessThanOrEqual" => ordering.is_some_and(std::cmp::Ordering::is_le),
        _ => false,
    }
}

/// The data rows of `rect` a filter matches among the sheet's present rows (the header row is
/// never tested), and whether a row the sheet does not state matches the same criteria.
#[expect(
    clippy::too_many_lines,
    reason = "every filter criterion kind is evaluated in one place"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the rows, range, criteria, computation, shared strings, columns, formats and root prefix are one filter's inputs"
)]
fn matching_rows(
    rows: &[super::SheetRow],
    rect: &Rect,
    criteria: &[Criterion],
    computed: Option<&formula::SheetComputed>,
    shared: &[String],
    columns: &[super::ColEntry],
    formats: &FilterFormats,
    root_prefix: &str,
    part: &str,
) -> Result<(HashSet<u64>, HashSet<u64>, bool), Failure> {
    let mut cell_values: HashMap<(u64, usize), FilterCell> = HashMap::new();
    let mut present_data: Vec<u64> = Vec::new();
    let mut row_styles: HashMap<u64, String> = HashMap::new();
    for row in rows {
        if row.number <= rect.first_row || row.number > rect.last_row {
            continue;
        }
        present_data.push(row.number);
        let row_style = super::row_style_of(Some(&row.xml));
        if let Some(style) = &row_style {
            row_styles.insert(row.number, style.clone());
        }
        for cell in row_cells(row, part)? {
            if cell.column < rect.first_column || cell.column > rect.last_column {
                continue;
            }
            let reference = format!("{}{}", column_letters(cell.column), row.number);
            let style = super::style_of(&cell.xml)
                .or_else(|| super::inherited_style(row_style.as_deref(), columns, cell.column));
            let value = cell_value(
                &cell.xml,
                &cell.scope,
                &reference,
                computed,
                shared,
                style.as_deref(),
                formats,
                root_prefix,
            )
            .map_err(|_| part_too_deep(part))?;
            cell_values.insert((row.number, cell.column), value);
        }
    }
    let mut present_set: HashSet<u64> = present_data.iter().copied().collect();
    if let Some(computed) = computed {
        for (&(column, row), cell) in &computed.cells {
            let row = u64::from(row);
            let cell_column = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
            if !(cell.spill || cell.data_table)
                || row <= rect.first_row
                || row > rect.last_row
                || cell_column < rect.first_column
                || cell_column > rect.last_column
            {
                continue;
            }
            let Some(value) = cell.value.as_ref().or(cell.stated.as_ref()) else {
                continue;
            };
            if cell_values.contains_key(&(row, cell_column)) {
                continue;
            }
            if present_set.insert(row) {
                present_data.push(row);
            }
            let style = super::inherited_style(
                row_styles.get(&row).map(String::as_str),
                columns,
                cell_column,
            );
            cell_values.insert(
                (row, cell_column),
                formula_scalar(value, style.as_deref(), formats),
            );
        }
    }
    present_data.sort_unstable();
    if criteria.is_empty() {
        return Ok((present_set.clone(), present_set, true));
    }
    let mut matched: Option<HashSet<u64>> = None;
    let mut missing_matches = true;
    for criterion in criteria {
        let (hits, missing_hit): (HashSet<u64>, bool) = match criterion {
            Criterion::Values {
                column,
                values,
                blank,
            } => {
                let column = *column;
                let lowered: Vec<String> =
                    values.iter().map(|value| value.to_lowercase()).collect();
                let check = |text: Option<&str>| match text {
                    None | Some("") => *blank,
                    Some(text) => lowered.contains(&text.to_lowercase()),
                };
                let hits = present_data
                    .iter()
                    .filter(|row| {
                        check(
                            cell_values
                                .get(&(**row, column))
                                .and_then(|value| value.text.as_deref()),
                        )
                    })
                    .copied()
                    .collect();
                (hits, *blank)
            }
            Criterion::Custom {
                column,
                comparisons,
                and,
            } => {
                let column = *column;
                let check_one =
                    |text: Option<&str>, (operator, value): &(String, String)| match text {
                        None | Some("") => {
                            if value.is_empty() {
                                operator == "equal"
                            } else {
                                operator == "notEqual"
                            }
                        }
                        Some(_) if value.is_empty() => operator == "notEqual",
                        Some(text) => compare_text(text, operator, value),
                    };
                let check = |text: Option<&str>| {
                    if *and {
                        comparisons
                            .iter()
                            .all(|comparison| check_one(text, comparison))
                    } else {
                        comparisons
                            .iter()
                            .any(|comparison| check_one(text, comparison))
                    }
                };
                let hits = present_data
                    .iter()
                    .filter(|row| {
                        check(
                            cell_values
                                .get(&(**row, column))
                                .and_then(|value| value.text.as_deref()),
                        )
                    })
                    .copied()
                    .collect();
                (hits, check(None))
            }
            Criterion::Top {
                column,
                value,
                percent,
                bottom,
            } => {
                let column = *column;
                let mut scored: Vec<(u64, f64)> = present_data
                    .iter()
                    .filter_map(|row| {
                        let value = cell_values.get(&(*row, column))?;
                        let number = value
                            .number
                            .or_else(|| value.text.as_deref()?.trim().parse::<f64>().ok())?;
                        Some((*row, number))
                    })
                    .collect();
                scored.sort_by(|a, b| {
                    let order = a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal);
                    if *bottom { order } else { order.reverse() }
                });
                let count = f64::from(u32::try_from(scored.len()).unwrap_or(u32::MAX));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a top-N count is a non-negative whole number the filter takes"
                )]
                let take = if *percent {
                    (count * value / 100.0).ceil().max(0.0) as usize
                } else {
                    value.floor().max(0.0) as usize
                };
                let hits = scored.into_iter().take(take).map(|(row, _)| row).collect();
                (hits, false)
            }
        };
        missing_matches &= missing_hit;
        matched = Some(match matched {
            None => hits,
            Some(previous) => previous.intersection(&hits).copied().collect(),
        });
    }
    Ok((matched.unwrap_or_default(), present_set, missing_matches))
}

/// Write a sheet filter's `<autoFilter>` element, widening the sheet's dimension to cover it.
fn set_sheet_filter_xml(
    sheet: &str,
    rect: Rect,
    criteria: &[Criterion],
    part: &str,
) -> Result<String, Failure> {
    let widened =
        super::widen_dimension_rect(sheet, &rect, part)?.unwrap_or_else(|| sheet.to_string());
    xml::ensure_local_closed(&widened, "autoFilter", "the sheet part")?;
    let prefix = xml::root_prefix(&widened);
    let existing = xml::root_child_in_scope(
        &widened,
        "autoFilter",
        "spreadsheetml",
        &xml::root_prefix(&widened),
    );
    let next = if let Some(existing) = &existing {
        let element = auto_filter_xml(Some(&existing.text), &prefix, &rect, criteria);
        format!(
            "{}{element}{}",
            &widened[..existing.start],
            &widened[existing.end..]
        )
    } else {
        let element = auto_filter_xml(None, &prefix, &rect, criteria);
        super::insert_worksheet_child(&widened, "autoFilter", &element)?
    };
    Ok(next)
}

/// An `<autoFilter>` element holding `criteria` for `rect`: an existing element keeps its own open
/// tag — its attributes and namespace declarations — with `ref` rewritten to the range, and a new
/// one is spelled under `prefix`.
fn auto_filter_xml(
    existing: Option<&str>,
    prefix: &str,
    rect: &Rect,
    criteria: &[Criterion],
) -> String {
    let criteria_xml = criteria_xml(criteria, rect, prefix);
    let name = existing
        .and_then(|text| xml::first_tag_name(text))
        .map_or_else(
            || xml::qualified_local(prefix, "autoFilter"),
            str::to_string,
        );
    let open = existing.map_or_else(
        || format!("<{name} ref=\"{}\">", rect_label(rect)),
        |text| {
            let open = xml::set_xml_attribute(
                xml::open_of_local(text, "autoFilter"),
                "ref",
                Some(&rect_label(rect)),
            );
            xml::open_to_paired(&open)
        },
    );
    format!("{open}{criteria_xml}</{name}>")
}

/// Hide the data rows of `rect` that do not match `criteria`, writing missing hidden rows.
fn apply_filter_rows(
    sheet_text: &str,
    rect: Rect,
    criteria: &[Criterion],
    computed: Option<&formula::SheetComputed>,
    shared: &[String],
    formats: &FilterFormats,
    part: &str,
) -> Result<String, Failure> {
    let parsed = sheet_rows(sheet_text, part)?;
    let root_prefix = xml::root_prefix(sheet_text);
    let columns = super::column_style_entries(sheet_text);
    let (matched, present, missing_matches) = matching_rows(
        &parsed,
        &rect,
        criteria,
        computed,
        shared,
        &columns,
        formats,
        &root_prefix,
        part,
    )?;
    let parsed_present: HashSet<u64> = parsed.iter().map(|row| row.number).collect();
    let in_data = |row: &u64| *row > rect.first_row && *row <= rect.last_row;
    let present_data = present.iter().filter(|row| in_data(row)).count();
    let matched_data = matched.iter().filter(|row| in_data(row)).count();
    let data_total = rect.last_row.saturating_sub(rect.first_row);
    let present_u64 = u64::try_from(present_data).unwrap_or(u64::MAX);
    let missing_count = data_total.saturating_sub(present_u64);
    let hidden_present = present_data.saturating_sub(matched_data);
    let hidden_missing = if missing_matches { 0 } else { missing_count };
    let hidden_total = u64::try_from(hidden_present)
        .unwrap_or(u64::MAX)
        .saturating_add(hidden_missing);
    let max = vocabulary().limits.xlsx_hidden_lines_max;
    if hidden_total > u64::try_from(max).unwrap_or(u64::MAX) {
        return Err(hidden_limit(
            "edit_hidden_rows_limit",
            usize::try_from(hidden_total).unwrap_or(usize::MAX),
            max,
        ));
    }
    let mut missing: Vec<u64> = if missing_matches {
        present
            .difference(&parsed_present)
            .copied()
            .filter(|row| in_data(row) && !matched.contains(row))
            .collect()
    } else {
        (rect.first_row.saturating_add(1)..=rect.last_row)
            .filter(|row| !parsed_present.contains(row) && !matched.contains(row))
            .collect()
    };
    missing.sort_unstable();
    write_row_hidden(
        sheet_text,
        &parsed,
        |row| in_data(&row).then(|| !matched.contains(&row)),
        &missing,
        part,
    )
}

fn computed(editor: &Editor, input: &FormulaInput) -> formula::Computed {
    let mut package = formula::MemoryPackage::new(editor.parts());
    formula::compute(&mut package, input)
}

/// `set_filter`: declare a filter on the sheet or on a table, and optionally apply it to rows.
#[expect(
    clippy::too_many_lines,
    reason = "every filter request shape is bounded in one place"
)]
pub(super) fn set_filter(
    editor: &mut Editor,
    edit: &Value,
    formula_input: &FormulaInput,
) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let table_name = requested_table(edit)?;
    let range_value = edit.get("range").filter(|value| !value.is_null());
    let given_rect = match range_value {
        None => None,
        Some(value) => Some(grid_rect(Some(value)).map_err(Failure::usage)?),
    };
    let apply = match edit.get("apply") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(other) => {
            return Err(Failure::usage(marks.format(
                "edit_toggle_boolean",
                &[("toggle", "apply"), ("value", &stringified(Some(other)))],
            )));
        }
    };
    let parsed = parse_criteria(edit.get("criteria"))?;
    let (rect, table) = if let Some(name) = table_name {
        let table = table_named(editor, &sheet.name, &sheet.part, name)?;
        let rect = match given_rect {
            Some(rect) if rect == table.rect => table.data_rect,
            Some(rect) if rect == table.filter_rect || rect == table.data_rect => rect,
            Some(_) => {
                return Err(Failure::usage(marks.format(
                    "edit_filter_table_missing",
                    &[
                        ("sheet", &quoted(&sheet.name)),
                        ("range", &stringified(range_value)),
                    ],
                )));
            }
            None => table.filter_rect,
        };
        (rect, Some(table))
    } else {
        let Some(rect) = given_rect else {
            return Err(Failure::usage(marks.get("edit_filter_shape").to_string()));
        };
        (rect, None)
    };
    let criteria = fit_criteria(parsed, &rect)?;
    let computed = apply.then(|| computed(editor, formula_input));
    let rels = if apply {
        editor.read(super::WORKBOOK_RELS)?.unwrap_or_default()
    } else {
        String::new()
    };
    let shared = if apply {
        let shared_part =
            super::workbook_related_target(&rels, REL_SHARED_STRINGS, SHARED_STRINGS_PART);
        shared_strings(editor, &shared_part)?
    } else {
        Vec::new()
    };
    let formats = if apply {
        let styles_part = super::workbook_related_target(&rels, REL_STYLES, super::STYLES);
        let styles = editor.read(&styles_part)?.unwrap_or_default();
        let workbook = editor.read(super::WORKBOOK)?.unwrap_or_default();
        FilterFormats::new(&styles, &workbook)
    } else {
        FilterFormats::default()
    };
    let sheet_name = sheet.name.clone();
    if let Some(table) = table {
        let part = table.part;
        let table_name = table.name;
        let mut written = false;
        editor.part_edit(&part, |text| {
            match set_table_filter_xml(text, &rect, &criteria)? {
                Some(next) => {
                    written = true;
                    Ok(next)
                }
                None => Ok(text.to_string()),
            }
        })?;
        if !written {
            return Err(Failure::usage(marks.format(
                "edit_filter_table_name_missing",
                &[
                    ("sheet", &quoted(&sheet.name)),
                    ("name", &quoted(&table_name)),
                ],
            )));
        }
        sheet_view_edit(editor, &sheet.part, |sheet_text, _| {
            let widened = super::widen_dimension_rect(sheet_text, &rect, &sheet.part)?
                .unwrap_or_else(|| sheet_text.to_string());
            if apply {
                let figure = computed.as_ref().and_then(|all| all.sheet(&sheet_name));
                apply_filter_rows(
                    &widened,
                    rect,
                    &criteria,
                    figure,
                    &shared,
                    &formats,
                    &sheet.part,
                )
            } else {
                Ok(widened)
            }
        })?;
    } else {
        sheet_view_edit(editor, &sheet.part, |sheet_text, _| {
            let filtered = set_sheet_filter_xml(sheet_text, rect, &criteria, &sheet.part)?;
            if apply {
                let figure = computed.as_ref().and_then(|all| all.sheet(&sheet_name));
                apply_filter_rows(
                    &filtered,
                    rect,
                    &criteria,
                    figure,
                    &shared,
                    &formats,
                    &sheet.part,
                )
            } else {
                Ok(filtered)
            }
        })?;
        let formula = format!(
            "{}!${}${}:${}${}",
            super::refs::sheet_qualifier(&sheet.name),
            column_letters(rect.first_column),
            rect.first_row,
            column_letters(rect.last_column),
            rect.last_row
        );
        editor.part_edit(super::WORKBOOK, |workbook| {
            super::names::set_filter_database_name(workbook, sheet.index, Some(&formula))
        })?;
    }
    if let Some(computed) = computed {
        editor.remember_computed(formula_input, computed);
    }
    Ok(())
}

/// `remove_filter`: drop the sheet's or a table's filter, leaving hidden rows hidden.
pub(super) fn remove_filter(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let table_name = requested_table(edit)?;
    let mut removed = false;
    if let Some(name) = table_name {
        let table = table_named(editor, &sheet.name, &sheet.part, name)?;
        editor.part_edit(&table.part, |text| {
            let next = without_auto_filter(text)?;
            if next != text {
                removed = true;
            }
            Ok(next)
        })?;
    } else {
        sheet_view_edit(editor, &sheet.part, |sheet_text, _| {
            xml::ensure_local_closed(sheet_text, "autoFilter", "the sheet part")?;
            if let Some(existing) = xml::root_child_in_scope(
                sheet_text,
                "autoFilter",
                "spreadsheetml",
                &xml::root_prefix(sheet_text),
            ) {
                removed = true;
                Ok(format!(
                    "{}{}",
                    &sheet_text[..existing.start],
                    &sheet_text[existing.end..]
                ))
            } else {
                Ok(sheet_text.to_string())
            }
        })?;
        editor.part_edit(super::WORKBOOK, |workbook| {
            let next = super::names::set_filter_database_name(workbook, sheet.index, None)?;
            if next != workbook {
                removed = true;
            }
            Ok(next)
        })?;
    }
    if removed {
        editor.note(marks.get("edit_filter_removed_note").to_string(), false);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::edit as run_edit;
    use super::super::test_helpers::{
        ROWS_SHEET_HEAD as SHEET_HEAD, SHEET_OPEN, SHEET_OPEN_RELS, part, produced, refused,
        refused_on, set_part, with_extra_parts, with_sheet,
    };
    use super::*;
    use crate::test_support::build::xlsx_basic;
    use crate::testing::{edited_package, opened_workbook_bytes};
    use serde_json::json;

    /// A `SHEET_OPEN` worksheet around `body`.
    fn sheet_with(body: &str) -> String {
        format!("{SHEET_OPEN}{body}</worksheet>")
    }

    fn sheet_with_rels(body: &str) -> String {
        format!("{SHEET_OPEN_RELS}{body}</worksheet>")
    }

    const HEAD_ROWS: &str = concat!(
        r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Head</t></is></c></row>"#,
        r#"<row r="2"><c r="B2"><v>9</v></c></row><row r="3"><c r="A3"><v>1</v></c></row></sheetData>"#,
    );

    #[test]
    fn freeze_refuses_conflicting_forms_and_invalid_origins() {
        for edit in [
            json!({ "op": "set_freeze", "sheet": "First", "cell": "B2", "rows": 1 }),
            json!({ "op": "set_freeze", "sheet": "First", "cell": "B2", "x_split": 1000 }),
            json!({ "op": "set_freeze", "sheet": "First", "rows": 1, "y_split": 1000 }),
            json!({ "op": "set_freeze", "sheet": "First", "cell": "B2", "top_left_cell": "B2" }),
            json!({ "op": "set_freeze", "sheet": "First", "top_left_cell": "B2" }),
        ] {
            refused_on(
                &xlsx_basic(),
                &edit,
                "a freeze needs a cell, rows and columns, or split offsets",
            );
        }
        refused_on(
            &xlsx_basic(),
            &json!({ "op": "set_freeze", "sheet": "First", "x_split": 1000, "top_left_cell": "B2\" state=\"frozen" }),
            "top_left_cell",
        );
        let (outcome, directory) = produced(
            xlsx_basic(),
            json!([{ "op": "set_freeze", "sheet": "First", "x_split": 1000, "top_left_cell": "C5" }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        assert!(
            part(&directory, "xl/worksheets/sheet1.xml")
                .contains(r#"<pane xSplit="1000" topLeftCell="C5" state="split"/>"#)
        );
    }

    #[test]
    fn filter_criteria_use_their_exact_canonical_spelling() {
        let sheet = with_sheet(SHEET_HEAD);
        refused_on(
            &sheet,
            &json!({
                "op": "set_filter", "sheet": "First", "range": "A1:A4",
                "criteria": [{ "column": "A", "operator": ">", "value": 1 }]
            }),
            "a filter criterion must be a value list",
        );
        refused_on(
            &sheet,
            &json!({
                "op": "set_filter", "sheet": "First", "range": "A1:A4",
                "criteria": [{ "column": "A", "values": ["1"], "bogus": true }]
            }),
            "a filter criterion must be a value list",
        );
        refused_on(
            &sheet,
            &json!({
                "op": "set_filter", "sheet": "First", "range": "A1:A4",
                "criteria": [{ "column": "A", "values": [[1]] }]
            }),
            "a filter criterion must be a value list",
        );
        refused_on(
            &xlsx_basic(),
            &json!({ "op": "set_filter", "sheet": "First", "table": "Nope" }),
            r#"is named "Nope""#,
        );
        let (outcome, directory) = produced(
            sheet,
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A4",
                "criteria": [{ "column": "A", "operator": "greaterThan", "value": 1 }],
                "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<customFilter operator="greaterThan" val="1"/>"#),
            "{written}"
        );
        assert!(written.contains(r#"<row r="2" hidden="1">"#), "{written}");
    }

    #[test]
    fn duplicate_criteria_columns_and_blank_custom_comparisons_are_refused_or_ignored() {
        refused_on(
            &with_sheet(SHEET_HEAD),
            &json!({
                "op": "set_filter", "sheet": "First", "range": "A1:B4",
                "criteria": [
                    { "column": "A", "values": ["1"] },
                    { "column": "A", "values": ["2"] }
                ]
            }),
            "filter column A appears more than once",
        );
        let sheet = sheet_with(HEAD_ROWS);
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "operator": "lessThan", "value": "9" }],
                "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<row r="2" hidden="1">"#), "{written}");
        assert!(!written.contains(r#"<row r="3" hidden="1"/>"#), "{written}");
    }

    #[test]
    fn an_empty_custom_filter_value_matches_blanks_only() {
        let sheet = sheet_with(HEAD_ROWS);
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "operator": "equal", "value": "" }],
                "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains(r#"<row r="2" hidden="1">"#), "{written}");
        assert!(written.contains(r#"<row r="3" hidden="1">"#), "{written}");
    }

    #[test]
    fn hiding_all_present_rows_sparse_or_not_is_refused_and_duplicate_tokens_are_not_counted() {
        let sparse = sheet_with(
            "<sheetData><row r=\"2\"><c r=\"A2\"><v>1</v></c></row><row r=\"4\"><c r=\"A4\"><v>2</v></c></row></sheetData>",
        );
        refused_on(
            &with_sheet(&sparse),
            &json!({ "op": "set_hidden", "sheet": "First", "rows": [2, 4], "hidden": true }),
            "leave every row of",
        );
        let (outcome, _) = produced(
            with_sheet(SHEET_HEAD),
            json!([{ "op": "set_hidden", "sheet": "First", "rows": ["1:1000", "1:1000"], "hidden": false }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
    }

    #[test]
    fn hiding_columns_past_the_limit_is_refused() {
        refused_on(
            &with_sheet(SHEET_HEAD),
            &json!({ "op": "set_hidden", "sheet": "First", "columns": "A:XFD", "hidden": true }),
            "columns one edit may hide",
        );
    }

    #[test]
    fn hiding_rows_on_a_sheet_with_no_rows_is_allowed() {
        let sheet = sheet_with("<sheetData></sheetData>");
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "rows": [1], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<row r="1" hidden="1"/>"#), "{written}");
    }

    #[test]
    fn a_freeze_range_is_refused_and_a_zero_frozen_pane_is_removed() {
        let sheet = sheet_with(
            "<sheetViews><sheetView workbookViewId=\"0\"><pane xSplit=\"1\" topLeftCell=\"B1\" activePane=\"topRight\" state=\"frozen\"/></sheetView></sheetViews><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><v>2</v></c></row></sheetData>",
        );
        refused_on(
            &with_sheet(&sheet),
            &json!({ "op": "set_freeze", "sheet": "First", "cell": "B2:C3" }),
            "cell",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "delete_column", "sheet": "First", "column": "A" }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("<pane"), "{written}");
    }

    #[test]
    fn printed_ranges_round_trip_into_hiding_and_unhiding_skips_the_hide_limit() {
        let (outcome, directory) = produced(
            with_sheet(SHEET_HEAD),
            json!([
                { "op": "set_hidden", "sheet": "First", "rows": "2-4", "hidden": true },
                { "op": "set_hidden", "sheet": "First", "rows": "2-4", "hidden": false }
            ]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        assert!(!part(&directory, "xl/worksheets/sheet1.xml").contains("hidden="));
        let (outcome, _) = produced(
            with_sheet(SHEET_HEAD),
            json!([{ "op": "set_hidden", "sheet": "First", "rows": "1-2000", "hidden": false }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
    }

    #[test]
    fn run_text_skips_phonetic_runs_and_unescapes_x_strings() {
        let si = r#"<si><t>He_x0041_llo</t><rPh sb="0" eb="1"><t>phonetic</t></rPh><r><t>!</t></r></si>"#;
        let outer = xml::ScopeChain::default();
        assert_eq!(one_line(run_text(si, "si", &outer, "")), "HeAllo!");
        let foreign = r#"<si xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><t>ok</t><r xmlns="urn:other"><t>other</t></r><r><t xmlns="urn:other">other</t></r></si>"#;
        assert_eq!(one_line(run_text(foreign, "si", &outer, "")), "ok");
        let depth = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<si>{}<t>deep</t>{}</si>",
            "<r>".repeat(depth),
            "</r>".repeat(depth)
        );
        assert_eq!(run_text(&deep, "si", &outer, ""), "");
        let shallow = format!("<si>{}<t>ok</t>{}</si>", "<r>".repeat(3), "</r>".repeat(3));
        assert_eq!(run_text(&shallow, "si", &outer, ""), "ok");
    }

    #[test]
    fn a_filter_refuses_a_formula_past_the_depth_bound() {
        let depth = vocabulary().limits.xml_element_depth_max;
        let cell = format!(
            "<c r=\"A1\">{}<f>1</f>{}</c>",
            "<n>".repeat(depth),
            "</n>".repeat(depth)
        );
        let formats = FilterFormats::default();
        let outcome = cell_value(
            &cell,
            &xml::ScopeChain::default(),
            "A1",
            None,
            &[],
            None,
            &formats,
            "",
        );
        assert_eq!(outcome.err(), Some(xml::TooDeep));
    }

    #[test]
    fn a_table_named_with_entities_is_addressed_as_decoded_and_criteria_shape_precedes_the_lookup()
    {
        let sheet = sheet_with_rels("<sheetData/>");
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#;
        let table = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="A &amp; B" ref="A1:C3"><tableColumns/></table>"#;
        let (outcome, directory) = produced(
            with_extra_parts(&sheet, Some(rels), &[("xl/tables/table1.xml", table)]),
            json!([{
                "op": "set_filter", "sheet": "First", "table": "A & B",
                "criteria": [{ "column": "A", "values": ["x"] }]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        assert!(part(&directory, "xl/tables/table1.xml").contains(r#"<autoFilter ref="A1:C3">"#));
        refused_on(
            &with_sheet(SHEET_HEAD),
            &json!({
                "op": "set_filter", "sheet": "First", "table": "Nope",
                "criteria": [{ "column": 5, "values": ["x"] }]
            }),
            "a filter criterion",
        );
    }

    #[test]
    fn removing_a_filter_clears_a_stale_database_name_without_an_auto_filter() {
        let book = edited_package(&xlsx_basic(), |parts| {
            let workbook = parts
                .iter()
                .find(|(name, _)| name == "xl/workbook.xml")
                .map(|(_, bytes)| String::from_utf8(bytes.clone()).expect("utf8"))
                .expect("the workbook");
            let workbook = workbook.replace(
                "</sheets>",
                r#"</sheets><definedNames><definedName name="_xlnm._FilterDatabase" localSheetId="0" hidden="1">First!$A$1:$B$3</definedName></definedNames>"#,
            );
            set_part(parts, "xl/workbook.xml", &workbook);
        });
        let (outcome, directory) =
            produced(book, json!([{ "op": "remove_filter", "sheet": "First" }]));
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        assert!(!part(&directory, "xl/workbook.xml").contains("_xlnm._FilterDatabase"));
    }

    const DATE_STYLES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></numFmts>"#,
        r#"<cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="164" applyNumberFormat="1"/></cellXfs>"#,
        r#"</styleSheet>"#,
    );
    fn date_sheet() -> String {
        sheet_with(concat!(
            r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Date</t></is></c></row>"#,
            r#"<row r="2"><c r="A2" s="1"><v>45292</v></c></row><row r="3"><c r="A3"><v>1</v></c></row></sheetData>"#,
        ))
    }
    const DATE1904_WORKBOOK: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<workbookPr date1904="1"/><sheets>"#,
        r#"<sheet name="First" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Second" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#,
    );

    #[test]
    fn a_filter_compares_the_displayed_date_and_refuses_malformed_top_counts() {
        for criteria in [
            json!({ "column": "A", "values": ["2024-01-01"] }),
            json!({ "column": "A", "operator": "equal", "value": "2024-01-01" }),
        ] {
            let (outcome, directory) = produced(
                with_extra_parts(&date_sheet(), None, &[("xl/styles.xml", DATE_STYLES)]),
                json!([{
                    "op": "set_filter", "sheet": "First", "range": "A1:A3",
                    "criteria": [criteria], "apply": true
                }]),
            );
            assert!(outcome.failure.is_none(), "{}", refused(&outcome));
            let written = part(&directory, "xl/worksheets/sheet1.xml");
            assert!(!written.contains(r#"<row r="2" hidden="1""#), "{written}");
            assert!(written.contains(r#"<row r="3" hidden="1""#), "{written}");
        }
        let expected = numfmt::general_or_display(45292.0, 164, Some("yyyy-mm-dd"), true)
            .expect("the date1904 display");
        assert_ne!(expected, "2024-01-01");
        let (outcome, directory) = produced(
            with_extra_parts(
                &date_sheet(),
                None,
                &[
                    ("xl/styles.xml", DATE_STYLES),
                    ("xl/workbook.xml", DATE1904_WORKBOOK),
                ],
            ),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "values": [expected] }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains(r#"<row r="2" hidden="1""#), "{written}");
        assert!(written.contains(r#"<row r="3" hidden="1""#), "{written}");

        for top in [
            json!({ "column": "A", "top": 0 }),
            json!({ "column": "A", "top": 1.5 }),
            json!({ "column": "A", "top": -1 }),
            json!({ "column": "A", "top": 0, "percent": true }),
            json!({ "column": "A", "top": 101, "percent": true }),
        ] {
            refused_on(
                &with_sheet(SHEET_HEAD),
                &json!({
                    "op": "set_filter", "sheet": "First", "range": "A1:A3",
                    "criteria": [top]
                }),
                "filter criterion",
            );
        }
    }

    #[test]
    fn table_roots_and_direct_filters_are_checked_and_a_refused_table_leaves_the_sheet_alone() {
        let sheet = sheet_with_rels(
            "<dimension ref=\"A1\"/><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData>",
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#;
        for table in [
            r#"<notTable xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><tableColumns/></notTable>"#,
            r#"<table xmlns="urn:example:other" id="1" displayName="T" ref="A1:A2"><tableColumns/></table>"#,
        ] {
            refused_on(
                &with_extra_parts(&sheet, Some(rels), &[("xl/tables/table1.xml", table)]),
                &json!({ "op": "set_filter", "sheet": "First", "table": "T" }),
                r#"is named "T""#,
            );
        }
        let prefixed = r#"<x:table xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><x:tableColumns count="1"><x:tableColumn id="1" name="A"/></x:tableColumns></x:table>"#;
        let (mut editor, _directory) = opened_workbook_bytes(with_extra_parts(
            &sheet,
            Some(rels),
            &[(
                "xl/tables/table1.xml",
                r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#,
            )],
        ));
        editor
            .part_edit("xl/tables/table1.xml", |_| Ok(prefixed.to_string()))
            .expect("a prefixed table part");
        run_edit(
            &mut editor,
            &[json!({
                "op": "set_filter", "sheet": "First", "table": "T",
                "criteria": [{ "column": "A", "values": ["2"] }]
            })],
        )
        .expect("filter through a prefixed table root");
        let written = editor.peek("xl/tables/table1.xml").expect("the table");
        assert!(
            written.contains(r#"<x:autoFilter ref="A1:A2">"#),
            "{written}"
        );
        assert!(!written.contains("<autoFilter"), "{written}");

        let nested_table = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><autoFilter ref="A1:A2"><filterColumn colId="0"/></autoFilter><extLst><ext uri="x"><autoFilter ref="Z1:Z2"/></ext></extLst><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#;
        let (outcome, directory) = produced(
            with_extra_parts(
                &sheet,
                Some(rels),
                &[("xl/tables/table1.xml", nested_table)],
            ),
            json!([{ "op": "remove_filter", "sheet": "First", "table": "T" }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/tables/table1.xml");
        assert!(
            written.contains(r#"<autoFilter ref="Z1:Z2"/>"#),
            "{written}"
        );
        assert!(!written.contains("filterColumn"), "{written}");

        let nested_sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><autoFilter ref=\"A1:A1\"/><extLst><ext uri=\"x\"><autoFilter ref=\"Z1:Z2\"/></ext></extLst>",
        );
        let (outcome, directory) = produced(
            with_sheet(&nested_sheet),
            json!([{ "op": "remove_filter", "sheet": "First" }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<autoFilter ref="Z1:Z2"/>"#),
            "{written}"
        );
        assert!(!written.contains(r#"ref="A1:A1""#), "{written}");

        let unclosed = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns>"#;
        let rect = Rect {
            first_row: 1,
            last_row: 2,
            first_column: 0,
            last_column: 0,
        };
        assert!(set_table_filter_xml(unclosed, &rect, &[]).is_err());
        let foreign = r#"<table xmlns="urn:example:other" id="1" displayName="T" ref="A1:A2"><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#;
        let (mut editor, _directory) = opened_workbook_bytes(with_extra_parts(
            &sheet,
            Some(rels),
            &[("xl/tables/table1.xml", foreign)],
        ));
        let before = editor.peek("xl/worksheets/sheet1.xml").expect("sheet");
        let failure = run_edit(
            &mut editor,
            &[json!({
                "op": "set_filter", "sheet": "First", "table": "T",
                "criteria": [{ "column": "A", "values": ["999"] }], "apply": true
            })],
        )
        .expect_err("a table filter that cannot be written is refused");
        assert!(failure.reason.contains(r#"is named "T""#), "{failure:?}");
        assert_eq!(
            editor.peek("xl/worksheets/sheet1.xml").expect("sheet"),
            before,
            "the refused table write widens no dimension and hides no row"
        );
    }

    #[test]
    fn a_no_op_freeze_or_unhide_leaves_the_sheet_bytes_untouched() {
        let sheet = sheet_with(
            "<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><cols><col min=\"1\" max=\"2\" width=\"9\"/></cols><sheetData/>",
        );
        for edit in [
            json!({ "op": "set_freeze", "sheet": "First", "cell": "A1" }),
            json!({ "op": "set_hidden", "sheet": "First", "columns": "A:B", "hidden": false }),
        ] {
            let (outcome, directory) = produced(with_sheet(&sheet), json!([edit]));
            assert!(outcome.failure.is_none(), "{}", refused(&outcome));
            assert_eq!(part(&directory, "xl/worksheets/sheet1.xml"), sheet);
        }
    }

    #[test]
    fn an_unclosed_auto_filter_is_refused_by_both_filter_paths() {
        let unclosed_mark = "holds <autoFilter> opened and never closed";
        let sheet = concat!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<dimension ref="A1"/><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>"#,
            r#"<autoFilter ref="A1:A1"></worksheet>"#,
        );
        let table = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><autoFilter ref="A1:A2"><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#;
        let rect = Rect {
            first_row: 1,
            last_row: 2,
            first_column: 0,
            last_column: 0,
        };
        assert!(
            set_sheet_filter_xml(sheet, rect, &[], "")
                .expect_err("an unclosed filter")
                .reason
                .contains(unclosed_mark)
        );
        assert!(
            set_table_filter_xml(table, &rect, &[])
                .expect_err("an unclosed filter")
                .reason
                .contains(unclosed_mark)
        );
        assert!(
            without_auto_filter(table)
                .expect_err("an unclosed filter")
                .reason
                .contains(unclosed_mark)
        );
        let (mut editor, _directory) = opened_workbook_bytes(xlsx_basic());
        editor
            .part_edit("xl/worksheets/sheet1.xml", |_| Ok(sheet.to_string()))
            .expect("the raw sheet");
        for edit in [
            json!({ "op": "set_filter", "sheet": "First", "range": "A1:A1" }),
            json!({ "op": "remove_filter", "sheet": "First" }),
        ] {
            let failure = run_edit(&mut editor, &[edit]).expect_err("an unclosed filter");
            assert!(failure.reason.contains(unclosed_mark), "{failure:?}");
        }
    }

    #[test]
    fn rebuilding_an_auto_filter_keeps_its_open_tag_and_declarations() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData><autoFilter ref=\"A1:A2\" note=\"keep\" xmlns:u=\"urn:u\"><filterColumn colId=\"0\"/></autoFilter>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A2",
                "criteria": [{ "column": "A", "values": ["2"] }]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<autoFilter ref="A1:A2" note="keep" xmlns:u="urn:u">"#),
            "{written}"
        );
    }

    #[test]
    fn a_formula_in_a_prefixed_sheet_with_a_default_namespace_is_filtered_by_its_value() {
        let sheet = concat!(
            r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<x:sheetData><x:row r="1"><c r="A1"><v>0</v></c></x:row>"#,
            r#"<x:row r="2"><c r="A2"><f>1+4</f></c></x:row>"#,
            r#"<x:row r="3"><c r="A3"><v>1</v></c></x:row></x:sheetData></x:worksheet>"#,
        );
        let (outcome, directory) = produced(
            with_sheet(sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "values": ["5"] }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<row r="3" hidden="1">"#), "{written}");
        assert!(!written.contains(r#"<row r="2" hidden="1""#), "{written}");
    }

    #[test]
    fn a_filter_matches_a_spill_value_the_sheet_does_not_state() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>0</v></c></row><row r=\"2\"><c r=\"A2\"><f>SEQUENCE(2,1,10,1)</f></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "values": ["11"] }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"<row r="2" hidden="1">"#), "{written}");
        assert!(!written.contains(r#"<row r="3" hidden="1""#), "{written}");
    }

    #[test]
    fn a_filter_reads_styles_and_shared_strings_through_workbook_relationships() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\"><v>0</v></c><c r=\"B1\"><v>0</v></c></row><row r=\"2\"><c r=\"A2\" t=\"s\"><v>0</v></c><c r=\"B2\" s=\"1\"><v>45292</v></c></row><row r=\"3\"><c r=\"A3\" t=\"s\"><v>1</v></c><c r=\"B3\" s=\"1\"><v>45293</v></c></row></sheetData>",
        );
        let rels = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="custom/styles.xml"/>"#,
            r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="custom/strings.xml"/>"#,
            r#"</Relationships>"#,
        );
        let strings = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2">"#,
            r#"<si><t>Alpha</t></si><si><t>Beta</t></si></sst>"#,
        );
        let book = || {
            edited_package(&xlsx_basic(), |parts| {
                set_part(parts, "xl/worksheets/sheet1.xml", &sheet);
                set_part(parts, "xl/_rels/workbook.xml.rels", rels);
                set_part(parts, "xl/custom/styles.xml", DATE_STYLES);
                set_part(parts, "xl/custom/strings.xml", strings);
            })
        };
        for (criterion, matched_row) in [
            (json!({ "column": "A", "values": ["Alpha"] }), "2"),
            (json!({ "column": "B", "values": ["2024-01-01"] }), "2"),
        ] {
            let (outcome, directory) = produced(
                book(),
                json!([{
                    "op": "set_filter", "sheet": "First", "range": "A1:B3",
                    "criteria": [criterion], "apply": true
                }]),
            );
            assert!(outcome.failure.is_none(), "{}", refused(&outcome));
            let written = part(&directory, "xl/worksheets/sheet1.xml");
            assert!(
                !written.contains(&format!(r#"<row r="{matched_row}" hidden="1""#)),
                "{written}"
            );
            assert!(written.contains(r#"<row r="3" hidden="1">"#), "{written}");
        }
    }

    #[test]
    fn a_filter_reads_a_wrapped_cell_under_its_own_namespace_scope() {
        let sheet = concat!(
            r#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<s:sheetData><s:row r="1"><s:c r="A1"><s:v>0</s:v></s:c></s:row>"#,
            r#"<s:row r="2"><u:wrap xmlns:u="urn:u" xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<x:c r="A2"><x:f>1+4</x:f></x:c></u:wrap></s:row>"#,
            r#"<s:row r="3"><s:c r="A3"><s:v>1</s:v></s:c></s:row></s:sheetData></s:worksheet>"#,
        );
        let (outcome, directory) = produced(
            with_sheet(sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "values": ["5"] }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains(r#"r="2" hidden="1""#), "{written}");
        assert!(written.contains(r#"r="3" hidden="1""#), "{written}");
    }

    #[test]
    fn hiding_a_row_already_marked_hidden_keeps_its_bytes() {
        let sheet = sheet_with(concat!(
            r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row>"#,
            r#"<row r="2" hidden="true"><c r="A2"><v>2</v></c></row></sheetData>"#,
        ));
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{ "op": "set_hidden", "sheet": "First", "rows": [2], "hidden": true }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<row r="2" hidden="true">"#),
            "{written}"
        );
    }

    #[test]
    fn a_filter_ranks_computed_rows_in_row_order() {
        let sheet = sheet_with(
            "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Head</t></is></c></row><row r=\"2\"><c r=\"A2\"><f>SEQUENCE(2,1,5,0)</f></c></row></sheetData>",
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "top": 1 }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains(r#"<row r="2" hidden="1""#), "{written}");
        assert!(written.contains(r#"<row r="3" hidden="1""#), "{written}");
    }

    #[test]
    fn a_table_filter_keeps_its_open_tag_and_declarations() {
        let sheet = sheet_with_rels(
            "<dimension ref=\"A1\"/><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData>",
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#;
        let table = r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" displayName="T" ref="A1:A2"><autoFilter ref="A1:A2" note="keep" xmlns:u="urn:u"><filterColumn colId="0"/></autoFilter><tableColumns count="1"><tableColumn id="1" name="A"/></tableColumns></table>"#;
        let (outcome, directory) = produced(
            with_extra_parts(&sheet, Some(rels), &[("xl/tables/table1.xml", table)]),
            json!([{
                "op": "set_filter", "sheet": "First", "table": "T",
                "criteria": [{ "column": "A", "values": ["2"] }]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/tables/table1.xml");
        assert!(
            written.contains(r#"<autoFilter ref="A1:A2" note="keep" xmlns:u="urn:u">"#),
            "{written}"
        );
    }

    #[test]
    fn a_row_style_marked_custom_format_true_formats_its_filter_value() {
        let sheet = sheet_with(concat!(
            r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Date</t></is></c></row>"#,
            r#"<row r="2" s="1" customFormat="true"><c r="A2"><v>45292</v></c></row>"#,
            r#"<row r="3"><c r="A3"><v>1</v></c></row></sheetData>"#,
        ));
        let (outcome, directory) = produced(
            with_extra_parts(&sheet, None, &[("xl/styles.xml", DATE_STYLES)]),
            json!([{
                "op": "set_filter", "sheet": "First", "range": "A1:A3",
                "criteria": [{ "column": "A", "values": ["2024-01-01"] }], "apply": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains(r#"<row r="2" hidden="1""#), "{written}");
        assert!(written.contains(r#"<row r="3" hidden="1""#), "{written}");
    }
}
