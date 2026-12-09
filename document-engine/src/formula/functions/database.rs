//! The database functions: one aggregate over the rows of a table that satisfy a criteria range.
//!
//! A database is a range whose first row names its fields and whose other rows hold the records.
//! A criteria range is the same shape: its first row names fields and each later row is one set of
//! conditions, so several conditions in a row must all hold and several rows are alternatives.
//! The conditions themselves are read by [`Criterion`](crate::formula::criteria::Criterion), which
//! owns the one reading of `">5"`, `"a*"` and the rest.

use super::{as_array, cells};
use crate::formula::Error;
use crate::formula::Value;
use crate::formula::criteria::Criterion;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;

/// One database: its field names and its records.
struct Database {
    /// The field names, lower-cased as a workbook matches its own names.
    names: Vec<String>,
    /// The records, one `Vec` per row.
    rows: Vec<Vec<Value>>,
}

/// One criteria row: the field and the condition it states.
type Conditions = Vec<(usize, Criterion)>;

/// The database a call names.
fn read_database(args: &[Operand], ev: &mut Evaluator<'_>) -> Option<Database> {
    let array = as_array(&cells(args, 0, ev));
    if array.rows < 1 {
        return None;
    }
    let names: Vec<String> = (1..=array.cols)
        .map(|column| {
            crate::formula::eval::text_of(array.get(1, column))
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        })
        .collect();
    let mut rows = Vec::new();
    for row in 2..=array.rows {
        rows.push(
            (1..=array.cols)
                .map(|column| array.get(row, column).clone())
                .collect(),
        );
    }
    Some(Database { names, rows })
}

/// The index of the field a `field` argument names.
fn field_index(database: &Database, field: &Value) -> Option<usize> {
    match field {
        Value::Number(number) => {
            let index = super::whole(*number);
            if index < 1 || index > i64::try_from(database.names.len()).unwrap_or(0) {
                return None;
            }
            usize::try_from(index - 1).ok()
        }
        Value::Text(text) => {
            let wanted = text.trim().to_lowercase();
            database.names.iter().position(|name| *name == wanted)
        }
        _ => None,
    }
}

/// The criteria a call names: one set of conditions per criteria row.
fn read_criteria(args: &[Operand], ev: &mut Evaluator<'_>, database: &Database) -> Vec<Conditions> {
    let array = as_array(&cells(args, 2, ev));
    let mut rows = Vec::new();
    for row in 2..=array.rows {
        let mut conditions = Conditions::new();
        for column in 1..=array.cols {
            let name = crate::formula::eval::text_of(array.get(1, column))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let Some(field) = database.names.iter().position(|field| *field == name) else {
                continue;
            };
            let criterion = array.get(row, column);
            if matches!(criterion, Value::Empty)
                || matches!(criterion, Value::Text(text) if text.trim().is_empty())
            {
                continue;
            }
            conditions.push((field, Criterion::parse(criterion)));
        }
        rows.push(conditions);
    }
    rows
}

/// The records that satisfy the criteria.
fn matching<'a>(database: &'a Database, criteria: &[Conditions]) -> Vec<&'a Vec<Value>> {
    if criteria.is_empty() {
        return database.rows.iter().collect();
    }
    database
        .rows
        .iter()
        .filter(|row| {
            criteria.iter().any(|conditions| {
                conditions.iter().all(|(field, criterion)| {
                    row.get(*field).is_some_and(|cell| criterion.matches(cell))
                })
            })
        })
        .collect()
}

/// Charge the walk [`matching`] makes, before it starts: every record is compared against every
/// condition, at what comparing the two costs, so a crafted pattern is uncomputed rather than run
/// for hours.
fn charge_matching(ev: &mut Evaluator<'_>, database: &Database, criteria: &[Conditions]) -> bool {
    let steps = database.rows.iter().fold(0u64, |total, row| {
        criteria
            .iter()
            .flatten()
            .fold(total, |sum, (field, criterion)| {
                sum.saturating_add(row.get(*field).map_or(1, |cell| criterion.cost(cell)))
            })
    });
    ev.spend(steps)
}

/// The field a call names, and the database and criteria it reads.
fn setup(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
) -> Result<(Database, usize, Vec<Conditions>), Value> {
    if args.len() < 3 {
        return Err(Value::Error(Error::Value));
    }
    let Some(database) = read_database(args, ev) else {
        return Err(Value::Error(Error::Value));
    };
    let field = super::value(args, 1, ev);
    let Some(field) = field_index(&database, &field) else {
        return Err(Value::Error(Error::Value));
    };
    let criteria = read_criteria(args, ev, &database);
    if !charge_matching(ev, &database, &criteria) {
        return Err(Value::Error(Error::Value));
    }
    Ok((database, field, criteria))
}

/// The numbers a field holds among the matching records.
fn field_numbers(
    database: &Database,
    field: usize,
    criteria: &[Conditions],
) -> Result<Vec<f64>, Value> {
    let mut numbers = Vec::new();
    for row in matching(database, criteria) {
        match row.get(field) {
            Some(Value::Number(number)) => numbers.push(*number),
            Some(Value::Error(error)) => return Err(Value::Error(*error)),
            _ => {}
        }
    }
    Ok(numbers)
}

/// `DSUM(database, field, criteria)`
pub(super) fn dsum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    match field_numbers(&database, field, &criteria) {
        Ok(numbers) => Value::Number(numbers.iter().sum::<f64>()),
        Err(error) => error,
    }
}

/// `DAVERAGE(database, field, criteria)`
pub(super) fn daverage(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    match field_numbers(&database, field, &criteria) {
        Ok(numbers) if numbers.is_empty() => Value::Error(Error::Div0),
        Ok(numbers) => {
            let count = u32::try_from(numbers.len()).map_or(f64::from(u32::MAX), f64::from);
            Value::Number(numbers.iter().sum::<f64>() / count)
        }
        Err(error) => error,
    }
}

/// `DCOUNT(database, field, criteria)`
pub(super) fn dcount(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    match field_numbers(&database, field, &criteria) {
        Ok(numbers) => Value::Number(f64::from(u32::try_from(numbers.len()).unwrap_or(u32::MAX))),
        Err(error) => error,
    }
}

/// `DCOUNTA(database, field, criteria)`
pub(super) fn dcounta(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    let mut count = 0u32;
    for row in matching(&database, &criteria) {
        match row.get(field) {
            Some(Value::Empty) | None => {}
            Some(Value::Error(error)) => return Value::Error(*error),
            Some(_) => count = count.saturating_add(1),
        }
    }
    Value::Number(f64::from(count))
}

/// `DGET(database, field, criteria)`
pub(super) fn dget(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    let rows = matching(&database, &criteria);
    match rows.as_slice() {
        [] => Value::Error(Error::Value),
        [row] => row.get(field).cloned().unwrap_or(Value::Empty),
        _ => Value::Error(Error::Num),
    }
}

/// `DMAX(database, field, criteria)`
pub(super) fn dmax(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extreme(args, ev, false)
}

/// `DMIN(database, field, criteria)`
pub(super) fn dmin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    extreme(args, ev, true)
}

/// `DMAX` and `DMIN`.
fn extreme(args: &[Operand], ev: &mut Evaluator<'_>, smallest: bool) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    match field_numbers(&database, field, &criteria) {
        Ok(numbers) => {
            let answer = numbers
                .into_iter()
                .fold(None, |current: Option<f64>, number| {
                    Some(match current {
                        None => number,
                        Some(current) if smallest => current.min(number),
                        Some(current) => current.max(number),
                    })
                });
            Value::Number(answer.unwrap_or(0.0))
        }
        Err(error) => error,
    }
}

/// `DPRODUCT(database, field, criteria)`
pub(super) fn dproduct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    match field_numbers(&database, field, &criteria) {
        Ok(numbers) if numbers.is_empty() => Value::Number(0.0),
        Ok(numbers) => Value::Number(numbers.iter().product::<f64>()),
        Err(error) => error,
    }
}

/// `DSTDEV(database, field, criteria)`
pub(super) fn dstdev(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, true, true)
}

/// `DSTDEVP(database, field, criteria)`
pub(super) fn dstdevp(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, false, true)
}

/// `DVAR(database, field, criteria)`
pub(super) fn dvar(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, true, false)
}

/// `DVARP(database, field, criteria)`
pub(super) fn dvarp(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    deviation(args, ev, false, false)
}

/// The standard deviation or variance of a field's numbers.
fn deviation(args: &[Operand], ev: &mut Evaluator<'_>, sample: bool, root: bool) -> Value {
    let (database, field, criteria) = match setup(args, ev) {
        Ok(parts) => parts,
        Err(error) => return error,
    };
    let numbers = match field_numbers(&database, field, &criteria) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let count = numbers.len();
    if count == 0 || (sample && count < 2) {
        return Value::Error(Error::Div0);
    }
    let n = u32::try_from(count).map_or(f64::from(u32::MAX), f64::from);
    let mean = numbers.iter().sum::<f64>() / n;
    let sum = numbers
        .iter()
        .map(|number| (number - mean) * (number - mean))
        .sum::<f64>();
    let variance = sum / if sample { n - 1.0 } else { n };
    Value::Number(if root { variance.sqrt() } else { variance })
}
