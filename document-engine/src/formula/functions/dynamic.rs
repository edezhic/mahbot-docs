//! Array shaping: the functions that make a new array out of the values they are given.
//!
//! These are the dynamic-array family, so their answers are arrays rather than scalars, and a cell
//! holding one spills into the cells beside it (the evaluator places the spill). Every result is
//! bounded by the engine's array bound before it is built, so a request for a billion cells is
//! uncomputed and named rather than allocated.
//!
//! A negative count or index counts from the end, as Excel counts it: `TAKE(array,-2)` is the last
//! two rows and `CHOOSECOLS(array,-1)` the last column.

use super::{as_array, cells, given, number, number_or};
use crate::formula::Array;
use crate::formula::Error;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::formula::eval::compare_values;
use std::cmp::Ordering;
use std::collections::HashMap;

/// `SEQUENCE(rows, [columns], [start], [step])`
pub(super) fn sequence(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let rows = match number(args, 0, ev) {
        Ok(rows) => rows,
        Err(error) => return error,
    };
    let columns = match number_or(args, 1, 1.0, ev) {
        Ok(columns) => columns,
        Err(error) => return error,
    };
    let start = match number_or(args, 2, 1.0, ev) {
        Ok(start) => start,
        Err(error) => return error,
    };
    let step = match number_or(args, 3, 1.0, ev) {
        Ok(step) => step,
        Err(error) => return error,
    };
    let rows = super::dimension(rows);
    let columns = super::dimension(columns);
    if rows == 0 || columns == 0 {
        return Value::Error(Error::Value);
    }
    let mut value = start;
    super::build(ev, (rows, columns), |_, _, _| {
        let cell = Value::Number(value);
        value += step;
        cell
    })
}

/// A digest of one line of values, which finds the line among the lines already seen without
/// comparing it with every one of them. Equal lines digest alike; a collision is settled by the
/// values themselves, so the digest never decides which line a value is.
pub(super) fn line_digest(values: &[Value]) -> u64 {
    fn feed(digest: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *digest ^= u64::from(*byte);
            *digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn mix(digest: &mut u64, value: &Value) {
        match value {
            Value::Empty => feed(digest, &[0]),
            Value::Number(number) => {
                feed(digest, &[1]);
                // `-0` and `0` are one value, so they must digest alike.
                let number = if *number == 0.0 { 0.0 } else { *number };
                feed(digest, &number.to_bits().to_le_bytes());
            }
            Value::Text(text) => {
                feed(digest, &[2]);
                // The length comes first, so no two lines can digest alike by splitting the same
                // bytes differently: `("a", "bc")` and `("ab", "c")` are different lines.
                feed(
                    digest,
                    &u64::try_from(text.len()).unwrap_or(u64::MAX).to_le_bytes(),
                );
                feed(digest, text.as_bytes());
            }
            Value::Bool(flag) => feed(digest, &[3, u8::from(*flag)]),
            Value::Error(error) => feed(digest, &[4, *error as u8]),
            Value::Array(array) => {
                feed(digest, &[5]);
                feed(digest, &array.rows.to_le_bytes());
                feed(digest, &array.cols.to_le_bytes());
                for cell in &array.cells {
                    mix(digest, cell);
                }
            }
        }
    }
    let mut digest = 0xcbf2_9ce4_8422_2325;
    for value in values {
        mix(&mut digest, value);
    }
    digest
}

/// `UNIQUE(array, [by_column], [exactly_once])`
pub(super) fn unique(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let by_column = super::logical(args, 1, ev).unwrap_or_default();
    let exactly_once = super::logical(args, 2, ev).unwrap_or_default();
    let lines = if by_column { array.cols } else { array.rows };
    let width = if by_column { array.rows } else { array.cols };
    let mut seen: Vec<Vec<Value>> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    // A line is found among the lines already seen by its digest, so a column of a million values is
    // one walk rather than a comparison with every line before it. A digest that collides is settled
    // by the values themselves, so the digest never decides a line.
    let mut index: HashMap<u64, Vec<usize>> = HashMap::new();
    for line in 1..=lines {
        let values: Vec<Value> = (1..=width)
            .map(|index| {
                if by_column {
                    array.get(index, line).clone()
                } else {
                    array.get(line, index).clone()
                }
            })
            .collect();
        let positions = index.entry(line_digest(&values)).or_default();
        if let Some(position) = positions
            .iter()
            .copied()
            .find(|&position| seen[position] == values)
        {
            counts[position] += 1;
        } else {
            positions.push(seen.len());
            seen.push(values);
            counts.push(1);
        }
    }
    let kept: Vec<Vec<Value>> = seen
        .into_iter()
        .zip(counts)
        .filter(|(_, count)| !exactly_once || *count == 1)
        .map(|(values, _)| values)
        .collect();
    if kept.is_empty() {
        return Value::Error(Error::Calc);
    }
    let lines = u32::try_from(kept.len()).unwrap_or(0);
    if by_column {
        super::build(ev, (width, lines), |_, row, column| {
            let at = usize::try_from(column - 1).unwrap_or(0);
            let line = usize::try_from(row - 1).unwrap_or(0);
            kept[at][line].clone()
        })
    } else {
        super::build(ev, (lines, width), |_, row, column| {
            let line = usize::try_from(row - 1).unwrap_or(0);
            let at = usize::try_from(column - 1).unwrap_or(0);
            kept[line][at].clone()
        })
    }
}

/// `SORT(array, [index], [order], [by_column])`
pub(super) fn sort(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    // A sort index is a position, never an order: the third argument is the order, so a negative
    // index is `#VALUE!` rather than a request to sort the other way.
    let index = match number_or(args, 1, 1.0, ev) {
        Ok(index) => super::whole(index),
        Err(error) => return error,
    };
    let descending = match number_or(args, 2, 1.0, ev) {
        Ok(order) => order < 0.0,
        Err(error) => return error,
    };
    let by_column = super::logical(args, 3, ev).unwrap_or_default();
    let lines = if by_column { array.cols } else { array.rows };
    let width = if by_column { array.rows } else { array.cols };
    if index < 1 || index > i64::from(width) {
        return Value::Error(Error::Value);
    }
    let key = u32::try_from(index).unwrap_or(1);
    let mut order: Vec<u32> = (1..=lines).collect();
    order.sort_by(|left, right| {
        let left = if by_column {
            array.get(key, *left)
        } else {
            array.get(*left, key)
        };
        let right = if by_column {
            array.get(key, *right)
        } else {
            array.get(*right, key)
        };
        let ordering = compare_values(left, right).unwrap_or(Ordering::Equal);
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    });
    let (rows, cols) = if by_column {
        (width, lines)
    } else {
        (lines, width)
    };
    super::build(ev, (rows, cols), |_, row, column| {
        let (line, position) = if by_column {
            (column, row)
        } else {
            (row, column)
        };
        let line = order[usize::try_from(line - 1).unwrap_or(0)];
        if by_column {
            array.get(position, line).clone()
        } else {
            array.get(line, position).clone()
        }
    })
}

/// `FILTER(array, include, [if_empty])`
///
/// `include` is a single column of the array's own rows or a single row of its columns; any other
/// shape names no filter and is `#VALUE!`.
pub(super) fn filter(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let include = as_array(&cells(args, 1, ev));
    // An argument's own error is the answer: `FILTER(range, #DIV/0!)` is `#DIV/0!`, which is what
    // Excel answers, rather than the `#VALUE!` an include that is not a vector would give.
    if let Some(error) = include
        .cells
        .iter()
        .chain(&array.cells)
        .find_map(Value::error)
    {
        return Value::Error(error);
    }
    let by_row = if include.cols == 1 && include.rows == array.rows {
        true
    } else if include.rows == 1 && include.cols == array.cols {
        false
    } else {
        return Value::Error(Error::Value);
    };
    let lines = if by_row { array.rows } else { array.cols };
    let kept: Vec<u32> = (1..=lines)
        .filter(|line| {
            matches!(
                if by_row {
                    include.get(*line, 1)
                } else {
                    include.get(1, *line)
                },
                Value::Bool(true) | Value::Number(_)
            )
        })
        .collect();
    if kept.is_empty() {
        return super::value_or(args, 2, Value::Error(Error::Calc), ev);
    }
    let lines = u32::try_from(kept.len()).unwrap_or(0);
    if by_row {
        super::build(ev, (lines, array.cols), |_, row, column| {
            let line = kept[usize::try_from(row - 1).unwrap_or(0)];
            array.get(line, column).clone()
        })
    } else {
        super::build(ev, (array.rows, lines), |_, row, column| {
            let line = kept[usize::try_from(column - 1).unwrap_or(0)];
            array.get(row, line).clone()
        })
    }
}

/// `TRANSPOSE(array)`
pub(super) fn transpose(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    super::build(ev, (array.cols, array.rows), |_, row, column| {
        array.get(column, row).clone()
    })
}

/// `HSTACK(...)`
pub(super) fn hstack(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let arrays: Vec<Array> = args
        .iter()
        .map(|argument| as_array(&argument.array(ev)))
        .collect();
    let rows = arrays.iter().map(|array| array.rows).max().unwrap_or(0);
    let cols: u32 = arrays.iter().map(|array| array.cols).sum();
    if rows == 0 || cols == 0 {
        return Value::Error(Error::Value);
    }
    // The column each block ends at, so a cell knows which block its column falls in: one entry per
    // argument, never one per column.
    let mut ends: Vec<u32> = Vec::with_capacity(arrays.len());
    let mut at = 0u32;
    for array in &arrays {
        at = at.saturating_add(array.cols);
        ends.push(at);
    }
    super::build(ev, (rows, cols), |_, row, column| {
        let index = ends.partition_point(|&end| end < column);
        let first = if index == 0 { 1 } else { ends[index - 1] + 1 };
        let array = &arrays[index];
        if row <= array.rows {
            array.get(row, column - first + 1).clone()
        } else {
            Value::Error(Error::Na)
        }
    })
}

/// `VSTACK(...)`
pub(super) fn vstack(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let arrays: Vec<Array> = args
        .iter()
        .map(|argument| as_array(&argument.array(ev)))
        .collect();
    let cols = arrays.iter().map(|array| array.cols).max().unwrap_or(0);
    let rows: u32 = arrays.iter().map(|array| array.rows).sum();
    if rows == 0 || cols == 0 {
        return Value::Error(Error::Value);
    }
    let mut ends: Vec<u32> = Vec::with_capacity(arrays.len());
    let mut at = 0u32;
    for array in &arrays {
        at = at.saturating_add(array.rows);
        ends.push(at);
    }
    super::build(ev, (rows, cols), |_, row, column| {
        let index = ends.partition_point(|&end| end < row);
        let first = if index == 0 { 1 } else { ends[index - 1] + 1 };
        let array = &arrays[index];
        if column <= array.cols {
            array.get(row - first + 1, column).clone()
        } else {
            Value::Error(Error::Na)
        }
    })
}

/// `TAKE(array, rows, [columns])`
pub(super) fn take(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    slice(args, ev, true)
}

/// `DROP(array, rows, [columns])`
pub(super) fn drop_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    slice(args, ev, false)
}

/// `TAKE` and `DROP`, which share the reading of a signed count. A count the call omits is every
/// row or column for `TAKE` and none for `DROP`.
fn slice(args: &[Operand], ev: &mut Evaluator<'_>, keep: bool) -> Value {
    let array = as_array(&cells(args, 0, ev));
    // An argument's own error is the answer, before any window is taken: `DROP(#DIV/0!,1)` is
    // `#DIV/0!` and not the `#CALC!` an empty result would give.
    if let Some(error) = array.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let rows = match number_or(args, 1, if keep { f64::from(array.rows) } else { 0.0 }, ev) {
        Ok(rows) => rows,
        Err(error) => return error,
    };
    let columns = match number_or(args, 2, if keep { f64::from(array.cols) } else { 0.0 }, ev) {
        Ok(columns) => columns,
        Err(error) => return error,
    };
    let (Some((first_row, last_row)), Some((first_column, last_column))) = (
        window(array.rows, rows, keep),
        window(array.cols, columns, keep),
    ) else {
        return Value::Error(Error::Calc);
    };
    super::build(
        ev,
        (last_row - first_row + 1, last_column - first_column + 1),
        |_, row, column| {
            array
                .get(
                    first_row.saturating_add(row).saturating_sub(1),
                    first_column.saturating_add(column).saturating_sub(1),
                )
                .clone()
        },
    )
}

/// The window a signed count leaves of `length`, when it leaves one.
fn window(length: u32, count: f64, keep: bool) -> Option<(u32, u32)> {
    let count = super::whole(count);
    let length = i64::from(length);
    let kept = count.abs().min(length);
    let (first, last) = if count >= 0 {
        if keep { (1, kept) } else { (kept + 1, length) }
    } else if keep {
        (length - kept + 1, length)
    } else {
        (1, length - kept)
    };
    // Taking nothing and dropping everything both leave no cells, which Excel answers with
    // `#CALC!`; dropping nothing leaves the whole of it.
    if first > last || first < 1 {
        return None;
    }
    Some((u32::try_from(first).ok()?, u32::try_from(last).ok()?))
}

/// `CHOOSECOLS(array, ...)`
pub(super) fn choosecols(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    choose_lines(args, ev, true)
}

/// `CHOOSEROWS(array, ...)`
pub(super) fn chooserows(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    choose_lines(args, ev, false)
}

/// `CHOOSECOLS` and `CHOOSEROWS`, which differ in which way they read the array.
fn choose_lines(args: &[Operand], ev: &mut Evaluator<'_>, columns: bool) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let length = if columns { array.cols } else { array.rows };
    let mut chosen = Vec::new();
    for index in 1..args.len() {
        let position = match number(args, index, ev) {
            Ok(position) => position,
            Err(error) => return error,
        };
        let position = super::whole(position);
        let position = if position < 0 {
            i64::from(length).saturating_add(position).saturating_add(1)
        } else {
            position
        };
        if position < 1 || position > i64::from(length) {
            return Value::Error(Error::Value);
        }
        chosen.push(u32::try_from(position).unwrap_or(1));
    }
    if chosen.is_empty() {
        return Value::Error(Error::Value);
    }
    let lines = u32::try_from(chosen.len()).unwrap_or(0);
    let (rows, cols) = if columns {
        (array.rows, lines)
    } else {
        (lines, array.cols)
    };
    super::build(ev, (rows, cols), |_, row, column| {
        if columns {
            array
                .get(row, chosen[usize::try_from(column - 1).unwrap_or(0)])
                .clone()
        } else {
            array
                .get(chosen[usize::try_from(row - 1).unwrap_or(0)], column)
                .clone()
        }
    })
}

/// `SORTBY(array, by_array1, [sort_order1], ...)`
pub(super) fn sortby(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    if let Some(error) = array.cells.iter().find_map(Value::error) {
        return Value::Error(error);
    }
    let mut keys: Vec<(Array, bool)> = Vec::new();
    let mut index = 1;
    while index < args.len() {
        let by = as_array(&cells(args, index, ev));
        let mut descending = false;
        let mut step = 1;
        if index + 1 < args.len() {
            let order = number(args, index + 1, ev);
            if let Ok(order) = order
                && (order.abs() - 1.0).abs() < f64::EPSILON
            {
                descending = order < 0.0;
                step = 2;
            }
        }
        keys.push((by, descending));
        index += step;
    }
    let Some((first, _)) = keys.first() else {
        return Value::Error(Error::Value);
    };
    let by_row = first.rows == array.rows && first.cols == 1;
    let by_column = first.rows == 1 && first.cols == array.cols;
    if !by_row && !by_column {
        return Value::Error(Error::Value);
    }
    let lines = if by_row { array.rows } else { array.cols };
    for (by, _) in &keys {
        if (by_row && (by.rows != array.rows || by.cols != 1))
            || (by_column && (by.cols != array.cols || by.rows != 1))
        {
            return Value::Error(Error::Value);
        }
    }
    let mut order: Vec<u32> = (1..=lines).collect();
    order.sort_by(|left, right| {
        for (by, descending) in &keys {
            let (left, right) = if by_row {
                (by.get(*left, 1), by.get(*right, 1))
            } else {
                (by.get(1, *left), by.get(1, *right))
            };
            let ordering = compare_values(left, right).unwrap_or(Ordering::Equal);
            let ordering = if *descending {
                ordering.reverse()
            } else {
                ordering
            };
            if ordering != Ordering::Equal {
                return ordering;
            }
        }
        Ordering::Equal
    });
    if by_row {
        super::build(ev, (lines, array.cols), |_, row, column| {
            let line = order[usize::try_from(row - 1).unwrap_or(0)];
            array.get(line, column).clone()
        })
    } else {
        super::build(ev, (array.rows, lines), |_, row, column| {
            let line = order[usize::try_from(column - 1).unwrap_or(0)];
            array.get(row, line).clone()
        })
    }
}

/// `RANDARRAY([rows], [columns], [min], [max], [whole_number])`
pub(super) fn randarray(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let rows = match number_or(args, 0, 1.0, ev) {
        Ok(rows) => super::dimension(rows),
        Err(error) => return error,
    };
    let columns = match number_or(args, 1, 1.0, ev) {
        Ok(columns) => super::dimension(columns),
        Err(error) => return error,
    };
    let minimum = match number_or(args, 2, 0.0, ev) {
        Ok(minimum) => minimum,
        Err(error) => return error,
    };
    let maximum = match number_or(args, 3, 1.0, ev) {
        Ok(maximum) => maximum,
        Err(error) => return error,
    };
    let whole = if given(args, 4) {
        match super::logical(args, 4, ev) {
            Ok(whole) => whole,
            Err(error) => return error,
        }
    } else {
        false
    };
    if rows == 0 || columns == 0 || minimum > maximum {
        return Value::Error(Error::Value);
    }
    super::build(ev, (rows, columns), |ev, _, _| {
        let random = ev.random();
        if whole {
            Value::Number((minimum + (random * (maximum - minimum + 1.0)).floor()).min(maximum))
        } else {
            Value::Number(minimum + random * (maximum - minimum))
        }
    })
}

/// `EXPAND(array, rows, [columns], [pad_with])`
pub(super) fn expand(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let rows = match number(args, 1, ev) {
        Ok(rows) => rows,
        Err(error) => return error,
    };
    let rows = super::dimension(rows);
    let columns = match number_or(args, 2, f64::from(array.cols), ev) {
        Ok(columns) => super::dimension(columns),
        Err(error) => return error,
    };
    let pad = super::value_or(args, 3, Value::Error(Error::Na), ev);
    if rows < array.rows || columns < array.cols || rows == 0 || columns == 0 {
        return Value::Error(Error::Value);
    }
    // A cell is the array's own value where the expansion covers it and the pad where it does not.
    // The builder charges every cell it makes and the bytes of every text, so the pad copied into a
    // million cells is named rather than held.
    super::build(ev, (rows, columns), |_, row, column| {
        if row <= array.rows && column <= array.cols {
            array.get(row, column).clone()
        } else {
            pad.clone()
        }
    })
}

/// `TOCOL(array, [ignore], [scan_by_column])`
pub(super) fn tocol(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let values = flatten(args, ev);
    let Some(values) = values else {
        return Value::Error(Error::Value);
    };
    if values.is_empty() {
        return Value::Error(Error::Calc);
    }
    let count = u32::try_from(values.len()).unwrap_or(1).max(1);
    super::build(ev, (count, 1), |_, row, _| {
        values[usize::try_from(row - 1).unwrap_or(0)].clone()
    })
}

/// `TOROW(array, [ignore], [scan_by_column])`
pub(super) fn torow(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let values = flatten(args, ev);
    let Some(values) = values else {
        return Value::Error(Error::Value);
    };
    if values.is_empty() {
        return Value::Error(Error::Calc);
    }
    let count = u32::try_from(values.len()).unwrap_or(1).max(1);
    super::build(ev, (1, count), |_, _, column| {
        values[usize::try_from(column - 1).unwrap_or(0)].clone()
    })
}

/// The values `TOCOL` and `TOROW` read, in the scan order they state, with the ignored ones
/// dropped.
fn flatten(args: &[Operand], ev: &mut Evaluator<'_>) -> Option<Vec<Value>> {
    let array = as_array(&cells(args, 0, ev));
    let ignore = if given(args, 1) {
        super::whole(number(args, 1, ev).ok()?)
    } else {
        0
    };
    let by_column = if given(args, 2) {
        super::logical(args, 2, ev).ok()?
    } else {
        false
    };
    let keep = |value: &Value| match ignore {
        1 => !matches!(value, Value::Empty),
        2 => !matches!(value, Value::Error(_)),
        3 => !matches!(value, Value::Empty | Value::Error(_)),
        _ => true,
    };
    let mut values = Vec::new();
    if by_column {
        for column in 1..=array.cols {
            for row in 1..=array.rows {
                let value = array.get(row, column);
                if keep(value) {
                    values.push(value.clone());
                }
            }
        }
    } else {
        for value in &array.cells {
            if keep(value) {
                values.push(value.clone());
            }
        }
    }
    Some(values)
}

/// `WRAPROWS(vector, wrap_count, [pad_with])`
pub(super) fn wraprows(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    wrap(args, ev, true)
}

/// `WRAPCOLS(vector, wrap_count, [pad_with])`
pub(super) fn wrapcols(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    wrap(args, ev, false)
}

/// `WRAPROWS` and `WRAPCOLS`.
fn wrap(args: &[Operand], ev: &mut Evaluator<'_>, rows: bool) -> Value {
    let array = as_array(&cells(args, 0, ev));
    let count = match number(args, 1, ev) {
        Ok(count) => count,
        Err(error) => return error,
    };
    let count = super::dimension(count);
    if count == 0 {
        return Value::Error(Error::Value);
    }
    let pad = super::value_or(args, 2, Value::Error(Error::Na), ev);
    let values: Vec<Value> = array.cells.clone();
    let lines = values.len().div_ceil(usize::try_from(count).unwrap_or(1));
    let (rows_count, cols_count) = if rows {
        (u32::try_from(lines).unwrap_or(1), count)
    } else {
        (count, u32::try_from(lines).unwrap_or(1))
    };
    // A cell is the vector's own value where the wrap has one and the pad where it does not: the
    // pad is one value copied into every hole, and the builder charges the copies like any other
    // cells and texts.
    let at = usize::try_from(count).unwrap_or(1);
    super::build(ev, (rows_count, cols_count), |_, row, column| {
        let (line, position) = if rows { (row, column) } else { (column, row) };
        let index = usize::try_from(line.saturating_sub(1))
            .unwrap_or(0)
            .saturating_mul(at)
            .saturating_add(usize::try_from(position.saturating_sub(1)).unwrap_or(0));
        values.get(index).cloned().unwrap_or_else(|| pad.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::{Error, choosecols, filter, sort, sortby, unique};
    use crate::FormulaInput;
    use crate::formula::Array;
    use crate::formula::Value;
    use crate::formula::book::Book;
    use crate::formula::eval::{Evaluator, Operand, Outcome};

    /// The array `values` make, row by row.
    fn array(rows: u32, cols: u32, values: Vec<Value>) -> Array {
        Array {
            rows,
            cols,
            cells: values,
        }
    }

    /// `FILTER(array, include)` with no `if_empty`.
    fn filtered(array: Array, include: Array) -> Value {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let args = [
            Operand::ready(Outcome::Value(Value::Array(array)), true),
            Operand::ready(Outcome::Value(Value::Array(include)), true),
        ];
        filter(&args, &mut ev)
    }

    /// A choice of columns builds one cell per row and chosen column, so the cells it would build
    /// are held to the array bound before the first of them is built: a column of a million rows
    /// taken twice is past the bound rather than two million cells.
    #[test]
    fn a_choice_of_columns_is_held_to_the_array_bound() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let column = array(1_048_576, 1, vec![Value::Number(1.0); 1_048_576]);
        let index = Operand::ready(Outcome::Value(Value::Number(1.0)), true);
        let args = [
            Operand::ready(Outcome::Value(Value::Array(column.clone())), true),
            index.clone(),
            index,
        ];
        assert_eq!(choosecols(&args, &mut ev), Value::Error(Error::Value));
        // The same call naming one column is the column itself, so the bound is not a refusal of
        // the array that already fits.
        let args = [
            Operand::ready(Outcome::Value(Value::Array(column)), true),
            Operand::ready(Outcome::Value(Value::Number(1.0)), true),
        ];
        match choosecols(&args, &mut ev) {
            Value::Array(array) => assert_eq!(array.rows, 1_048_576),
            other => panic!("CHOOSECOLS answered {other:?}"),
        }
    }

    /// `SORT` with `by_column` permutes the array's columns and keeps its shape: a wide array is
    /// read by its rows, never transposed into them.
    #[test]
    fn a_sort_by_column_permutes_columns_and_keeps_the_shape() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        // Three rows of two columns, sorted by its first row descending: the second column first.
        let values = array(
            3,
            2,
            vec![
                Value::Number(1.0),
                Value::Number(10.0),
                Value::Number(2.0),
                Value::Number(20.0),
                Value::Number(3.0),
                Value::Number(30.0),
            ],
        );
        let args = [
            Operand::ready(Outcome::Value(Value::Array(values)), true),
            Operand::ready(Outcome::Value(Value::Number(1.0)), true),
            Operand::ready(Outcome::Value(Value::Number(-1.0)), true),
            Operand::ready(Outcome::Value(Value::Bool(true)), true),
        ];
        let Value::Array(sorted) = sort(&args, &mut ev) else {
            panic!("SORT answers an array");
        };
        assert_eq!((sorted.rows, sorted.cols), (3, 2));
        let expected = [10.0, 1.0, 20.0, 2.0, 30.0, 3.0];
        for (cell, want) in sorted.cells.iter().zip(expected) {
            assert_eq!(cell, &Value::Number(want));
        }
    }

    /// `SORTBY` reads a key that is one row as a key on the columns, and keeps the array's shape the
    /// same way `SORT` does.
    #[test]
    fn a_sort_by_column_key_permutes_columns_and_keeps_the_shape() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let values = array(
            3,
            2,
            vec![
                Value::Number(1.0),
                Value::Number(10.0),
                Value::Number(2.0),
                Value::Number(20.0),
                Value::Number(3.0),
                Value::Number(30.0),
            ],
        );
        let key = array(1, 2, vec![Value::Number(1.0), Value::Number(10.0)]);
        let args = [
            Operand::ready(Outcome::Value(Value::Array(values)), true),
            Operand::ready(Outcome::Value(Value::Array(key)), true),
            Operand::ready(Outcome::Value(Value::Number(-1.0)), true),
        ];
        let Value::Array(sorted) = sortby(&args, &mut ev) else {
            panic!("SORTBY answers an array");
        };
        assert_eq!((sorted.rows, sorted.cols), (3, 2));
        let expected = [10.0, 1.0, 20.0, 2.0, 30.0, 3.0];
        for (cell, want) in sorted.cells.iter().zip(expected) {
            assert_eq!(cell, &Value::Number(want));
        }
    }

    /// A line is found among the lines already seen by its digest, so a column of a million values
    /// is one walk rather than a comparison with every line before it, and the answer is the order
    /// the lines first appeared in.
    #[test]
    fn unique_keeps_the_order_its_lines_first_appear_in() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let lines = array(
            5,
            1,
            vec![
                Value::Number(3.0),
                Value::Number(1.0),
                Value::Number(3.0),
                Value::Number(2.0),
                Value::Number(1.0),
            ],
        );
        let args = [Operand::ready(Outcome::Value(Value::Array(lines)), true)];
        match unique(&args, &mut ev) {
            Value::Array(array) => {
                assert_eq!(array.rows, 3);
                assert_eq!(array.get(1, 1), &Value::Number(3.0));
                assert_eq!(array.get(2, 1), &Value::Number(1.0));
                assert_eq!(array.get(3, 1), &Value::Number(2.0));
            }
            other => panic!("UNIQUE answered {other:?}"),
        }
    }

    /// The include array filters rows when it is a column of the array's rows and columns when it
    /// is a row of its columns, so a one-row array of three is filtered by a row of three.
    #[test]
    fn an_include_array_filters_the_axis_it_is_laid_across() {
        assert_eq!(
            filtered(
                array(
                    1,
                    3,
                    vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)],
                ),
                array(
                    1,
                    3,
                    vec![Value::Bool(true), Value::Bool(false), Value::Bool(true)],
                ),
            ),
            Value::Array(array(1, 2, vec![Value::Number(1.0), Value::Number(3.0)]))
        );
        assert_eq!(
            filtered(
                array(
                    3,
                    1,
                    vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)],
                ),
                array(
                    3,
                    1,
                    vec![Value::Bool(false), Value::Bool(true), Value::Bool(true)],
                ),
            ),
            Value::Array(array(2, 1, vec![Value::Number(2.0), Value::Number(3.0)]))
        );
    }

    /// An include array that is neither a column of the array's rows nor a row of its columns
    /// names no filter at all.
    #[test]
    fn an_include_array_of_another_shape_is_a_value_error() {
        assert_eq!(
            filtered(
                array(
                    2,
                    2,
                    vec![
                        Value::Number(1.0),
                        Value::Number(2.0),
                        Value::Number(3.0),
                        Value::Number(4.0),
                    ],
                ),
                array(
                    2,
                    2,
                    vec![
                        Value::Bool(true),
                        Value::Bool(false),
                        Value::Bool(true),
                        Value::Bool(true),
                    ],
                ),
            ),
            Value::Error(Error::Value)
        );
    }
}
