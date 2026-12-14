//! Aggregation: `SUM` and its kin, `COUNT`, `MIN`/`MAX`, the conditional families, and the
//! statistical measures — deviations, ranks, percentiles and the regression pair.
//!
//! Every one of them reads ranges as ranges: a value inside a reference contributes only when it is
//! a number, so a column of mixed text and figures sums its figures, while a literal the formula
//! writes is coerced as Excel coerces it (`SUM("3")` is three). An error inside a reference is the
//! answer of a total, which is Excel's rule and the reason each total checks before it adds — while
//! `COUNT` and `COUNTBLANK`, which count rather than add, skip an error the way they skip any other
//! value that is not what they count.
//!
//! The conditional families read their criterion through [`criteria`](crate::formula::criteria),
//! which owns the one reading of `">5"`, `"<>x"`, `"a*"` and the rest.

use super::{as_array, cells, flat, given, into_array, number_or, value};
use crate::formula::Array;
use crate::formula::Error;
use crate::formula::Value;
use crate::formula::criteria::{Criterion, charge};
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::number as numbers;
use std::cmp::Ordering;

/// `SUM(...)`
pub(super) fn sum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::aggregation(args, ev) {
        Ok(numbers) => Value::Number(numbers.iter().sum()),
        Err(error) => error,
    }
}

/// `COUNT(...)`, which counts the numbers.
///
/// A reference's errors, text and logical values are not numbers and are not counted; an error the
/// formula hands over as a single value is the answer, because the argument was evaluated before
/// `COUNT` saw it.
pub(super) fn count(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut count = 0u32;
    for argument in args {
        let value = argument.array(ev);
        if !argument.reference()
            && !matches!(value, Value::Array(_))
            && let Some(error) = value.error()
        {
            return Value::Error(error);
        }
        for cell in flat(&value) {
            if matches!(cell, Value::Number(_)) {
                count = count.saturating_add(1);
            }
        }
    }
    Value::Number(f64::from(count))
}

/// `COUNTA(...)`, which counts everything that is not an empty cell.
pub(super) fn counta(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut count = 0u32;
    for argument in args {
        let value = argument.array(ev);
        // A cell holding an error is not empty, so it is one of the cells `COUNTA` counts; only a
        // call that cannot be read at all is refused.
        for cell in flat(&value) {
            if !matches!(cell, Value::Empty) {
                count = count.saturating_add(1);
            }
        }
    }
    Value::Number(f64::from(count))
}

/// `AVERAGE(...)`
pub(super) fn average(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (total, count) = totals(args, ev);
    match total {
        Err(error) => error,
        Ok(_) if count == 0 => Value::Error(Error::Div0),
        Ok(total) => Value::Number(total / f64::from(count)),
    }
}

/// `MIN(...)`
pub(super) fn min(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extremes(args, ev, true)
}

/// `MAX(...)`
pub(super) fn max(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extremes(args, ev, false)
}

/// `SUMPRODUCT(...)`, which multiplies the arrays position by position and sums the products.
pub(super) fn sumproduct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let arrays: Vec<_> = args
        .iter()
        .map(|argument| as_array(&argument.array(ev)))
        .collect();
    let Some(first) = arrays.first() else {
        return Value::Error(Error::Value);
    };
    let shape = (first.rows, first.cols);
    if arrays.iter().any(|array| (array.rows, array.cols) != shape) {
        return Value::Error(Error::Value);
    }
    let mut total = 0.0;
    for row in 1..=shape.0 {
        for column in 1..=shape.1 {
            let mut product = 1.0;
            for array in &arrays {
                match array.get(row, column) {
                    Value::Number(number) => product *= number,
                    Value::Error(error) => return Value::Error(*error),
                    _ => product = 0.0,
                }
            }
            total += product;
        }
    }
    Value::Number(total)
}

/// `SUMIF(range, criterion, [sum_range])`
pub(super) fn sumif(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &[1], ev, summed)
}

/// One criterion's total.
fn summed(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let range = as_array(&cells(args, 0, ev));
    let stated = value(args, 1, ev);
    if let Some(error) = stated.error() {
        return Value::Error(error);
    }
    let criterion = Criterion::parse(&stated);
    let sums = if given(args, 2) {
        as_array(&summed_range(args, 2, range.rows, range.cols, ev))
    } else {
        range.clone()
    };
    if !charge(ev, &range, &criterion) {
        return Value::Error(Error::Value);
    }
    let mut total = 0.0;
    for row in 1..=range.rows {
        for column in 1..=range.cols {
            if !criterion.matches(range.get(row, column)) {
                continue;
            }
            match sums.get(row, column) {
                Value::Number(number) => total += number,
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    Value::Number(total)
}

/// The cells a `SUMIF` or `AVERAGEIF` sums: the range anchored at the one the call states and
/// covering the criteria range's shape, which is Excel's rule for a sum range of another shape —
/// `SUMIF(A1:A4,">2",B1)` sums `B2:B4`.
fn summed_range(
    args: &[Operand],
    at: usize,
    rows: u32,
    cols: u32,
    ev: &mut Evaluator<'_>,
) -> Value {
    let array = match args.get(at).and_then(|argument| argument.range(ev)) {
        Some(range) if range.rows() != rows || range.cols() != cols => {
            let expanded = crate::formula::eval::Range {
                sheets: range.sheets,
                first_column: range.first_column,
                first_row: range.first_row,
                last_column: range.first_column.saturating_add(cols).saturating_sub(1),
                last_row: range.first_row.saturating_add(rows).saturating_sub(1),
            };
            into_array(ev.materialize(crate::formula::eval::Outcome::Range(expanded)))
        }
        _ => as_array(&cells(args, at, ev)),
    };
    if array.rows == rows && array.cols == cols {
        return Value::Array(array);
    }
    // A sum range the call states as a value rather than a reference cannot be read past what it
    // states, so the cells beyond it are empty.
    super::build(ev, (rows, cols), |_, row, column| {
        if row <= array.rows && column <= array.cols {
            array.get(row, column).clone()
        } else {
            Value::Empty
        }
    })
}

/// `COUNTIF(range, criterion)`
pub(super) fn countif(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &[1], ev, counted)
}

/// One criterion's count.
fn counted(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let range = as_array(&cells(args, 0, ev));
    let stated = value(args, 1, ev);
    if let Some(error) = stated.error() {
        return Value::Error(error);
    }
    let criterion = Criterion::parse(&stated);
    if !charge(ev, &range, &criterion) {
        return Value::Error(Error::Value);
    }
    let mut count = 0u32;
    for row in 1..=range.rows {
        for column in 1..=range.cols {
            if criterion.matches(range.get(row, column)) {
                count = count.saturating_add(1);
            }
        }
    }
    Value::Number(f64::from(count))
}

/// `SUMIFS(sum_range, criteria_range, criterion, ...)`
pub(super) fn sumifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &criteria_positions(args.len(), 2), ev, summed_if)
}

/// Every criterion's total at once.
fn summed_if(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let sums = as_array(&cells(args, 0, ev));
    let tests = match criteria_pairs(args, ev, 1) {
        Ok(tests) => tests,
        Err(error) => return error,
    };
    if !aligned(&tests, sums.rows, sums.cols) {
        return Value::Error(Error::Value);
    }
    if !charge_tests(ev, &tests) {
        return Value::Error(Error::Value);
    }
    let mut total = 0.0;
    for row in 1..=sums.rows {
        for column in 1..=sums.cols {
            if !tests
                .iter()
                .all(|(range, criterion)| criterion.matches(range.get(row, column)))
            {
                continue;
            }
            match sums.get(row, column) {
                Value::Number(number) => total += number,
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    Value::Number(total)
}

/// `COUNTIFS(criteria_range, criterion, ...)`
pub(super) fn countifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &criteria_positions(args.len(), 1), ev, counted_if)
}

/// Every criterion's count at once.
fn counted_if(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let tests = match criteria_pairs(args, ev, 0) {
        Ok(tests) => tests,
        Err(error) => return error,
    };
    let Some((first, _)) = tests.first() else {
        return Value::Error(Error::Value);
    };
    let shape = (first.rows, first.cols);
    if !aligned(&tests, shape.0, shape.1) {
        return Value::Error(Error::Value);
    }
    if !charge_tests(ev, &tests) {
        return Value::Error(Error::Value);
    }
    let mut count = 0u32;
    for row in 1..=shape.0 {
        for column in 1..=shape.1 {
            if tests
                .iter()
                .all(|(range, criterion)| criterion.matches(range.get(row, column)))
            {
                count = count.saturating_add(1);
            }
        }
    }
    Value::Number(f64::from(count))
}

/// The positions the criteria of an `…IFS` call stand at: every second one, from `first`.
fn criteria_positions(count: usize, first: usize) -> Vec<usize> {
    (first..count).step_by(2).collect()
}

/// Charge a `…IFS` call's walk over its criteria ranges, before it starts: every range's cells
/// against its own criterion.
fn charge_tests(ev: &mut Evaluator<'_>, tests: &[(Array, Criterion)]) -> bool {
    tests
        .iter()
        .all(|(range, criterion)| charge(ev, range, criterion))
}

/// Whether every criteria range has the shape of the range the call sums, averages or counts: Excel
/// answers `#VALUE!` for ranges that do not line up, rather than reading past the shorter one and
/// answering a number that looks computed.
fn aligned(tests: &[(Array, Criterion)], rows: u32, cols: u32) -> bool {
    tests
        .iter()
        .all(|(range, _)| range.rows == rows && range.cols == cols)
}

/// The criteria ranges and criteria of a `…IFS` call, read in pairs from `first`.
fn criteria_pairs(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    first: usize,
) -> Result<Vec<(Array, Criterion)>, Value> {
    if args.len() <= first {
        return Err(Value::Error(Error::Value));
    }
    let mut tests = Vec::new();
    let mut index = first;
    while index + 1 < args.len() {
        let range = as_array(&cells(args, index, ev));
        let stated = value(args, index + 1, ev);
        if let Some(error) = stated.error() {
            return Err(Value::Error(error));
        }
        tests.push((range, Criterion::parse(&stated)));
        index += 2;
    }
    if tests.is_empty() {
        return Err(Value::Error(Error::Value));
    }
    Ok(tests)
}

/// The sum and count of every number the arguments hold.
fn totals(args: &[Operand], ev: &mut Evaluator<'_>) -> (Result<f64, Value>, u32) {
    match super::aggregation(args, ev) {
        Ok(numbers) => (
            Ok(numbers.iter().sum()),
            u32::try_from(numbers.len()).unwrap_or(u32::MAX),
        ),
        Err(error) => (Err(error), 0),
    }
}

/// `MIN` and `MAX`, which answer zero when the arguments hold no number.
fn extremes(args: &[Operand], ev: &mut Evaluator<'_>, smallest: bool) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let answer = numbers.into_iter().reduce(|current, number| {
        if smallest {
            current.min(number)
        } else {
            current.max(number)
        }
    });
    Value::Number(answer.unwrap_or(0.0))
}

/// The variance of `numbers`, or `None` when they are too few for the kind asked for.
fn variance_of(numbers: &[f64], sample: bool) -> Option<f64> {
    let count = numbers.len();
    if count == 0 || (sample && count < 2) {
        return None;
    }
    let n = u32::try_from(count).map_or(f64::from(u32::MAX), f64::from);
    let mean = numbers.iter().sum::<f64>() / n;
    let sum = numbers
        .iter()
        .map(|number| (number - mean) * (number - mean))
        .sum::<f64>();
    Some(sum / if sample { n - 1.0 } else { n })
}

/// `STDEV` and `STDEV.S`: the sample standard deviation.
pub(super) fn stdev_s(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, true, false)
}

/// `STDEV.P` and `STDEVP`: the population standard deviation.
pub(super) fn stdev_p(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, false, false)
}

/// `STDEVA`: the sample standard deviation, text and logical values included.
pub(super) fn stdeva(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, true, true)
}

/// `STDEVPA`: the population standard deviation, text and logical values included.
pub(super) fn stdevpa(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, false, true)
}

/// The standard deviation the four `STDEV` spellings share.
fn deviation(args: &[Operand], ev: &mut Evaluator<'_>, sample: bool, include: bool) -> Value {
    let numbers = match read_numbers(args, ev, include) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    match variance_of(&numbers, sample) {
        Some(variance) => Value::Number(variance.sqrt()),
        None => Value::Error(Error::Div0),
    }
}

/// `VAR` and `VAR.S`: the sample variance.
pub(super) fn var_s(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    variance(args, ev, true, false)
}

/// `VAR.P` and `VARP`: the population variance.
pub(super) fn var_p(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    variance(args, ev, false, false)
}

/// `VARA`: the sample variance, text and logical values included.
pub(super) fn vara(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    variance(args, ev, true, true)
}

/// `VARPA`: the population variance, text and logical values included.
pub(super) fn varpa(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    variance(args, ev, false, true)
}

/// The variance the four `VAR` spellings share.
fn variance(args: &[Operand], ev: &mut Evaluator<'_>, sample: bool, include: bool) -> Value {
    let numbers = match read_numbers(args, ev, include) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    match variance_of(&numbers, sample) {
        Some(variance) => Value::Number(variance),
        None => Value::Error(Error::Div0),
    }
}

/// The numbers an `…A` or plain aggregation reads.
fn read_numbers(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    include: bool,
) -> Result<Vec<f64>, Value> {
    if include {
        super::aggregation_a(args, ev)
    } else {
        super::aggregation(args, ev)
    }
}

/// `MEDIAN(...)`
pub(super) fn median(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut values = match super::aggregation(args, ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if values.is_empty() {
        return Value::Error(Error::Num);
    }
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let middle = values.len() / 2;
    let answer = if values.len() % 2 == 1 {
        values[middle]
    } else {
        f64::midpoint(values[middle - 1], values[middle])
    };
    Value::Number(answer)
}

/// The value and count of every distinct number, in the order each first appears.
fn counts(numbers: &[f64]) -> Vec<(f64, u32)> {
    let mut counts: Vec<(f64, u32)> = Vec::new();
    for number in numbers {
        match counts
            .iter_mut()
            .find(|(value, _)| numbers::same(*value, *number))
        {
            Some((_, count)) => *count = count.saturating_add(1),
            None => counts.push((*number, 1)),
        }
    }
    counts
}

/// `MODE` and `MODE.SNGL`: the most frequent number, the lowest when several tie.
pub(super) fn mode_sngl(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let mut best: Option<(f64, u32)> = None;
    for (value, count) in counts(&numbers) {
        if count < 2 {
            continue;
        }
        best = Some(match best {
            None => (value, count),
            Some((_, current_count)) if count > current_count => (value, count),
            Some((current, current_count)) if count == current_count && value < current => {
                (value, count)
            }
            Some(best) => best,
        });
    }
    match best {
        Some((value, _)) => Value::Number(value),
        None => Value::Error(Error::Na),
    }
}

/// `MODE.MULT(...)`: every most frequent number, in ascending order.
pub(super) fn mode_mult(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let counts = counts(&numbers);
    let Some(highest) = counts.iter().map(|(_, count)| *count).max() else {
        return Value::Error(Error::Na);
    };
    if highest < 2 {
        return Value::Error(Error::Na);
    }
    let mut modes: Vec<f64> = counts
        .iter()
        .filter(|(_, count)| *count == highest)
        .map(|(value, _)| *value)
        .collect();
    modes.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let rows = u32::try_from(modes.len()).unwrap_or(1);
    super::build(ev, (rows, 1), |_, row, _| {
        Value::Number(modes[usize::try_from(row - 1).unwrap_or(0)])
    })
}

/// `LARGE(array, k)`
pub(super) fn large(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extreme(args, ev, true)
}

/// `SMALL(array, k)`
pub(super) fn small(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extreme(args, ev, false)
}

/// `LARGE` and `SMALL`, which differ in which end they count from.
fn extreme(args: &[Operand], ev: &mut Evaluator<'_>, largest: bool) -> Value {
    super::lift_over(args, &[1], ev, |args, ev| at_rank(args, ev, largest))
}

/// The one rank of one list.
fn at_rank(args: &[Operand], ev: &mut Evaluator<'_>, largest: bool) -> Value {
    let mut values = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let k = match super::number(args, 1, ev) {
        Ok(k) => k,
        Err(error) => return error,
    };
    let k = super::whole(k);
    if values.is_empty() || k < 1 || k > i64::try_from(values.len()).unwrap_or(0) {
        return Value::Error(Error::Num);
    }
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let index = if largest {
        values.len().saturating_sub(usize::try_from(k).unwrap_or(1))
    } else {
        usize::try_from(k).unwrap_or(1).saturating_sub(1)
    };
    Value::Number(values.get(index).copied().unwrap_or(0.0))
}

/// `RANK` and `RANK.EQ`: the rank of a number within a range.
pub(super) fn rank_eq(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rank(args, ev, false)
}

/// `RANK.AVG`: the rank of a number, ties sharing the average of their ranks.
pub(super) fn rank_avg(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rank(args, ev, true)
}

/// `RANK`'s two spellings, which differ only in how they place a tie.
fn rank(args: &[Operand], ev: &mut Evaluator<'_>, average: bool) -> Value {
    super::lift_over(args, &[0], ev, |args, ev| ranked(args, ev, average))
}

/// One number's rank in one list.
fn ranked(args: &[Operand], ev: &mut Evaluator<'_>, average: bool) -> Value {
    if args.len() < 2 {
        return Value::Error(Error::Value);
    }
    let target = match super::number(args, 0, ev) {
        Ok(target) => target,
        Err(error) => return error,
    };
    // Only the second argument is the list ranked; the third is the order, not another value.
    let values = match super::aggregation(&args[1..2], ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let ascending = match number_or(args, 2, 0.0, ev) {
        Ok(order) => order != 0.0,
        Err(error) => return error,
    };
    let mut found = false;
    let mut better = 0u32;
    let mut ties = 0u32;
    for value in &values {
        if numbers::same(*value, target) {
            found = true;
            ties = ties.saturating_add(1);
        } else {
            let before = if ascending {
                *value < target
            } else {
                *value > target
            };
            if before {
                better = better.saturating_add(1);
            }
        }
    }
    if !found {
        return Value::Error(Error::Na);
    }
    let rank = f64::from(better.saturating_add(1));
    Value::Number(if average {
        rank + f64::from(ties.saturating_sub(1)) / 2.0
    } else {
        rank
    })
}

/// The percentile `k` of `numbers`, by the inclusive or exclusive definition.
fn percentile(numbers: &[f64], k: f64, exclusive: bool) -> Option<f64> {
    let mut values = numbers.to_vec();
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let count = values.len();
    if count == 0 || !k.is_finite() {
        return None;
    }
    let n = u32::try_from(count).map_or(f64::from(u32::MAX), f64::from);
    if exclusive {
        if !(k > 0.0 && k < 1.0) {
            return None;
        }
        let position = k * (n + 1.0);
        if position < 1.0 || position > n {
            return None;
        }
        let lower = position.floor();
        let fraction = position - lower;
        let index = usize::try_from(super::whole(lower)).ok()?;
        let first = *values.get(index.checked_sub(1)?)?;
        if fraction == 0.0 {
            return Some(first);
        }
        let second = *values.get(index)?;
        return Some(first + (second - first) * fraction);
    }
    if !(0.0..=1.0).contains(&k) {
        return None;
    }
    if count == 1 {
        return Some(values[0]);
    }
    let position = k * (n - 1.0);
    let lower = position.floor();
    let fraction = position - lower;
    let index = usize::try_from(super::whole(lower)).ok()?;
    let first = *values.get(index)?;
    if fraction == 0.0 {
        return Some(first);
    }
    let second = *values.get(index.checked_add(1)?)?;
    Some(first + (second - first) * fraction)
}

/// `PERCENTILE` and `PERCENTILE.INC`
pub(super) fn percentile_inc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    percentile_fn(args, ev, false)
}

/// `PERCENTILE.EXC`
pub(super) fn percentile_exc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    percentile_fn(args, ev, true)
}

/// `PERCENTILE`'s two spellings.
fn percentile_fn(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    super::lift_over(args, &[1], ev, |args, ev| {
        at_percentile(args, ev, exclusive)
    })
}

/// One percentile of one list.
fn at_percentile(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    let numbers = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let k = match super::number(args, 1, ev) {
        Ok(k) => k,
        Err(error) => return error,
    };
    match percentile(&numbers, k, exclusive) {
        Some(answer) => Value::Number(answer),
        None => Value::Error(Error::Num),
    }
}

/// `QUARTILE` and `QUARTILE.INC`
pub(super) fn quartile_inc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    quartile(args, ev, false)
}

/// `QUARTILE.EXC`
pub(super) fn quartile_exc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    quartile(args, ev, true)
}

/// `QUARTILE`'s two spellings.
fn quartile(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    super::lift_over(args, &[1], ev, |args, ev| at_quartile(args, ev, exclusive))
}

/// One quartile of one list.
fn at_quartile(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    let numbers = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let quart = match super::number(args, 1, ev) {
        Ok(quart) => quart,
        Err(error) => return error,
    };
    let quart = super::whole(quart);
    if !(0..=4).contains(&quart) {
        return Value::Error(Error::Num);
    }
    match percentile(
        &numbers,
        f64::from(u32::try_from(quart).unwrap_or(0)) / 4.0,
        exclusive,
    ) {
        Some(answer) => Value::Number(answer),
        None => Value::Error(Error::Num),
    }
}

/// `PERCENTRANK` and `PERCENTRANK.INC`
pub(super) fn percentrank_inc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    percentrank(args, ev, false)
}

/// `PERCENTRANK.EXC`
pub(super) fn percentrank_exc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    percentrank(args, ev, true)
}

/// `PERCENTRANK`'s two spellings.
fn percentrank(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    super::lift_over(args, &[1], ev, |args, ev| {
        at_percentrank(args, ev, exclusive)
    })
}

/// One number's percentile rank in one list.
fn at_percentrank(args: &[Operand], ev: &mut Evaluator<'_>, exclusive: bool) -> Value {
    let mut values = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let target = match super::number(args, 1, ev) {
        Ok(target) => target,
        Err(error) => return error,
    };
    let significance = match number_or(args, 2, 3.0, ev) {
        Ok(significance) if significance >= 1.0 => super::whole(significance),
        Ok(_) => return Value::Error(Error::Num),
        Err(error) => return error,
    };
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let Some(first) = values.first().copied() else {
        return Value::Error(Error::Num);
    };
    let Some(last) = values.last().copied() else {
        return Value::Error(Error::Num);
    };
    if target < first || target > last {
        return Value::Error(Error::Na);
    }
    let count = values.len();
    if count == 1 {
        return Value::Number(1.0);
    }
    let n = u32::try_from(count).map_or(f64::from(u32::MAX), f64::from);
    let mut rank = 1.0;
    for (index, pair) in values.windows(2).enumerate() {
        let (low, high) = (pair[0], pair[1]);
        if target >= low && target <= high {
            let fraction = if numbers::same(low, high) {
                0.0
            } else {
                (target - low) / (high - low)
            };
            let position = u32::try_from(index).map_or(0.0, f64::from);
            rank = if exclusive {
                (position + 1.0 + fraction) / (n + 1.0)
            } else {
                (position + fraction) / (n - 1.0)
            };
            break;
        }
    }
    if numbers::same(target, last) {
        rank = if exclusive { n / (n + 1.0) } else { 1.0 };
    }
    let factor = 10f64.powi(i32::try_from(significance).unwrap_or(3));
    Value::Number((rank * factor).trunc() / factor)
}

/// The means and deviations a correlation needs.
struct Spread {
    mean_x: f64,
    mean_y: f64,
    sum_xx: f64,
    sum_yy: f64,
    sum_xy: f64,
    count: usize,
}

/// The spread of a set of pairs, or `None` when there are none.
#[expect(
    clippy::similar_names,
    reason = "the sums of squares and the cross-product are named for the pair they are taken over"
)]
fn spread(pairs: &[(f64, f64)]) -> Option<Spread> {
    if pairs.is_empty() {
        return None;
    }
    let count = u32::try_from(pairs.len()).map_or(f64::from(u32::MAX), f64::from);
    let mean_x = pairs.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = pairs.iter().map(|(_, y)| y).sum::<f64>() / count;
    let mut sum_xx = 0.0;
    let mut sum_yy = 0.0;
    let mut sum_xy = 0.0;
    for (x, y) in pairs {
        sum_xx += (x - mean_x) * (x - mean_x);
        sum_yy += (y - mean_y) * (y - mean_y);
        sum_xy += (x - mean_x) * (y - mean_y);
    }
    Some(Spread {
        mean_x,
        mean_y,
        sum_xx,
        sum_yy,
        sum_xy,
        count: pairs.len(),
    })
}

/// The correlation two ranges share.
fn correlation(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let pairs = match super::pairs(args, ev, 0, 1) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    let denominator = (spread.sum_xx * spread.sum_yy).sqrt();
    if denominator == 0.0 || !denominator.is_finite() {
        return Value::Error(Error::Div0);
    }
    Value::Number(spread.sum_xy / denominator)
}

/// `CORREL(array1, array2)`
pub(super) fn correl(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    correlation(args, ev)
}

/// `PEARSON(array1, array2)`, which is `CORREL` under another name.
pub(super) fn pearson(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    correlation(args, ev)
}

/// `COVARIANCE.P(array1, array2)`
pub(super) fn covariance_p(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    covariance(args, ev, false)
}

/// `COVARIANCE.S(array1, array2)`
pub(super) fn covariance_s(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    covariance(args, ev, true)
}

/// `COVARIANCE`'s two spellings.
fn covariance(args: &[Operand], ev: &mut Evaluator<'_>, sample: bool) -> Value {
    let pairs = match super::pairs(args, ev, 0, 1) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    let divisor = if sample {
        if spread.count < 2 {
            return Value::Error(Error::Div0);
        }
        u32::try_from(spread.count).map_or(f64::from(u32::MAX), f64::from) - 1.0
    } else {
        u32::try_from(spread.count).map_or(f64::from(u32::MAX), f64::from)
    };
    Value::Number(spread.sum_xy / divisor)
}

/// `SLOPE(known_y, known_x)`
pub(super) fn slope(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    // The pairs are read as (x, y) so the slope's numerator is the x deviation times the y one.
    let pairs = match super::pairs(args, ev, 1, 0) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    if spread.sum_xx == 0.0 {
        return Value::Error(Error::Div0);
    }
    Value::Number(spread.sum_xy / spread.sum_xx)
}

/// `INTERCEPT(known_y, known_x)`
pub(super) fn intercept(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let pairs = match super::pairs(args, ev, 1, 0) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    if spread.sum_xx == 0.0 {
        return Value::Error(Error::Div0);
    }
    let slope = spread.sum_xy / spread.sum_xx;
    Value::Number(spread.mean_y - slope * spread.mean_x)
}

/// `RSQ(known_y, known_x)`
pub(super) fn rsq(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let pairs = match super::pairs(args, ev, 1, 0) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    let denominator = spread.sum_xx * spread.sum_yy;
    if denominator == 0.0 {
        return Value::Error(Error::Div0);
    }
    Value::Number((spread.sum_xy * spread.sum_xy) / denominator)
}

/// `FORECAST` and `FORECAST.LINEAR`
pub(super) fn forecast(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let x = match super::number(args, 0, ev) {
        Ok(x) => x,
        Err(error) => return error,
    };
    let pairs = match super::pairs(args, ev, 2, 1) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    let Some(spread) = spread(&pairs) else {
        return Value::Error(Error::Div0);
    };
    if spread.sum_xx == 0.0 {
        return Value::Error(Error::Div0);
    }
    let slope = spread.sum_xy / spread.sum_xx;
    let intercept = spread.mean_y - slope * spread.mean_x;
    Value::Number(intercept + slope * x)
}

/// `GEOMEAN(...)`
pub(super) fn geomean(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() || numbers.iter().any(|number| *number <= 0.0) {
        return Value::Error(Error::Num);
    }
    let count = u32::try_from(numbers.len()).map_or(f64::from(u32::MAX), f64::from);
    let mean = numbers.iter().map(|number| number.ln()).sum::<f64>() / count;
    Value::Number(mean.exp())
}

/// `HARMEAN(...)`
pub(super) fn harmean(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() || numbers.iter().any(|number| *number <= 0.0) {
        return Value::Error(Error::Num);
    }
    let count = u32::try_from(numbers.len()).map_or(f64::from(u32::MAX), f64::from);
    let reciprocal = numbers.iter().map(|number| 1.0 / number).sum::<f64>();
    Value::Number(count / reciprocal)
}

/// `DEVSQ(...)`
pub(super) fn devsq(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() {
        return Value::Error(Error::Num);
    }
    let count = u32::try_from(numbers.len()).map_or(f64::from(u32::MAX), f64::from);
    let mean = numbers.iter().sum::<f64>() / count;
    let sum = numbers
        .iter()
        .map(|number| (number - mean) * (number - mean))
        .sum::<f64>();
    Value::Number(sum)
}

/// `AVEDEV(...)`
pub(super) fn avedev(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() {
        return Value::Error(Error::Num);
    }
    let count = u32::try_from(numbers.len()).map_or(f64::from(u32::MAX), f64::from);
    let mean = numbers.iter().sum::<f64>() / count;
    let sum = numbers
        .iter()
        .map(|number| (number - mean).abs())
        .sum::<f64>();
    Value::Number(sum / count)
}

/// `AVERAGEIF(range, criterion, [average_range])`
pub(super) fn averageif(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &[1], ev, averaged)
}

/// One criterion's average.
fn averaged(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let range = as_array(&cells(args, 0, ev));
    let stated = value(args, 1, ev);
    if let Some(error) = stated.error() {
        return Value::Error(error);
    }
    let criterion = Criterion::parse(&stated);
    let averages = if given(args, 2) {
        as_array(&summed_range(args, 2, range.rows, range.cols, ev))
    } else {
        range.clone()
    };
    if !charge(ev, &range, &criterion) {
        return Value::Error(Error::Value);
    }
    let mut total = 0.0;
    let mut count = 0u32;
    for row in 1..=range.rows {
        for column in 1..=range.cols {
            if !criterion.matches(range.get(row, column)) {
                continue;
            }
            match averages.get(row, column) {
                Value::Number(number) => {
                    total += number;
                    count = count.saturating_add(1);
                }
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    if count == 0 {
        return Value::Error(Error::Div0);
    }
    Value::Number(total / f64::from(count))
}

/// `AVERAGEIFS(average_range, criteria_range, criterion, ...)`
pub(super) fn averageifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    super::lift_over(args, &criteria_positions(args.len(), 2), ev, averaged_if)
}

/// Every criterion's average at once.
fn averaged_if(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let averages = as_array(&cells(args, 0, ev));
    let tests = match criteria_pairs(args, ev, 1) {
        Ok(tests) => tests,
        Err(error) => return error,
    };
    if !aligned(&tests, averages.rows, averages.cols) {
        return Value::Error(Error::Value);
    }
    if !charge_tests(ev, &tests) {
        return Value::Error(Error::Value);
    }
    let mut total = 0.0;
    let mut count = 0u32;
    for row in 1..=averages.rows {
        for column in 1..=averages.cols {
            if !tests
                .iter()
                .all(|(range, criterion)| criterion.matches(range.get(row, column)))
            {
                continue;
            }
            match averages.get(row, column) {
                Value::Number(number) => {
                    total += number;
                    count = count.saturating_add(1);
                }
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    if count == 0 {
        return Value::Error(Error::Div0);
    }
    Value::Number(total / f64::from(count))
}

/// `MAXIFS(max_range, criteria_range, criterion, ...)`
pub(super) fn maxifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    conditional_extreme(args, ev, false)
}

/// `MINIFS(min_range, criteria_range, criterion, ...)`
pub(super) fn minifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    conditional_extreme(args, ev, true)
}

/// `MAXIFS` and `MINIFS`.
fn conditional_extreme(args: &[Operand], ev: &mut Evaluator<'_>, smallest: bool) -> Value {
    super::lift_over(args, &criteria_positions(args.len(), 2), ev, |args, ev| {
        conditioned(args, ev, smallest)
    })
}

/// One criterion's extreme.
fn conditioned(args: &[Operand], ev: &mut Evaluator<'_>, smallest: bool) -> Value {
    let values = as_array(&cells(args, 0, ev));
    let tests = match criteria_pairs(args, ev, 1) {
        Ok(tests) => tests,
        Err(error) => return error,
    };
    if !aligned(&tests, values.rows, values.cols) {
        return Value::Error(Error::Value);
    }
    if !charge_tests(ev, &tests) {
        return Value::Error(Error::Value);
    }
    let mut answer: Option<f64> = None;
    for row in 1..=values.rows {
        for column in 1..=values.cols {
            if !tests
                .iter()
                .all(|(range, criterion)| criterion.matches(range.get(row, column)))
            {
                continue;
            }
            match values.get(row, column) {
                Value::Number(number) => {
                    answer = Some(match answer {
                        None => *number,
                        Some(current) if smallest => current.min(*number),
                        Some(current) => current.max(*number),
                    });
                }
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    Value::Number(answer.unwrap_or(0.0))
}

/// `COUNTBLANK(range)`
pub(super) fn countblank(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = cells(args, 0, ev);
    let mut count = 0u32;
    for cell in flat(&value) {
        match cell {
            // An error is not blank, so it is not counted; nothing in the range is the answer.
            Value::Empty => count = count.saturating_add(1),
            Value::Text(text) if text.is_empty() => count = count.saturating_add(1),
            _ => {}
        }
    }
    Value::Number(f64::from(count))
}

/// `FREQUENCY(data_array, bins_array)`
pub(super) fn frequency(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let data = as_array(&cells(args, 0, ev));
    let bins = as_array(&cells(args, 1, ev));
    let mut bounds: Vec<f64> = Vec::new();
    for bin in &bins.cells {
        match bin {
            Value::Number(number) => bounds.push(*number),
            Value::Error(error) => return Value::Error(*error),
            _ => bounds.push(0.0),
        }
    }
    if bounds.is_empty() {
        return Value::Error(Error::Na);
    }
    let mut counts = vec![0u32; bounds.len().saturating_add(1)];
    // One comparison per data cell and bin, which a crafted pair of million-cell arguments makes a
    // trillion: the walk is charged before it starts, as `SEARCH` charges its own.
    let steps = u64::try_from(data.cells.len())
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::try_from(bounds.len()).unwrap_or(u64::MAX));
    if !ev.spend(steps) {
        return Value::Error(Error::Value);
    }
    for cell in &data.cells {
        match cell {
            Value::Number(number) => {
                let mut placed = false;
                for (index, bound) in bounds.iter().enumerate() {
                    if number <= bound {
                        counts[index] = counts[index].saturating_add(1);
                        placed = true;
                        break;
                    }
                }
                if !placed && let Some(last) = counts.last_mut() {
                    *last = last.saturating_add(1);
                }
            }
            Value::Error(error) => return Value::Error(*error),
            _ => {}
        }
    }
    let rows = u32::try_from(counts.len()).unwrap_or(1);
    super::build(ev, (rows, 1), |_, row, _| {
        Value::Number(f64::from(counts[usize::try_from(row - 1).unwrap_or(0)]))
    })
}
