//! The workbook's own way of writing an instant: a day count with a fraction, and the two systems
//! a workbook may count from.
//!
//! Excel stores a date as a serial number of days since a base, with the time of day as the
//! fraction. The 1900 system counts 1900-01-01 as 1 and, because Lotus 1-2-3 did, keeps a
//! twenty-ninth of February 1900 that never happened — serial 60 — so every serial from 61 on is
//! one higher than the calendar says. Its day 0 is the `1900-01-00` Excel shows for a zero date:
//! year 1900, month 1, day 0. The 1904 system counts 1904-01-01 as 0. A workbook states
//! which system it uses (`workbookPr/@date1904`), and both directions here take that flag.
//!
//! The civil calendar itself is [`crate::numfmt`]'s: one conversion from a serial to a civil date
//! serves the displayed number and the computed `YEAR`/`MONTH`/`DAY` alike, so the two cannot name
//! different days. What this module adds is the direction a formula needs — a civil date and a time
//! of day to the serial `DATE`, `TIME` and the moment-taking functions answer with.
//!
//! Nothing here reads a clock: the moment a volatile function answers with is the caller's
//! ([`crate::Moment`]), converted to the workbook's own serial in the zone the caller states.

use crate::numfmt::{
    EPOCH_1900, EPOCH_1904, SERIAL_LIMIT, civil_date, civil_from_days, days_from_civil,
};

/// The serial a count of days names in the workbook's own system.
#[must_use]
pub(crate) fn serial_of_days(days: i64, date1904: bool) -> f64 {
    if date1904 {
        return whole(days - EPOCH_1904);
    }
    let serial = days - EPOCH_1900;
    // Serial 60 is the 1900-02-29 Lotus kept, so every day after it is numbered one higher.
    if serial > 59 {
        whole(serial + 1)
    } else {
        whole(serial)
    }
}

/// A whole day count as a number. A count this large is not a date a formula can hold, but it is
/// still a number rather than a panic.
#[expect(
    clippy::cast_precision_loss,
    reason = "a serial past 2^53 is not a date any formula states, and the nearest double is the honest answer"
)]
fn whole(days: i64) -> f64 {
    days as f64
}

/// The civil date a serial names, or `None` when the serial is not a date the workbook holds: a
/// negative one, or one past the calendar's own range in the system the workbook counts in.
///
/// Day 0 of the 1900 system is the `1900-01-00` Excel writes for a zero date — a year and a month
/// with a day of nothing — so `YEAR(0)`, `MONTH(0)` and `DAY(0)` answer as Excel answers them.
#[must_use]
pub(crate) fn civil_of(serial: f64, date1904: bool) -> Option<(i32, u32, u32)> {
    if !serial.is_finite() {
        return None;
    }
    let serial = serial.floor();
    if serial < 0.0 || serial > whole(SERIAL_LIMIT) {
        return None;
    }
    let (year, month, day) = civil_date(integer(serial), date1904)?;
    Some((i32::try_from(year).ok()?, month, day))
}

/// The time of day a serial names, as whole hours, minutes and seconds.
#[must_use]
pub(crate) fn clock_of(serial: f64) -> (u32, u32, u32) {
    if !serial.is_finite() {
        return (0, 0, 0);
    }
    let fraction = serial - serial.floor();
    let seconds = (fraction * SECONDS_PER_DAY).round();
    // A fraction that rounds up to the whole day is midnight, not a day later.
    let seconds = if seconds >= SECONDS_PER_DAY {
        0.0
    } else {
        seconds
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a fraction of a day is fewer than 86,400 seconds, and the clamp above keeps it at zero"
    )]
    let seconds = seconds as u32;
    (seconds / 3600, (seconds % 3600) / 60, seconds % 60)
}

/// The seconds in a day.
const SECONDS_PER_DAY: f64 = 86_400.0;

/// The serial Excel's `DATE` answers with: the year, month and day it is given, with a month or a
/// day outside its own range carried into the next one, as Excel carries them.
#[must_use]
pub(crate) fn serial_of_date(year: f64, month: f64, day: f64, date1904: bool) -> Option<f64> {
    if !year.is_finite() || !month.is_finite() || !day.is_finite() {
        return None;
    }
    let (year, month, day) = (year.trunc(), month.trunc(), day.trunc());
    // A year below 1900 is a two-digit year, as Excel reads it.
    let year = if (0.0..1900.0).contains(&year) {
        year + 1900.0
    } else {
        year
    };
    if !(1900.0..=9999.0).contains(&year) {
        return None;
    }
    let months = year.mul_add(12.0, month - 1.0);
    if !months.is_finite() || months.abs() > whole(SERIAL_LIMIT) * 12.0 {
        return None;
    }
    let year = months.div_euclid(12.0);
    let month = months.rem_euclid(12.0);
    let year = i32::try_from(integer(year)).ok()?;
    let month = u32::try_from(integer(month)).ok()? + 1;
    // The day is carried in the workbook's own serial arithmetic, which is how a day past the end
    // of a month lands on the next one — and how `DATE(1900,2,29)` is the day Lotus kept.
    let first = serial_of_days(days_from_civil(i64::from(year), month, 1), date1904);
    Some(first + whole(integer(day).checked_sub(1)?))
}

/// A whole number as an integer, for the parts of a date the range check above has already held.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is a whole number inside the calendar's own range"
)]
fn integer(value: f64) -> i64 {
    value as i64
}

/// The serial Excel's `TIME` answers with: the time of day the hours, minutes and seconds name,
/// with anything outside a day carried round it.
#[must_use]
pub(crate) fn serial_of_time(hour: f64, minute: f64, second: f64) -> Option<f64> {
    if !hour.is_finite() || !minute.is_finite() || !second.is_finite() {
        return None;
    }
    let seconds = hour.trunc() * 3600.0 + minute.trunc() * 60.0 + second.trunc();
    if seconds < 0.0 {
        return None;
    }
    let fraction = (seconds / SECONDS_PER_DAY).fract();
    Some(if fraction < 0.0 {
        fraction + 1.0
    } else {
        fraction
    })
}

/// The serial the moment names in the workbook's own system, the zone applied.
#[must_use]
pub(crate) fn serial_of_moment(moment: crate::Moment, date1904: bool) -> f64 {
    let local = moment
        .unix_seconds
        .saturating_add(i64::from(moment.zone_offset_minutes).saturating_mul(60));
    let days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let date = serial_of_days(days_from_civil(year, month, day), date1904);
    let fraction = i32::try_from(seconds).map_or(0.0, f64::from) / SECONDS_PER_DAY;
    date + fraction
}

#[cfg(test)]
mod tests {
    use super::{civil_of, clock_of, serial_of_date, serial_of_moment, serial_of_time};

    /// One instant, in a zone two hours ahead of UTC.
    fn moment(seconds: i64) -> crate::Moment {
        crate::Moment {
            unix_seconds: seconds,
            zone_offset_minutes: 120,
        }
    }

    #[test]
    fn the_1900_system_keeps_the_day_lotus_added() {
        assert_eq!(serial_of_date(1900.0, 1.0, 1.0, false), Some(1.0));
        assert_eq!(serial_of_date(1900.0, 2.0, 28.0, false), Some(59.0));
        // Serial 60 is the 1900-02-29 the calendar never had, and the day after it is 61.
        assert_eq!(civil_of(60.0, false), Some((1900, 2, 29)));
        assert_eq!(serial_of_date(1900.0, 2.0, 29.0, false), Some(60.0));
        assert_eq!(serial_of_date(1900.0, 2.0, 31.0, false), Some(62.0));
        assert_eq!(civil_of(59.0, false), Some((1900, 2, 28)));
    }

    /// Excel's zero date is the day before the 1900 system's first, and the 1904 system's day 0 is
    /// its own first day.
    #[test]
    fn the_1900_system_s_zero_date_is_the_day_before_its_first() {
        assert_eq!(civil_of(0.0, false), Some((1900, 1, 0)));
        assert_eq!(civil_of(0.5, false), Some((1900, 1, 0)));
        assert_eq!(civil_of(1.0, false), Some((1900, 1, 1)));
    }

    #[test]
    fn the_1904_system_counts_from_its_own_first_day() {
        assert_eq!(serial_of_date(1904.0, 1.0, 1.0, true), Some(0.0));
        assert_eq!(serial_of_date(1904.0, 1.0, 2.0, true), Some(1.0));
        assert_eq!(civil_of(0.0, true), Some((1904, 1, 1)));
        // The same civil day is one day less in the 1904 system.
        let modern = serial_of_date(2024.0, 2.0, 29.0, false).unwrap();
        let shifted = serial_of_date(2024.0, 2.0, 29.0, true).unwrap();
        assert_eq!(modern - shifted, 1462.0);
    }

    #[test]
    fn a_month_and_a_day_carry_into_the_next_one() {
        assert_eq!(
            serial_of_date(2024.0, 13.0, 1.0, false),
            serial_of_date(2025.0, 1.0, 1.0, false)
        );
        assert_eq!(
            serial_of_date(2024.0, 1.0, 0.0, false),
            serial_of_date(2023.0, 12.0, 31.0, false)
        );
    }

    #[test]
    fn the_time_of_day_is_the_fraction_of_the_day() {
        assert_eq!(
            clock_of(serial_of_time(12.0, 0.0, 0.0).unwrap()),
            (12, 0, 0)
        );
        assert_eq!(clock_of(serial_of_time(5.0, 0.0, 0.0).unwrap()), (5, 0, 0));
        // A time past midnight carries round the day.
        assert_eq!(clock_of(serial_of_time(26.0, 0.0, 0.0).unwrap()), (2, 0, 0));
    }

    #[test]
    fn the_moment_is_read_in_the_zone_it_states() {
        // 2024-01-01T00:00:00Z is 2024-01-01 02:00 in a zone two hours ahead.
        let serial = serial_of_moment(moment(1_704_067_200), false);
        assert_eq!(
            serial.floor(),
            serial_of_date(2024.0, 1.0, 1.0, false).unwrap()
        );
        assert_eq!(clock_of(serial), (2, 0, 0));
    }
}
