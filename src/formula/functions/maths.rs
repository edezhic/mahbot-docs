//! Arithmetic: the `Maths` family — the operators, the trigonometric and hyperbolic functions, the
//! combinatorics, the base conversions and the subtotals — rounded the way Excel rounds them.
//!
//! Rounding is decimal: the fifteen significant digits Excel shows are what the `ROUND` family
//! rounds, away from zero (`ROUND`), up (`ROUNDUP`) or toward zero (`ROUNDDOWN`), so `ROUND(1.005,2)`
//! is 1.01 and not the 1 the double's binary product would give ([`crate::number::decimal_round`]).
//! Every other answer is the full double Excel keeps. `MOD` carries the divisor's sign as Excel's
//! does, `INT` floors, and a domain the operation has no answer for — a negative square root, zero
//! to the power zero — is `#NUM!` rather than a NaN. `ROMAN` and `ARABIC` read and write the
//! numerals Excel spells, and `SUBTOTAL` applies one of the aggregations to the references it is
//! given.

use crate::formula::Error;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::number as numbers;

use super::{both, number_or, three};
/// `ABS(value)`
pub(super) fn abs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(value) => Value::Number(value.abs()),
        Err(error) => error,
    }
}

/// `INT(value)`, which floors toward negative infinity.
pub(super) fn int(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(value) => Value::Number(value.floor()),
        Err(error) => error,
    }
}

/// `SQRT(value)`
pub(super) fn sqrt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(value) if value >= 0.0 => Value::Number(value.sqrt()),
        Ok(_) => Value::Error(Error::Num),
        Err(error) => error,
    }
}

/// `POWER(base, exponent)`
pub(super) fn power(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (base, exponent) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if base == 0.0 && exponent == 0.0 {
        return Value::Error(Error::Num);
    }
    let result = base.powf(exponent);
    if result.is_finite() {
        Value::Number(result)
    } else {
        Value::Error(Error::Num)
    }
}

/// `MOD(number, divisor)`, which carries the divisor's sign.
pub(super) fn mod_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, divisor) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if divisor == 0.0 {
        return Value::Error(Error::Div0);
    }
    Value::Number(number - divisor * (number / divisor).floor())
}

/// `ROUND(number, digits)`, which rounds halves away from zero.
pub(super) fn round(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rounded(args, ev, numbers::Rounding::Half)
}

/// `ROUNDUP(number, digits)`, which rounds away from zero.
pub(super) fn roundup(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rounded(args, ev, numbers::Rounding::Up)
}

/// `ROUNDDOWN(number, digits)`, which rounds toward zero.
pub(super) fn rounddown(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rounded(args, ev, numbers::Rounding::Down)
}

/// `RANDBETWEEN(low, high)`, whose numbers come from the evaluator's own seeded sequence.
pub(super) fn randbetween(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (low, high) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let low = low.ceil();
    let high = high.floor();
    if !low.is_finite() || !high.is_finite() || low > high {
        return Value::Error(Error::Num);
    }
    let span = (high - low + 1.0).max(1.0);
    Value::Number(low + (ev.random() * span).floor())
}

/// `ROUND`'s family, which shares everything but the direction it rounds in.
fn rounded(args: &[Operand], ev: &mut Evaluator<'_>, mode: numbers::Rounding) -> Value {
    let (value, places) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if !value.is_finite() || !places.is_finite() {
        return Value::Error(Error::Num);
    }
    // A digit count past what an `i32` states is the same answer as one at its edge, and clamping
    // it there keeps `ROUND(1.5,1E10)` the value itself rather than rounding it at zero places.
    let places = super::whole(places);
    let places = i32::try_from(places).unwrap_or(if places < 0 { i32::MIN } else { i32::MAX });
    Value::Number(numbers::decimal_round(value, places, mode))
}

/// One number through a function. Every caller is on
/// [`LIFTS`](crate::formula::manifest::LIFTS), so the dispatcher reaches this with the single
/// element it is to answer for.
fn each(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    apply: impl Fn(f64) -> Result<f64, Error>,
) -> Value {
    super::numeric_one(&super::cells(args, 0, ev), &apply)
}

/// Two numbers through a function, the dispatcher having lifted them element by element.
fn pair(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    apply: impl Fn(f64, f64) -> Result<f64, Error>,
) -> Value {
    super::numeric_one2(
        &super::cells(args, 0, ev),
        &super::cells(args, 1, ev),
        &apply,
    )
}

/// `SIN(number)`
pub(super) fn sin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.sin()))
}

/// `COS(number)`
pub(super) fn cos(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.cos()))
}

/// `TAN(number)`
pub(super) fn tan(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.tan()))
}

/// `ASIN(number)`
pub(super) fn asin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if (-1.0..=1.0).contains(&value) {
            Ok(value.asin())
        } else {
            Err(Error::Num)
        }
    })
}

/// `ACOS(number)`
pub(super) fn acos(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if (-1.0..=1.0).contains(&value) {
            Ok(value.acos())
        } else {
            Err(Error::Num)
        }
    })
}

/// `ATAN(number)`
pub(super) fn atan(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.atan()))
}

/// `ATAN2(x, y)`, the angle of the point `(x, y)`.
pub(super) fn atan2(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    pair(args, ev, |x, y| {
        if x == 0.0 && y == 0.0 {
            Err(Error::Div0)
        } else {
            Ok(y.atan2(x))
        }
    })
}

/// `SINH(number)`
pub(super) fn sinh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.sinh()))
}

/// `COSH(number)`
pub(super) fn cosh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.cosh()))
}

/// `TANH(number)`
pub(super) fn tanh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.tanh()))
}

/// `ASINH(number)`
pub(super) fn asinh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.asinh()))
}

/// `ACOSH(number)`
pub(super) fn acosh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if value >= 1.0 {
            Ok(value.acosh())
        } else {
            Err(Error::Num)
        }
    })
}

/// `ATANH(number)`
pub(super) fn atanh(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if value > -1.0 && value < 1.0 {
            Ok(value.atanh())
        } else {
            Err(Error::Num)
        }
    })
}

/// `EXP(number)`
pub(super) fn exp(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.exp()))
}

/// `LN(number)`
pub(super) fn ln(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if value > 0.0 {
            Ok(value.ln())
        } else {
            Err(Error::Num)
        }
    })
}

/// `LOG(number, [base])`
pub(super) fn log(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let base = match number_or(args, 1, 10.0, ev) {
        Ok(base) => base,
        Err(error) => return error,
    };
    let apply = |value: f64| {
        if value > 0.0 && base > 0.0 && (base - 1.0).abs() > f64::EPSILON {
            Ok(value.log(base))
        } else {
            Err(Error::Num)
        }
    };
    super::numeric_one(&super::cells(args, 0, ev), &apply)
}

/// `LOG10(number)`
pub(super) fn log10(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if value > 0.0 {
            Ok(value.log10())
        } else {
            Err(Error::Num)
        }
    })
}

/// `SQRTPI(number)`
pub(super) fn sqrtpi(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        if value >= 0.0 {
            Ok((value * std::f64::consts::PI).sqrt())
        } else {
            Err(Error::Num)
        }
    })
}

/// `PI()`
pub(super) fn pi(_args: &[Operand], _ev: &mut Evaluator<'_>) -> Value {
    Value::Number(std::f64::consts::PI)
}

/// `FACT(number)`
pub(super) fn fact(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = match super::number(args, 0, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    match factorial(value) {
        Some(answer) => Value::Number(answer),
        None => Value::Error(Error::Num),
    }
}

/// The factorial of a whole number, or `None` when it is not one this engine can hold.
fn factorial(value: f64) -> Option<f64> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let count = super::whole(value);
    if count > 170 {
        return None;
    }
    let mut answer = 1.0;
    for step in 2..=count {
        answer *= u32::try_from(step).map_or(0.0, f64::from);
    }
    Some(answer)
}

/// `FACTDOUBLE(number)`
pub(super) fn factdouble(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = match super::number(args, 0, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    if !value.is_finite() || value < 0.0 {
        return Value::Error(Error::Num);
    }
    let count = super::whole(value);
    if count > 300 {
        return Value::Error(Error::Num);
    }
    let mut answer = 1.0;
    let mut step = count;
    while step > 1 {
        answer *= u32::try_from(step).map_or(0.0, f64::from);
        step -= 2;
    }
    Value::Number(answer)
}

/// `COMBIN(number, number_chosen)`
pub(super) fn combin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, chosen) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    match combinations(number, chosen) {
        Some(answer) => Value::Number(answer),
        None => Value::Error(Error::Num),
    }
}

/// The number of `chosen`-element combinations of `number` things.
fn combinations(number: f64, chosen: f64) -> Option<f64> {
    if !number.is_finite() || !chosen.is_finite() || number < 0.0 || chosen < 0.0 {
        return None;
    }
    let (number, chosen) = (super::whole(number), super::whole(chosen));
    if chosen > number {
        return None;
    }
    let chosen = chosen.min(number - chosen);
    let mut answer = 1.0;
    for step in 1..=chosen {
        answer = answer * u32::try_from(number - chosen + step).map_or(0.0, f64::from)
            / u32::try_from(step).map_or(1.0, f64::from);
    }
    Some(answer)
}

/// `COMBINA(number, number_chosen)`
pub(super) fn combina(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, chosen) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if !number.is_finite() || !chosen.is_finite() || number < 1.0 || chosen < 0.0 {
        return Value::Error(Error::Num);
    }
    let total = number + chosen - 1.0;
    match combinations(total, chosen) {
        Some(answer) => Value::Number(answer),
        None => Value::Error(Error::Num),
    }
}

/// `PERMUT(number, number_chosen)`
pub(super) fn permut(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, chosen) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if !number.is_finite() || !chosen.is_finite() || number < 0.0 || chosen < 0.0 {
        return Value::Error(Error::Num);
    }
    let (number, chosen) = (super::whole(number), super::whole(chosen));
    if chosen > number {
        return Value::Error(Error::Num);
    }
    let mut answer = 1.0;
    for step in 0..chosen {
        answer *= u32::try_from(number - step).map_or(0.0, f64::from);
    }
    Value::Number(answer)
}

/// `PERMUTATIONA(number, number_chosen)`
pub(super) fn permutationa(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, chosen) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if !number.is_finite() || !chosen.is_finite() || number < 0.0 || chosen < 0.0 {
        return Value::Error(Error::Num);
    }
    let answer = number.powf(chosen.trunc());
    if answer.is_finite() {
        Value::Number(answer)
    } else {
        Value::Error(Error::Num)
    }
}

/// `GCD(...)`
pub(super) fn gcd(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let mut answer = 0u64;
    for number in numbers {
        if number < 0.0 || !number.is_finite() {
            return Value::Error(Error::Num);
        }
        let value = u64::try_from(super::whole(number)).unwrap_or(u64::MAX);
        answer = greatest_common(answer, value);
    }
    Value::Number(whole_number(answer))
}

/// The greatest common divisor of two whole numbers.
fn greatest_common(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

/// `LCM(...)`
pub(super) fn lcm(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    let mut answer = 1u64;
    for number in numbers {
        if number < 0.0 || !number.is_finite() {
            return Value::Error(Error::Num);
        }
        let value = u64::try_from(super::whole(number)).unwrap_or(u64::MAX);
        if value == 0 {
            return Value::Number(0.0);
        }
        let divisor = greatest_common(answer, value);
        answer = answer / divisor.max(1) * value;
        if answer > 1u64 << 53 {
            return Value::Error(Error::Num);
        }
    }
    Value::Number(whole_number(answer))
}

/// A whole count as the number a cell holds.
#[expect(
    clippy::cast_precision_loss,
    reason = "a count past 2^53 is refused before it reaches here"
)]
fn whole_number(value: u64) -> f64 {
    value as f64
}

/// `MROUND(number, multiple)`
pub(super) fn mround(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (number, multiple) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if multiple == 0.0 {
        return Value::Number(0.0);
    }
    if (number < 0.0) != (multiple < 0.0) {
        return Value::Error(Error::Num);
    }
    // The quotient is read at the fifteen digits Excel shows before it is rounded, so a multiple
    // that divides the number to just under a half still rounds away from zero.
    let quotient = numbers::round_significant(number / multiple).round();
    Value::Number(numbers::round_significant(quotient * multiple))
}

/// `CEILING(number, [significance])`
pub(super) fn ceiling(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    to_multiple(args, ev, true)
}

/// `CEILING.MATH(number, [significance], [mode])`
pub(super) fn ceiling_math(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let significance = match number_or(args, 1, 1.0, ev) {
        Ok(significance) => significance.abs(),
        Err(error) => return error,
    };
    let mode = match number_or(args, 2, 0.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    if significance == 0.0 {
        return Value::Number(0.0);
    }
    let ratio = number / significance;
    let answer = if number < 0.0 && mode != 0 {
        ratio.floor()
    } else {
        ratio.ceil()
    };
    Value::Number(answer * significance)
}

/// `CEILING.PRECISE(number, [significance])`
pub(super) fn ceiling_precise(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let significance = match number_or(args, 1, 1.0, ev) {
        Ok(significance) => significance.abs(),
        Err(error) => return error,
    };
    if significance == 0.0 {
        return Value::Number(0.0);
    }
    Value::Number((number / significance).ceil() * significance)
}

/// `ISO.CEILING(number, [significance])`
pub(super) fn iso_ceiling(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    ceiling_precise(args, ev)
}

/// `FLOOR(number, [significance])`
pub(super) fn floor(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    to_multiple(args, ev, false)
}

/// `CEILING` and `FLOOR`, which differ only in the direction they round: the number's ratio to the
/// significance is rounded up (away from zero when both are negative) or down, and the multiple is
/// the answer. `CEILING(-2.5,-1)` is -3 and `FLOOR(-2.5,-1)` is -2.
fn to_multiple(args: &[Operand], ev: &mut Evaluator<'_>, up: bool) -> Value {
    let (number, significance) = match both(super::number(args, 0, ev), number_or(args, 1, 1.0, ev))
    {
        Ok(values) => values,
        Err(error) => return error,
    };
    if significance == 0.0 {
        return Value::Number(0.0);
    }
    if number > 0.0 && significance < 0.0 {
        return Value::Error(Error::Num);
    }
    let ratio = number / significance;
    Value::Number(if up { ratio.ceil() } else { ratio.floor() } * significance)
}

/// `FLOOR.MATH(number, [significance], [mode])`
pub(super) fn floor_math(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let significance = match number_or(args, 1, 1.0, ev) {
        Ok(significance) => significance.abs(),
        Err(error) => return error,
    };
    let mode = match number_or(args, 2, 0.0, ev) {
        Ok(mode) => super::whole(mode),
        Err(error) => return error,
    };
    if significance == 0.0 {
        return Value::Number(0.0);
    }
    let ratio = number / significance;
    let answer = if number < 0.0 && mode == 0 {
        ratio.ceil()
    } else {
        ratio.floor()
    };
    Value::Number(answer * significance)
}

/// `FLOOR.PRECISE(number, [significance])`
pub(super) fn floor_precise(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let significance = match number_or(args, 1, 1.0, ev) {
        Ok(significance) => significance.abs(),
        Err(error) => return error,
    };
    if significance == 0.0 {
        return Value::Number(0.0);
    }
    Value::Number((number / significance).floor() * significance)
}

/// `TRUNC(number, [digits])`
pub(super) fn trunc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    rounded(args, ev, numbers::Rounding::Down)
}

/// `SIGN(number)`
pub(super) fn sign(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        Ok(if value > 0.0 {
            1.0
        } else if value < 0.0 {
            -1.0
        } else {
            0.0
        })
    })
}

/// `EVEN(number)`
pub(super) fn even(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        let magnitude = (value.abs() / 2.0).ceil() * 2.0;
        Ok(if value < 0.0 { -magnitude } else { magnitude })
    })
}

/// `ODD(number)`
pub(super) fn odd(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| {
        let mut magnitude = (value.abs() / 2.0).ceil() * 2.0 - 1.0;
        if magnitude < value.abs() {
            magnitude += 2.0;
        }
        Ok(if value < 0.0 { -magnitude } else { magnitude })
    })
}

/// `DEGREES(number)`
pub(super) fn degrees(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.to_degrees()))
}

/// `RADIANS(number)`
pub(super) fn radians(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    each(args, ev, |value| Ok(value.to_radians()))
}

/// `PRODUCT(...)`
pub(super) fn product(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() {
        return Value::Number(0.0);
    }
    let answer = numbers.iter().product::<f64>();
    if answer.is_finite() {
        Value::Number(answer)
    } else {
        Value::Error(Error::Num)
    }
}

/// `SUMSQ(...)`
pub(super) fn sumsq(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    Value::Number(numbers.iter().map(|number| number * number).sum::<f64>())
}

/// `SUMX2MY2(array_x, array_y)`
pub(super) fn sumx2my2(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    squares(args, ev, |x, y| x * x - y * y)
}

/// `SUMX2PY2(array_x, array_y)`
pub(super) fn sumx2py2(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    squares(args, ev, |x, y| x * x + y * y)
}

/// `SUMXMY2(array_x, array_y)`
pub(super) fn sumxmy2(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    squares(args, ev, |x, y| (x - y) * (x - y))
}

/// The sum of `apply` over two same-shaped ranges.
fn squares(args: &[Operand], ev: &mut Evaluator<'_>, apply: impl Fn(f64, f64) -> f64) -> Value {
    let pairs = match super::pairs(args, ev, 0, 1) {
        Ok(pairs) => pairs,
        Err(error) => return error,
    };
    Value::Number(pairs.iter().map(|(x, y)| apply(*x, *y)).sum::<f64>())
}

/// `SERIESSUM(x, n, m, coefficients)`
pub(super) fn seriesum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (x, n, m) = match three(
        super::number(args, 0, ev),
        super::number(args, 1, ev),
        super::number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let coefficients = super::as_array(&super::cells(args, 3, ev));
    let mut total = 0.0;
    for (index, coefficient) in coefficients.cells.iter().enumerate() {
        match coefficient {
            Value::Number(coefficient) => {
                let power = n + m * u32::try_from(index).map_or(0.0, f64::from);
                total += coefficient * x.powf(power);
            }
            Value::Error(error) => return Value::Error(*error),
            _ => return Value::Error(Error::Value),
        }
    }
    if total.is_finite() {
        Value::Number(total)
    } else {
        Value::Error(Error::Num)
    }
}

/// `QUOTIENT(numerator, denominator)`
pub(super) fn quotient(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (numerator, denominator) =
        match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
            Ok(values) => values,
            Err(error) => return error,
        };
    if denominator == 0.0 {
        return Value::Error(Error::Div0);
    }
    Value::Number((numerator / denominator).trunc())
}

/// `MULTINOMIAL(...)`
pub(super) fn multinomial(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let numbers = match super::aggregation(args, ev) {
        Ok(numbers) => numbers,
        Err(error) => return error,
    };
    if numbers.is_empty() {
        return Value::Error(Error::Num);
    }
    let mut total = 0.0;
    let mut denominator = 1.0;
    for number in &numbers {
        if *number < 0.0 || !number.is_finite() {
            return Value::Error(Error::Num);
        }
        total += number.trunc();
        let Some(factorial) = factorial(number.trunc()) else {
            return Value::Error(Error::Num);
        };
        denominator *= factorial;
    }
    let Some(numerator) = factorial(total) else {
        return Value::Error(Error::Num);
    };
    if denominator == 0.0 {
        return Value::Error(Error::Num);
    }
    Value::Number(numerator / denominator)
}

/// The classic Roman numerals, most significant first.
const ROMAN: &[(u32, &str)] = &[
    (10 * 10 * 10, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

/// The pairs Excel's simplified forms add, by form number.
const ROMAN_SIMPLIFIED: &[&[(u32, &str)]] = &[
    &[],
    &[(950, "LM"), (450, "LD"), (95, "VC"), (45, "VL")],
    &[(990, "XM"), (490, "XD"), (99, "IC"), (49, "IL")],
    &[(995, "VM"), (495, "VD"), (95, "VC"), (45, "VL")],
    &[(999, "IM"), (499, "ID"), (99, "IC"), (49, "IL")],
];

/// `ROMAN(number, [form])`
pub(super) fn roman(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let form = match number_or(args, 1, 0.0, ev) {
        Ok(form) => super::whole(form),
        Err(error) => return error,
    };
    if !(0..=4).contains(&form) {
        return Value::Error(Error::Value);
    }
    let value = super::whole(number);
    if !(0..=3999).contains(&value) {
        return Value::Error(Error::Value);
    }
    let mut table = ROMAN.to_vec();
    if let Some(extra) = ROMAN_SIMPLIFIED.get(usize::try_from(form).unwrap_or(0)) {
        table.extend_from_slice(extra);
        table.sort_by_key(|(amount, _)| std::cmp::Reverse(*amount));
    }
    let mut remaining = u32::try_from(value).unwrap_or(0);
    let mut text = String::new();
    for (amount, numeral) in table {
        while remaining >= amount {
            text.push_str(numeral);
            remaining -= amount;
        }
    }
    Value::Text(text)
}

/// `ARABIC(text)`
pub(super) fn arabic(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    match arabic_value(&text) {
        Some(value) => Value::Number(value),
        None => Value::Error(Error::Value),
    }
}

/// The number a Roman numeral states.
fn arabic_value(text: &str) -> Option<f64> {
    let text = text.trim();
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if text.is_empty() || text.chars().count() > usize::from(u8::MAX) {
        return None;
    }
    let mut total = 0i64;
    let mut previous = 0i64;
    for character in text.chars().rev() {
        let value = match character.to_ascii_uppercase() {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            'C' => 100,
            'D' => 500,
            'M' => 10 * 10 * 10,
            _ => return None,
        };
        if value < previous {
            total -= value;
        } else {
            total += value;
            previous = value;
        }
    }
    if negative {
        total = -total;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a numeral this engine accepts is far inside the range a double holds exactly"
    )]
    Some(total as f64)
}

/// `BASE(number, radix, [min_length])`
pub(super) fn base(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let radix = match super::number(args, 1, ev) {
        Ok(radix) => radix,
        Err(error) => return error,
    };
    let radix = super::whole(radix);
    if !(2..=36).contains(&radix) || !number.is_finite() || number < 0.0 {
        return Value::Error(Error::Num);
    }
    // Excel's own limit on the padded length, checked before anything is padded: a stated minimum
    // past it is `#NUM!` rather than a run of that many zeros.
    let minimum = match number_or(args, 2, 0.0, ev) {
        Ok(minimum) if (0.0..=255.0).contains(&minimum) => {
            usize::try_from(super::whole(minimum)).unwrap_or(0)
        }
        Ok(_) => return Value::Error(Error::Num),
        Err(error) => return error,
    };
    let radix = u32::try_from(radix).unwrap_or(10);
    let mut remaining = u64::try_from(super::whole(number)).unwrap_or(0);
    let mut digits = Vec::new();
    loop {
        let digit = u32::try_from(remaining % u64::from(radix)).unwrap_or(0);
        digits.push(
            char::from_digit(digit, radix)
                .unwrap_or('0')
                .to_ascii_uppercase(),
        );
        remaining /= u64::from(radix);
        if remaining == 0 {
            break;
        }
    }
    digits.resize(minimum.max(digits.len()), '0');
    digits.reverse();
    Value::Text(digits.into_iter().collect())
}

/// `DECIMAL(text, radix)`
pub(super) fn decimal(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let radix = match super::number(args, 1, ev) {
        Ok(radix) => radix,
        Err(error) => return error,
    };
    let radix = super::whole(radix);
    if !(2..=36).contains(&radix) {
        return Value::Error(Error::Num);
    }
    let radix = u32::try_from(radix).unwrap_or(10);
    let text = text.trim();
    if text.is_empty() || text.chars().count() > usize::from(u8::MAX) {
        return Value::Error(Error::Num);
    }
    let mut value = 0.0;
    for character in text.chars() {
        let Some(digit) = character.to_digit(radix) else {
            return Value::Error(Error::Num);
        };
        value = value * f64::from(radix) + f64::from(digit);
        if !value.is_finite() {
            return Value::Error(Error::Num);
        }
    }
    Value::Number(value)
}

/// `SUBTOTAL(function_num, ref1, ...)`
pub(super) fn subtotal(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Error(Error::Value);
    }
    let function = match super::number(args, 0, ev) {
        Ok(function) => function,
        Err(error) => return error,
    };
    let function = super::whole(function);
    let base = if function >= 100 {
        function - 100
    } else {
        function
    };
    let rest = &args[1..];
    match base {
        1 => super::statistics::average(rest, ev),
        2 => super::statistics::count(rest, ev),
        3 => super::statistics::counta(rest, ev),
        4 => super::statistics::max(rest, ev),
        5 => super::statistics::min(rest, ev),
        6 => product(rest, ev),
        7 => super::statistics::stdev_s(rest, ev),
        8 => super::statistics::stdev_p(rest, ev),
        9 => super::statistics::sum(rest, ev),
        10 => super::statistics::var_s(rest, ev),
        11 => super::statistics::var_p(rest, ev),
        _ => Value::Error(Error::Value),
    }
}

#[cfg(test)]
mod tests {
    use super::base;
    use crate::FormulaInput;
    use crate::formula::Value;
    use crate::formula::book::Book;
    use crate::formula::eval::{Evaluator, Operand, Outcome};

    /// `BASE(number, radix, minimum)`.
    fn based(number: f64, radix: f64, minimum: f64) -> Value {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let args = [number, radix, minimum]
            .map(|value| Operand::ready(Outcome::Value(Value::Number(value)), true));
        base(&args, &mut ev)
    }

    /// A padded length past the one a cell can hold is `#NUM!` before anything is padded: the
    /// answer must not be a run of a billion zeros.
    #[test]
    fn a_padded_length_past_the_bound_is_refused_before_it_is_padded() {
        assert_eq!(based(10.0, 2.0, 4.0), Value::Text("1010".to_owned()));
        assert_eq!(based(10.0, 2.0, 0.0), Value::Text("1010".to_owned()));
        assert_eq!(
            based(1.0, 10.0, 255.0),
            Value::Text(format!("{}1", "0".repeat(254)))
        );
        assert_eq!(
            based(1.0, 10.0, 1_000_000_000.0),
            Value::Error(super::Error::Num)
        );
        assert_eq!(based(1.0, 10.0, 1e15), Value::Error(super::Error::Num));
    }

    /// A digit count past what the arithmetic states is the same answer as one at its edge, and not
    /// the zero places a narrower conversion would fall back to.
    #[test]
    fn a_digit_count_past_the_arithmetic_is_not_zero_places() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let mut rounded = |value: f64, places: f64| {
            let args = [value, places]
                .map(|number| Operand::ready(Outcome::Value(Value::Number(number)), true));
            super::rounded(&args, &mut ev, crate::number::Rounding::Half)
        };
        assert_eq!(rounded(1.5, 1e10), Value::Number(1.5));
        assert_eq!(rounded(1.5, 2.0), Value::Number(1.5));
        assert_eq!(rounded(5.0, -1e10), Value::Number(0.0));
        assert_eq!(rounded(5.0, -2.0), Value::Number(0.0));
        assert_eq!(rounded(1.005, 2.0), Value::Number(1.01));
    }
}
