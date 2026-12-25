//! The row and column operations and the sheet-local ranges stored beside its cells.
//!
//! # Invariants
//!
//! - This module moves the sheet's cells and the ranges its own geometry states (merges, filters,
//!   sort state, dimensions, hyperlink anchors, page breaks); [`refs`] rewrites formula text and
//!   the references other parts carry.
//! - A shift that moved nothing returns the part it was handed, so a part rewritten for nothing is
//!   not a change the caller sees.
//! - Every part this module reads goes through the editor, so the walks it makes are charged like
//!   the ones the edits themselves make.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::Editor;
use super::refs::{self, Edit};
use super::xml;
use super::{
    COLUMN, ROW, insert_rows, materialize_addresses, remove_column, row_cells, sheet_edit,
    sheet_part, sheet_row_max, sheet_rows, used_range,
};
use crate::operation::Failure;
use crate::package::address::{Accept, column_value, parse, parse_cell};
use crate::support::column_letters;
use crate::vocabulary::vocabulary;

static PANE_SELECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<(?:pane|selection)\b[^<>]*>").expect("a pane or selection tag must be a pattern")
});

/// Whether a line moves for an insert (a line at or after the point) or a delete (only the lines
/// after it — the deleted line itself is gone).
fn moves(line: u64, at: u64, delta: i64) -> bool {
    if delta > 0 { line >= at } else { line > at }
}

/// A moved line number, kept inside the sheet's grid: a line at the sheet's own last row or column
/// stays there instead of naming one past the edge, which no reader of the sheet has.
pub(super) fn shift_number(value: u64, at: u64, delta: i64, max: u64) -> u64 {
    if !moves(value, at, delta) {
        return value;
    }
    let moved = i128::from(value).saturating_add(i128::from(delta));
    u64::try_from(moved.clamp(0, i128::from(max))).unwrap_or(max)
}

/// A zero-based column moved by one column operation.
fn shift_column(column: usize, at: u64, delta: i64) -> usize {
    let value = u64::try_from(column.saturating_add(1)).unwrap_or(u64::MAX);
    let max = u64::try_from(super::sheet_column_max()).unwrap_or(u64::MAX);
    usize::try_from(shift_number(value, at, delta, max).saturating_sub(1)).unwrap_or(0)
}

/// One token of a range — `$A$1`, `B:D`, `3:7`, a single cell — moved; a token in another shape (a
/// defined name, `Sheet1!A1`) is left exactly as it is.
pub(super) fn shift_token(token: &str, kind: &str, at: u64, delta: i64) -> String {
    if let Some(cell) = cell_token(token) {
        let column = if kind == COLUMN {
            shift_column(cell.column, at, delta)
        } else {
            cell.column
        };
        let row = if kind == ROW {
            shift_number(cell.row, at, delta, sheet_row_max())
        } else {
            cell.row
        };
        return format!(
            "{}{}{}{}",
            cell.column_marker,
            column_letters(column),
            cell.row_marker,
            row
        );
    }
    if let Some((marker, letters)) = column_token(token) {
        if kind != COLUMN {
            return token.to_string();
        }
        return format!(
            "{}{}",
            marker,
            column_letters(shift_column(column_value(letters).unwrap_or(0), at, delta))
        );
    }
    if let Some((marker, digits)) = row_token(token) {
        if kind != ROW {
            return token.to_string();
        }
        return format!(
            "{}{}",
            marker,
            shift_number(digits.parse().unwrap_or(0), at, delta, sheet_row_max())
        );
    }
    token.to_string()
}

/// One end of a cell reference: its `$` markers, the zero-based column and the row.
struct CellToken<'a> {
    column_marker: &'a str,
    column: usize,
    row_marker: &'a str,
    row: u64,
}

/// `$A$1` split into its markers, its column and its row.
fn cell_token(token: &str) -> Option<CellToken<'_>> {
    let address = parse_cell(token, Accept::SHIFT)?;
    let column_part = address.column.as_ref()?;
    let row_part = address.row.as_ref()?;
    if !(1..=3).contains(&column_part.text.len()) {
        return None;
    }
    Some(CellToken {
        column_marker: if column_part.absolute { "$" } else { "" },
        column: column_value(column_part.text)?,
        row_marker: if row_part.absolute { "$" } else { "" },
        row: row_part.text.parse().ok()?,
    })
}

/// `$B` split into its marker and its letters.
fn column_token(token: &str) -> Option<(&str, &str)> {
    let address = parse(token, Accept::SHIFT)?;
    address.row.is_none().then_some(())?;
    let part = address.column?;
    (1..=3)
        .contains(&part.text.len())
        .then_some((if part.absolute { "$" } else { "" }, part.text))
}

/// `$7` split into its marker and its digits.
fn row_token(token: &str) -> Option<(&str, &str)> {
    let address = parse(token, Accept::SHIFT)?;
    address.column.is_none().then_some(())?;
    let part = address.row?;
    Some((if part.absolute { "$" } else { "" }, part.text))
}

/// A range or an address (`A1:C5`, `$A$1:$B$2`, `B:D`, `3:7`), both ends moved; a value in another
/// shape is returned byte-identical.
pub(super) fn shift_ref(reference: &str, kind: &str, at: u64, delta: i64) -> String {
    let parts: Vec<&str> = reference.split(':').collect();
    let shifted: Vec<String> = parts
        .iter()
        .map(|part| shift_token(part, kind, at, delta))
        .collect();
    if shifted
        .iter()
        .zip(&parts)
        .all(|(moved, held)| moved == held)
    {
        reference.to_string()
    } else {
        shifted.join(":")
    }
}

/// A `[low, high]` line range with the line `at` deleted: the deleted line is gone from the range
/// when it was inside it, so the range shrinks by one, and a range that was that line alone
/// vanishes. `None` when nothing is left.
fn delete_range(low: u64, high: u64, at: u64) -> Option<(u64, u64)> {
    let next_low = if low > at { low.saturating_sub(1) } else { low };
    let next_high = if high >= at {
        high.saturating_sub(1)
    } else {
        high
    };
    if next_high < next_low {
        None
    } else {
        Some((next_low, next_high))
    }
}

/// A token naming whole lines (`B:D` on a column shift, `3:7` on a row shift): its line range with
/// one line deleted. `None` in the outer `Option` for any other token, `Some(None)` when nothing of
/// the range is left.
#[expect(
    clippy::option_option,
    reason = "a tri-state: the outer `None` is a token that names no line, the inner one a range the delete emptied"
)]
fn delete_line_ref(reference: &str, kind: &str, at: u64) -> Option<Option<String>> {
    let parts: Vec<&str> = reference.split(':').collect();
    if parts.len() > 2 {
        return None;
    }
    let tokens: Vec<(&str, u64)> = parts
        .iter()
        .map(|part| {
            if kind == COLUMN {
                let (marker, letters) = column_token(part)?;
                let number = u64::try_from(crate::package::address::column_value(letters)?)
                    .ok()?
                    .saturating_add(1);
                Some((marker, number))
            } else {
                let (marker, digits) = row_token(part)?;
                Some((marker, digits.parse().ok()?))
            }
        })
        .collect::<Option<Vec<_>>>()?;
    let numbers: Vec<u64> = tokens.iter().map(|(_, number)| *number).collect();
    let low = numbers.iter().copied().min().unwrap_or(0);
    let high = numbers.iter().copied().max().unwrap_or(0);
    let Some((span_low, span_high)) = delete_range(low, high, at) else {
        return Some(None);
    };
    if span_low == low && span_high == high {
        return Some(Some(reference.to_string()));
    }
    let highest = numbers
        .iter()
        .position(|number| *number == high)
        .unwrap_or(0);
    let rebuilt: Vec<String> = tokens
        .iter()
        .enumerate()
        .map(|(index, (marker, _))| {
            let number = if index == highest {
                span_high
            } else {
                span_low
            };
            if kind == COLUMN {
                format!(
                    "{marker}{}",
                    column_letters(usize::try_from(number.saturating_sub(1)).unwrap_or(0))
                )
            } else {
                format!("{marker}{number}")
            }
        })
        .collect();
    Some(Some(rebuilt.join(":")))
}

/// A range with one line deleted on the shift's axis. A merge shrinks the way a spreadsheet's
/// merged cells do: a range the delete narrowed to one cell is no longer a merge and is dropped,
/// but one that was ALREADY a single cell and the delete merely moved keeps its own spelling.
/// `None` when nothing of the range is left.
pub(super) fn delete_range_ref(
    reference: &str,
    kind: &str,
    at: u64,
    delta: i64,
    merge: bool,
) -> Option<String> {
    if delta > 0 {
        return Some(shift_ref(reference, kind, at, delta));
    }
    if !merge && let Some(line) = delete_line_ref(reference, kind, at) {
        return line;
    }
    let parts: Vec<&str> = reference.split(':').collect();
    let cells: Vec<Option<CellToken<'_>>> = parts.iter().map(|part| cell_token(part)).collect();
    if cells.iter().any(Option::is_none)
        || (if merge {
            parts.len() != 2
        } else {
            parts.len() > 2
        })
    {
        return Some(if merge {
            shift_ref(reference, kind, at, delta)
        } else {
            reference.to_string()
        });
    }
    let tokens: Vec<CellToken<'_>> = cells.into_iter().flatten().collect();
    let columns: Vec<u64> = tokens
        .iter()
        .map(|cell| u64::try_from(cell.column.saturating_add(1)).unwrap_or(u64::MAX))
        .collect();
    let rows: Vec<u64> = tokens.iter().map(|cell| cell.row).collect();
    let low_column = columns.iter().copied().min().unwrap_or(0);
    let high_column = columns.iter().copied().max().unwrap_or(0);
    let low_row = rows.iter().copied().min().unwrap_or(0);
    let high_row = rows.iter().copied().max().unwrap_or(0);
    let column_span = if kind == COLUMN {
        delete_range(low_column, high_column, at)
    } else {
        Some((low_column, high_column))
    };
    let row_span = if kind == ROW {
        delete_range(low_row, high_row, at)
    } else {
        Some((low_row, high_row))
    };
    let (Some((column_low, column_high)), Some((row_low, row_high))) = (column_span, row_span)
    else {
        return None;
    };
    if column_low == low_column
        && column_high == high_column
        && row_low == low_row
        && row_high == high_row
    {
        return Some(reference.to_string());
    }
    let highest_column = columns
        .iter()
        .position(|column| *column == high_column)
        .unwrap_or(0);
    let highest_row = rows.iter().position(|row| *row == high_row).unwrap_or(0);
    let rebuilt: Vec<String> = tokens
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let column = if index == highest_column {
                column_high
            } else {
                column_low
            };
            let row = if index == highest_row {
                row_high
            } else {
                row_low
            };
            format!(
                "{}{}{}{}",
                cell.column_marker,
                column_letters(usize::try_from(column.saturating_sub(1)).unwrap_or(0)),
                cell.row_marker,
                row
            )
        })
        .collect();
    if column_high == column_low && row_high == row_low {
        if !merge {
            return rebuilt.first().cloned();
        }
        // A merge that no longer merges is dropped; one that was already a single cell and is
        // merely moved keeps its own two-end spelling.
        return if low_column == high_column && low_row == high_row {
            Some(rebuilt.join(":"))
        } else {
            None
        };
    }
    Some(rebuilt.join(":"))
}

// ── the containers and the ranges they carry ────────────────────────────────────────────────

/// The `<selection>` element's own name.
const SELECTION: &str = "selection";

/// What an element carrying an `sqref` is, in the words a reader of the answer knows it by.
fn describe_range(name: &str) -> String {
    let marks = &vocabulary().marks;
    match name {
        "conditionalFormatting" => marks.get("edit_range_conditional_format"),
        "dataValidation" => marks.get("edit_range_data_validation"),
        "protectedRange" => marks.get("edit_range_protected"),
        "ignoredError" => marks.get("edit_range_ignored_error"),
        // The element's own name is the mark the vocabulary prints for it.
        _ if name == SELECTION => marks.get("edit_range_selection"),
        // A carrier outside these is named by its range alone: a raw element name is markup, not
        // something a reader of the answer knows the sheet by.
        _ => super::RANGE,
    }
    .to_string()
}

/// The whitespace-separated range tokens of a value, each one moved the way a region is: a token
/// the delete covered whole is dropped, so `None` means nothing of the range is left. `Some(vec![])`
/// means the value held no token at all, so there was nothing to move and the element stays.
fn kept_range(range: &str, kind: &str, at: u64, delta: i64) -> Option<Vec<String>> {
    let tokens: Vec<&str> = range.split_whitespace().collect();
    if tokens.is_empty() {
        return Some(Vec::new());
    }
    let kept: Vec<String> = tokens
        .iter()
        .filter_map(|token| delete_range_ref(token, kind, at, delta, false))
        .collect();
    (!kept.is_empty()).then_some(kept)
}

fn range_gone_note(editor: &mut Editor, range: &str, what: &str, kind: &str) {
    editor.note(
        vocabulary().marks.format(
            "edit_shift_range_gone",
            &[
                ("kind", kind),
                ("what", what),
                ("range", &super::quoted(range)),
            ],
        ),
        true,
    );
}

/// One element carrying an `sqref` attribute, its range moved: the element with its range
/// rewritten, or `None` to drop it. An extended rule keeps its own `xm:sqref` child, so a
/// nonstandard `sqref` attribute whose range vanishes is removed instead of dropping the rule.
fn shifted_sqref(
    editor: &mut Editor,
    whole: &str,
    name: &str,
    value: &str,
    kind: &str,
    at: u64,
    delta: i64,
) -> Option<String> {
    let what = describe_range(name);
    let kept = match kept_range(value, kind, at, delta) {
        Some(kept) => kept,
        None if xml::first_element(whole, "xm:sqref").is_some() => {
            return Some(xml::set_xml_attribute(whole, "sqref", None));
        }
        None => {
            range_gone_note(editor, value, &what, kind);
            return None;
        }
    };
    if kept.is_empty() {
        return Some(whole.to_string());
    }
    let joined = kept.join(" ");
    Some(xml::set_xml_attribute(whole, "sqref", Some(&joined)))
}

/// The counted containers whose children carry an `sqref` themselves, with the name each child is
/// known by. Their children are moved inside the container's own pass, NEVER by the bare-element
/// pass: that is what lets a container the delete emptied go with its last child.
const SQUREF_CONTAINERS: &[(&str, &str)] = &[
    ("dataValidations", "dataValidation"),
    ("protectedRanges", "protectedRange"),
    ("ignoredErrors", "ignoredError"),
];

/// One element of `xml` starting at `start`, as its end, its name, whether it closes itself and the
/// attributes it states. `None` for a position that does not start a tag whose name is one the
/// shift's pattern reads.
fn open_tag_at(xml_text: &str, start: usize) -> Option<(usize, String, bool, &str)> {
    let bytes = xml_text.as_bytes();
    if bytes.get(start) != Some(&b'<') {
        return None;
    }
    let name_start = start.saturating_add(1);
    let mut name_end = name_start;
    let read = |from: usize| {
        let mut at = from;
        while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
            at = at.saturating_add(1);
        }
        at
    };
    name_end = read(name_end);
    if name_end == name_start {
        return None;
    }
    if bytes.get(name_end) == Some(&b':') {
        let local_end = read(name_end.saturating_add(1));
        if local_end == name_end.saturating_add(1) {
            return None;
        }
        name_end = local_end;
    }
    let name = xml_text[name_start..name_end].to_string();
    let open_end = xml::open_tag_end(&xml_text[start..])?;
    let tag_end = start.saturating_add(open_end);
    let close = tag_end.saturating_sub(1);
    let middle = &xml_text[name_end..close];
    if middle.contains('<') {
        return None;
    }
    Some((tag_end, name, middle.trim_end().ends_with('/'), middle))
}

/// The end of the element `name` whose open tag ends at `from`, by the shared close-tag pattern.
fn close_of(xml_text: &str, from: usize, name: &str) -> Option<usize> {
    let close = xml::pattern(xml::close_tag(name));
    close
        .find(xml_text.get(from..)?)
        .map(|found| from.saturating_add(found.end()))
}

/// A whole element that carries an `sqref` of addresses, with one line deleted: each token shrinks
/// the way a merge range does and the rewritten element keeps every surviving token. When no token
/// is left the element goes with them, and the note says what was dropped.
fn shift_sqrefs(editor: &mut Editor, sheet: &str, kind: &str, at: u64, delta: i64) -> String {
    let mut moved = String::with_capacity(sheet.len());
    let mut copied = 0usize;
    let mut position = 0usize;
    while position < sheet.len() {
        let Some(offset) = sheet.get(position..).and_then(|rest| rest.find('<')) else {
            break;
        };
        let start = position.saturating_add(offset);
        let Some((tag_end, name, self_closing, middle)) = open_tag_at(sheet, start) else {
            position = start.saturating_add(1);
            continue;
        };
        let Some(value) = xml::attribute_value_any_quote(middle, "sqref") else {
            position = start.saturating_add(1);
            continue;
        };
        let end = if self_closing {
            tag_end
        } else {
            let Some(end) = close_of(sheet, tag_end, &name) else {
                position = start.saturating_add(1);
                continue;
            };
            end
        };
        // A counted container's child is moved by that container's own pass below.
        if SQUREF_CONTAINERS.iter().any(|(_, child)| *child == name) {
            position = end;
            continue;
        }
        let whole = &sheet[start..end];
        let next = shifted_sqref(editor, whole, &name, value, kind, at, delta);
        moved.push_str(&sheet[copied..start]);
        if let Some(text) = next {
            moved.push_str(&text);
        }
        copied = end;
        position = end;
    }
    moved.push_str(&sheet[copied.min(sheet.len())..]);
    for &(container, child) in SQUREF_CONTAINERS {
        let pattern = xml::element_pattern(container);
        moved = pattern
            .replace_all(&moved, |captures: &regex::Captures<'_>| {
                let block = captures.get(0).map_or("", |found| found.as_str());
                xml::counted_container(block, &xml::element_pattern(child), |entry| {
                    let open = xml::open_tag_of(entry, child);
                    let Some(value) = xml::attribute_value_any_quote(open, "sqref") else {
                        return Some(entry.to_string());
                    };
                    shifted_sqref(editor, entry, child, value, kind, at, delta)
                })
            })
            .into_owned();
    }
    moved
}

/// One `<col>` entry with a column operation applied: an insert shifts `min`/`max` the way a column
/// address moves, a delete shrinks the range and drops the entry when its own column is the deleted
/// one, leaving it would give two entries the same range.
fn column_entry(tag: &str, at: u64, delta: i64) -> Option<String> {
    let open = xml::element_edges(tag, "col").map_or(tag, |edges| edges.open);
    let number = |name: &str| {
        xml::attribute_value_any_quote(open, name)
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u64>().ok())
    };
    let (Some(min), Some(max)) = (number("min"), number("max")) else {
        return Some(tag.to_string());
    };
    let (low, high) = if delta > 0 {
        let max_column = u64::try_from(super::sheet_column_max()).unwrap_or(u64::MAX);
        (
            shift_number(min, at, delta, max_column),
            shift_number(max, at, delta, max_column),
        )
    } else {
        delete_range(min, max, at)?
    };
    let with_min = xml::set_xml_attribute(tag, "min", Some(&low.to_string()));
    Some(xml::set_xml_attribute(
        &with_min,
        "max",
        Some(&high.to_string()),
    ))
}

/// The `<brk id>` page breaks of a `<rowBreaks>`/`<colBreaks>` block. A break's id is a BOUNDARY —
/// the number of lines above it — not a line, so a break at or below the line that went moves up
/// with it instead of keeping a number the data below it no longer sits at.
fn shift_breaks(block: &str, at: u64, delta: i64, max: u64) -> String {
    static BREAK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<brk\b[^<>]*>").expect("a page break must be a pattern"));
    BREAK
        .replace_all(block, |captures: &regex::Captures<'_>| {
            let tag = captures.get(0).map_or("", |found| found.as_str());
            let Some(raw) = xml::attribute_value_any_quote(tag, "id") else {
                return tag.to_string();
            };
            let Ok(value) = raw.parse::<u64>() else {
                return tag.to_string();
            };
            if value < at {
                return tag.to_string();
            }
            let next = if delta > 0 {
                value
                    .saturating_add(u64::try_from(delta).unwrap_or(0))
                    .min(max)
            } else {
                value
                    .saturating_sub(u64::try_from(-delta).unwrap_or(0))
                    .max(1)
            };
            xml::set_xml_attribute(tag, "id", Some(&next.to_string()))
        })
        .into_owned()
}

/// One extended rule, or `None` to drop it when the delete took its whole range.
fn extended_rule(
    editor: &mut Editor,
    entry: &str,
    what: &str,
    kind: &str,
    at: u64,
    delta: i64,
) -> Option<String> {
    let mut entry = entry.to_string();
    if let Some(sqref) = xml::first_element(&entry, "xm:sqref") {
        let range =
            xml::element_parts(&sqref.text, "xm:sqref").map_or_else(String::new, |p| p.body);
        let Some(kept) = kept_range(&range, kind, at, delta) else {
            range_gone_note(editor, &range, what, kind);
            return None;
        };
        if !kept.is_empty() {
            let range = format!("<xm:sqref>{}</xm:sqref>", kept.join(" "));
            entry = format!("{}{range}{}", &entry[..sqref.start], &entry[sqref.end..]);
        }
    }
    Some(entry)
}

/// `xml` with the extended rules' ranges narrowed. An extended conditional format keeps its range
/// beside its own `<x14:cfRule>` children, an extended data validation holds its own: each goes
/// whole when the range is gone, and a container the delete emptied goes with it.
fn extended_rules(editor: &mut Editor, sheet: &str, kind: &str, at: u64, delta: i64) -> String {
    let shift = |block: &str, editor: &mut Editor| -> String {
        let conditional = xml::element_pattern("x14:conditionalFormattings").replace_all(
            block,
            |captures: &regex::Captures<'_>| {
                let container = captures.get(0).map_or("", |found| found.as_str());
                let what = vocabulary()
                    .marks
                    .get("edit_range_extended_conditional_format")
                    .to_string();
                xml::counted_container(
                    container,
                    &xml::element_pattern("x14:conditionalFormatting"),
                    |entry| extended_rule(editor, entry, &what, kind, at, delta),
                )
            },
        );
        let validation = xml::element_pattern("x14:dataValidations").replace_all(
            &conditional,
            |captures: &regex::Captures<'_>| {
                let container = captures.get(0).map_or("", |found| found.as_str());
                let what = vocabulary()
                    .marks
                    .get("edit_range_extended_data_validation")
                    .to_string();
                xml::counted_container(
                    container,
                    &xml::element_pattern("x14:dataValidation"),
                    |entry| extended_rule(editor, entry, &what, kind, at, delta),
                )
            },
        );
        validation.into_owned()
    };
    let wrapper = |block: &str, editor: &mut Editor| -> String {
        let shifted = shift(block, editor);
        if !holds_rule_container(block) {
            return shifted;
        }
        // The wrapper's own open tag is not payload: a wrapper whose shift left no element inside
        // it held one of the two containers and nothing else, so it goes with them.
        let body_start = xml::element_edges(&shifted, "ext").map_or(0, |edges| edges.body_start);
        if shifted.get(body_start..).is_some_and(holds_an_element) {
            shifted
        } else {
            String::new()
        }
    };
    EXTENSION_LIST
        .replace_all(sheet, |captures: &regex::Captures<'_>| {
            let block = captures.get(0).map_or("", |found| found.as_str());
            if !EXT_ELEMENT.is_match(block) {
                return block.to_string();
            }
            let shifted =
                xml::element_pattern("ext").replace_all(block, |inner: &regex::Captures<'_>| {
                    wrapper(inner.get(0).map_or("", |found| found.as_str()), editor)
                });
            if EXT_ELEMENT.is_match(&shifted) {
                shifted.into_owned()
            } else {
                String::new()
            }
        })
        .into_owned()
}

/// An `<ext>` wrapper, the element an `<extLst>` holds.
static EXT_ELEMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<ext\b").expect("an extension element must be a pattern"));

/// One `<extLst>` block: an extension list whose own open tag may carry attributes, read whole so
/// its `<ext>` children are the elements a shift moves.
static EXTENSION_LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        "{}[\\s\\S]*?{}",
        xml::open_tag_with("extLst", r"\b[^<>]*"),
        xml::close_tag("extLst")
    ))
    .expect("an extension list must be a pattern")
});

/// Whether a fragment holds an element of its own: a `<` followed by a letter, never the `</` of a
/// close tag the wrapper's own payload ends with.
fn holds_an_element(fragment: &str) -> bool {
    fragment
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'<' && pair[1].is_ascii_alphabetic())
}

/// Whether a block holds one of the two containers an extended rule lives in.
fn holds_rule_container(block: &str) -> bool {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<x14:(?:conditionalFormattings|dataValidations)\b")
            .expect("an extended rule container must be a pattern")
    });
    PATTERN.is_match(block)
}

/// A whole element that names a range in its own `ref` — the sheet's own `<dimension>` extent, its
/// `<autoFilter>` range — with the ref narrowed on the deleted axis the way the merges are. A ref
/// the delete covered whole takes the element with it rather than leaving an empty `ref`.
fn ref_element(element: &str, name: &str, kind: &str, at: u64, delta: i64) -> Option<String> {
    let open = xml::open_tag_of(element, name);
    let Some(reference) = xml::attribute_value_any_quote(open, "ref") else {
        return Some(element.to_string());
    };
    let next = delete_range_ref(reference, kind, at, delta, false)?;
    Some(xml::set_xml_attribute(element, "ref", Some(&next)))
}

// ── the shift itself ────────────────────────────────────────────────────────────────────────

/// What a shift carries: whether the caller's own delete took cells out before this call, and
/// whether the caller already materialized the addresses.
pub(super) struct ShiftOptions {
    pub(super) removed: bool,
    pub(super) addressed: bool,
}

/// Move every address one row or column insert/delete moved, across a sheet part.
///
/// # Errors
///
/// A walk over a part takes the call past its work budget.
fn shift_sheet(
    editor: &mut Editor,
    sheet: &str,
    kind: &str,
    at: u64,
    delta: i64,
    options: &ShiftOptions,
) -> Result<String, Failure> {
    let materialized = if options.addressed {
        sheet.to_string()
    } else {
        materialize_addresses(sheet)?
    };
    let mut shifted = super::shift_sheet_data(&materialized, kind, at, delta);
    shifted = replace_elements(&shifted, "dimension", |element| {
        ref_element(element, "dimension", kind, at, delta)
    });
    shifted = replace_elements(&shifted, "mergeCells", |block| {
        Some(xml::counted_container(
            block,
            &xml::element_pattern("mergeCell"),
            |cell| {
                let open = xml::open_tag_of(cell, "mergeCell");
                let Some(reference) = xml::attribute_value_any_quote(open, "ref") else {
                    return Some(cell.to_string());
                };
                let next = delete_range_ref(reference, kind, at, delta, true)?;
                Some(xml::set_xml_attribute(cell, "ref", Some(&next)))
            },
        ))
    });
    // An `<autoFilter ref>` names the range the filter covers, so it narrows or goes with a delete
    // exactly as the merges above do.
    shifted = replace_elements(&shifted, "autoFilter", |element| {
        ref_element(element, "autoFilter", kind, at, delta)
    });
    for name in ["sortState", "sortCondition"] {
        shifted = replace_elements(&shifted, name, |element| {
            ref_element(element, name, kind, at, delta)
        });
    }
    // A pane's `topLeftCell` and a selection's `activeCell` name a cursor POSITION in the grid
    // rather than a range of content, so a position after the deleted line moves up and an insert
    // pushes a position at or after the point down.
    shifted = PANE_SELECTION
        .replace_all(&shifted, |captures: &regex::Captures<'_>| {
            let tag = captures.get(0).map_or("", |found| found.as_str());
            let with_top = replace_attribute_value(tag, "topLeftCell", |value| {
                shift_ref(value, kind, at, delta)
            });
            replace_attribute_value(&with_top, "activeCell", |value| {
                shift_ref(value, kind, at, delta)
            })
        })
        .into_owned();
    shifted = replace_elements(&shifted, "hyperlinks", |block| {
        Some(xml::counted_container(
            block,
            &xml::element_pattern("hyperlink"),
            |link| {
                let open = xml::open_tag_of(link, "hyperlink");
                let Some(reference) = xml::attribute_value_any_quote(open, "ref") else {
                    return Some(link.to_string());
                };
                let next = delete_range_ref(reference, kind, at, delta, false)?;
                Some(xml::set_xml_attribute(link, "ref", Some(&next)))
            },
        ))
    });
    // `conditionalFormatting`, `dataValidation` and `pane`/`selection` all carry a `sqref` of
    // addresses; each token shrinks or drops the way the merges above do.
    let mut sqrefs = shift_sqrefs(editor, &shifted, kind, at, delta);
    if kind == COLUMN {
        sqrefs = replace_elements(&sqrefs, "cols", |block| {
            Some(xml::counted_container(
                block,
                &xml::element_pattern("col"),
                |entry| column_entry(entry, at, delta),
            ))
        });
    }
    let break_max = if kind == ROW {
        sheet_row_max()
    } else {
        u64::try_from(super::sheet_column_max()).unwrap_or(u64::MAX)
    };
    if kind == ROW {
        sqrefs = replace_elements(&sqrefs, "rowBreaks", |block| {
            Some(shift_breaks(block, at, delta, break_max))
        });
    } else {
        sqrefs = replace_elements(&sqrefs, "colBreaks", |block| {
            Some(shift_breaks(block, at, delta, break_max))
        });
    }
    // The extended forms of the same two rules live in an `<extLst>` beside them.
    let moved = extended_rules(editor, &sqrefs, kind, at, delta);
    // What owes a content change is the sheet having changed: a shift that moved a surviving
    // address, or a delete that took cells without moving one (the last line of a sheet). An
    // insert past the used range did neither.
    let shifted_part = moved != materialized;
    if !shifted_part && !options.removed {
        return Ok(sheet.to_string());
    }
    editor.mark_content();
    Ok(if shifted_part {
        moved
    } else {
        sheet.to_string()
    })
}

/// `text` with every element `name` passed through `change`, an element it drops removed.
fn replace_elements(
    text: &str,
    name: &str,
    mut change: impl FnMut(&str) -> Option<String>,
) -> String {
    xml::element_pattern(name)
        .replace_all(text, |captures: &regex::Captures<'_>| {
            change(captures.get(0).map_or("", |found| found.as_str())).unwrap_or_default()
        })
        .into_owned()
}

/// `tag` with the value of its first `name` attribute passed through `change`.
fn replace_attribute_value(tag: &str, name: &str, change: impl Fn(&str) -> String) -> String {
    let Some(value) = xml::attribute_value_any_quote(tag, name) else {
        return tag.to_string();
    };
    let next = change(value);
    if next == value {
        tag.to_string()
    } else {
        xml::set_xml_attribute(tag, name, Some(&next))
    }
}

// ── the four arms ───────────────────────────────────────────────────────────────────────────

/// `insert_row`: an empty row at the caller's position, every line from there down moved by one.
///
/// # Errors
///
/// The sheet cannot be read, the row is past the used range, or the grid has no room for it.
pub(super) fn insert_row(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let row = super::row_number(edit.get(ROW))?;
    let name = sheet.name;
    let part = sheet.part;
    sheet_edit(editor, &part, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (row_max, _) = used_range(xml_text)?;
        if row_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_rows_insert",
                &[("sheet", &super::quoted(&name))],
            )));
        }
        if row > row_max.saturating_add(1) {
            return Err(Failure::usage(marks.format(
                "edit_row_past_range",
                &[(ROW, &row.to_string()), ("max", &row_max.to_string())],
            )));
        }
        // An insert moves every line from `row` down by one, so a sheet already reaching the
        // grid's last row cannot take one.
        if row_max >= sheet_row_max() {
            return Err(Failure::usage(marks.format(
                "edit_sheet_last_row",
                &[
                    ("sheet", &super::quoted(&name)),
                    ("max", &sheet_row_max().to_string()),
                ],
            )));
        }
        refs::check_shift_cut(xml_text, ROW, row, 1)?;
        let options = ShiftOptions {
            removed: false,
            addressed: false,
        };
        let shifted = shift_sheet(editor, xml_text, ROW, row, 1, &options)?;
        insert_rows(&shifted, &[(row, format!("<row r=\"{row}\"/>"))])
    })?;
    let outcome = refs::rewrite_workbook(
        editor,
        &Edit::Shift {
            sheet: &name,
            axis: ROW,
            at: row,
            delta: 1,
        },
        None,
    )?;
    outcome.emit(editor, "shift");
    Ok(())
}

/// `delete_row`: the row at the caller's position taken out, every line below it moved up by one.
///
/// # Errors
///
/// The sheet cannot be read, or the row is past the used range.
pub(super) fn delete_row(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let row = super::row_number(edit.get(ROW))?;
    let name = sheet.name;
    let part = sheet.part;
    sheet_edit(editor, &part, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (row_max, _) = used_range(xml_text)?;
        if row_max == 0 {
            return Err(Failure::usage(
                marks.format("edit_sheet_no_rows", &[("sheet", &super::quoted(&name))]),
            ));
        }
        if row > row_max {
            return Err(Failure::usage(marks.format(
                "edit_row_past_range",
                &[(ROW, &row.to_string()), ("max", &row_max.to_string())],
            )));
        }
        refs::check_shift_cut(xml_text, ROW, row, -1)?;
        // The addresses a writer left implicit are materialized BEFORE the line goes, so a line
        // taken out from above an addressless row does not renumber it.
        let materialized = materialize_addresses(xml_text)?;
        let target = sheet_rows(&materialized)?
            .into_iter()
            .find(|candidate| candidate.number == row);
        let without = match &target {
            Some(target) => format!(
                "{}{}",
                &materialized[..target.start],
                &materialized[target.end..]
            ),
            None => materialized.clone(),
        };
        // The delete takes the content the line held, whether or not it moves a surviving address.
        let took_cells = target
            .as_ref()
            .is_some_and(|target| row_cells(&target.xml).is_ok_and(|cells| !cells.is_empty()));
        let options = ShiftOptions {
            removed: took_cells,
            addressed: true,
        };
        shift_sheet(editor, &without, ROW, row, -1, &options)
    })?;
    let outcome = refs::rewrite_workbook(
        editor,
        &Edit::Shift {
            sheet: &name,
            axis: ROW,
            at: row,
            delta: -1,
        },
        None,
    )?;
    outcome.emit(editor, "shift");
    Ok(())
}

/// `insert_column`: an empty column at the caller's position, every column from there right moved by
/// one.
///
/// # Errors
///
/// The sheet cannot be read, the column is past the used range, or the grid has no room for it.
pub(super) fn insert_column(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let column = super::column_number(edit.get(COLUMN))?;
    let name = sheet.name;
    let part = sheet.part;
    let written = super::interpolated(edit.get(COLUMN));
    sheet_edit(editor, &part, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (_, column_max) = used_range(xml_text)?;
        if column_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_columns_insert",
                &[("sheet", &super::quoted(&name))],
            )));
        }
        if column
            > u64::try_from(column_max)
                .unwrap_or(u64::MAX)
                .saturating_add(1)
        {
            return Err(Failure::usage(marks.format(
                "edit_column_past_range",
                &[
                    (COLUMN, &written),
                    ("last", &column_letters(column_max.saturating_sub(1))),
                ],
            )));
        }
        if column_max >= super::sheet_column_max() {
            return Err(Failure::usage(marks.format(
                "edit_sheet_last_column",
                &[
                    ("sheet", &super::quoted(&name)),
                    ("last", &super::last_column_name()),
                ],
            )));
        }
        refs::check_shift_cut(xml_text, COLUMN, column, 1)?;
        let options = ShiftOptions {
            removed: false,
            addressed: false,
        };
        shift_sheet(editor, xml_text, COLUMN, column, 1, &options)
    })?;
    let outcome = refs::rewrite_workbook(
        editor,
        &Edit::Shift {
            sheet: &name,
            axis: COLUMN,
            at: column,
            delta: 1,
        },
        None,
    )?;
    outcome.emit(editor, "shift");
    Ok(())
}

/// `delete_column`: the column at the caller's position taken out, every column to its right moved
/// left by one.
///
/// # Errors
///
/// The sheet cannot be read, or the column is past the used range.
pub(super) fn delete_column(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let column = super::column_number(edit.get(COLUMN))?;
    let name = sheet.name;
    let part = sheet.part;
    let written = super::interpolated(edit.get(COLUMN));
    sheet_edit(editor, &part, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (_, column_max) = used_range(xml_text)?;
        if column_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_columns",
                &[("sheet", &super::quoted(&name))],
            )));
        }
        if column > u64::try_from(column_max).unwrap_or(u64::MAX) {
            return Err(Failure::usage(marks.format(
                "edit_column_past_range",
                &[
                    (COLUMN, &written),
                    ("last", &column_letters(column_max.saturating_sub(1))),
                ],
            )));
        }
        refs::check_shift_cut(xml_text, COLUMN, column, -1)?;
        // The addresses a writer left implicit are materialized before the column is removed, so
        // the cell that sits in the deleted column by position is found rather than left behind.
        let materialized = materialize_addresses(xml_text)?;
        let stripped = remove_column(&materialized, column)?;
        let options = ShiftOptions {
            removed: stripped != materialized,
            addressed: true,
        };
        shift_sheet(editor, &stripped, COLUMN, column, -1, &options)
    })?;
    let outcome = refs::rewrite_workbook(
        editor,
        &Edit::Shift {
            sheet: &name,
            axis: COLUMN,
            at: column,
            delta: -1,
        },
        None,
    )?;
    outcome.emit(editor, "shift");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_moves_both_of_its_ends() {
        assert_eq!(shift_ref("A1:B2", ROW, 2, 1), "A1:B3");
        assert_eq!(shift_ref("$A$1:$B$2", COLUMN, 2, 1), "$A$1:$C$2");
        assert_eq!(shift_ref("B:D", COLUMN, 3, -1), "B:C");
        assert_eq!(shift_ref("3:7", ROW, 5, -1), "3:6");
    }

    #[test]
    fn a_token_in_another_shape_is_left_exactly_as_it_is() {
        assert_eq!(shift_ref("Rate", ROW, 2, 1), "Rate");
        assert_eq!(shift_ref("A1", ROW, 1, -1), "A1");
        assert_eq!(shift_ref("Data!A1", ROW, 2, 1), "Data!A1");
    }

    #[test]
    fn a_moved_line_stays_inside_the_grid() {
        assert_eq!(shift_number(1_048_576, 1_048_576, 1, 1_048_576), 1_048_576);
        assert_eq!(shift_number(3, 2, -1, 1_048_576), 2);
        assert_eq!(shift_number(1, 2, -1, 1_048_576), 1);
    }

    #[test]
    fn a_delete_shrinks_a_range_and_drops_what_it_covered_whole() {
        assert_eq!(
            delete_range_ref("A1:B3", ROW, 2, -1, false),
            Some("A1:B2".to_string())
        );
        assert_eq!(delete_range_ref("A2:B2", ROW, 2, -1, false), None);
        assert_eq!(
            delete_range_ref("A5:B6", ROW, 2, -1, false),
            Some("A4:B5".to_string())
        );
        assert_eq!(
            delete_range_ref("A1", ROW, 2, -1, false),
            Some("A1".to_string()),
            "a reference the delete does not reach keeps its own spelling"
        );
    }

    #[test]
    fn a_merge_that_no_longer_merges_is_dropped_but_one_that_is_moved_is_kept() {
        assert_eq!(
            delete_range_ref("A1:B2", ROW, 2, -1, true),
            Some("A1:B1".to_string()),
            "a merge narrowed to one row still joins two cells"
        );
        assert_eq!(
            delete_range_ref("A2:B2", ROW, 2, -1, true),
            None,
            "a merge the delete covered whole is gone"
        );
        assert_eq!(
            delete_range_ref("A5:A5", ROW, 2, -1, true),
            Some("A4:A4".to_string()),
            "a merge that was already one cell and is merely moved keeps its spelling"
        );
        assert_eq!(
            delete_range_ref("A1:B3", ROW, 3, -1, true),
            Some("A1:B2".to_string())
        );
    }

    #[test]
    fn a_deleted_line_takes_a_hyperlink_naming_it_and_moves_one_below_it() {
        assert_eq!(delete_range_ref("B2", ROW, 2, -1, false), None);
        assert_eq!(
            delete_range_ref("B3", ROW, 2, -1, false),
            Some("B2".to_string())
        );
    }

    #[test]
    fn a_greater_than_inside_a_value_does_not_end_the_open_tag() {
        let element =
            r#"<conditionalFormatting note="a > b" sqref="A2"><cfRule/></conditionalFormatting>"#;
        let Some((tag_end, name, self_closing, middle)) = open_tag_at(element, 0) else {
            panic!("the element starts with an open tag");
        };
        assert_eq!(name, "conditionalFormatting");
        assert!(!self_closing);
        assert_eq!(&element[tag_end..], "<cfRule/></conditionalFormatting>");
        assert_eq!(xml::attribute_value_any_quote(middle, "sqref"), Some("A2"));
        let tag = r#"<cfRule note="a > b" sqref="A2"/>"#;
        let Some((tag_end, _, self_closing, middle)) = open_tag_at(tag, 0) else {
            panic!("the tag starts with an open tag");
        };
        assert!(self_closing);
        assert_eq!(tag_end, tag.len());
        assert_eq!(xml::attribute_value_any_quote(middle, "sqref"), Some("A2"));
    }

    #[test]
    fn single_quoted_attributes_move_like_double_quoted_ones() {
        assert_eq!(
            ref_element("<dimension ref='A1:B3'/>", "dimension", ROW, 2, 1).as_deref(),
            Some("<dimension ref=\"A1:B4\"/>")
        );
        assert_eq!(
            column_entry("<col min='2' max='3' width='8'/>", 2, 1).as_deref(),
            Some("<col min=\"3\" max=\"4\" width='8'/>")
        );
        assert_eq!(
            replace_attribute_value("<selection activeCell='A3'/>", "activeCell", |value| {
                shift_ref(value, ROW, 2, -1)
            }),
            "<selection activeCell=\"A2\"/>"
        );
    }

    #[test]
    fn a_worksheet_sort_state_moves_with_its_rows() {
        let part = r#"<sortState ref="A2:B5"><sortCondition ref="A2:A5"/></sortState>"#;
        let moved = replace_elements(part, "sortState", |element| {
            ref_element(element, "sortState", ROW, 2, 1)
        });
        let moved = replace_elements(&moved, "sortCondition", |element| {
            ref_element(element, "sortCondition", ROW, 2, 1)
        });
        assert_eq!(
            moved,
            r#"<sortState ref="A3:B6"><sortCondition ref="A3:A6"/></sortState>"#
        );
    }

    #[test]
    fn a_counted_container_follows_its_survivors_and_goes_when_it_holds_none() {
        let block = r#"<hyperlinks><hyperlink ref="A1"/><hyperlink ref="A2"/></hyperlinks>"#;
        let kept = xml::counted_container(block, &xml::element_pattern("hyperlink"), |entry| {
            (entry != r#"<hyperlink ref="A1"/>"#).then(|| entry.to_string())
        });
        assert_eq!(kept, r#"<hyperlinks><hyperlink ref="A2"/></hyperlinks>"#);
        let gone = xml::counted_container(block, &xml::element_pattern("hyperlink"), |_| None);
        assert_eq!(gone, "");
    }

    #[test]
    fn a_shift_token_keeps_its_own_acceptance() {
        assert!(cell_token("$a$1").is_some());
        assert!(
            cell_token("ABCD1").is_none(),
            "more than three letters is no token"
        );
        assert!(cell_token("A1B").is_none());
        assert_eq!(column_token("$b"), Some(("$", "b")));
        assert_eq!(row_token("$7"), Some(("$", "7")));
        assert!(row_token("0").is_some(), "no grid bound here");
    }
}
