//! How the engine prints and compares a spreadsheet number.
//!
//! Excel keeps a value as a double but displays and compares it in fifteen significant decimal
//! digits: a display shows at most fifteen, and two values that agree at fifteen digits are equal.
//! [`general`] is the General format under that rule, [`round_significant`] the fifteen-digit
//! decimal those two acts round to — never what a value is stored or carried between operations
//! as — [`decimal_round`] the ROUND family's own rule, which rounds the decimal a person sees
//! rather than the double's binary product, and [`js_number`] the spelling a produced part stores
//! a value with: the request writer's own shortest round-trip form, not the display.
//!
//! The rule is the one [`crate::numfmt`] already applies to a formatted cell, stated once here so
//! the formula half, the reading and the renderer cannot disagree about it.

/// A value as the fifteen significant decimal digits Excel displays and compares at.
///
/// The decimal is formed first (`d.dddddddddddddde±NN`) and read back, so the result is the
/// double nearest the fifteen-digit decimal — the value a display or a comparison sees — rather
/// than a binary rounding that can land a unit in the last place away. It is not the value a
/// result is stored or carried between operations as; Excel keeps the full double there.
pub(crate) fn round_significant(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    format!("{value:.14e}").parse::<f64>().unwrap_or(value)
}

/// How a value is rounded to a stated number of decimal places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rounding {
    /// To the nearest, a half away from zero.
    Half,
    /// Away from zero.
    Up,
    /// Toward zero.
    Down,
}

/// `value` rounded to `places` decimal places the way Excel rounds it: the fifteen significant
/// decimal digits a person sees, rounded half away from zero.
///
/// The binary product is not that number. `ROUND(1.005,2)` is 1.01 because the decimal is 1.005,
/// while the double nearest it is 1.00499999999999989, which scaling by a hundred rounds down to 1.
/// A place above the value's leading digit leaves nothing to keep — `ROUND(5,-2)` and `ROUND(123,-16)`
/// are both zero — and a place finer than the fifteen digits is the value itself.
pub(crate) fn decimal_round(value: f64, places: i32, mode: Rounding) -> f64 {
    // A place past the exponent a double can state is the same answer as one at the edge of it, and
    // clamping first keeps the exponent arithmetic below inside its own range.
    let places = places.clamp(-400, 400);
    if !value.is_finite() || value == 0.0 || places > 15 {
        return value;
    }
    let text = format!("{:.14e}", value.abs());
    let Some((mantissa, exponent)) = text.split_once('e') else {
        return value;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    // The index of the first digit to drop, counted from the leading significant digit. A negative
    // one means the rounding place is above the leading digit, with leading zeros between them.
    let drop = exponent.saturating_add(places).saturating_add(1);
    if drop >= i32::try_from(digits.len()).unwrap_or(0) {
        return value;
    }
    let keep = usize::try_from(drop.max(0)).unwrap_or(0);
    let mut kept = digits[..keep].to_vec();
    let dropped = &digits[keep..];
    let away = match mode {
        // Only the leading zeros are dropped, so nothing rounds toward the place; rounding away
        // from zero always does, which is why `ROUNDUP(5,-2)` is 100 and `ROUND(5,-2)` is zero.
        Rounding::Half if drop < 0 => false,
        Rounding::Half => dropped.first().is_some_and(|digit| *digit >= b'5'),
        Rounding::Up => dropped.iter().any(|digit| *digit != b'0'),
        Rounding::Down => false,
    };
    if away {
        carry(&mut kept);
    }
    if kept.is_empty() {
        return 0.0;
    }
    let rounded = format!(
        "{}e{}",
        std::str::from_utf8(&kept).unwrap_or("0"),
        exponent - drop + 1
    )
    .parse::<f64>()
    .unwrap_or(value);
    if value < 0.0 { -rounded } else { rounded }
}

/// One added to a string of decimal digits, carrying as it goes.
fn carry(digits: &mut Vec<u8>) {
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit += 1;
            return;
        }
    }
    digits.insert(0, b'1');
}

/// Whether two numbers agree at fifteen significant digits, which is how Excel compares them.
#[expect(
    clippy::float_cmp,
    reason = "two values that agree at fifteen digits are the same value to Excel, and the rounded \
              doubles are exactly equal or they are not"
)]
pub(crate) fn same(left: f64, right: f64) -> bool {
    round_significant(left) == round_significant(right)
}

/// The exponent of a value's leading significant digit, read from the same fifteen-digit decimal
/// the display rounds from.
fn decade(value: f64) -> i32 {
    let text = format!("{:.14e}", value.abs());
    text.split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or(0)
}

/// A number as Excel's General format shows it: at most fifteen significant digits, never the
/// double's full expansion. `0.1 + 0.2` prints `0.3`.
///
/// A whole value inside the range a person reads as a number prints without a fraction; a value
/// of 1e15 or more, or below 1e-4, prints in the exponent form Excel switches to, with its
/// exponent signed and at least two digits wide. Trailing zeros of a fractional part are dropped,
/// so the text states the value and not the budget it was held to.
pub(crate) fn general(value: f64) -> String {
    if !value.is_finite() {
        // A number the double cannot hold is the error Excel answers with. A value is sanitised
        // before it reaches a reader or a part, so nothing should get here; printing `0` would be a
        // guess if it did.
        return "#NUM!".to_string();
    }
    let value = round_significant(value);
    if value == 0.0 {
        return "0".to_string();
    }
    let exponent = decade(value);
    if !(-4..15).contains(&exponent) {
        let text = format!("{value:.14e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let exponent: i32 = exponent.parse().unwrap_or(0);
        return format!("{mantissa}E{exponent:+03}");
    }
    // A positional spelling carries at most fifteen significant digits: the places after the
    // point are what is left of fifteen once the integer part is counted.
    let places = usize::try_from(14 - exponent).unwrap_or(0);
    let text = format!("{value:.places$}");
    // Only a fractional part's trailing zeros are dropped; a whole number's own zeros state its
    // magnitude and must stay (`100000000000000` is not `1`).
    if let Some((integer, fraction)) = text.split_once('.') {
        let fraction = fraction.trim_end_matches('0');
        if fraction.is_empty() {
            integer.to_string()
        } else {
            format!("{integer}.{fraction}")
        }
    } else {
        text
    }
}

/// A number as a produced part stores it: the shortest spelling that round-trips, whole-valued
/// doubles without a fraction, a negative zero as `0`, and the exponent form JavaScript switches
/// to below 1e-6 or at 1e21. The stored value is the full double; only the display is held to
/// fifteen digits.
pub(crate) fn js_number(value: f64) -> String {
    if !value.is_finite() {
        // Nothing stores a value that is not a number: a computed one is sanitised to `#NUM!`
        // before a part sees it, so this branch is unreachable rather than a spelling.
        return "#NUM!".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs();
    if (1e-6..1e21).contains(&magnitude) {
        return format!("{value}");
    }
    let text = format!("{value:e}");
    match text.split_once('e') {
        Some((mantissa, exponent)) if !exponent.starts_with('-') => {
            format!("{mantissa}e+{exponent}")
        }
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::{general, round_significant, same};

    #[test]
    fn general_shows_fifteen_digits_and_never_the_double() {
        assert_eq!(general(0.1 + 0.2), "0.3");
        assert_eq!(general(1.0 / 3.0), "0.333333333333333");
        assert_eq!(general(42.0), "42");
        assert_eq!(general(-0.0), "0");
        assert_eq!(general(1234.5), "1234.5");
        assert_eq!(general(123_456_789_012_345.0), "123456789012345");
        assert_eq!(general(1_234_567_890_123_456.0), "1.23456789012346E+15");
        assert_eq!(general(1e15), "1E+15");
        assert_eq!(general(1e-4), "0.0001");
        assert_eq!(general(1e-5), "1E-05");
        assert_eq!(general(1.5e-5), "1.5E-05");
    }

    /// A whole number's own zeros state its magnitude, so only a fractional part's trailing zeros
    /// are dropped.
    #[test]
    fn general_keeps_a_whole_numbers_zeros() {
        assert_eq!(general(100_000_000_000_000.0), "100000000000000");
        assert_eq!(general(-100_000_000_000_000.0), "-100000000000000");
        assert_eq!(general(250_000_000_000_000.0), "250000000000000");
        assert_eq!(general(9.99e14), "999000000000000");
    }

    /// Excel rounds the decimal a person sees, not the double's binary product: 1.005 is stored as
    /// the double just below it, and scaling that by a hundred rounds the wrong way.
    #[test]
    fn decimal_round_rounds_the_decimal_excel_shows() {
        use super::{Rounding, decimal_round};
        for (value, places, expected) in [
            (1.005, 2, 1.01),
            (1.015, 2, 1.02),
            (1.025, 2, 1.03),
            (8.325, 2, 8.33),
            (0.285, 2, 0.29),
            (2.675, 2, 2.68),
            (-1.005, 2, -1.01),
            (1250.0, -2, 1300.0),
            (1234.5, -2, 1200.0),
            (0.005, 2, 0.01),
            (0.004, 2, 0.0),
        ] {
            let answer = decimal_round(value, places, Rounding::Half);
            assert!(
                super::same(answer, expected),
                "{value} to {places} places: {answer}, expected {expected}"
            );
        }
        // Away from zero and toward it keep their own directions on the same decimal.
        assert!(super::same(decimal_round(1.005, 2, Rounding::Up), 1.01));
        assert!(super::same(decimal_round(1.005, 2, Rounding::Down), 1.0));
        assert!(super::same(decimal_round(-1.005, 2, Rounding::Down), -1.0));
    }

    /// A place above the value's leading digit leaves nothing to round toward: `ROUND` and
    /// `ROUNDDOWN` answer zero, and only rounding away from zero leaves the place itself.
    #[test]
    fn a_place_above_the_value_rounds_to_nothing_or_to_the_place() {
        use super::{Rounding, decimal_round};
        for (value, places) in [(5.0, -2), (0.5, -1), (5234.0, -5), (123.0, -16)] {
            assert_eq!(decimal_round(value, places, Rounding::Half), 0.0);
            assert_eq!(decimal_round(value, places, Rounding::Down), 0.0);
        }
        assert_eq!(decimal_round(5.0, -2, Rounding::Up), 100.0);
        assert_eq!(decimal_round(123.0, -16, Rounding::Up), 1e16);
        // The place the value's own leading digit sits at still rounds to it.
        assert_eq!(decimal_round(50.0, -2, Rounding::Half), 100.0);
        assert_eq!(decimal_round(49.0, -2, Rounding::Half), 0.0);
        // A place at the edge of what an integer can state is the same answer, not an overflow.
        assert_eq!(decimal_round(5.0, i32::MIN, Rounding::Half), 0.0);
        assert!(decimal_round(5.0, i32::MIN, Rounding::Up).is_infinite());
    }

    #[test]
    fn a_number_is_the_one_javascript_prints() {
        assert_eq!(crate::number::js_number(2.0), "2");
        assert_eq!(crate::number::js_number(2.5), "2.5");
        assert_eq!(crate::number::js_number(0.0), "0");
        // JavaScript prints a negative zero as `0`, which a zero turn's sine would otherwise break.
        assert_eq!(crate::number::js_number(-0.0), "0");
        // Below 1e-6 and at or above 1e21 JavaScript switches to the exponent form.
        assert_eq!(
            crate::number::js_number(6.123_233_995_736_766e-17),
            "6.123233995736766e-17"
        );
        assert_eq!(crate::number::js_number(1e-7), "1e-7");
        assert_eq!(crate::number::js_number(1e21), "1e+21");
        // A whole value is printed from the digits its shortest spelling needs, padded with zeros,
        // not from the double's exact binary value: the two differ past 2^53.
        assert_eq!(
            crate::number::js_number(1.234_567_890_123_456_8e18),
            "1234567890123456800"
        );
        assert_eq!(crate::number::js_number(1e20), "100000000000000000000");
        // Between the fraction and exponent thresholds the fixed form is used, however small.
        assert_eq!(crate::number::js_number(1.5e-6), "0.0000015");
        // A value is stored as the full double: only the display is held to fifteen digits.
        assert_eq!(
            crate::number::js_number(0.300_000_000_000_000_04),
            "0.30000000000000004"
        );
    }

    #[test]
    fn fifteen_digits_decide_equality() {
        assert!(same(0.1 + 0.2, 0.3));
        assert!(!same(1.0, 1.000_000_000_000_1));
        assert_eq!(round_significant(0.300_000_000_000_000_04), 0.3);
    }
}
