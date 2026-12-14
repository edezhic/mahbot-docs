//! Finding things: the position functions, the lookups, and the reference builders.
//!
//! A lookup reads its table as an array and answers with a value or a position, never with a
//! reference into the workbook, so a caller can use the answer as any other value. `INDEX` and
//! `MATCH` count from one as Excel counts; `VLOOKUP` and `HLOOKUP` are approximate unless the call
//! says otherwise, which is Excel's default and the one a reader is most often surprised by.
//!
//! `ROW`, `COLUMN`, `ISREF`, `OFFSET` and `INDIRECT` read their argument as a reference, so they
//! ask the evaluator for the range rather than for a value: `ROW(A5)` is five because the
//! reference says so, and `OFFSET` answers the cells an offset names rather than the value of one.
//! `INDIRECT` reads both spellings a workbook writes, the A1 address and the R1C1 one whose
//! relative parts count from the formula's own cell.

use super::{as_array, both, cells, given, into_array, number, number_or, string, value};
use crate::formula::Array;
use crate::formula::Error;
use crate::formula::Uncomputed;
use crate::formula::Value;
use crate::formula::criteria::{Pattern, charge_walk};
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::formula::eval::Outcome;
use crate::formula::eval::Range;
use crate::formula::eval::compare_values;
use crate::formula::eval::element;
use crate::formula::eval::numeric_value;
use crate::formula::eval::shape;
use crate::formula::refs;
use crate::number;
use std::cmp::Ordering;

/// `ROW([reference])`
///
/// A reference answers one number per row it covers — `ROW(A1:A3)` is `{1;2;3}` — which is what
/// `SUM(ROW(A1:A3))` sums; a one-row reference answers the row itself.
pub(super) fn row(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Number(f64::from(ev.position().1));
    }
    let Some(range) = args[0].range(ev) else {
        return Value::Error(Error::Value);
    };
    indexes(range.first_row, range.rows(), true, ev)
}

/// `COLUMN([reference])`
///
/// A reference answers one number per column it covers, as [`row`] does per row.
pub(super) fn column(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Number(f64::from(ev.position().0));
    }
    let Some(range) = args[0].range(ev) else {
        return Value::Error(Error::Value);
    };
    indexes(range.first_column, range.cols(), false, ev)
}

/// The numbers `first`, `first+1`, … for `count` of them, down a column or across a row, or the
/// number itself when there is one.
fn indexes(first: u32, count: u32, down: bool, ev: &mut Evaluator<'_>) -> Value {
    if count <= 1 {
        return Value::Number(f64::from(first));
    }
    let (rows, cols) = if down { (count, 1) } else { (1, count) };
    super::build(ev, (rows, cols), |_, row, column| {
        let at = if down { row } else { column };
        Value::Number(f64::from(first.saturating_add(at.saturating_sub(1))))
    })
}

/// `ROWS(array)`
pub(super) fn rows(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if let Some(range) = args.first().and_then(|argument| argument.range(ev)) {
        return Value::Number(f64::from(
            range
                .last_row
                .saturating_sub(range.first_row)
                .saturating_add(1),
        ));
    }
    match cells(args, 0, ev) {
        Value::Array(array) => Value::Number(f64::from(array.rows)),
        _ => Value::Number(1.0),
    }
}

/// `COLUMNS(array)`
pub(super) fn columns(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    // The rectangle the reference covers, not the value it holds: `COLUMNS(A1)` is one whatever A1
    // holds, an error included.
    if let Some(range) = args.first().and_then(|argument| argument.range(ev)) {
        return Value::Number(f64::from(
            range
                .last_column
                .saturating_sub(range.first_column)
                .saturating_add(1),
        ));
    }
    match cells(args, 0, ev) {
        Value::Array(array) => Value::Number(f64::from(array.cols)),
        _ => Value::Number(1.0),
    }
}

/// `INDEX(array, row, [column])`
///
/// With no column, a one-row array reads the single index as the column number, a one-column array
/// reads it as the row number, and any other shape reads it as the row — the whole row is the
/// answer then. An index the caller writes as an array answers one block per index, stacked: the
/// rows it names down a column, the columns it names across a row, and the cells it names in the
/// index's own shape.
pub(super) fn index(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let rows = cells(args, 1, ev);
    let columns = given(args, 2).then(|| cells(args, 2, ev));
    if matches!(rows, Value::Array(_)) || matches!(columns, Some(Value::Array(_))) {
        return indexed_blocks(&array, &rows, columns.as_ref(), ev);
    }
    let row = match numeric_value(&rows) {
        Ok(row) => super::whole(row),
        Err(error) => return Value::Error(error),
    };
    let column = match columns.as_ref().map(numeric_value) {
        None => None,
        Some(Ok(column)) => Some(super::whole(column)),
        Some(Err(error)) => return Value::Error(error),
    };
    // With no column, a one-row array reads the index as the column and a one-column array reads
    // it as the row.
    match column {
        Some(column) => pick(&array, row, column),
        None if array.rows == 1 => pick(&array, 1, row),
        None if array.cols == 1 => pick(&array, row, 1),
        None => pick(&array, row, 0),
    }
    .into_value()
}

/// One index per element of the shape the two index arguments broadcast to: the block each names,
/// stacked. The indexes are read before a block is built, so an index that is not a number is the
/// call's error rather than one cell of its answer; the stack then reads each element's indexes
/// again where it builds its block, as the lookups beside it do, so no list of them is held.
fn indexed_blocks(
    array: &Array,
    rows: &Value,
    columns: Option<&Value>,
    ev: &mut Evaluator<'_>,
) -> Value {
    let row_indexes = as_array(rows);
    let column_indexes = columns.map(as_array);
    let shape = match &column_indexes {
        Some(columns) => match shape(
            (row_indexes.rows, row_indexes.cols),
            (columns.rows, columns.cols),
        ) {
            Some(shape) => shape,
            None => return Value::Error(Error::Value),
        },
        None => (row_indexes.rows, row_indexes.cols),
    };
    // The shape is held to the array bound and the index walk charged before a block is built: the
    // indexes are the call's work, and a shape past the bound is answered rather than walked.
    if let Err(uncomputed) = ev.check_array(shape.0, shape.1) {
        ev.trap(uncomputed);
        return Value::Error(Error::Value);
    }
    for row in 1..=shape.0 {
        for column in 1..=shape.1 {
            if let Err(error) =
                indexes_at(&row_indexes, column_indexes.as_ref(), row, column, shape)
            {
                return Value::Error(error);
            }
        }
    }
    stacked_from(shape, ev, |row, column, _| {
        let Ok((row_index, column_index)) =
            indexes_at(&row_indexes, column_indexes.as_ref(), row, column, shape)
        else {
            return Array::single(Value::Error(Error::Value));
        };
        match &column_indexes {
            Some(_) => pick(array, row_index, column_index),
            // A one-row array reads the index as the column, as it does with a scalar.
            None if array.rows == 1 => pick(array, 1, row_index),
            None => pick(array, row_index, 0),
        }
    })
}

/// The row and column one element of the index shape names.
fn indexes_at(
    row_indexes: &Array,
    column_indexes: Option<&Array>,
    row: u32,
    column: u32,
    shape: (u32, u32),
) -> Result<(i64, i64), Error> {
    let row_index =
        numeric_value(element(row_indexes, row, column, shape.0, shape.1)).map(super::whole)?;
    let column_index = match column_indexes {
        Some(columns) => {
            numeric_value(element(columns, row, column, shape.0, shape.1)).map(super::whole)?
        }
        None => 0,
    };
    Ok((row_index, column_index))
}

/// Where the element at `row` and `column` of a `shape` stands in row-major order.
fn ordinal(shape: (u32, u32), row: u32, column: u32) -> usize {
    usize::try_from(
        row.saturating_sub(1)
            .saturating_mul(shape.1)
            .saturating_add(column.saturating_sub(1)),
    )
    .unwrap_or(0)
}

/// The cell, row or column `row` and `column` name, a zero naming the whole row or column and both
/// zeros the whole array.
///
/// The block is a copy of cells the array already holds and is bounded by them, so it is charged
/// where [`stacked_from`] takes it as a block rather than built through the one home.
fn pick(array: &Array, row: i64, column: i64) -> Array {
    if row < 0 || column < 0 || row > i64::from(array.rows) || column > i64::from(array.cols) {
        return Array::single(Value::Error(Error::Ref));
    }
    if row == 0 && column == 0 {
        return array.clone();
    }
    if row == 0 {
        let Some(column) = u32::try_from(column).ok() else {
            return Array::single(Value::Error(Error::Ref));
        };
        let mut cells = Vec::with_capacity(usize::try_from(array.rows).unwrap_or(0));
        for row in 1..=array.rows {
            cells.push(array.get(row, column).clone());
        }
        return Array {
            rows: array.rows,
            cols: 1,
            cells,
        };
    }
    if column == 0 {
        let Some(row) = u32::try_from(row).ok() else {
            return Array::single(Value::Error(Error::Ref));
        };
        let mut cells = Vec::with_capacity(usize::try_from(array.cols).unwrap_or(0));
        for column in 1..=array.cols {
            cells.push(array.get(row, column).clone());
        }
        return Array {
            rows: 1,
            cols: array.cols,
            cells,
        };
    }
    let (Ok(row), Ok(column)) = (u32::try_from(row), u32::try_from(column)) else {
        return Array::single(Value::Error(Error::Ref));
    };
    Array::single(array.get(row, column).clone())
}

/// `MATCH(lookup, array, [match_type])`
pub(super) fn match_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &[0], ev, matched)
}

/// One value's position.
fn matched(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let target = value(args, 0, ev);
    if let Some(error) = target.error() {
        return Value::Error(error);
    }
    let array = as_array(&cells(args, 1, ev));
    if let Some(error) = array.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let mode = match number_or(args, 2, 1.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    let pattern = pattern_of(&target, mode == 0);
    if !charge_walk(ev, pattern.as_ref(), &array.cells) {
        return Value::Error(Error::Value);
    }
    match find_position(&target, &array.cells, mode, pattern.as_ref()) {
        Some(position) => Value::Number(f64::from(
            u32::try_from(position)
                .unwrap_or(u32::MAX)
                .saturating_add(1),
        )),
        None => Value::Error(Error::Na),
    }
}

/// The zero-based position a `MATCH` finds, by Excel's three match modes.
fn find_position(
    target: &Value,
    cells: &[Value],
    mode: i64,
    pattern: Option<&Pattern>,
) -> Option<usize> {
    if mode == 0 {
        return cells.iter().position(|cell| matches(target, cell, pattern));
    }
    let mut best = None;
    for (index, cell) in cells.iter().enumerate() {
        let ordering = compare_values(target, cell);
        // A cell that equals the value by the equality rule is a match in an approximate search too,
        // so a text value the cell states as a number finds it. The comparison the ordering already
        // made is the one that decides, so each candidate is compared once.
        if ordering == Some(Ordering::Equal) || number_text(target, cell) {
            return Some(index);
        }
        let Some(ordering) = ordering else {
            continue;
        };
        let fits = if mode > 0 {
            ordering != Ordering::Less
        } else {
            ordering != Ordering::Greater
        };
        if fits {
            best = Some(index);
        } else {
            break;
        }
    }
    best
}

/// Whether two values are equal by Excel's comparison.
fn equal(left: &Value, right: &Value) -> bool {
    compare_values(left, right) == Some(Ordering::Equal)
}

/// Whether `cell` answers a lookup for `target`: a text target that states a pattern matches as
/// one when the call allows it, and everything else compares as Excel compares it.
fn matches(target: &Value, cell: &Value, pattern: Option<&Pattern>) -> bool {
    if let (Some(pattern), Value::Text(text)) = (pattern, cell) {
        return pattern.matches(text);
    }
    equal(target, cell) || number_text(target, cell)
}

/// The pattern a lookup value states, when it states one and the call matches exact values as
/// patterns.
fn pattern_of(target: &Value, exact: bool) -> Option<Pattern> {
    match target {
        Value::Text(text) if exact => Pattern::new(text),
        _ => None,
    }
}

/// Whether a lookup value of one type names a cell of the other: Excel reads `MATCH("2",{1,2,3})`
/// as 2, and `HLOOKUP("2",…)` as the column holding 2.
fn number_text(target: &Value, cell: &Value) -> bool {
    match (target, cell) {
        (Value::Text(text), Value::Number(number)) | (Value::Number(number), Value::Text(text)) => {
            super::parse_number(text).is_some_and(|value| number::same(value, *number))
        }
        _ => false,
    }
}

/// `VLOOKUP(lookup, table, column, [approximate])`
///
/// An array of lookup values or of column numbers answers one block per lookup value: the columns
/// it names in the row it finds, stacked.
pub(super) fn vlookup(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let targets = as_array(&cells(args, 0, ev));
    let table = as_array(&cells(args, 1, ev));
    if let Some(error) = table.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let approximate = match approximate(args, 3, ev) {
        Ok(approximate) => approximate,
        Err(error) => return error,
    };
    let columns = match picked(args, 2, table.cols, ev) {
        Ok(columns) => columns,
        Err(error) => return error,
    };
    stacked_from((targets.rows, targets.cols), ev, |row, column, ev| {
        let target = element(&targets, row, column, targets.rows, targets.cols);
        if let Some(error) = target.error() {
            return Array::single(Value::Error(error));
        }
        // The search walks the table's first column once per lookup value, so it is charged per
        // value: a million values over a million rows is uncomputed rather than run to the end.
        let pattern = pattern_of(target, !approximate);
        if !charge_walk(
            ev,
            pattern.as_ref(),
            (1..=table.rows).map(|row| table.get(row, 1)),
        ) {
            return Array::single(Value::Error(Error::Value));
        }
        match found_row(target, &table, approximate, pattern.as_ref()) {
            Some(row) => Array {
                rows: 1,
                cols: u32::try_from(columns.len()).unwrap_or(1),
                cells: columns
                    .iter()
                    .map(|&column| table.get(row, column).clone())
                    .collect(),
            },
            None => Array::single(Value::Error(Error::Na)),
        }
    })
}

/// `HLOOKUP(lookup, table, row, [approximate])`
///
/// As [`vlookup`] across the table rather than down it: the rows the row numbers name in the
/// column the lookup value finds, stacked.
pub(super) fn hlookup(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let targets = as_array(&cells(args, 0, ev));
    let table = as_array(&cells(args, 1, ev));
    if let Some(error) = table.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let approximate = match approximate(args, 3, ev) {
        Ok(approximate) => approximate,
        Err(error) => return error,
    };
    let rows = match picked(args, 2, table.rows, ev) {
        Ok(rows) => rows,
        Err(error) => return error,
    };
    stacked_from((targets.rows, targets.cols), ev, |row, column, ev| {
        let target = element(&targets, row, column, targets.rows, targets.cols);
        if let Some(error) = target.error() {
            return Array::single(Value::Error(error));
        }
        // As [`vlookup`], down the table's first row rather than across its first column.
        let pattern = pattern_of(target, !approximate);
        if !charge_walk(
            ev,
            pattern.as_ref(),
            (1..=table.cols).map(|column| table.get(1, column)),
        ) {
            return Array::single(Value::Error(Error::Value));
        }
        match found_column(target, &table, approximate, pattern.as_ref()) {
            Some(column) => Array {
                rows: u32::try_from(rows.len()).unwrap_or(1),
                cols: 1,
                cells: rows
                    .iter()
                    .map(|&row| table.get(row, column).clone())
                    .collect(),
            },
            None => Array::single(Value::Error(Error::Na)),
        }
    })
}

/// Whether the call asks for an approximate match, Excel's default.
fn approximate(args: &[Operand], at: usize, ev: &mut Evaluator<'_>) -> Result<bool, Value> {
    if given(args, at) {
        super::logical(args, at, ev)
    } else {
        Ok(true)
    }
}

/// The row or column numbers the call names, each held to the table's extent: a number outside it
/// is `#REF!` before any row is searched.
fn picked(
    args: &[Operand],
    at: usize,
    extent: u32,
    ev: &mut Evaluator<'_>,
) -> Result<Vec<u32>, Value> {
    let indexes = as_array(&cells(args, at, ev));
    let mut picked = Vec::with_capacity(indexes.cells.len());
    for index in &indexes.cells {
        let index = match numeric_value(index) {
            Ok(index) => super::whole(index),
            Err(error) => return Err(Value::Error(error)),
        };
        if index < 1 || index > i64::from(extent) {
            return Err(Value::Error(Error::Ref));
        }
        picked.push(u32::try_from(index).unwrap_or(1));
    }
    Ok(picked)
}

/// The row a lookup value finds in the table's first column.
fn found_row(
    target: &Value,
    table: &Array,
    approximate: bool,
    pattern: Option<&Pattern>,
) -> Option<u32> {
    let mut found = None;
    for row in 1..=table.rows {
        let candidate = table.get(row, 1);
        if approximate {
            match compare_values(target, candidate) {
                Some(Ordering::Greater | Ordering::Equal) => found = Some(row),
                Some(Ordering::Less) => break,
                None => {}
            }
        } else if matches(target, candidate, pattern) {
            found = Some(row);
            break;
        }
    }
    found
}

/// The column a lookup value finds in the table's first row.
fn found_column(
    target: &Value,
    table: &Array,
    approximate: bool,
    pattern: Option<&Pattern>,
) -> Option<u32> {
    let mut found = None;
    for column in 1..=table.cols {
        let candidate = table.get(1, column);
        if approximate {
            match compare_values(target, candidate) {
                Some(Ordering::Greater | Ordering::Equal) => found = Some(column),
                Some(Ordering::Less) => break,
                None => {}
            }
        } else if matches(target, candidate, pattern) {
            found = Some(column);
            break;
        }
    }
    found
}

/// `LOOKUP(lookup, vector, [result])`
pub(super) fn lookup(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let target = value(args, 0, ev);
    if let Some(error) = target.error() {
        return Value::Error(error);
    }
    let vector = as_array(&cells(args, 1, ev));
    if let Some(error) = vector.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let result = if given(args, 2) {
        as_array(&cells(args, 2, ev))
    } else {
        vector.clone()
    };
    // The search walks the vector once, so it is charged before the walk starts.
    if !charge_walk(ev, None, &vector.cells) {
        return Value::Error(Error::Value);
    }
    match find_position(&target, &vector.cells, 1, None) {
        Some(position) => {
            let offset = u32::try_from(position).unwrap_or(0).saturating_add(1);
            // A vector is read across when it is one row and down when it is one column, and the
            // result is read the same way, so `LOOKUP(2,{1,2,3},{10,20,30})` is 20.
            let (row, column) = if vector.rows == 1 {
                (1, offset)
            } else {
                (offset, 1)
            };
            result.get(row, column).clone()
        }
        None => Value::Error(Error::Na),
    }
}

/// `XLOOKUP(lookup, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])`
///
/// An array of lookup values answers one block per value, stacked: the row of the return array
/// when the lookup array is a column, and its column when the lookup array is a row.
pub(super) fn xlookup(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let targets = as_array(&cells(args, 0, ev));
    // The lookup array and the return array are read once, however many values the call names, and
    // the fallback only when a value is not found.
    let lookup = as_array(&cells(args, 1, ev));
    if let Some(error) = lookup.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let result = as_array(&cells(args, 2, ev));
    let mode = match number_or(args, 4, 0.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    let search = match number_or(args, 5, 1.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    let mut absent: Option<Array> = None;
    stacked_from((targets.rows, targets.cols), ev, |row, column, ev| {
        let target = element(&targets, row, column, targets.rows, targets.cols);
        if let Some(error) = target.error() {
            return Array::single(Value::Error(error));
        }
        // The search walks the lookup array once per value, so it is charged per value, and a
        // pattern match reads the value as a pattern, which costs the pattern's parts per text.
        let pattern = pattern_of(target, mode == 2);
        if !charge_walk(ev, pattern.as_ref(), &lookup.cells) {
            return Array::single(Value::Error(Error::Value));
        }
        if let Some(found) = xlooked_up(target, &lookup, &result, mode, search, pattern.as_ref()) {
            return found;
        }
        // What the call states for a value it does not find is read when one is not found and not
        // before: a fallback that reads the clock, draws a random number or cannot be computed at
        // all leaves a call that finds every value exactly as it found it. It is read once, however
        // many values are missing.
        if let Some(stated) = &absent {
            stated.clone()
        } else {
            // A fallback that is a range spills as the answer does, exactly as `IFERROR`'s other
            // branch does.
            let stated = if given(args, 3) {
                as_array(&cells(args, 3, ev))
            } else {
                Array::single(Value::Error(Error::Na))
            };
            absent = Some(stated.clone());
            stated
        }
    })
}

/// One value's result: the block of the return array it names, or nothing when the lookup misses.
fn xlooked_up(
    target: &Value,
    lookup: &Array,
    result: &Array,
    mode: i64,
    search: i64,
    pattern: Option<&Pattern>,
) -> Option<Array> {
    let position = xfind(target, lookup, mode, search, pattern)?;
    let offset = u32::try_from(position).unwrap_or(0).saturating_add(1);
    // The return array answers a whole row when the lookup array is a column, and a whole column
    // when it is a row: `XLOOKUP(2,A1:A3,B1:C3)` is both columns of one row.
    Some(if lookup.rows == 1 {
        Array {
            rows: result.rows,
            cols: 1,
            cells: (1..=result.rows)
                .map(|row| result.get(row, offset).clone())
                .collect(),
        }
    } else {
        Array {
            rows: 1,
            cols: result.cols,
            cells: (1..=result.cols)
                .map(|column| result.get(offset, column).clone())
                .collect(),
        }
    })
}

/// `XMATCH(lookup, array, [match_mode], [search_mode])`
pub(super) fn xmatch(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &[0], ev, xmatched)
}

/// One value's position.
fn xmatched(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let target = value(args, 0, ev);
    if let Some(error) = target.error() {
        return Value::Error(error);
    }
    let array = as_array(&cells(args, 1, ev));
    if let Some(error) = array.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let mode = match number_or(args, 2, 0.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    let search = match number_or(args, 3, 1.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    let pattern = pattern_of(&target, mode == 2);
    if !charge_walk(ev, pattern.as_ref(), &array.cells) {
        return Value::Error(Error::Value);
    }
    match xfind(&target, &array, mode, search, pattern.as_ref()) {
        Some(position) => Value::Number(f64::from(
            u32::try_from(position)
                .unwrap_or(u32::MAX)
                .saturating_add(1),
        )),
        None => Value::Error(Error::Na),
    }
}

/// The zero-based position an `XLOOKUP` or `XMATCH` finds, by its match and search modes.
///
/// Mode 1 is an exact match or the next larger value and -1 an exact match or the next smaller;
/// mode 2 matches the value as a pattern and 0 asks for the value itself.
fn xfind(
    target: &Value,
    array: &Array,
    mode: i64,
    search: i64,
    pattern: Option<&Pattern>,
) -> Option<usize> {
    let cells = &array.cells;
    match mode {
        1 => nearest(target, cells, search, true),
        -1 => nearest(target, cells, search, false),
        2 => walked(cells, search).find(|&index| matches(target, &cells[index], pattern)),
        _ => walked(cells, search).find(|&index| equal(target, &cells[index])),
    }
}

/// The cells' positions in the order the search mode walks them.
fn walked(cells: &[Value], search: i64) -> impl Iterator<Item = usize> + '_ {
    let backwards = search < 0;
    (0..cells.len()).map(move |step| {
        if backwards {
            cells.len().saturating_sub(step).saturating_sub(1)
        } else {
            step
        }
    })
}

/// The nearest cell on the side `larger` names — the next larger value for a mode of 1 and the next
/// smaller for -1 — with an exact match answering at once. The nearest is the answer whichever way
/// the search walks, which is what Excel's approximate match finds in sorted data.
fn nearest(target: &Value, cells: &[Value], search: i64, larger: bool) -> Option<usize> {
    let side = if larger {
        Ordering::Less
    } else {
        Ordering::Greater
    };
    let mut best: Option<usize> = None;
    for index in walked(cells, search) {
        let Some(ordering) = compare_values(target, &cells[index]) else {
            continue;
        };
        if ordering == Ordering::Equal {
            return Some(index);
        }
        if ordering != side {
            continue;
        }
        let nearer = best.is_none_or(|current| {
            let closer = if larger {
                Ordering::Less
            } else {
                Ordering::Greater
            };
            compare_values(&cells[index], &cells[current]) == Some(closer)
        });
        if nearer {
            best = Some(index);
        }
    }
    best
}

/// `CHOOSE(index, value, ...)`
///
/// A single index answers the one value it names. An array of indexes answers one block per index,
/// stacked: `CHOOSE({1,2},A1:A3,B1:B3)` and `CHOOSE({1;2},…)` are both the three rows of `A` beside
/// the three rows of `B`, and `CHOOSE({1,2},"a","b")` is the row `a` `b`. Which way the blocks stack
/// is what they are: rows across when each block is one row, columns down when each is one column.
pub(super) fn choose(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let index = cells(args, 0, ev);
    if let Value::Array(indexes) = index {
        return chosen_blocks(&indexes, args, ev);
    }
    let index = match numeric_value(&index) {
        Ok(index) => super::whole(index),
        Err(error) => return Value::Error(error),
    };
    if index < 1 || index >= i64::try_from(args.len()).unwrap_or(1) {
        return Value::Error(Error::Value);
    }
    args[usize::try_from(index).unwrap_or(1)].array(ev)
}

/// The blocks an array of indexes chooses, stacked.
///
/// Every index is read before a block is built, so an index that is not a number is the call's
/// error rather than one cell of its answer; the blocks themselves are built once each, however
/// many indexes name them.
fn chosen_blocks(indexes: &Array, args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let shape = (indexes.rows, indexes.cols);
    for index in &indexes.cells {
        if let Err(error) = chosen_at(index, args.len()) {
            return Value::Error(error);
        }
    }
    let mut blocks: Vec<Option<Array>> = vec![None; args.len()];
    stacked_from(shape, ev, |row, column, ev| {
        let index = element(indexes, row, column, shape.0, shape.1);
        let at = match chosen_at(index, args.len()) {
            Ok(at) => at,
            Err(error) => return Array::single(Value::Error(error)),
        };
        if blocks[at].is_none() {
            blocks[at] = Some(into_array(args[at].array(ev)));
        }
        blocks[at]
            .clone()
            .unwrap_or_else(|| Array::single(Value::Error(Error::Value)))
    })
}

/// The argument the index `value` names, or the error the call answers instead.
fn chosen_at(value: &Value, args: usize) -> Result<usize, Error> {
    let index = numeric_value(value).map(super::whole)?;
    let at = usize::try_from(index).map_err(|_| Error::Value)?;
    if index < 1 || at >= args {
        return Err(Error::Value);
    }
    Ok(at)
}

/// The blocks one per element of `shape`, built by `block` and stacked: the stack grows as the
/// blocks do, is held to the array bound as it grows and charges each block it takes, so a call
/// naming a million blocks of a wide table is uncomputed and named rather than built.
fn stacked_from(
    shape: (u32, u32),
    ev: &mut Evaluator<'_>,
    mut block: impl FnMut(u32, u32, &mut Evaluator<'_>) -> Array,
) -> Value {
    let count = shape.0.saturating_mul(shape.1);
    // The stack is held to the bound before a block is built, and once more when the last block has
    // said how wide the stack is: nothing is reserved for a stack that will not be built. A block
    // whose own read spent the work bound stops it too, so the call does not build an answer it
    // will not be allowed to give.
    let mut blocks: Vec<Array> = Vec::new();
    let mut extent = (1u32, 1u32);
    for row in 1..=shape.0 {
        for column in 1..=shape.1 {
            if ev.stopped() || !stacked_bound(count, extent, ev) {
                return Value::Error(Error::Value);
            }
            let built = block(row, column, ev);
            // A block is a copy of cells the array already holds, and a stack of a million blocks is
            // inside every other bound at once: the copy is charged as it is made — its cells and,
            // for a text, the bytes it costs — before the next block is built.
            if !ev.spend(u64::from(built.rows).saturating_mul(u64::from(built.cols))) {
                return Value::Error(Error::Value);
            }
            for value in &built.cells {
                if !ev.spend_text(value) {
                    return Value::Error(Error::Value);
                }
            }
            extent = (extent.0.max(built.rows), extent.1.max(built.cols));
            blocks.push(built);
        }
    }
    if !stacked_bound(count, extent, ev) {
        return Value::Error(Error::Value);
    }
    let blocks: Vec<&Array> = blocks.iter().collect();
    stacked(&blocks, shape, ev)
}

/// Whether `count` blocks, the largest of them covering `extent`, can be stacked: the stack holds
/// `count` blocks of that extent, so this is the one statement of the array bound every function
/// that answers a stack holds itself to, and the reason it names is the array's own.
fn stacked_bound(count: u32, extent: (u32, u32), ev: &mut Evaluator<'_>) -> bool {
    let cells = u64::from(count)
        .saturating_mul(u64::from(extent.0))
        .saturating_mul(u64::from(extent.1));
    if Evaluator::fits_cells(cells) {
        return true;
    }
    ev.trap(Uncomputed::Array);
    false
}

/// The blocks stacked into one answer: rows across when each block is one row, columns down when
/// each is one column, and the index's own shape when each is a single cell.
fn stacked(blocks: &[&Array], shape: (u32, u32), ev: &mut Evaluator<'_>) -> Value {
    let count = u32::try_from(blocks.len()).unwrap_or(0);
    let scalars = blocks
        .iter()
        .all(|block| block.rows == 1 && block.cols == 1);
    let across = blocks.iter().all(|block| block.rows == 1);
    let down = blocks.iter().all(|block| block.cols == 1);
    let (rows, cols) = if scalars {
        shape
    } else if across {
        (
            count,
            blocks.iter().map(|block| block.cols).max().unwrap_or(1),
        )
    } else if down {
        (
            blocks.iter().map(|block| block.rows).max().unwrap_or(1),
            count,
        )
    } else {
        return Value::Error(Error::Value);
    };
    let value = super::build(ev, (rows, cols), |_, row, column| {
        // A block is placed where the index that chose it stands: across when the blocks are rows,
        // down when they are columns.
        let at = if scalars {
            ordinal(shape, row, column)
        } else if across {
            usize::try_from(row.saturating_sub(1)).unwrap_or(0)
        } else {
            usize::try_from(column.saturating_sub(1)).unwrap_or(0)
        };
        match blocks.get(at) {
            Some(block) if scalars => block.get(1, 1).clone(),
            Some(block) if across => element(block, 1, column, 1, cols).clone(),
            Some(block) => element(block, row, 1, rows, 1).clone(),
            None => Value::Error(Error::Value),
        }
    });
    // A stack of one cell is that cell, as any one-cell array is its value.
    match value {
        Value::Array(array) => array.into_value(),
        value => value,
    }
}

/// `OFFSET(reference, rows, columns, [height], [width])`
///
/// The answer is the reference the offset names, not the cells' values: a caller that wants the
/// values reads it as a value, and one that wants the cells — `ROW`, `ROWS`, `ISREF` — gets them.
pub(super) fn offset(args: &[Operand], ev: &mut Evaluator<'_>) -> Outcome {
    match offset_range(args, ev) {
        Ok(range) => Outcome::Range(range),
        Err(error) => Outcome::Value(error),
    }
}

/// The reference `OFFSET` names, or the error it answers instead.
fn offset_range(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<Range, Value> {
    let Some(range) = args.first().and_then(|argument| argument.range(ev)) else {
        return Err(Value::Error(Error::Value));
    };
    let (rows, columns) = both(number(args, 1, ev), number(args, 2, ev))?;
    let height = match number_or(args, 3, f64::from(range.rows()), ev) {
        Ok(height) if height >= 1.0 => super::whole(height),
        Ok(_) => return Err(Value::Error(Error::Ref)),
        Err(error) => return Err(error),
    };
    let width = match number_or(args, 4, f64::from(range.cols()), ev) {
        Ok(width) if width >= 1.0 => super::whole(width),
        Ok(_) => return Err(Value::Error(Error::Ref)),
        Err(error) => return Err(error),
    };
    let Some(sheet) = range.sheets.first().copied() else {
        return Err(Value::Error(Error::Ref));
    };
    let first_row = i64::from(range.first_row).saturating_add(super::whole(rows));
    let first_column = i64::from(range.first_column).saturating_add(super::whole(columns));
    if first_row < 1 || first_column < 1 {
        return Err(Value::Error(Error::Ref));
    }
    let (Ok(first_row), Ok(first_column)) = (u32::try_from(first_row), u32::try_from(first_column))
    else {
        return Err(Value::Error(Error::Ref));
    };
    let (Ok(height), Ok(width)) = (u32::try_from(height), u32::try_from(width)) else {
        return Err(Value::Error(Error::Ref));
    };
    Ok(Range {
        sheets: vec![sheet],
        first_column,
        first_row,
        last_column: first_column.saturating_add(width).saturating_sub(1),
        last_row: first_row.saturating_add(height).saturating_sub(1),
    })
}

/// `INDIRECT(text, [a1])`
///
/// As [`offset`], the answer is the reference the text names rather than the cells' values.
pub(super) fn indirect(args: &[Operand], ev: &mut Evaluator<'_>) -> Outcome {
    match indirect_range(args, ev) {
        Ok(range) => Outcome::Range(range),
        Err(error) => Outcome::Value(error),
    }
}

/// The reference `INDIRECT` names, or the error it answers instead.
fn indirect_range(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<Range, Value> {
    let text = string(args, 0, ev)?;
    let a1 = if given(args, 1) {
        super::logical(args, 1, ev)?
    } else {
        true
    };
    if a1 {
        let Ok(crate::formula::ast::Expr::Ref(reference)) = crate::formula::parser::parse(&text)
        else {
            return Err(Value::Error(Error::Ref));
        };
        ev.range_of(&reference).ok_or(Value::Error(Error::Ref))
    } else {
        r1c1_range(&text, ev).ok_or(Value::Error(Error::Ref))
    }
}

/// The range an R1C1 reference names, its relative parts read from the formula's own cell.
fn r1c1_range(text: &str, ev: &mut Evaluator<'_>) -> Option<Range> {
    let (sheet_name, rest) = match text.rsplit_once('!') {
        Some((sheet, rest)) => (Some(sheet.trim_matches('\'')), rest),
        None => (None, text),
    };
    let sheet = match sheet_name {
        Some(name) => ev.sheet_named(name)?,
        None => ev.sheet(),
    };
    let (first, last) = match rest.split_once(':') {
        Some((first, last)) => (first, last),
        None => (rest, rest),
    };
    let position = ev.position();
    let (first_column, first_row) = r1c1_cell(first, position)?;
    let (last_column, last_row) = r1c1_cell(last, position)?;
    Some(Range {
        sheets: vec![sheet],
        first_column: first_column.min(last_column),
        first_row: first_row.min(last_row),
        last_column: first_column.max(last_column),
        last_row: first_row.max(last_row),
    })
}

/// One end of an R1C1 reference: `R`, `R1`, `R[1]`, `R[-1]`, then the same for `C`.
fn r1c1_cell(text: &str, position: (u32, u32)) -> Option<(u32, u32)> {
    let rest = text.strip_prefix('R').or_else(|| text.strip_prefix('r'))?;
    let split = rest.find(['C', 'c'])?;
    let row = r1c1_part(&rest[..split], position.1)?;
    let column = r1c1_part(&rest[split + 1..], position.0)?;
    Some((column, row))
}

/// One part of an R1C1 reference: an absolute number, or an offset in brackets.
fn r1c1_part(part: &str, base: u32) -> Option<u32> {
    if part.is_empty() {
        return Some(base);
    }
    if let Some(inner) = part
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        let delta = inner.parse::<i64>().ok()?;
        let value = i64::from(base).checked_add(delta)?;
        return u32::try_from(value).ok().filter(|value| *value >= 1);
    }
    part.parse::<u32>().ok().filter(|value| *value >= 1)
}

/// `FORMULATEXT(reference)`
pub(super) fn formulatext(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let Some(range) = args.first().and_then(|argument| argument.range(ev)) else {
        return Value::Error(Error::Value);
    };
    let Some(sheet) = range.sheets.first().copied() else {
        return Value::Error(Error::Ref);
    };
    match ev
        .cell(sheet, range.first_column, range.first_row)
        .and_then(|cell| cell.formula.as_ref())
    {
        Some(formula) if !formula.text.is_empty() => Value::Text(format!("={}", formula.text)),
        _ => Value::Error(Error::Na),
    }
}

/// `ADDRESS(row, column, [absolute], [a1], [sheet])`
pub(super) fn address(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (row, column) = match both(number(args, 0, ev), number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let row = super::whole(row);
    let column = super::whole(column);
    if row < 1 || column < 1 {
        return Value::Error(Error::Value);
    }
    let absolute = match number_or(args, 2, 1.0, ev) {
        Ok(absolute) => super::whole(absolute),
        Err(error) => return error,
    };
    if !(1..=4).contains(&absolute) {
        return Value::Error(Error::Value);
    }
    let a1 = if given(args, 3) {
        match super::logical(args, 3, ev) {
            Ok(a1) => a1,
            Err(error) => return error,
        }
    } else {
        true
    };
    let (Ok(row), Ok(column)) = (u32::try_from(row), u32::try_from(column)) else {
        return Value::Error(Error::Value);
    };
    let mut text = if a1 {
        let column_text = refs::column_letters(column);
        match absolute {
            1 => format!("${column_text}${row}"),
            2 => format!("{column_text}${row}"),
            3 => format!("${column_text}{row}"),
            _ => format!("{column_text}{row}"),
        }
    } else {
        // The relative part of an R1C1 address is an offset from the cell that writes it.
        let (current_column, current_row) = ev.position();
        let row_part = if absolute == 1 || absolute == 2 {
            format!("R{row}")
        } else {
            format!("R[{}]", i64::from(row) - i64::from(current_row))
        };
        let column_part = if absolute == 1 || absolute == 3 {
            format!("C{column}")
        } else {
            format!("C[{}]", i64::from(column) - i64::from(current_column))
        };
        format!("{row_part}{column_part}")
    };
    if given(args, 4) {
        let sheet = match string(args, 4, ev) {
            Ok(sheet) => sheet,
            Err(error) => return error,
        };
        text = format!("{}{text}", sheet_prefix(&sheet));
    }
    Value::Text(text)
}

/// A sheet's name as a reference spells it: bare when the name is one Excel leaves bare, and quoted
/// with its own apostrophes doubled otherwise, so `Data` stays `Data!` and `My Sheet` becomes
/// `'My Sheet'!`.
fn sheet_prefix(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_');
    if plain {
        format!("{name}!")
    } else {
        format!("'{}'!", name.replace('\'', "''"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, index};
    use crate::FormulaInput;
    use crate::formula::Array;
    use crate::formula::Value;
    use crate::formula::book::Book;
    use crate::formula::eval::{Evaluator, Operand, Outcome};

    /// The array `values` make, row by row.
    fn array(rows: u32, cols: u32, values: &[f64]) -> Array {
        Array {
            rows,
            cols,
            cells: values.iter().copied().map(Value::Number).collect(),
        }
    }

    /// `INDEX(array, index)`, with the column argument omitted.
    fn without_column(array: Array, row: f64) -> Value {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let args = [
            Operand::ready(Outcome::Value(Value::Array(array)), true),
            Operand::ready(Outcome::Value(Value::Number(row)), true),
        ];
        index(&args, &mut ev)
    }

    /// An index with no column is the column number of a one-row array, the row number of a
    /// one-column one, and the row of anything else — whose whole row is then the answer.
    #[test]
    fn an_index_with_no_column_names_the_axis_the_array_has() {
        assert_eq!(
            without_column(array(1, 3, &[1.0, 2.0, 3.0]), 2.0),
            Value::Number(2.0)
        );
        assert_eq!(
            without_column(array(3, 1, &[1.0, 2.0, 3.0]), 2.0),
            Value::Number(2.0)
        );
        assert_eq!(
            without_column(
                array(3, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]),
                2.0
            ),
            Value::Array(array(1, 3, &[4.0, 5.0, 6.0]))
        );
        assert_eq!(
            without_column(array(1, 3, &[1.0, 2.0, 3.0]), 4.0),
            Value::Error(Error::Ref)
        );
    }
}
