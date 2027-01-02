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

use serde_json::Value;

use super::Editor;
use super::part_too_deep;
use super::refs::{self, Edit};
use super::{
    COL, COLUMN, ROW, Rect, insert_rows, materialize_addresses, reference_rect, remove_column,
    rewrite_sqref_child, row_cells, sheet_edit, sheet_part, sheet_row_max, sheet_rows, used_range,
};
use crate::operation::Failure;
use crate::package::address::{Accept, column_value, parse, parse_cell};
use crate::support::column_letters;
use crate::vocabulary::vocabulary;
use crate::writing::xml;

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
                let number = u64::try_from(column_value(letters)?)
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
/// rewritten, or `None` to drop it. An element carrying its own `xm:sqref` child loses the
/// nonstandard attribute instead of the whole element when the attribute's range vanishes.
#[expect(
    clippy::too_many_arguments,
    reason = "one element's shift carries its name, range, axis, line and namespace pattern"
)]
fn shifted_sqref(
    editor: &mut Editor,
    whole: &str,
    name: &str,
    value: &str,
    kind: &str,
    at: u64,
    delta: i64,
    has_xm_sqref: bool,
) -> Option<String> {
    let what = describe_range(name);
    let kept = match kept_range(value, kind, at, delta) {
        Some(kept) => kept,
        None if has_xm_sqref => {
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

/// One base `<conditionalFormatting>` block with any nested same-name containers: each container's
/// own `sqref` moves, direct rules lose the range they inherit when their container's range is gone,
/// and a container with no surviving child or range goes.
fn shift_base_conditional(
    editor: &mut Editor,
    element: &str,
    scopes: &mut Vec<Vec<(String, String)>>,
    shift: &ExtShift,
    what: &str,
    inherited_alive: bool,
    depth: usize,
) -> Result<Option<String>, Failure> {
    if depth >= vocabulary().limits.xml_element_depth_max {
        return Err(part_too_deep(shift.part));
    }
    let base_local = "conditionalFormatting";
    let (updated, attr_outcome) = shift_sqref_attribute(editor, element, base_local, what, shift);
    let spans = xml::child_element_spans_sharing_containers(
        &updated,
        base_local,
        "cfRule",
        true,
        scopes,
        "spreadsheetml",
        shift.root_prefix,
    );
    scopes.push(xml::namespace_layer(xml::open_of_local(
        &updated, base_local,
    )));
    let direct_alive = if attr_outcome.had {
        attr_outcome.survives
    } else {
        inherited_alive
    };
    let mut had = 0usize;
    let mut kept = 0usize;
    let mut failure: Option<Failure> = None;
    let mapped = xml::replace_children(&updated, base_local, &spans, &mut |child| {
        if failure.is_some() {
            return Some(child.to_string());
        }
        had = had.saturating_add(1);
        let local = xml::first_tag_name(child).map_or("", xml::local_of);
        let next = if local == base_local {
            match shift_base_conditional(
                editor,
                child,
                scopes,
                shift,
                what,
                direct_alive,
                depth.saturating_add(1),
            ) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    return Some(child.to_string());
                }
            }
        } else if direct_alive {
            Some(child.to_string())
        } else {
            None
        };
        if next.is_some() {
            kept = kept.saturating_add(1);
        }
        next
    });
    scopes.pop();
    if let Some(error) = failure {
        return Err(error);
    }
    if had > 0 && kept == 0 {
        return Ok(None);
    }
    if had == 0 && (attr_outcome == CarrierOutcome::GONE || (!attr_outcome.had && !direct_alive)) {
        return Ok(None);
    }
    Ok(Some(mapped))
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
#[cfg(test)]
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

/// A whole element that carries an `sqref` of addresses, with one line deleted: each token shrinks
/// the way a merge range does and the rewritten element keeps every surviving token. When no token
/// is left the element goes with them, and the note says what was dropped.
#[expect(
    clippy::too_many_lines,
    reason = "one shift moves every sqref carrier the two rule families state"
)]
fn shift_sqrefs(
    editor: &mut Editor,
    sheet: &str,
    kind: &str,
    at: u64,
    delta: i64,
    part: &str,
) -> Result<String, Failure> {
    let root_prefix = xml::root_prefix(sheet);
    let mut failure: Option<Failure> = None;
    let mut moved = xml::scoped_replace_elements(
        sheet,
        "spreadsheetml",
        &root_prefix,
        |local, open| {
            local == "conditionalFormatting"
                || (!SQUREF_CONTAINERS.iter().any(|(_, child)| *child == local)
                    && xml::attribute_value(open, "sqref").is_some())
        },
        |element, layers| {
            if failure.is_some() {
                return Some(element.to_string());
            }
            let name = xml::first_tag_name(element)?;
            let local = xml::local_of(name);
            if local == "conditionalFormatting" {
                let mut scopes = layers.to_vec();
                let shift = ExtShift {
                    kind,
                    at,
                    delta,
                    root_prefix: &root_prefix,
                    part,
                };
                let what = describe_range(local);
                return match shift_base_conditional(
                    editor,
                    element,
                    &mut scopes,
                    &shift,
                    &what,
                    true,
                    0,
                ) {
                    Ok(next) => next,
                    Err(error) => {
                        failure = Some(error);
                        Some(element.to_string())
                    }
                };
            }
            let open_end = xml::open_tag_end(element).unwrap_or(element.len());
            let open = &element[..open_end];
            let value = xml::attribute_value(open, "sqref")?;
            let has_xm =
                !xml::scoped_element_spans_in(element, "sqref", "xm", &root_prefix, layers)
                    .is_empty();
            shifted_sqref(editor, element, local, value, kind, at, delta, has_xm)
        },
    );
    for &(container, child) in SQUREF_CONTAINERS {
        moved = xml::scoped_replace_elements(
            &moved,
            "spreadsheetml",
            &root_prefix,
            |local, _| local == container,
            |block, layers| {
                let mut held = 0usize;
                let mut kept = 0usize;
                let mut child_layers = layers.to_vec();
                child_layers.push(xml::namespace_layer(xml::open_of_local(block, container)));
                let updated = xml::map_children_in_scope(
                    block,
                    container,
                    child,
                    layers,
                    "spreadsheetml",
                    &root_prefix,
                    &mut |entry| {
                        held = held.saturating_add(1);
                        let open = xml::open_of_local(entry, child);
                        let Some(value) = xml::attribute_value(open, "sqref") else {
                            kept = kept.saturating_add(1);
                            return Some(entry.to_string());
                        };
                        let has_xm = !xml::scoped_element_spans_in(
                            entry,
                            "sqref",
                            "xm",
                            &root_prefix,
                            &child_layers,
                        )
                        .is_empty();
                        let next =
                            shifted_sqref(editor, entry, child, value, kind, at, delta, has_xm);
                        if next.is_some() {
                            kept = kept.saturating_add(1);
                        }
                        next
                    },
                );
                if held == 0 {
                    return Some(block.to_string());
                }
                if kept == 0 {
                    return None;
                }
                Some(xml::set_count_if_present(&updated, container, kept))
            },
        );
    }
    if let Some(error) = failure {
        return Err(error);
    }
    Ok(moved)
}

/// One `<col>` entry with a column operation applied: an insert shifts `min`/`max` the way a column
/// address moves, a delete shrinks the range and drops the entry when its own column is the deleted
/// one, leaving it would give two entries the same range.
fn column_entry(tag: &str, at: u64, delta: i64) -> Option<String> {
    let open = xml::element_edges_local(tag, COL).map_or(tag, |edges| edges.open);
    let number = |name: &str| {
        xml::attribute_value(open, name)
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u64>().ok())
    };
    let Some(min) = number("min") else {
        return Some(tag.to_string());
    };
    let max = number("max").unwrap_or(min);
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
fn shift_breaks(
    block: &str,
    layers: &[Vec<(String, String)>],
    root_prefix: &str,
    at: u64,
    delta: i64,
    max: u64,
) -> String {
    xml::scoped_replace_elements_in(
        block,
        "spreadsheetml",
        root_prefix,
        layers,
        |local, _| local == "brk",
        |element, _| {
            let tag = xml::open_of_local(element, "brk");
            let Some(raw) = xml::attribute_value(tag, "id") else {
                return Some(element.to_string());
            };
            let Ok(value) = raw.parse::<u64>() else {
                return Some(element.to_string());
            };
            if value < at {
                return Some(element.to_string());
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
            Some(xml::set_xml_attribute(
                element,
                "id",
                Some(&next.to_string()),
            ))
        },
    )
}

/// One shift's axis, deletion point, part root prefix and directions, shared by the extended
/// rule helpers.
struct ExtShift<'a> {
    kind: &'a str,
    at: u64,
    delta: i64,
    root_prefix: &'a str,
    part: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CarrierOutcome {
    had: bool,
    survives: bool,
}

impl CarrierOutcome {
    const NONE: Self = Self {
        had: false,
        survives: false,
    };
    const KEPT: Self = Self {
        had: true,
        survives: true,
    };
    const GONE: Self = Self {
        had: true,
        survives: false,
    };
}

/// Shift the direct `xm:sqref` children of `element`, dropping each whose whole range vanished.
fn shift_sqref_children(
    editor: &mut Editor,
    element: &str,
    element_local: &str,
    layers: &[Vec<(String, String)>],
    what: &str,
    shift: &ExtShift,
) -> (String, CarrierOutcome) {
    let mut had = false;
    let mut survives = false;
    let updated = xml::map_children_in_scope(
        element,
        element_local,
        "sqref",
        layers,
        "xm",
        shift.root_prefix,
        &mut |child| {
            let range = xml::element_body_text(child, "sqref").unwrap_or_default();
            if range.trim().is_empty() {
                return Some(child.to_string());
            }
            had = true;
            match kept_range(&range, shift.kind, shift.at, shift.delta) {
                None => {
                    range_gone_note(editor, &range, what, shift.kind);
                    None
                }
                Some(kept) => {
                    survives = true;
                    let joined = kept.join(" ");
                    if joined == range {
                        Some(child.to_string())
                    } else {
                        Some(rewrite_sqref_child(child, &joined))
                    }
                }
            }
        },
    );
    (updated, CarrierOutcome { had, survives })
}

/// Shift the `sqref` attribute of `element`, removing it when its whole range vanished.
fn shift_sqref_attribute(
    editor: &mut Editor,
    element: &str,
    local: &str,
    what: &str,
    shift: &ExtShift,
) -> (String, CarrierOutcome) {
    let open = xml::open_of_local(element, local);
    let Some(value) = xml::x_string_attribute(open, "sqref") else {
        return (element.to_string(), CarrierOutcome::NONE);
    };
    let range = value.trim().to_owned();
    if range.is_empty() {
        return (element.to_string(), CarrierOutcome::NONE);
    }
    match kept_range(&range, shift.kind, shift.at, shift.delta) {
        None => {
            range_gone_note(editor, &range, what, shift.kind);
            (
                xml::set_xml_attribute(element, "sqref", None),
                CarrierOutcome::GONE,
            )
        }
        Some(kept) => {
            let joined = kept.join(" ");
            let next = if joined == range {
                element.to_string()
            } else {
                xml::set_xml_attribute(element, "sqref", Some(&joined))
            };
            (next, CarrierOutcome::KEPT)
        }
    }
}

/// One extended rule: its own range children move, and the rule goes only when it had a range of
/// its own and none of it survived, or it inherited an entry range that is gone.
fn shift_conditional_rule(
    editor: &mut Editor,
    rule: &str,
    layers: &[Vec<(String, String)>],
    what: &str,
    shift: &ExtShift,
    inherited_alive: bool,
) -> Option<String> {
    let (updated, outcome) = shift_sqref_children(editor, rule, "cfRule", layers, what, shift);
    if outcome.had {
        outcome.survives.then_some(updated)
    } else if inherited_alive {
        Some(updated)
    } else {
        None
    }
}

/// One extended conditional-format entry: its own range carriers and its rules' ranges move range
/// by range; dropping the entry's own range never drops a rule that keeps its own range. A
/// singular entry nested inside another moves with the same rule.
fn shift_conditional_entry(
    editor: &mut Editor,
    entry: &str,
    scopes: &mut Vec<Vec<(String, String)>>,
    what: &str,
    shift: &ExtShift,
    container_alive: bool,
    depth: usize,
) -> Result<Option<String>, Failure> {
    if depth >= vocabulary().limits.xml_element_depth_max {
        return Err(part_too_deep(shift.part));
    }
    let entry_local = "conditionalFormatting";
    let (updated, child_outcome) =
        shift_sqref_children(editor, entry, entry_local, scopes, what, shift);
    let (updated, attr_outcome) = shift_sqref_attribute(editor, &updated, entry_local, what, shift);
    let had_own = child_outcome.had || attr_outcome.had;
    let survives = child_outcome.survives || attr_outcome.survives;
    let inherited_alive = if had_own { survives } else { container_alive };
    let spans = xml::child_element_spans_sharing_containers(
        &updated,
        entry_local,
        "cfRule",
        true,
        scopes,
        "x14",
        shift.root_prefix,
    );
    scopes.push(xml::namespace_layer(xml::open_of_local(
        &updated,
        entry_local,
    )));
    let mut had_rules = 0usize;
    let mut kept_rules = 0usize;
    let mut failure: Option<Failure> = None;
    let mapped = xml::replace_children(&updated, entry_local, &spans, &mut |rule| {
        if failure.is_some() {
            return Some(rule.to_string());
        }
        had_rules = had_rules.saturating_add(1);
        let local = xml::first_tag_name(rule).map_or("", xml::local_of);
        let next = if local == entry_local {
            match shift_conditional_entry(
                editor,
                rule,
                scopes,
                what,
                shift,
                inherited_alive,
                depth.saturating_add(1),
            ) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    return Some(rule.to_string());
                }
            }
        } else {
            shift_conditional_rule(editor, rule, scopes, what, shift, inherited_alive)
        };
        if next.is_some() {
            kept_rules = kept_rules.saturating_add(1);
        }
        next
    });
    scopes.pop();
    if let Some(error) = failure {
        return Err(error);
    }
    if had_rules > 0 {
        Ok((kept_rules > 0).then_some(mapped))
    } else if had_own && !survives {
        Ok(None)
    } else {
        Ok(Some(mapped))
    }
}

/// One extended data validation: its own range children and attribute move together, and the
/// validation goes only when it had a range of its own and none survived, or its container's range
/// is gone.
fn shift_validation_rule(
    editor: &mut Editor,
    rule: &str,
    layers: &[Vec<(String, String)>],
    what: &str,
    shift: &ExtShift,
    inherited_alive: bool,
) -> Option<String> {
    let local = "dataValidation";
    let (updated, child_outcome) = shift_sqref_children(editor, rule, local, layers, what, shift);
    let (updated, attr_outcome) = shift_sqref_attribute(editor, &updated, local, what, shift);
    let had_own = child_outcome.had || attr_outcome.had;
    let survives = child_outcome.survives || attr_outcome.survives;
    if had_own {
        survives.then_some(updated)
    } else if inherited_alive {
        Some(updated)
    } else {
        None
    }
}

/// One extended rule container: its own fallback range and its entries or rules move; an emptied
/// container goes and a `count` it states follows what remains. A conditional container holds
/// same-name nested containers, whose entries resolve their own nearest container's range.
#[expect(
    clippy::too_many_arguments,
    reason = "one container carries its name, child kind, scopes, range kind and shift"
)]
fn shift_extended_container(
    editor: &mut Editor,
    container: &str,
    container_local: &str,
    child_local: &str,
    scopes: &mut Vec<Vec<(String, String)>>,
    entries: bool,
    what: &str,
    shift: &ExtShift,
    parent_alive: bool,
    depth: usize,
) -> Result<Option<String>, Failure> {
    if depth >= vocabulary().limits.xml_element_depth_max {
        return Err(part_too_deep(shift.part));
    }
    let (updated, attr_outcome) =
        shift_sqref_attribute(editor, container, container_local, what, shift);
    let inherited_alive = if attr_outcome.had {
        attr_outcome.survives
    } else {
        parent_alive
    };
    let spans = xml::child_element_spans_sharing_containers(
        &updated,
        container_local,
        child_local,
        entries,
        scopes,
        "x14",
        shift.root_prefix,
    );
    scopes.push(xml::namespace_layer(xml::open_of_local(
        &updated,
        container_local,
    )));
    let mut had = 0usize;
    let mut kept = 0usize;
    let mut failure: Option<Failure> = None;
    let mapped = xml::replace_children(&updated, container_local, &spans, &mut |child| {
        if failure.is_some() {
            return Some(child.to_string());
        }
        had = had.saturating_add(1);
        let local = xml::first_tag_name(child).map_or("", xml::local_of);
        let next = if entries && local == container_local {
            match shift_extended_container(
                editor,
                child,
                container_local,
                child_local,
                scopes,
                entries,
                what,
                shift,
                inherited_alive,
                depth.saturating_add(1),
            ) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    return Some(child.to_string());
                }
            }
        } else if entries {
            match shift_conditional_entry(
                editor,
                child,
                scopes,
                what,
                shift,
                inherited_alive,
                depth.saturating_add(1),
            ) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    return Some(child.to_string());
                }
            }
        } else {
            shift_validation_rule(editor, child, scopes, what, shift, inherited_alive)
        };
        if next.is_some() {
            kept = kept.saturating_add(1);
        }
        next
    });
    scopes.pop();
    if let Some(error) = failure {
        return Err(error);
    }
    if had > 0 && kept == 0 {
        return Ok(None);
    }
    if had == 0 && (attr_outcome == CarrierOutcome::GONE || (!attr_outcome.had && !inherited_alive))
    {
        return Ok(None);
    }
    if had > 0 {
        Ok(Some(xml::set_count_if_present(
            &mapped,
            container_local,
            kept,
        )))
    } else {
        Ok(Some(mapped))
    }
}

/// `xml` with the extended rules' ranges narrowed. An extended conditional format keeps its range
/// beside its own `<x14:cfRule>` children, an extended data validation holds its own: each carrier
/// moves range by range, a rule goes only when its own range is gone, and a container the delete
/// emptied goes with it.
///
/// # Errors
///
/// The sheet's extension list is malformed, its markup is opened and never closed, or the sheet
/// nests past the element-depth bound.
fn extended_rules(
    editor: &mut Editor,
    sheet: &str,
    kind: &str,
    at: u64,
    delta: i64,
    part: &str,
) -> Result<String, Failure> {
    let root_prefix = xml::root_prefix(sheet);
    let Some((ext_start, ext_end)) = super::rules::ext_lst_span(sheet, part)? else {
        return Ok(sheet.to_string());
    };
    let ext_text = &sheet[ext_start..ext_end];
    let outer = xml::namespace_layers_at(sheet, ext_start).map_err(|_| part_too_deep(part))?;
    let mut ext_outer = outer.clone();
    ext_outer.push(xml::namespace_layer(xml::open_of_local(ext_text, "extLst")));
    let rule_shift = ExtShift {
        kind,
        at,
        delta,
        root_prefix: &root_prefix,
        part,
    };
    let mut failure: Option<Failure> = None;
    let shifted = xml::map_children_in_scope(
        ext_text,
        "extLst",
        "ext",
        &outer,
        "spreadsheetml",
        &root_prefix,
        &mut |ext| {
            if failure.is_some() {
                return Some(ext.to_string());
            }
            let mut ext_layers = ext_outer.clone();
            ext_layers.push(xml::namespace_layer(xml::open_of_local(ext, "ext")));
            let conditional_what = vocabulary()
                .marks
                .get("edit_range_extended_conditional_format");
            let updated = match shift_extended_child_containers(
                editor,
                ext,
                "conditionalFormattings",
                "conditionalFormatting",
                &ext_outer,
                &ext_layers,
                true,
                conditional_what,
                &rule_shift,
            ) {
                Ok(updated) => updated,
                Err(error) => {
                    failure = Some(error);
                    return Some(ext.to_string());
                }
            };
            let validation_what = vocabulary()
                .marks
                .get("edit_range_extended_data_validation");
            let updated = match shift_extended_child_containers(
                editor,
                &updated,
                "dataValidations",
                "dataValidation",
                &ext_outer,
                &ext_layers,
                false,
                validation_what,
                &rule_shift,
            ) {
                Ok(updated) => updated,
                Err(error) => {
                    failure = Some(error);
                    return Some(ext.to_string());
                }
            };
            if updated == ext {
                return Some(ext.to_string());
            }
            let body_start =
                xml::element_edges_local(&updated, "ext").map_or(0, |edges| edges.body_start);
            if updated.get(body_start..).is_some_and(holds_an_element) {
                Some(updated)
            } else {
                None
            }
        },
    );
    if let Some(error) = failure {
        return Err(error);
    }
    if shifted == ext_text {
        return Ok(sheet.to_string());
    }
    let replacement = if xml::body_is_empty(&shifted, "extLst") {
        String::new()
    } else {
        shifted
    };
    Ok(format!(
        "{}{}{}",
        &sheet[..ext_start],
        replacement,
        &sheet[ext_end..]
    ))
}

/// Every `container_local` child of `element` shifted as an extended rule container, stopping at
/// the first refusal so a partially shifted container is not written.
#[expect(
    clippy::too_many_arguments,
    reason = "one wrapper carries the container pair, scope layers and shift it delegates to"
)]
fn shift_extended_child_containers(
    editor: &mut Editor,
    element: &str,
    container_local: &str,
    child_local: &str,
    outer_layers: &[Vec<(String, String)>],
    layers: &[Vec<(String, String)>],
    entries: bool,
    what: &str,
    shift: &ExtShift,
) -> Result<String, Failure> {
    let mut failure: Option<Failure> = None;
    let updated = xml::map_children_in_scope(
        element,
        "ext",
        container_local,
        outer_layers,
        "x14",
        shift.root_prefix,
        &mut |container| {
            if failure.is_some() {
                return Some(container.to_string());
            }
            let mut scopes = layers.to_vec();
            match shift_extended_container(
                editor,
                container,
                container_local,
                child_local,
                &mut scopes,
                entries,
                what,
                shift,
                true,
                0,
            ) {
                Ok(next) => next,
                Err(error) => {
                    failure = Some(error);
                    Some(container.to_string())
                }
            }
        },
    );
    match failure {
        Some(error) => Err(error),
        None => Ok(updated),
    }
}

/// Whether a fragment holds an element of its own: a `<` followed by a letter, never the `</` of a
/// close tag the wrapper's own payload ends with.
fn holds_an_element(fragment: &str) -> bool {
    fragment
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'<' && pair[1].is_ascii_alphabetic())
}

/// A whole element that names a range in its own `ref` — the sheet's own `<dimension>` extent, its
/// `<autoFilter>` range — with the ref narrowed on the deleted axis the way the merges are. A ref
/// the delete covered whole takes the element with it rather than leaving an empty `ref`.
fn ref_element(element: &str, name: &str, kind: &str, at: u64, delta: i64) -> Option<String> {
    let open = xml::open_of_local(element, name);
    let Some(reference) = xml::attribute_value(open, "ref") else {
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
#[expect(
    clippy::too_many_lines,
    reason = "one shift moves every carrier the sheet itself states in document order"
)]
fn shift_sheet(
    editor: &mut Editor,
    sheet: &str,
    kind: &str,
    at: u64,
    delta: i64,
    options: &ShiftOptions,
    part: &str,
) -> Result<String, Failure> {
    let materialized = if options.addressed {
        sheet.to_string()
    } else {
        materialize_addresses(sheet, part)?
    };
    let mut shifted = super::shift_sheet_data(&materialized, kind, at, delta, part);
    let root_prefix = xml::root_prefix(&shifted);
    shifted = replace_elements(&shifted, "dimension", |element, _| {
        ref_element(element, "dimension", kind, at, delta)
    });
    xml::ensure_local_closed(&shifted, "mergeCell", "the sheet part")?;
    shifted = replace_elements(&shifted, "mergeCells", |block, layers| {
        Some(xml::counted_container_in_scope(
            block,
            "mergeCells",
            "mergeCell",
            layers,
            "spreadsheetml",
            &root_prefix,
            |cell| {
                let open = xml::open_of_local(cell, "mergeCell");
                let Some(reference) = xml::attribute_value(open, "ref") else {
                    return Some(cell.to_string());
                };
                let next = delete_range_ref(reference, kind, at, delta, true)?;
                Some(xml::set_xml_attribute(cell, "ref", Some(&next)))
            },
        ))
    });
    // An `<autoFilter ref>` names the range the filter covers, so it narrows or goes with a delete
    // exactly as the merges above do, and its column criteria follow the columns shifted.
    shifted = replace_elements(&shifted, "autoFilter", |element, layers| {
        let old = xml::x_string_attribute(xml::open_of_local(element, "autoFilter"), "ref")
            .and_then(|reference| reference_rect(&reference));
        let updated = ref_element(element, "autoFilter", kind, at, delta)?;
        if kind != COLUMN {
            return Some(updated);
        }
        let new = xml::x_string_attribute(xml::open_of_local(&updated, "autoFilter"), "ref")
            .and_then(|reference| reference_rect(&reference));
        Some(match (old, new) {
            (Some(old), Some(new)) => {
                shift_filter_columns(&updated, &old, &new, at, delta, layers, &root_prefix)
            }
            _ => updated,
        })
    });
    for name in ["sortState", "sortCondition"] {
        shifted = replace_elements(&shifted, name, |element, _| {
            ref_element(element, name, kind, at, delta)
        });
    }
    shifted = shift_positioned(&shifted, kind, at, delta);
    xml::ensure_local_closed(&shifted, "hyperlink", "the sheet part")?;
    shifted = replace_elements(&shifted, "hyperlinks", |block, layers| {
        Some(xml::counted_container_in_scope(
            block,
            "hyperlinks",
            "hyperlink",
            layers,
            "spreadsheetml",
            &root_prefix,
            |link| {
                let open = xml::open_of_local(link, "hyperlink");
                let Some(reference) = xml::attribute_value(open, "ref") else {
                    return Some(link.to_string());
                };
                let next = delete_range_ref(reference, kind, at, delta, false)?;
                Some(xml::set_xml_attribute(link, "ref", Some(&next)))
            },
        ))
    });
    // `conditionalFormatting`, `dataValidation` and `pane`/`selection` all carry a `sqref` of
    // addresses; each token shrinks or drops the way the merges above do.
    let mut sqrefs = shift_sqrefs(editor, &shifted, kind, at, delta, part)?;
    if kind == COLUMN {
        xml::ensure_local_closed(&sqrefs, COL, "the sheet part")?;
        sqrefs = replace_elements(&sqrefs, "cols", |block, layers| {
            Some(xml::counted_container_in_scope(
                block,
                "cols",
                COL,
                layers,
                "spreadsheetml",
                &root_prefix,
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
        sqrefs = replace_elements(&sqrefs, "rowBreaks", |block, layers| {
            Some(shift_breaks(
                block,
                layers,
                &root_prefix,
                at,
                delta,
                break_max,
            ))
        });
    } else {
        sqrefs = replace_elements(&sqrefs, "colBreaks", |block, layers| {
            Some(shift_breaks(
                block,
                layers,
                &root_prefix,
                at,
                delta,
                break_max,
            ))
        });
    }
    // The extended forms of the same two rules live in an `<extLst>` beside them.
    let extended = extended_rules(editor, &sqrefs, kind, at, delta, part)?;
    let (moved, split_pane) = adjust_panes(&extended, kind, at, delta);
    // What owes a content change is the sheet having changed: a shift that moved a surviving
    // address, or a delete that took cells without moving one (the last line of a sheet). An
    // insert past the used range did neither.
    let shifted_part = moved != materialized;
    if !shifted_part && !options.removed {
        return Ok(sheet.to_string());
    }
    if let Some((x, y)) = split_pane {
        editor.note(
            vocabulary()
                .marks
                .format("edit_shift_split_pane", &[("x", &x), ("y", &y)]),
            false,
        );
    }
    editor.mark_cells();
    Ok(if shifted_part {
        moved
    } else {
        sheet.to_string()
    })
}

/// A frozen pane's split count moved by one row or column operation: a line inserted at or above
/// the frozen region grows it, and a deleted line inside it shrinks it.
fn shift_split_count(count: u64, at: u64, delta: i64) -> u64 {
    if delta > 0 {
        if at <= count {
            count.saturating_add(u64::try_from(delta).unwrap_or(0))
        } else {
            count
        }
    } else if at <= count {
        count.saturating_sub(u64::try_from(-delta).unwrap_or(0))
    } else {
        count
    }
}

/// Move each `<filterColumn>` of an `<autoFilter>` to the column it filtered after a column shift;
/// a criterion whose column the shift deletes is dropped.
pub(super) fn shift_filter_columns(
    element: &str,
    old: &Rect,
    new: &Rect,
    at: u64,
    delta: i64,
    outer_layers: &[Vec<(String, String)>],
    root_prefix: &str,
) -> String {
    xml::map_children_in_scope(
        element,
        "autoFilter",
        "filterColumn",
        outer_layers,
        "spreadsheetml",
        root_prefix,
        &mut |column| {
            let id = xml::attribute_value(xml::open_of_local(column, "filterColumn"), "colId")
                .and_then(|value| value.trim().parse::<usize>().ok())?;
            let absolute = old.first_column.saturating_add(id);
            let at = usize::try_from(at).unwrap_or(usize::MAX).saturating_sub(1);
            let moved = match delta.cmp(&0) {
                std::cmp::Ordering::Greater => Some(if absolute >= at {
                    absolute.saturating_add(1)
                } else {
                    absolute
                }),
                std::cmp::Ordering::Less => match absolute.cmp(&at) {
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some(absolute.saturating_sub(1)),
                    std::cmp::Ordering::Less => Some(absolute),
                },
                std::cmp::Ordering::Equal => Some(absolute),
            };
            let moved =
                moved.filter(|column| *column >= new.first_column && *column <= new.last_column)?;
            Some(xml::set_xml_attribute(
                column,
                "colId",
                Some(&moved.saturating_sub(new.first_column).to_string()),
            ))
        },
    )
}

/// A pane's `topLeftCell` and a selection's `activeCell` name a cursor position in the grid rather
/// than a range of content, so a position after the deleted line moves up and an insert pushes a
/// position at or after the point down.
fn shift_positioned(text: &str, kind: &str, at: u64, delta: i64) -> String {
    let root_prefix = xml::root_prefix(text);
    let mut shifted = text.to_string();
    for name in ["pane", SELECTION] {
        shifted = xml::scoped_replace_elements(
            &shifted,
            "spreadsheetml",
            &root_prefix,
            |local, _| local == name,
            |element, _| {
                let open = xml::open_of_local(element, name);
                let with_top = replace_attribute_value(open, "topLeftCell", |value| {
                    shift_ref(value, kind, at, delta)
                });
                let mapped = replace_attribute_value(&with_top, "activeCell", |value| {
                    shift_ref(value, kind, at, delta)
                });
                Some(if mapped == open {
                    element.to_string()
                } else {
                    format!("{mapped}{}", &element[open.len()..])
                })
            },
        );
    }
    shifted
}

/// Move a frozen pane's split counts with the lines they freeze, leaving a split pane's twip
/// offsets untouched; the latter's offsets are returned so the caller can say so.
fn adjust_panes(text: &str, kind: &str, at: u64, delta: i64) -> (String, Option<(String, String)>) {
    let mut split = None;
    let root_prefix = xml::root_prefix(text);
    let adjusted = xml::scoped_replace_elements(
        text,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "pane",
        |element, _| {
            let tag = xml::open_of_local(element, "pane");
            let state = xml::attribute_value(tag, "state").unwrap_or_default();
            if state == "frozen" || state == "frozenSplit" {
                let mut next = tag.to_string();
                if kind == COLUMN
                    && let Some(raw) = xml::attribute_value(tag, "xSplit")
                    && let Ok(count) = raw.trim().parse::<u64>()
                {
                    let moved = shift_split_count(count, at, delta);
                    next = xml::set_xml_attribute(&next, "xSplit", Some(&moved.to_string()));
                }
                if kind == ROW
                    && let Some(raw) = xml::attribute_value(tag, "ySplit")
                    && let Ok(count) = raw.trim().parse::<u64>()
                {
                    let moved = shift_split_count(count, at, delta);
                    next = xml::set_xml_attribute(&next, "ySplit", Some(&moved.to_string()));
                }
                let x = xml::attribute_value(&next, "xSplit")
                    .and_then(|value| value.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                let y = xml::attribute_value(&next, "ySplit")
                    .and_then(|value| value.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                if x == 0 && y == 0 {
                    return None;
                }
                return Some(if next == tag {
                    element.to_string()
                } else {
                    format!("{next}{}", &element[tag.len()..])
                });
            }
            if xml::attribute_value(tag, "xSplit").is_some()
                || xml::attribute_value(tag, "ySplit").is_some()
            {
                split = Some((
                    xml::attribute_value(tag, "xSplit")
                        .unwrap_or("0")
                        .to_string(),
                    xml::attribute_value(tag, "ySplit")
                        .unwrap_or("0")
                        .to_string(),
                ));
            }
            Some(element.to_string())
        },
    );
    (adjusted, split)
}

/// `text` with every spreadsheetml element `name` passed through `change`, an element it drops
/// removed.
fn replace_elements(
    text: &str,
    name: &str,
    mut change: impl FnMut(&str, &[Vec<(String, String)>]) -> Option<String>,
) -> String {
    let root_prefix = xml::root_prefix(text);
    xml::scoped_replace_elements(
        text,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == name,
        |element, layers| change(element, layers),
    )
}

/// `tag` with the value of its first `name` attribute passed through `change`.
fn replace_attribute_value(tag: &str, name: &str, change: impl Fn(&str) -> String) -> String {
    let Some(value) = xml::attribute_value(tag, name) else {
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
    sheet_edit(editor, &part, &name, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (row_max, _) = used_range(xml_text, &part)?;
        if row_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_rows_insert",
                &[("sheet", &super::quoted_name(&name))],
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
                    ("sheet", &super::quoted_name(&name)),
                    ("max", &sheet_row_max().to_string()),
                ],
            )));
        }
        refs::check_shift_cut(xml_text, ROW, row, 1, &part)?;
        let options = ShiftOptions {
            removed: false,
            addressed: false,
        };
        let shifted = shift_sheet(editor, xml_text, ROW, row, 1, &options, &part)?;
        let row_name = xml::qualified_local(&xml::root_prefix(&shifted), ROW);
        insert_rows(
            &shifted,
            &[(row, format!("<{row_name} r=\"{row}\"/>"))],
            &part,
        )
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
    sheet_edit(editor, &part, &name, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (row_max, _) = used_range(xml_text, &part)?;
        if row_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_rows",
                &[("sheet", &super::quoted_name(&name))],
            )));
        }
        if row > row_max {
            return Err(Failure::usage(marks.format(
                "edit_row_past_range",
                &[(ROW, &row.to_string()), ("max", &row_max.to_string())],
            )));
        }
        refs::check_shift_cut(xml_text, ROW, row, -1, &part)?;
        // The addresses a writer left implicit are materialized BEFORE the line goes, so a line
        // taken out from above an addressless row does not renumber it.
        let materialized = materialize_addresses(xml_text, &part)?;
        let target = sheet_rows(&materialized, &part)?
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
            .is_some_and(|target| row_cells(target, &part).is_ok_and(|cells| !cells.is_empty()));
        let options = ShiftOptions {
            removed: took_cells,
            addressed: true,
        };
        shift_sheet(editor, &without, ROW, row, -1, &options, &part)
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
    sheet_edit(editor, &part, &name, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (_, column_max) = used_range(xml_text, &part)?;
        if column_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_columns_insert",
                &[("sheet", &super::quoted_name(&name))],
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
                    ("sheet", &super::quoted_name(&name)),
                    ("last", &super::last_column_name()),
                ],
            )));
        }
        refs::check_shift_cut(xml_text, COLUMN, column, 1, &part)?;
        let options = ShiftOptions {
            removed: false,
            addressed: false,
        };
        shift_sheet(editor, xml_text, COLUMN, column, 1, &options, &part)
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
    sheet_edit(editor, &part, &name, |xml_text, editor| {
        let marks = &vocabulary().marks;
        let (_, column_max) = used_range(xml_text, &part)?;
        if column_max == 0 {
            return Err(Failure::usage(marks.format(
                "edit_sheet_no_columns",
                &[("sheet", &super::quoted_name(&name))],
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
        refs::check_shift_cut(xml_text, COLUMN, column, -1, &part)?;
        // The addresses a writer left implicit are materialized before the column is removed, so
        // the cell that sits in the deleted column by position is found rather than left behind.
        let materialized = materialize_addresses(xml_text, &part)?;
        let stripped = remove_column(&materialized, column, &part)?;
        let options = ShiftOptions {
            removed: stripped != materialized,
            addressed: true,
        };
        shift_sheet(editor, &stripped, COLUMN, column, -1, &options, &part)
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
        assert_eq!(xml::attribute_value(middle, "sqref"), Some("A2"));
        let tag = r#"<cfRule note="a > b" sqref="A2"/>"#;
        let Some((tag_end, _, self_closing, middle)) = open_tag_at(tag, 0) else {
            panic!("the tag starts with an open tag");
        };
        assert!(self_closing);
        assert_eq!(tag_end, tag.len());
        assert_eq!(xml::attribute_value(middle, "sqref"), Some("A2"));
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
    fn a_nested_singular_extended_rule_shifts_its_inner_range() {
        let main = vocabulary().namespaces.uri("spreadsheetml", 0);
        let x14 = vocabulary().namespaces.uri("x14", 0);
        let xm = vocabulary().namespaces.uri("xm", 0);
        let sheet = format!(
            r#"<worksheet xmlns="{main}" xmlns:x14="{x14}" xmlns:xm="{xm}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row><row r="3"><c r="A3"><v>3</v></c></row></sheetData><extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="expression" priority="1"><xm:sqref>A2</xm:sqref></x14:cfRule><x14:conditionalFormatting><x14:cfRule type="expression" priority="2"><xm:sqref>B3</xm:sqref></x14:cfRule></x14:conditionalFormatting></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"#
        );
        let book =
            crate::testing::edited_package(&crate::test_support::build::xlsx_basic(), |parts| {
                for (name, bytes) in parts.iter_mut() {
                    if name == "xl/worksheets/sheet1.xml" {
                        *bytes = sheet.clone().into_bytes();
                    }
                }
            });
        let (mut editor, _directory) = crate::testing::opened_workbook_bytes(book);
        delete_row(
            &mut editor,
            &serde_json::json!({ "sheet": "First", "row": 2 }),
        )
        .expect("a row delete");
        let after = editor.peek("xl/worksheets/sheet1.xml").expect("the sheet");
        assert!(after.contains("<xm:sqref>B2</xm:sqref>"), "{after}");
        assert!(!after.contains("<xm:sqref>B3</xm:sqref>"), "{after}");
    }

    #[test]
    fn only_elements_in_the_main_namespace_are_rewritten() {
        let sheet = r#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:sortState ref="A2:B3"/><sortState ref="A2:B3"/><wrap xmlns="urn:other"><sortState ref="A2:B3"/></wrap><wrap xmlns=""><sortState ref="A2:B3"/></wrap></s:worksheet>"#;
        let moved = replace_elements(sheet, "sortState", |element, _| {
            ref_element(element, "sortState", ROW, 2, 1)
        });
        assert_eq!(
            moved,
            r#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:sortState ref="A3:B4"/><sortState ref="A2:B3"/><wrap xmlns="urn:other"><sortState ref="A2:B3"/></wrap><wrap xmlns=""><sortState ref="A2:B3"/></wrap></s:worksheet>"#
        );
    }

    #[test]
    fn a_worksheet_sort_state_moves_with_its_rows() {
        let part = r#"<sortState ref="A2:B5"><sortCondition ref="A2:A5"/></sortState>"#;
        let moved = replace_elements(part, "sortState", |element, _| {
            ref_element(element, "sortState", ROW, 2, 1)
        });
        let moved = replace_elements(&moved, "sortCondition", |element, _| {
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

    #[test]
    fn page_breaks_resolve_under_their_enclosing_default_namespace() {
        let layers = vec![vec![(
            String::new(),
            "http://schemas.openxmlformats.org/spreadsheetml/2006/main".to_string(),
        )]];
        let shifted = shift_breaks(
            r#"<rowBreaks><brk id="2"/></rowBreaks>"#,
            &layers,
            "x",
            1,
            -1,
            100,
        );
        assert!(shifted.contains(r#"<brk id="1"/>"#), "{shifted}");
    }
}
