//! Number bases, bit operations, the error function and complex arithmetic.
//!
//! The base conversions are Excel's two's-complement ones: a binary numeral is ten bits wide, an
//! octal one thirty and a hexadecimal one forty, so `DEC2BIN(-1)` is ten ones and
//! `HEX2DEC("FFFFFFFFFF")` is minus one. A numeral that does not fit the width it is read at is
//! `#NUM!`.
//!
//! A complex number is the text Excel writes for one — `3+4i`, `-2j`, `i` — and every function here
//! reads and writes that same spelling, so a value passed from one to the next is unchanged.
//!
//! `ERF` and `ERFC` are the regularised incomplete gamma in the shape the error function has
//! (`erf(x)` is `P(1/2, x²)` with `x`'s sign), summed by its series or its continued fraction, so
//! they answer to the last digit a double holds: `ERF(1)` is `0.842700792949715`. A large argument's
//! `ERFC` is that upper half itself rather than one minus `ERF`, whose subtraction would cost every
//! digit of a small answer.

use crate::formula::Error;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::number as numbers;

use super::{both, number_or};

/// The bits a binary numeral may state.
const BINARY_BITS: u32 = 10;
/// The bits an octal numeral may state.
const OCTAL_BITS: u32 = 30;
/// The bits a hexadecimal numeral may state.
const HEXADECIMAL_BITS: u32 = 40;

/// `BIN2DEC(number)`
pub(super) fn bin2dec(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    to_decimal(args, ev, 2, BINARY_BITS)
}

/// `BIN2HEX(number, [places])`
pub(super) fn bin2hex(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 2, BINARY_BITS, 16, HEXADECIMAL_BITS)
}

/// `BIN2OCT(number, [places])`
pub(super) fn bin2oct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 2, BINARY_BITS, 8, OCTAL_BITS)
}

/// `DEC2BIN(number, [places])`
pub(super) fn dec2bin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    from_decimal(args, ev, 2, BINARY_BITS)
}

/// `DEC2HEX(number, [places])`
pub(super) fn dec2hex(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    from_decimal(args, ev, 16, HEXADECIMAL_BITS)
}

/// `DEC2OCT(number, [places])`
pub(super) fn dec2oct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    from_decimal(args, ev, 8, OCTAL_BITS)
}

/// `HEX2BIN(number, [places])`
pub(super) fn hex2bin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 16, HEXADECIMAL_BITS, 2, BINARY_BITS)
}

/// `HEX2DEC(number)`
pub(super) fn hex2dec(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    to_decimal(args, ev, 16, HEXADECIMAL_BITS)
}

/// `HEX2OCT(number, [places])`
pub(super) fn hex2oct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 16, HEXADECIMAL_BITS, 8, OCTAL_BITS)
}

/// `OCT2BIN(number, [places])`
pub(super) fn oct2bin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 8, OCTAL_BITS, 2, BINARY_BITS)
}

/// `OCT2DEC(number)`
pub(super) fn oct2dec(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    to_decimal(args, ev, 8, OCTAL_BITS)
}

/// `OCT2HEX(number, [places])`
pub(super) fn oct2hex(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    convert(args, ev, 8, OCTAL_BITS, 16, HEXADECIMAL_BITS)
}

/// A numeral read in `radix` at `width` bits, answered as a decimal number.
fn to_decimal(args: &[Operand], ev: &mut Evaluator<'_>, radix: u32, width: u32) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    match read_digits(&text, radix, width) {
        Some(value) => Value::Number(signed(value)),
        None => Value::Error(Error::Num),
    }
}

/// A decimal number written in `radix` at `width` bits.
fn from_decimal(args: &[Operand], ev: &mut Evaluator<'_>, radix: u32, width: u32) -> Value {
    let value = match super::number(args, 0, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    let places = match places(args, ev) {
        Ok(places) => places,
        Err(error) => return error,
    };
    match write_digits(value, radix, width, places) {
        Some(text) => Value::Text(text),
        None => Value::Error(Error::Num),
    }
}

/// A numeral read in one radix and written in another.
fn convert(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    from: u32,
    from_width: u32,
    to: u32,
    to_width: u32,
) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let places = match places(args, ev) {
        Ok(places) => places,
        Err(error) => return error,
    };
    let Some(value) = read_digits(&text, from, from_width) else {
        return Value::Error(Error::Num);
    };
    match write_digits(signed(value), to, to_width, places) {
        Some(text) => Value::Text(text),
        None => Value::Error(Error::Num),
    }
}

/// The `places` argument, when the call states one.
fn places(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<Option<i64>, Value> {
    if !super::given(args, 1) {
        return Ok(None);
    }
    let places = super::number(args, 1, ev)?;
    let places = super::whole(places);
    if !(0..=10).contains(&places) {
        return Err(Value::Error(Error::Num));
    }
    Ok(Some(places))
}

/// A numeral as the two's-complement number it states.
fn read_digits(text: &str, radix: u32, width: u32) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 10 {
        return None;
    }
    let mut value = 0u64;
    for character in text.chars() {
        let digit = u64::from(character.to_digit(radix)?);
        value = value.checked_mul(u64::from(radix))?.checked_add(digit)?;
    }
    let limit = 1u64 << width;
    if value >= limit {
        return None;
    }
    if text.chars().count() == 10 && value >= (limit >> 1) {
        return Some(i64::try_from(value).ok()? - i64::try_from(limit).ok()?);
    }
    i64::try_from(value).ok()
}

/// A numeral's value as the number a cell holds.
#[expect(
    clippy::cast_precision_loss,
    reason = "a numeral of forty bits is far inside the range a double holds exactly"
)]
fn signed(value: i64) -> f64 {
    value as f64
}

/// A number written as a numeral in `radix` at `width` bits.
fn write_digits(value: f64, radix: u32, width: u32, places: Option<i64>) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let value = value.trunc();
    let limit = 1i64 << width;
    let half = limit >> 1;
    let value = super::whole(value);
    if value < -half || value >= half {
        return None;
    }
    let unsigned = if value < 0 {
        u64::try_from(value + limit).ok()?
    } else {
        u64::try_from(value).ok()?
    };
    let mut digits = Vec::new();
    let mut remaining = unsigned;
    loop {
        let digit = u32::try_from(remaining % u64::from(radix)).ok()?;
        digits.push(char::from_digit(digit, radix)?.to_ascii_uppercase());
        remaining /= u64::from(radix);
        if remaining == 0 {
            break;
        }
    }
    if value >= 0
        && let Some(places) = places
    {
        if i64::try_from(digits.len()).ok()? > places {
            return None;
        }
        while i64::try_from(digits.len()).ok()? < places {
            digits.push('0');
        }
    }
    if digits.len() > 10 {
        return None;
    }
    digits.reverse();
    Some(digits.into_iter().collect())
}

/// `BITAND(number1, number2)`
pub(super) fn bitand(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    bits(args, ev, |left, right| left & right)
}

/// `BITOR(number1, number2)`
pub(super) fn bitor(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    bits(args, ev, |left, right| left | right)
}

/// `BITXOR(number1, number2)`
pub(super) fn bitxor(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    bits(args, ev, |left, right| left ^ right)
}

/// One bit operation over two whole numbers.
fn bits(args: &[Operand], ev: &mut Evaluator<'_>, apply: impl Fn(u64, u64) -> u64) -> Value {
    let (left, right) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let (Some(left), Some(right)) = (bit_number(left), bit_number(right)) else {
        return Value::Error(Error::Num);
    };
    Value::Number(bits_to_number(apply(left, right)))
}

/// `BITLSHIFT(number, shift)`
pub(super) fn bitlshift(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    shift(args, ev, true)
}

/// `BITRSHIFT(number, shift)`
pub(super) fn bitrshift(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    shift(args, ev, false)
}

/// `BITLSHIFT` and `BITRSHIFT`.
fn shift(args: &[Operand], ev: &mut Evaluator<'_>, left: bool) -> Value {
    let (number, shift) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let Some(number) = bit_number(number) else {
        return Value::Error(Error::Num);
    };
    let shift = super::whole(shift);
    if !(-53..=53).contains(&shift) {
        return Value::Error(Error::Num);
    }
    let amount = shift.unsigned_abs();
    let shifted = if (shift >= 0) == left {
        number.saturating_mul(1u64 << u32::try_from(amount).unwrap_or(0))
    } else {
        number >> u32::try_from(amount).unwrap_or(0)
    };
    if shifted >= 1u64 << 48 {
        return Value::Error(Error::Num);
    }
    Value::Number(bits_to_number(shifted))
}

/// A number as a bit pattern, when it is one Excel accepts.
fn bit_number(value: f64) -> Option<u64> {
    if !value.is_finite() || value < 0.0 || value >= 281_474_976_710_656.0 {
        return None;
    }
    u64::try_from(super::whole(value)).ok()
}

/// A bit pattern as the number a cell holds.
#[expect(
    clippy::cast_precision_loss,
    reason = "a bit pattern below 2^48 is far inside the range a double holds exactly"
)]
fn bits_to_number(value: u64) -> f64 {
    value as f64
}

/// `DELTA(number1, [number2])`
pub(super) fn delta(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let first = match super::number(args, 0, ev) {
        Ok(first) => first,
        Err(error) => return error,
    };
    let second = match number_or(args, 1, 0.0, ev) {
        Ok(second) => second,
        Err(error) => return error,
    };
    Value::Number(if numbers::same(first, second) {
        1.0
    } else {
        0.0
    })
}

/// `GESTEP(number, [step])`
pub(super) fn gestep(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let step = match number_or(args, 1, 0.0, ev) {
        Ok(step) => step,
        Err(error) => return error,
    };
    Value::Number(if number >= step { 1.0 } else { 0.0 })
}

/// `ERF(lower, [upper])`
pub(super) fn erf(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let lower = match super::number(args, 0, ev) {
        Ok(lower) => lower,
        Err(error) => return error,
    };
    let upper = if super::given(args, 1) {
        match super::number(args, 1, ev) {
            Ok(upper) => upper,
            Err(error) => return error,
        }
    } else {
        return Value::Number(error_function(lower));
    };
    Value::Number(error_function(upper) - error_function(lower))
}

/// `ERFC(number)`
pub(super) fn erfc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::number(args, 0, ev) {
        Ok(number) => {
            let answer = complementary_error_function(number);
            Value::Number(answer)
        }
        Err(error) => error,
    }
}

/// The error function, `erf(x) = sign(x)·P(1/2, x²)`: the regularised lower incomplete gamma of the
/// square, which is the shape the error function has.
fn error_function(value: f64) -> f64 {
    if value.is_nan() {
        return f64::NAN;
    }
    if value.is_infinite() {
        return value.signum();
    }
    let magnitude = gamma_p(value * value);
    if value < 0.0 { -magnitude } else { magnitude }
}

/// The complementary error function. A large argument's answer is summed as `Q(1/2, x²)` itself
/// rather than taken as `1 - erf`, whose subtraction would cost every digit of a small answer.
fn complementary_error_function(value: f64) -> f64 {
    if value.is_nan() {
        return f64::NAN;
    }
    if value.is_infinite() {
        return if value < 0.0 { 2.0 } else { 0.0 };
    }
    if value < 0.0 {
        return 2.0 - complementary_error_function(-value);
    }
    if value >= 2.0 {
        gamma_q(value * value)
    } else {
        1.0 - error_function(value)
    }
}

/// `P(1/2, x)`, the regularised lower incomplete gamma: the series below one and a half, where it
/// converges quickly, and the continued fraction's complement above.
fn gamma_p(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x < 1.5 {
        gamma_series(x)
    } else {
        1.0 - gamma_fraction(x)
    }
}

/// `Q(1/2, x)`, the regularised upper incomplete gamma, summed directly where it is small.
fn gamma_q(x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    if x < 1.5 {
        1.0 - gamma_series(x)
    } else {
        gamma_fraction(x)
    }
}

/// `P(1/2, x)` by its series, `x^n / (1/2 · 3/2 · … · (1/2 + n))` summed until a term stops
/// moving the sum.
fn gamma_series(x: f64) -> f64 {
    let mut sum = 2.0;
    let mut term = sum;
    let mut denominator = 0.5;
    for _ in 0..SERIES_TERMS {
        denominator += 1.0;
        term *= x / denominator;
        sum += term;
        if term.abs() < sum.abs() * SERIES_EPSILON {
            break;
        }
    }
    sum * (-x + 0.5 * x.ln() - ln_gamma_half()).exp()
}

/// `Q(1/2, x)` by its continued fraction, evaluated by Lentz's method.
#[expect(
    clippy::many_single_char_names,
    reason = "Lentz's method names its terms b, c, d and h, and a longer name would hide which one a line moves"
)]
fn gamma_fraction(x: f64) -> f64 {
    let mut b = x + 0.5;
    let mut c = 1.0 / CONTINUED_FRACTION_TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for index in 1..=SERIES_TERMS {
        #[expect(
            clippy::cast_precision_loss,
            reason = "the term index is bounded by the iteration count, far inside the mantissa"
        )]
        let index = index as f64;
        let numerator = -index * (index - 0.5);
        b += 2.0;
        d = numerator * d + b;
        if d.abs() < CONTINUED_FRACTION_TINY {
            d = CONTINUED_FRACTION_TINY;
        }
        c = b + numerator / c;
        if c.abs() < CONTINUED_FRACTION_TINY {
            c = CONTINUED_FRACTION_TINY;
        }
        d = 1.0 / d;
        let step = d * c;
        h *= step;
        if (step - 1.0).abs() < SERIES_EPSILON {
            break;
        }
    }
    (-x + 0.5 * x.ln() - ln_gamma_half()).exp() * h
}

/// `ln Γ(1/2)`, which is `ln √π`.
fn ln_gamma_half() -> f64 {
    0.5 * std::f64::consts::PI.ln()
}

/// The terms either expansion is summed over before it stops on its own.
const SERIES_TERMS: usize = 300;

/// The relative change at which a term stops moving the sum.
const SERIES_EPSILON: f64 = 1e-17;

/// The floor Lentz's method holds a divisor at, so a step cannot divide by zero.
const CONTINUED_FRACTION_TINY: f64 = 1e-300;

/// `COMPLEX(real, imaginary, [suffix])`
pub(super) fn complex(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (real, imaginary) = match both(super::number(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let suffix = if super::given(args, 2) {
        match super::string(args, 2, ev) {
            Ok(suffix) if suffix == "i" || suffix == "j" => suffix,
            Ok(_) => return Value::Error(Error::Value),
            Err(error) => return error,
        }
    } else {
        "i".to_owned()
    };
    Value::Text(write_complex(Complex { real, imaginary }, &suffix))
}

/// One complex number.
#[derive(Clone, Copy)]
struct Complex {
    real: f64,
    imaginary: f64,
}

/// The complex number a value states.
fn read_complex(value: &Value) -> Option<Complex> {
    match value {
        Value::Number(number) => Some(Complex {
            real: *number,
            imaginary: 0.0,
        }),
        Value::Text(text) => parse_complex(text),
        _ => None,
    }
}

/// A complex number read from its Excel spelling.
fn parse_complex(text: &str) -> Option<Complex> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (body, suffix) = match text.strip_suffix('i') {
        Some(body) => (body, true),
        None => match text.strip_suffix('j') {
            Some(body) => (body, true),
            None => (text, false),
        },
    };
    if !suffix {
        // A spelling with no imaginary mark is a real number, not an imaginary one.
        let real = text.parse::<f64>().ok()?;
        return Some(Complex {
            real,
            imaginary: 0.0,
        });
    }
    if body.is_empty() {
        return Some(Complex {
            real: 0.0,
            imaginary: 1.0,
        });
    }
    if body == "+" {
        return Some(Complex {
            real: 0.0,
            imaginary: 1.0,
        });
    }
    if body == "-" {
        return Some(Complex {
            real: 0.0,
            imaginary: -1.0,
        });
    }
    let split = body
        .char_indices()
        .rev()
        .find(|(index, character)| {
            (*character == '+' || *character == '-')
                && *index > 0
                && !matches!(
                    body.as_bytes().get(index.saturating_sub(1)),
                    Some(b'e' | b'E')
                )
        })
        .map(|(index, _)| index);
    if let Some(index) = split {
        let real = body.get(..index)?.parse::<f64>().ok()?;
        let imaginary = match body.get(index..)? {
            "+" => 1.0,
            "-" => -1.0,
            part => part.parse::<f64>().ok()?,
        };
        Some(Complex { real, imaginary })
    } else {
        let imaginary = body.parse::<f64>().ok()?;
        Some(Complex {
            real: 0.0,
            imaginary,
        })
    }
}

/// A complex number written the way Excel writes one.
fn write_complex(value: Complex, suffix: &str) -> String {
    let real = if value.real.abs() < 1e-15 {
        0.0
    } else {
        value.real
    };
    let imaginary = if value.imaginary.abs() < 1e-15 {
        0.0
    } else {
        value.imaginary
    };
    let real_text = numbers::general(real);
    let imaginary_text = numbers::general(imaginary.abs());
    if imaginary == 0.0 {
        return real_text;
    }
    let magnitude = if imaginary_text == "1" {
        String::new()
    } else {
        imaginary_text
    };
    if real == 0.0 {
        return if imaginary < 0.0 {
            format!("-{magnitude}{suffix}")
        } else {
            format!("{magnitude}{suffix}")
        };
    }
    format!(
        "{real_text}{}{magnitude}{suffix}",
        if imaginary < 0.0 { "-" } else { "+" }
    )
}

/// The value a complex function reads, or the error it states.
fn complex_arg(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Result<Complex, Value> {
    let value = super::value(args, index, ev);
    if let Some(error) = value.error() {
        return Err(Value::Error(error));
    }
    match read_complex(&value) {
        Some(value) => Ok(value),
        None => Err(Value::Error(Error::Num)),
    }
}

/// Every complex value one argument contributes: a reference's cells or an array's elements, each
/// read as Excel's complex text or as the number it is. `IMSUM` and `IMPRODUCT` aggregate, so a
/// range argument is every cell it holds rather than the one an implicit intersection would pick.
fn complex_values(
    args: &[Operand],
    index: usize,
    ev: &mut Evaluator<'_>,
) -> Result<Vec<Complex>, Value> {
    let value = args[index].array(ev);
    if let Some(error) = value.error() {
        return Err(Value::Error(error));
    }
    let mut values = Vec::new();
    for cell in super::flat(&value) {
        match cell {
            Value::Empty => {}
            Value::Bool(flag) => values.push(Complex {
                real: if *flag { 1.0 } else { 0.0 },
                imaginary: 0.0,
            }),
            other => match read_complex(other) {
                Some(value) => values.push(value),
                None => return Err(Value::Error(Error::Num)),
            },
        }
    }
    Ok(values)
}

/// `IMABS(number)`
pub(super) fn imabs(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => {
            Value::Number((value.real * value.real + value.imaginary * value.imaginary).sqrt())
        }
        Err(error) => error,
    }
}

/// `IMAGINARY(number)`
pub(super) fn imaginary(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Number(value.imaginary),
        Err(error) => error,
    }
}

/// `IMREAL(number)`
pub(super) fn imreal(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Number(value.real),
        Err(error) => error,
    }
}

/// `IMCONJUGATE(number)`
pub(super) fn imconjugate(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Text(write_complex(
            Complex {
                real: value.real,
                imaginary: -value.imaginary,
            },
            "i",
        )),
        Err(error) => error,
    }
}

/// `IMSUM(...)`
pub(super) fn imsum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut total = Complex {
        real: 0.0,
        imaginary: 0.0,
    };
    for index in 0..args.len() {
        match complex_values(args, index, ev) {
            Ok(values) => {
                for value in values {
                    total.real += value.real;
                    total.imaginary += value.imaginary;
                }
            }
            Err(error) => return error,
        }
    }
    Value::Text(write_complex(total, "i"))
}

/// `IMPRODUCT(...)`
pub(super) fn improduct(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut total = Complex {
        real: 1.0,
        imaginary: 0.0,
    };
    for index in 0..args.len() {
        match complex_values(args, index, ev) {
            Ok(values) => {
                for value in values {
                    total = multiply(total, value);
                }
            }
            Err(error) => return error,
        }
    }
    Value::Text(write_complex(total, "i"))
}

/// `IMSUB(number1, number2)`
pub(super) fn imsub(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (left, right) = match both(complex_arg(args, 0, ev), complex_arg(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    Value::Text(write_complex(
        Complex {
            real: left.real - right.real,
            imaginary: left.imaginary - right.imaginary,
        },
        "i",
    ))
}

/// `IMDIV(number1, number2)`
pub(super) fn imdiv(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (left, right) = match both(complex_arg(args, 0, ev), complex_arg(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let denominator = right.real * right.real + right.imaginary * right.imaginary;
    if denominator == 0.0 {
        return Value::Error(Error::Num);
    }
    Value::Text(write_complex(
        Complex {
            real: (left.real * right.real + left.imaginary * right.imaginary) / denominator,
            imaginary: (left.imaginary * right.real - left.real * right.imaginary) / denominator,
        },
        "i",
    ))
}

/// `IMPOWER(number, power)`
pub(super) fn impower(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = match complex_arg(args, 0, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    let power = match super::number(args, 1, ev) {
        Ok(power) => power,
        Err(error) => return error,
    };
    if value.real == 0.0 && value.imaginary == 0.0 {
        return if power == 0.0 {
            Value::Error(Error::Num)
        } else {
            Value::Text("0".to_owned())
        };
    }
    let logarithm = logarithm(value);
    Value::Text(write_complex(
        exponent(Complex {
            real: logarithm.real * power,
            imaginary: logarithm.imaginary * power,
        }),
        "i",
    ))
}

/// `IMSQRT(number)`
pub(super) fn imsqrt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => {
            let modulus = (value.real * value.real + value.imaginary * value.imaginary).sqrt();
            let real = f64::midpoint(modulus, value.real).sqrt();
            let sign = if value.imaginary < 0.0 { -1.0 } else { 1.0 };
            let imaginary = f64::midpoint(modulus, -value.real).sqrt() * sign;
            Value::Text(write_complex(Complex { real, imaginary }, "i"))
        }
        Err(error) => error,
    }
}

/// `IMEXP(number)`
pub(super) fn imexp(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Text(write_complex(
            exponent(Complex {
                real: value.real,
                imaginary: value.imaginary,
            }),
            "i",
        )),
        Err(error) => error,
    }
}

/// `IMLN(number)`
pub(super) fn imln(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Text(write_complex(logarithm(value), "i")),
        Err(error) => error,
    }
}

/// `IMLOG10(number)`
pub(super) fn imlog10(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    logarithm_base(args, ev, 10.0)
}

/// `IMLOG2(number)`
pub(super) fn imlog2(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    logarithm_base(args, ev, 2.0)
}

/// `IMLOG10` and `IMLOG2`.
fn logarithm_base(args: &[Operand], ev: &mut Evaluator<'_>, base: f64) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => {
            let logarithm = logarithm(value);
            Value::Text(write_complex(
                Complex {
                    real: logarithm.real / base.ln(),
                    imaginary: logarithm.imaginary / base.ln(),
                },
                "i",
            ))
        }
        Err(error) => error,
    }
}

/// `IMSIN(number)`
pub(super) fn imsin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Text(write_complex(
            Complex {
                real: value.real.sin() * value.imaginary.cosh(),
                imaginary: value.real.cos() * value.imaginary.sinh(),
            },
            "i",
        )),
        Err(error) => error,
    }
}

/// `IMCOS(number)`
pub(super) fn imcos(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match complex_arg(args, 0, ev) {
        Ok(value) => Value::Text(write_complex(
            Complex {
                real: value.real.cos() * value.imaginary.cosh(),
                imaginary: -(value.real.sin() * value.imaginary.sinh()),
            },
            "i",
        )),
        Err(error) => error,
    }
}

/// `IMTAN(number)`
pub(super) fn imtan(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = match complex_arg(args, 0, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    let sine = Complex {
        real: value.real.sin() * value.imaginary.cosh(),
        imaginary: value.real.cos() * value.imaginary.sinh(),
    };
    let cosine = Complex {
        real: value.real.cos() * value.imaginary.cosh(),
        imaginary: -(value.real.sin() * value.imaginary.sinh()),
    };
    let denominator = cosine.real * cosine.real + cosine.imaginary * cosine.imaginary;
    if denominator == 0.0 {
        return Value::Error(Error::Num);
    }
    Value::Text(write_complex(
        Complex {
            real: (sine.real * cosine.real + sine.imaginary * cosine.imaginary) / denominator,
            imaginary: (sine.imaginary * cosine.real - sine.real * cosine.imaginary) / denominator,
        },
        "i",
    ))
}

/// The product of two complex numbers.
fn multiply(left: Complex, right: Complex) -> Complex {
    Complex {
        real: left.real * right.real - left.imaginary * right.imaginary,
        imaginary: left.real * right.imaginary + left.imaginary * right.real,
    }
}

/// `e` raised to a complex power.
fn exponent(value: Complex) -> Complex {
    let modulus = value.real.exp();
    Complex {
        real: modulus * value.imaginary.cos(),
        imaginary: modulus * value.imaginary.sin(),
    }
}

/// The natural logarithm of a complex number.
fn logarithm(value: Complex) -> Complex {
    Complex {
        real: (value.real * value.real + value.imaginary * value.imaginary)
            .sqrt()
            .ln(),
        imaginary: value.imaginary.atan2(value.real),
    }
}

#[cfg(test)]
mod tests {
    use super::{complementary_error_function, error_function};

    /// The error function answers to the last digit a double holds, in both directions of the
    /// argument, and `ERF(6)` is one to the last digit.
    #[test]
    fn the_error_function_answers_to_the_doubles_own_precision() {
        for (value, expected) in [
            (0.0, 0.0),
            (1.0, 0.842_700_792_949_714_9),
            (-1.0, -0.842_700_792_949_714_9),
            (0.5, 0.520_499_877_813_046_6),
        ] {
            let answer = error_function(value);
            assert!(
                (answer - expected).abs() < 1e-15,
                "erf({value}) answered {answer}, expected {expected}"
            );
        }
        assert_eq!(error_function(6.0), 1.0);
    }

    /// The complement is summed on its own where it is small, so `ERFC` keeps every digit of an
    /// answer that `1 - ERF` would lose.
    #[test]
    fn the_complementary_error_function_keeps_its_small_answers() {
        for (value, expected) in [
            (1.0, 0.157_299_207_050_285_13),
            (-1.0, 1.842_700_792_949_715),
            (2.0, 0.004_677_734_981_047_265),
        ] {
            let answer = complementary_error_function(value);
            assert!(
                (answer - expected).abs() < 1e-15,
                "erfc({value}) answered {answer}, expected {expected}"
            );
        }
        assert!(complementary_error_function(6.0) > 0.0);
    }
}
