//! Choice and inspection: `IF` and its kin, the logical connectives, the `IS…` family and the
//! workbook's own facts (`CELL`, `INFO`, `SHEET`, `SHEETS`).
//!
//! The functions that choose what to evaluate — `IF`, `IFERROR`, `IFS`, `LET`, `CHOOSE`, `ISREF` and
//! `ISFORMULA` — read their arguments as expressions ([`Operand::expression`]), so a branch a
//! condition does not take is never evaluated: a formula whose other branch would be circular or
//! uncomputed still answers. `SWITCH` is not one of them: every case is compared with the
//! expression, so every case and its value is read, as the reference reads them. `IF` with an array
//! condition evaluates both branches and broadcasts the choice over the shape, which is what Excel's
//! dynamic arrays do, and a branch that is itself a range is read as a value, so it spills rather
//! than intersecting to its first cell.
//!
//! `LET` binds names on the evaluator and puts the bindings back when it is done, so a name is
//! visible only inside the expression that declared it and an inner binding shadows an outer one.

use super::{flat, logical, value};
use crate::formula::Error;
use crate::formula::Uncomputed;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::formula::eval::Outcome;
use crate::formula::eval::logical_of;

/// `IF(condition, then, [otherwise])`
pub(super) fn if_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let condition = super::cells(args, 0, ev);
    if matches!(condition, Value::Array(_)) {
        // An array condition takes both branches and chooses per element, which is what Excel's
        // dynamic arrays do; a scalar condition takes only the branch it chooses.
        let then = args
            .get(1)
            .map_or(Value::Bool(true), |argument| argument.array(ev));
        let otherwise = args
            .get(2)
            .map_or(Value::Bool(false), |argument| argument.array(ev));
        return super::broadcast(
            &[condition, then, otherwise],
            ev,
            |cells, _| match logical_of(cells[0]) {
                Ok(true) => cells[1].clone(),
                Ok(false) => cells[2].clone(),
                Err(error) => Value::Error(error),
            },
        );
    }
    // A scalar condition takes one branch and never evaluates the other, and the branch it takes is
    // read as a value: a range branch spills rather than intersecting to its first cell.
    match logical_of(&condition) {
        Ok(true) => args
            .get(1)
            .map_or(Value::Bool(true), |argument| argument.array(ev)),
        Ok(false) => args
            .get(2)
            .map_or(Value::Bool(false), |argument| argument.array(ev)),
        Err(error) => Value::Error(error),
    }
}

/// `IFERROR(value, otherwise)`
pub(super) fn iferror(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    fallback(args, ev, |value| value.error().is_some())
}

/// `IFNA(value, otherwise)`
pub(super) fn ifna(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    fallback(args, ev, |value| value.error() == Some(Error::Na))
}

/// `IFERROR` and `IFNA`: the value, or the otherwise-branch where the value is the error the
/// function catches. The branch is read only where it answers, and as a value, so a range branch
/// spills rather than intersecting to its first cell.
fn fallback(args: &[Operand], ev: &mut Evaluator<'_>, catches: fn(&Value) -> bool) -> Value {
    let tested = super::cells(args, 0, ev);
    if matches!(tested, Value::Array(_)) {
        let otherwise = args
            .get(1)
            .map_or(Value::Empty, |argument| argument.array(ev));
        return super::broadcast(&[tested, otherwise], ev, |cells, _| {
            if catches(cells[0]) {
                cells[1].clone()
            } else {
                cells[0].clone()
            }
        });
    }
    if catches(&tested) {
        return args
            .get(1)
            .map_or(Value::Empty, |argument| argument.array(ev));
    }
    tested
}

/// `IFS(condition, value, ...)`
pub(super) fn ifs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut index = 0;
    while index + 1 < args.len() {
        let condition = args[index].array(ev);
        if matches!(condition, Value::Array(_)) {
            return ifs_over(args, ev, index, &condition);
        }
        match logical_of(&condition) {
            Ok(true) => return args[index + 1].array(ev),
            Ok(false) => index += 2,
            Err(error) => return Value::Error(error),
        }
    }
    Value::Error(Error::Na)
}

/// `IFS` from the first condition that is an array: every condition from there on and every value
/// is read as a value, and each element takes the value of its first true condition.
fn ifs_over(args: &[Operand], ev: &mut Evaluator<'_>, first: usize, condition: &Value) -> Value {
    let mut values = Vec::new();
    let mut index = first;
    while index + 1 < args.len() {
        values.push(if index == first {
            condition.clone()
        } else {
            args[index].array(ev)
        });
        values.push(args[index + 1].array(ev));
        index += 2;
    }
    super::broadcast(&values, ev, |cells, _| {
        for pair in cells.chunks(2) {
            match logical_of(pair[0]) {
                Ok(true) => return pair[1].clone(),
                Ok(false) => {}
                Err(error) => return Value::Error(error),
            }
        }
        Value::Error(Error::Na)
    })
}

/// `SWITCH(expression, case, value, ..., [otherwise])`
pub(super) fn switch(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Error(Error::Value);
    }
    // Every argument is read, because each case is compared with the expression and a value stands
    // beside the case that chose it: a case that is an array lifts the choice exactly as an array
    // expression does.
    let values: Vec<Value> = args.iter().map(|argument| argument.array(ev)).collect();
    if values.iter().any(|value| matches!(value, Value::Array(_))) {
        return super::broadcast(&values, ev, |cells, _| chosen_case(cells));
    }
    let cells: Vec<&Value> = values.iter().collect();
    chosen_case(&cells)
}

/// The value a `SWITCH` element takes: the first case its expression equals, or the default.
fn chosen_case(cells: &[&Value]) -> Value {
    let tested = cells[0];
    // An error in the expression is the answer, as it is for `IF` and every other function that
    // reads its argument: no case can equal an error.
    if let Some(error) = tested.error() {
        return Value::Error(error);
    }
    let mut index = 1;
    while index + 1 < cells.len() {
        if crate::formula::eval::compare_values(tested, cells[index])
            == Some(std::cmp::Ordering::Equal)
        {
            return cells[index + 1].clone();
        }
        index += 2;
    }
    if index < cells.len() {
        return cells[index].clone();
    }
    Value::Error(Error::Na)
}

/// `LET(name, value, ..., calculation)`
///
/// A name takes the value the call gives it: a range binding is the range, so `SUM(r)` sums all of
/// it, and the calculation answers what it answers — an array included, which is what spills.
pub(super) fn let_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    // A name/value pair and then the calculation: an argument list that does not end in a
    // calculation is not a call Excel reads as a value.
    if args.len() < 3 || args.len().is_multiple_of(2) {
        return Value::Error(Error::Value);
    }
    let mark = ev.mark();
    let mut index = 0;
    while index + 1 < args.len() {
        let Some(crate::formula::ast::Expr::Name(name)) = args[index].expression() else {
            ev.restore(mark);
            return Value::Error(Error::Value);
        };
        let name = name.clone();
        let bound = args[index + 1].outcome(ev);
        if let Outcome::Value(Value::Error(error)) = &bound {
            ev.restore(mark);
            return Value::Error(*error);
        }
        ev.bind(&name, bound);
        index += 2;
    }
    let result = args[args.len() - 1].array(ev);
    ev.restore(mark);
    result
}

/// `AND(...)`
pub(super) fn and(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    connect(args, ev, true)
}

/// `OR(...)`
pub(super) fn or(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    connect(args, ev, false)
}

/// `NOT(value)`
pub(super) fn not(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match logical(args, 0, ev) {
        Ok(value) => Value::Bool(!value),
        Err(error) => error,
    }
}

/// `AND` and `OR`: the logical values among the arguments, and nothing else.
fn connect(args: &[Operand], ev: &mut Evaluator<'_>, every: bool) -> Value {
    let mut seen = false;
    let mut answer = every;
    for argument in args {
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Value::Error(error);
        }
        for cell in flat(&value) {
            match cell {
                Value::Bool(value) => {
                    seen = true;
                    answer = if every {
                        answer && *value
                    } else {
                        answer || *value
                    };
                }
                Value::Number(number) => {
                    seen = true;
                    let value = *number != 0.0;
                    answer = if every {
                        answer && value
                    } else {
                        answer || value
                    };
                }
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    if seen {
        Value::Bool(answer)
    } else {
        Value::Error(Error::Value)
    }
}

/// `ISBLANK(value)`
pub(super) fn isblank(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(matches!(value(args, 0, ev), Value::Empty))
}

/// `ISNUMBER(value)`
pub(super) fn isnumber(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(matches!(value(args, 0, ev), Value::Number(_)))
}

/// `ISTEXT(value)`
pub(super) fn istext(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(matches!(value(args, 0, ev), Value::Text(_)))
}

/// `ISLOGICAL(value)`
pub(super) fn islogical(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(matches!(value(args, 0, ev), Value::Bool(_)))
}

/// `ISERROR(value)`
pub(super) fn iserror(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(value(args, 0, ev).error().is_some())
}

/// `ISNA(value)`
pub(super) fn isna(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(value(args, 0, ev).error() == Some(Error::Na))
}

/// `ISREF(value)`, which reads its argument as a reference rather than a value.
pub(super) fn isref(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(
        args.first()
            .is_some_and(|argument| argument.range(ev).is_some()),
    )
}

/// `ISFORMULA(reference)`
pub(super) fn isformula(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let Some(range) = args.first().and_then(|argument| argument.range(ev)) else {
        return Value::Error(Error::Value);
    };
    let Some(sheet) = range.sheets.first().copied() else {
        return Value::Bool(false);
    };
    Value::Bool(
        ev.cell(sheet, range.first_column, range.first_row)
            .is_some_and(|cell| cell.formula.is_some()),
    )
}

/// `ISEVEN(value)`
pub(super) fn iseven(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(value) => Value::Bool(super::whole(value) % 2 == 0),
        Err(error) => error,
    }
}

/// `ISODD(value)`
pub(super) fn isodd(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(value) => Value::Bool(super::whole(value) % 2 != 0),
        Err(error) => error,
    }
}

/// `TYPE(value)`: 1 for a number, 2 for text, 4 for a logical value, 16 for an error and 64 for an
/// array.
pub(super) fn type_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = super::cells(args, 0, ev);
    let code = match &value {
        Value::Array(_) => 1 << 6,
        Value::Number(_) | Value::Empty => 1,
        Value::Text(_) => 2,
        Value::Bool(_) => 4,
        Value::Error(_) => 16,
    };
    Value::Number(f64::from(code))
}

/// `N(value)`, which turns a value into the number it stands for and everything else into zero.
pub(super) fn n(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match value(args, 0, ev) {
        Value::Number(number) => Value::Number(number),
        Value::Bool(value) => Value::Number(if value { 1.0 } else { 0.0 }),
        Value::Error(error) => Value::Error(error),
        _ => Value::Number(0.0),
    }
}

/// `ERROR.TYPE(value)`, whose codes are the format's own.
pub(super) fn error_type(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let Value::Error(error) = value(args, 0, ev) else {
        return Value::Error(Error::Na);
    };
    let code = match error {
        Error::Null => 1,
        Error::Div0 => 2,
        Error::Value => 3,
        Error::Ref => 4,
        Error::Name => 5,
        Error::Num => 6,
        Error::Na => 7,
        Error::GettingData => 8,
        Error::Spill => 9,
        Error::Calc => 14,
        Error::Field => 15,
        Error::Blocked => 16,
        Error::Connect => 17,
        Error::Unknown => 18,
        Error::Busy => 19,
        Error::External => 20,
        Error::Placeholder => 21,
        Error::Python => 22,
        Error::Data => 23,
    };
    Value::Number(f64::from(code))
}

/// `ISNONTEXT(value)`
pub(super) fn isnontext(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    Value::Bool(!matches!(value(args, 0, ev), Value::Text(_)))
}

/// `XOR(...)`, which is true when an odd number of its arguments are.
pub(super) fn xor(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut truth = 0u32;
    let mut seen = false;
    for argument in args {
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Value::Error(error);
        }
        for cell in flat(&value) {
            match cell {
                Value::Bool(value) => {
                    seen = true;
                    if *value {
                        truth = truth.saturating_add(1);
                    }
                }
                Value::Number(number) => {
                    seen = true;
                    if *number != 0.0 {
                        truth = truth.saturating_add(1);
                    }
                }
                Value::Error(error) => return Value::Error(*error),
                _ => {}
            }
        }
    }
    if seen {
        Value::Bool(truth % 2 == 1)
    } else {
        Value::Error(Error::Value)
    }
}

/// `CELL(info_type, [reference])`, which answers what this engine can honestly know about a cell.
///
/// The address, the column, the row and the cell's own contents are the sheet's; the file's name, a
/// cell's number format and a column's width are the caller's environment, which the engine does
/// not read, so those are uncomputed and named rather than answered with an error Excel never shows
/// for them.
pub(super) fn cell(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let info = match super::string(args, 0, ev) {
        Ok(info) => info,
        Err(error) => return error,
    };
    let (sheet, column, row) = if args.len() > 1 {
        let Some(range) = args[1].range(ev) else {
            return Value::Error(Error::Value);
        };
        let Some(sheet) = range.sheets.first().copied() else {
            return Value::Error(Error::Ref);
        };
        (sheet, range.first_column, range.first_row)
    } else {
        let (column, row) = ev.position();
        (ev.sheet(), column, row)
    };
    match info.to_ascii_lowercase().as_str() {
        "address" => Value::Text(format!(
            "${}${row}",
            crate::formula::refs::column_letters(column)
        )),
        "col" => Value::Number(f64::from(column)),
        "row" => Value::Number(f64::from(row)),
        "contents" => ev.value_at(sheet, column, row),
        "type" => Value::Text(
            match ev.value_at(sheet, column, row) {
                Value::Empty => "b",
                Value::Text(_) => "l",
                _ => "v",
            }
            .to_owned(),
        ),
        // The rest of `CELL`'s kinds are facts about the caller's machine or the file's own
        // formatting — a file name, a directory, a column width, a colour, a format code — which
        // this engine does not read; anything else is not a kind at all, which Excel answers with
        // `#VALUE!` rather than a value.
        "color" | "filename" | "format" | "parentheses" | "prefix" | "protect" | "width" => {
            ev.trap(Uncomputed::Environment);
            Value::Error(Error::Value)
        }
        _ => Value::Error(Error::Value),
    }
}

/// `INFO(type_text)`, which answers what this engine can honestly know about the workbook.
pub(super) fn info(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let kind = match super::string(args, 0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    if kind.eq_ignore_ascii_case("numfile") {
        return Value::Number(f64::from(
            u32::try_from(ev.book().sheets.len()).unwrap_or(u32::MAX),
        ));
    }
    // The directory, the operating system, the release and the recalculation mode are the caller's
    // environment, which this module never reads; anything else is not a kind at all, which Excel
    // answers with `#VALUE!`.
    if [
        "directory",
        "memavail",
        "memused",
        "osversion",
        "recalc",
        "release",
        "system",
        "totmem",
    ]
    .iter()
    .any(|environment| kind.eq_ignore_ascii_case(environment))
    {
        ev.trap(Uncomputed::Environment);
    }
    Value::Error(Error::Value)
}

/// `SHEET([value])`
pub(super) fn sheet(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() || !super::given(args, 0) {
        return Value::Number(f64::from(
            u32::try_from(ev.sheet().saturating_add(1)).unwrap_or(u32::MAX),
        ));
    }
    if let Some(range) = args[0].range(ev)
        && let Some(sheet) = range.sheets.first()
    {
        return Value::Number(f64::from(
            u32::try_from(sheet.saturating_add(1)).unwrap_or(u32::MAX),
        ));
    }
    if let Ok(name) = super::string(args, 0, ev)
        && let Some(index) = ev.sheet_named(&name)
    {
        return Value::Number(f64::from(
            u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
        ));
    }
    Value::Error(Error::Na)
}

/// `SHEETS([reference])`
pub(super) fn sheets(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() || !super::given(args, 0) {
        return Value::Number(f64::from(
            u32::try_from(ev.book().sheets.len()).unwrap_or(u32::MAX),
        ));
    }
    match args[0].range(ev) {
        Some(range) => Value::Number(f64::from(
            u32::try_from(range.sheets.len()).unwrap_or(u32::MAX),
        )),
        None => Value::Error(Error::Value),
    }
}
