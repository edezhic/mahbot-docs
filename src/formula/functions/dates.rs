//! The date and time functions, which read and write the workbook's own serial numbers.
//!
//! [`dates`](crate::formula::dates) owns the conversion between a serial and a civil date, both
//! date systems and the 1900 leap day included; these functions only read their arguments and hand
//! the work over. The calendar's own arithmetic — the month a date is shifted by, the working days
//! between two of them, the fraction of a year — is stated here, on the civil calendar
//! [`dates`](crate::formula::dates) exposes. `TODAY` and `NOW` are the volatile pair: they read
//! the moment the caller stated ([`crate::FormulaInput::moment`]) and, with none stated, trap
//! [`Uncomputed::Volatile`] so the cell is uncomputed and named rather than showing a made-up date.

use super::{both, number, number_or, three};
use crate::formula::Error;
use crate::formula::Uncomputed;
use crate::formula::Value;
use crate::formula::dates;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::numfmt::{civil_from_days, days_from_civil};

/// `DATE(year, month, day)`
pub(super) fn date(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (year, month, day) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    match dates::serial_of_date(year, month, day, ev.date1904()) {
        Some(serial) => Value::Number(serial),
        None => Value::Error(Error::Num),
    }
}

/// `TIME(hour, minute, second)`
pub(super) fn time(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (hour, minute, second) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    match dates::serial_of_time(hour, minute, second) {
        Some(serial) => Value::Number(serial),
        None => Value::Error(Error::Num),
    }
}

/// `YEAR(serial)`
pub(super) fn year(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match civil(args, ev) {
        Ok((year, _, _)) => Value::Number(f64::from(year)),
        Err(error) => error,
    }
}

/// `MONTH(serial)`
pub(super) fn month(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match civil(args, ev) {
        Ok((_, month, _)) => Value::Number(f64::from(month)),
        Err(error) => error,
    }
}

/// `DAY(serial)`
pub(super) fn day(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match civil(args, ev) {
        Ok((_, _, day)) => Value::Number(f64::from(day)),
        Err(error) => error,
    }
}

/// `HOUR(serial)`
pub(super) fn hour(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match clock(args, ev) {
        Ok((hour, _, _)) => Value::Number(f64::from(hour)),
        Err(error) => error,
    }
}

/// `MINUTE(serial)`
pub(super) fn minute(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match clock(args, ev) {
        Ok((_, minute, _)) => Value::Number(f64::from(minute)),
        Err(error) => error,
    }
}

/// `SECOND(serial)`
pub(super) fn second(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match clock(args, ev) {
        Ok((_, _, second)) => Value::Number(f64::from(second)),
        Err(error) => error,
    }
}

/// `TODAY()`
pub(super) fn today(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    moment(args, ev, true)
}

/// `NOW()`
pub(super) fn now(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    moment(args, ev, false)
}

/// `TODAY` and `NOW`, which differ in whether the time of day is kept.
fn moment(_args: &[Operand], ev: &mut Evaluator<'_>, date_only: bool) -> Value {
    let Some(moment) = ev.moment() else {
        ev.trap(Uncomputed::Volatile);
        return Value::Error(Error::Value);
    };
    let serial = dates::serial_of_moment(moment, ev.date1904());
    Value::Number(if date_only { serial.floor() } else { serial })
}

/// The civil date a date function's argument names.
fn civil(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<(i32, u32, u32), Value> {
    let serial = number(args, 0, ev)?;
    dates::civil_of(serial, ev.date1904()).ok_or(Value::Error(Error::Num))
}

/// The time of day a date function's argument names.
fn clock(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<(u32, u32, u32), Value> {
    let serial = number(args, 0, ev)?;
    if !serial.is_finite() || serial < 0.0 {
        return Err(Value::Error(Error::Num));
    }
    Ok(dates::clock_of(serial))
}

/// `DATEDIF(start, end, unit)`
#[expect(
    clippy::similar_names,
    reason = "a date's two ends are named by the year, month and day each states"
)]
pub(super) fn datedif(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (start, end) = match both(serial(args, 0, ev), serial(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let unit = match super::string(args, 2, ev) {
        Ok(unit) => unit,
        Err(error) => return error,
    };
    if end < start {
        return Value::Error(Error::Num);
    }
    let (Some((year1, month1, day1)), Some((year2, month2, day2))) = (
        dates::civil_of(start, ev.date1904()),
        dates::civil_of(end, ev.date1904()),
    ) else {
        return Value::Error(Error::Num);
    };
    let months = (i64::from(year2) - i64::from(year1)) * 12
        + (i64::from(month2) - i64::from(month1))
        - i64::from(day2 < day1);
    match unit.to_ascii_uppercase().as_str() {
        "D" => Value::Number((end.floor() - start.floor()).max(0.0)),
        "Y" => Value::Number(whole_number(months.div_euclid(12))),
        "M" => Value::Number(whole_number(months)),
        "YM" => Value::Number(whole_number(months.rem_euclid(12))),
        "MD" => {
            let day = if day2 >= day1 {
                day2 - day1
            } else {
                let (year, month) = if month2 == 1 {
                    (year2 - 1, 12)
                } else {
                    (year2, month2 - 1)
                };
                days_in_month(year, month).saturating_sub(day1) + day2
            };
            Value::Number(f64::from(day))
        }
        "YD" => {
            let mut year = year2;
            let mut anniversary = date_serial(year, month1, day1, ev).unwrap_or(end);
            if anniversary > end {
                year -= 1;
                anniversary = date_serial(year, month1, day1, ev).unwrap_or(end);
            }
            Value::Number((end.floor() - anniversary.floor()).max(0.0))
        }
        _ => Value::Error(Error::Num),
    }
}

/// `DATEVALUE(text)`
pub(super) fn datevalue(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    match parse_date_text(&text, ev.date1904()) {
        Some(serial) => Value::Number(serial),
        None => Value::Error(Error::Value),
    }
}

/// `TIMEVALUE(text)`
pub(super) fn timevalue(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match super::string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    match parse_time_text(&text) {
        Some(serial) => Value::Number(serial),
        None => Value::Error(Error::Value),
    }
}

/// `DAYS(end, start)`
pub(super) fn days(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (end, start) = match both(serial(args, 0, ev), serial(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    Value::Number(end.floor() - start.floor())
}

/// `DAYS360(start, end, [method])`
#[expect(
    clippy::similar_names,
    reason = "a date's two ends are named by the year, month and day each states"
)]
pub(super) fn days360(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (start, end) = match both(serial(args, 0, ev), serial(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let european = if super::given(args, 2) {
        match super::logical(args, 2, ev) {
            Ok(method) => method,
            Err(error) => return error,
        }
    } else {
        false
    };
    let (Some((year1, month1, mut day1)), Some((year2, month2, mut day2))) = (
        dates::civil_of(start, ev.date1904()),
        dates::civil_of(end, ev.date1904()),
    ) else {
        return Value::Error(Error::Num);
    };
    if european {
        if day1 == 31 {
            day1 = 30;
        }
        if day2 == 31 {
            day2 = 30;
        }
    } else {
        if day1 == 31 || (month1 == 2 && day1 == days_in_month(year1, month1)) {
            day1 = 30;
        }
        if day2 == 31 && day1 == 30 {
            day2 = 30;
        }
        if month2 == 2 && day2 == days_in_month(year2, month2) && day1 == 30 {
            day2 = 30;
        }
    }
    let days = (i64::from(year2) - i64::from(year1)) * 360
        + (i64::from(month2) - i64::from(month1)) * 30
        + (i64::from(day2) - i64::from(day1));
    Value::Number(whole_number(days))
}

/// `EDATE(start, months)`
pub(super) fn edate(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    shift_month(args, ev, false)
}

/// `EOMONTH(start, months)`
pub(super) fn eomonth(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    shift_month(args, ev, true)
}

/// `EDATE` and `EOMONTH`, which differ in whether the day is kept or taken to the month's end.
fn shift_month(args: &[Operand], ev: &mut Evaluator<'_>, end: bool) -> Value {
    let start = match serial(args, 0, ev) {
        Ok(start) => start,
        Err(error) => return error,
    };
    let months = match number(args, 1, ev) {
        Ok(months) => months,
        Err(error) => return error,
    };
    let Some((year, month, day)) = dates::civil_of(start, ev.date1904()) else {
        return Value::Error(Error::Num);
    };
    let (year, month) = add_months(year, month, super::whole(months));
    let day = if end {
        days_in_month(year, month)
    } else {
        day.min(days_in_month(year, month))
    };
    match date_serial(year, month, day, ev) {
        Some(serial) => Value::Number(serial),
        None => Value::Error(Error::Num),
    }
}

/// `WEEKDAY(serial, [type])`
pub(super) fn weekday(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let serial = match serial(args, 0, ev) {
        Ok(serial) => serial,
        Err(error) => return error,
    };
    let kind = match number_or(args, 1, 1.0, ev) {
        Ok(kind) => super::whole(kind),
        Err(error) => return error,
    };
    match weekday_number(serial, ev.date1904(), kind) {
        Some(day) => Value::Number(f64::from(day)),
        None => Value::Error(Error::Num),
    }
}

/// `WEEKNUM(serial, [type])`
pub(super) fn weeknum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let serial = match serial(args, 0, ev) {
        Ok(serial) => serial,
        Err(error) => return error,
    };
    let kind = match number_or(args, 1, 1.0, ev) {
        Ok(kind) => super::whole(kind),
        Err(error) => return error,
    };
    if kind == 21 {
        return match iso_week(serial, ev) {
            Some(week) => Value::Number(f64::from(week)),
            None => Value::Error(Error::Num),
        };
    }
    if !matches!(kind, 1 | 2 | 11..=17) {
        return Value::Error(Error::Num);
    }
    let Some((year, _, _)) = dates::civil_of(serial, ev.date1904()) else {
        return Value::Error(Error::Num);
    };
    let Some(january) = date_serial(year, 1, 1, ev) else {
        return Value::Error(Error::Num);
    };
    let Some(first) = weekday_number(january, ev.date1904(), kind) else {
        return Value::Error(Error::Num);
    };
    let day_of_year = serial.floor() - january.floor() + 1.0;
    let week = ((day_of_year - 1.0 + f64::from(first.saturating_sub(1))) / 7.0).floor() + 1.0;
    Value::Number(week)
}

/// `ISOWEEKNUM(serial)`
pub(super) fn isoweeknum(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let serial = match serial(args, 0, ev) {
        Ok(serial) => serial,
        Err(error) => return error,
    };
    match iso_week(serial, ev) {
        Some(week) => Value::Number(f64::from(week)),
        None => Value::Error(Error::Num),
    }
}

/// `NETWORKDAYS(start, end, [holidays])`
pub(super) fn networkdays(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    network(args, ev, 2)
}

/// `NETWORKDAYS.INTL(start, end, [weekend], [holidays])`
pub(super) fn networkdays_intl(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    network(args, ev, 3)
}

/// `NETWORKDAYS`'s two spellings, which differ only in where the weekend argument sits.
fn network(args: &[Operand], ev: &mut Evaluator<'_>, holidays: usize) -> Value {
    let (start, end) = match both(serial(args, 0, ev), serial(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let weekend = if holidays == 3 && super::given(args, 2) {
        match weekend_days(args, 2, ev) {
            Some(days) => days,
            None => return Value::Error(Error::Value),
        }
    } else {
        default_weekend()
    };
    let Some(holidays) = holiday_list(args, holidays, ev) else {
        return Value::Error(Error::Value);
    };
    let (first, last, sign) = if start <= end {
        (start.floor(), end.floor(), 1.0)
    } else {
        (end.floor(), start.floor(), -1.0)
    };
    let Some(count) = working_days(first, last, weekend, &holidays, ev) else {
        return Value::Error(Error::Value);
    };
    Value::Number(f64::from(count) * sign)
}

/// `WORKDAY(start, days, [holidays])`
pub(super) fn workday(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    work(args, ev, 2)
}

/// `WORKDAY.INTL(start, days, [weekend], [holidays])`
pub(super) fn workday_intl(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    work(args, ev, 3)
}

/// `WORKDAY`'s two spellings, which differ only in where the weekend argument sits.
fn work(args: &[Operand], ev: &mut Evaluator<'_>, holidays: usize) -> Value {
    let start = match serial(args, 0, ev) {
        Ok(start) => start,
        Err(error) => return error,
    };
    let days = match number(args, 1, ev) {
        Ok(days) => days,
        Err(error) => return error,
    };
    let days = super::whole(days);
    let weekend = if holidays == 3 && super::given(args, 2) {
        match weekend_days(args, 2, ev) {
            Some(days) => days,
            None => return Value::Error(Error::Value),
        }
    } else {
        default_weekend()
    };
    let Some(holidays) = holiday_list(args, holidays, ev) else {
        return Value::Error(Error::Value);
    };
    let step = if days >= 0 { 1.0 } else { -1.0 };
    let mut remaining = days.abs();
    let mut current = start.floor();
    // Each day the walk looks at is one step of work, so a `days` far past the engine's work bound
    // is the bound's own reason rather than a walk nobody bounded.
    while remaining > 0 {
        current += step;
        if !current.is_finite() || !ev.spend(1) {
            return Value::Error(Error::Value);
        }
        if !is_working(current, ev, weekend, &holidays) {
            continue;
        }
        remaining -= 1;
    }
    Value::Number(current)
}

/// `YEARFRAC(start, end, [basis])`
pub(super) fn yearfrac(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (start, end) = match both(serial(args, 0, ev), serial(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let basis = match number_or(args, 2, 0.0, ev) {
        Ok(basis) => super::whole(basis),
        Err(error) => return error,
    };
    if !(0..=4).contains(&basis) {
        return Value::Error(Error::Num);
    }
    Value::Number(year_fraction(start, end, basis, ev))
}

/// The fraction of a year between two serials, by one of Excel's five bases.
#[expect(
    clippy::similar_names,
    reason = "a date's two ends are named by the year, month and day each states"
)]
fn year_fraction(start: f64, end: f64, basis: i64, ev: &Evaluator<'_>) -> f64 {
    if end < start {
        return -year_fraction(end, start, basis, ev);
    }
    match basis {
        0 => days360_between(start, end, false, ev),
        4 => days360_between(start, end, true, ev),
        2 => (end.floor() - start.floor()) / 360.0,
        3 => (end.floor() - start.floor()) / 365.0,
        _ => {
            let (Some((year1, _, _)), Some((year2, _, _))) = (
                dates::civil_of(start, ev.date1904()),
                dates::civil_of(end, ev.date1904()),
            ) else {
                return 0.0;
            };
            let days = end.floor() - start.floor();
            if year1 == year2 {
                let length = if is_leap(year1) { 366.0 } else { 365.0 };
                days / length
            } else {
                let years = f64::from(year2 - year1);
                let length = (date_serial(year2 + 1, 1, 1, ev).unwrap_or(end)
                    - date_serial(year1, 1, 1, ev).unwrap_or(start))
                    / years;
                days / length
            }
        }
    }
}

/// The 30/360 fraction of a year between two serials.
#[expect(
    clippy::similar_names,
    reason = "a date's two ends are named by the year, month and day each states"
)]
fn days360_between(start: f64, end: f64, european: bool, ev: &Evaluator<'_>) -> f64 {
    let (Some((year1, month1, mut day1)), Some((year2, month2, mut day2))) = (
        dates::civil_of(start, ev.date1904()),
        dates::civil_of(end, ev.date1904()),
    ) else {
        return 0.0;
    };
    if european {
        if day1 == 31 {
            day1 = 30;
        }
        if day2 == 31 {
            day2 = 30;
        }
    } else {
        if day1 == 31 || (month1 == 2 && day1 == days_in_month(year1, month1)) {
            day1 = 30;
        }
        if day2 == 31 && day1 == 30 {
            day2 = 30;
        }
    }
    let days = (i64::from(year2) - i64::from(year1)) * 360
        + (i64::from(month2) - i64::from(month1)) * 30
        + (i64::from(day2) - i64::from(day1));
    whole_number(days) / 360.0
}

/// The serial a date argument names.
fn serial(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Result<f64, Value> {
    let value = number(args, index, ev)?;
    if !value.is_finite() || value < 0.0 {
        return Err(Value::Error(Error::Num));
    }
    Ok(value)
}

/// The serial a civil date names in the workbook's own system.
fn date_serial(year: i32, month: u32, day: u32, ev: &Evaluator<'_>) -> Option<f64> {
    dates::serial_of_date(
        f64::from(year),
        f64::from(month),
        f64::from(day),
        ev.date1904(),
    )
}

/// The days in a month of the proleptic Gregorian calendar.
fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 30,
    }
}

/// A whole count as the number a cell holds.
#[expect(
    clippy::cast_precision_loss,
    reason = "a date function's count is far inside the range a double holds exactly"
)]
fn whole_number(value: i64) -> f64 {
    value as f64
}

/// Whether `year` is a leap year in the proleptic Gregorian calendar.
fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The year and month `months` after `year` and `month`.
fn add_months(year: i32, month: u32, months: i64) -> (i32, u32) {
    let total = i64::from(year) * 12 + i64::from(month) - 1 + months;
    let year = total.div_euclid(12);
    let month = total.rem_euclid(12) + 1;
    (
        i32::try_from(year).unwrap_or(0),
        u32::try_from(month).unwrap_or(1),
    )
}

/// The day of the week a serial names, by Excel's own numbering: type 1 is Sunday, type 2 is
/// Monday, type 3 is Monday as zero, and types 11 to 17 start the week on Monday to Sunday.
fn weekday_number(serial: f64, date1904: bool, kind: i64) -> Option<u32> {
    if !serial.is_finite() || serial < 0.0 {
        return None;
    }
    // The 1904 system counts from a day the 1900 system numbers 1462, so the weekday of a serial
    // is the weekday of its 1900-system twin.
    let adjusted = serial.trunc() + if date1904 { 1462.0 } else { 0.0 };
    let day = super::whole(adjusted).rem_euclid(7);
    let sunday = u32::try_from(if day == 0 { 7 } else { day }).unwrap_or(1);
    let monday = (sunday + 5) % 7 + 1;
    match kind {
        1 | 17 => Some(sunday),
        2 | 11 => Some(monday),
        3 => Some(monday - 1),
        12..=16 => {
            let start = u32::try_from(kind - 11).unwrap_or(0);
            Some((monday - 1 + 7 - start) % 7 + 1)
        }
        _ => None,
    }
}

/// The ISO 8601 week number a serial names.
fn iso_week(serial: f64, ev: &Evaluator<'_>) -> Option<u32> {
    let (year, month, day) = dates::civil_of(serial, ev.date1904())?;
    let days = days_from_civil(i64::from(year), month, day);
    let weekday = (days + 3).rem_euclid(7) + 1;
    let thursday = days + (4 - weekday);
    let (year, _, _) = civil_from_days(thursday);
    let january = days_from_civil(year, 1, 1);
    u32::try_from((thursday - january) / 7 + 1).ok()
}

/// The default weekend: Saturday and Sunday, indexed Monday to Sunday.
fn default_weekend() -> [bool; 7] {
    [false, false, false, false, false, true, true]
}

/// The weekend days a `…INTL` call states.
fn weekend_days(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Option<[bool; 7]> {
    let value = super::value(args, index, ev);
    if let Value::Number(code) = value {
        return weekend_code(super::whole(code));
    }
    if let Value::Text(text) = &value {
        let text = text.trim();
        if text.chars().count() == 7 {
            let mut days = [false; 7];
            for (position, character) in text.chars().enumerate() {
                if character == '1'
                    && let Some(day) = days.get_mut(position)
                {
                    *day = true;
                }
            }
            return Some(days);
        }
        if let Ok(code) = text.parse::<i64>() {
            return weekend_code(code);
        }
    }
    None
}

/// The weekend days a code names.
fn weekend_code(code: i64) -> Option<[bool; 7]> {
    let mut days = [false; 7];
    match code {
        1 => {
            days[5] = true;
            days[6] = true;
        }
        2 => {
            days[0] = true;
            days[6] = true;
        }
        3..=7 => {
            let start = usize::try_from(code - 3).ok()?;
            *days.get_mut(start)? = true;
            *days.get_mut(start + 1)? = true;
        }
        11..=17 => {
            let day = usize::try_from((code - 11 + 6) % 7).ok()?;
            *days.get_mut(day)? = true;
        }
        _ => return None,
    }
    Some(days)
}

/// The holiday serials a call states.
fn holiday_list(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Option<Vec<f64>> {
    if !super::given(args, index) {
        return Some(Vec::new());
    }
    let value = super::cells(args, index, ev);
    let array = super::as_array(&value);
    let mut holidays = Vec::new();
    for cell in &array.cells {
        match cell {
            Value::Number(number) => holidays.push(number.floor()),
            Value::Error(_) => return None,
            _ => {}
        }
    }
    Some(holidays)
}

/// Whether a serial is a working day.
fn is_working(serial: f64, ev: &Evaluator<'_>, weekend: [bool; 7], holidays: &[f64]) -> bool {
    let Some((year, month, day)) = dates::civil_of(serial, ev.date1904()) else {
        return false;
    };
    let days = days_from_civil(i64::from(year), month, day);
    let weekday = (days + 3).rem_euclid(7);
    let position = usize::try_from(weekday).unwrap_or(0);
    !weekend.get(position).copied().unwrap_or(false) && !holidays.contains(&serial.floor())
}

/// The working days between two serials, both ends included.
fn working_days(
    first: f64,
    last: f64,
    weekend: [bool; 7],
    holidays: &[f64],
    ev: &mut Evaluator<'_>,
) -> Option<u32> {
    if last < first {
        return None;
    }
    let mut count = 0u32;
    let mut serial = first;
    // One day is one step of work, charged as the walk goes, so a span past the engine's work bound
    // is that bound's reason rather than a loop nobody bounded.
    while serial <= last {
        if !ev.spend(1) {
            return None;
        }
        if is_working(serial, ev, weekend, holidays) {
            count = count.saturating_add(1);
        }
        serial += 1.0;
    }
    Some(count)
}

/// The serial a date text names, when the whole of it is a date this engine reads.
pub(super) fn parse_date_text(text: &str, date1904: bool) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // A date may carry a time; the date is what `DATEVALUE` reads.
    let date: String = if text.contains(':') {
        text.split_whitespace()
            .filter(|part| !part.contains(':'))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        text.to_owned()
    };
    let date = date.trim();
    if date.is_empty() {
        return None;
    }
    if let Some((year, month, day)) = month_name_date(date) {
        return dates::serial_of_date(f64::from(year), f64::from(month), f64::from(day), date1904);
    }
    let parts: Vec<&str> = date
        .split(['-', '/', '.'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let (year, month, day): (i32, u32, u32) = match parts.as_slice() {
        [year, month, day] if year.len() == 4 => {
            (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
        }
        [month, day, year] => {
            let year = read_year(year)?;
            (year, month.parse().ok()?, day.parse().ok()?)
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    dates::serial_of_date(f64::from(year), f64::from(month), f64::from(day), date1904)
}

/// The year a two- or four-digit spelling names, as Excel reads one.
fn read_year(text: &str) -> Option<i32> {
    let year: i32 = text.parse().ok()?;
    Some(if year < 100 {
        if year < 30 { year + 2000 } else { year + 1900 }
    } else {
        year
    })
}

/// The date a spelling with a month's name states.
fn month_name_date(text: &str) -> Option<(i32, u32, u32)> {
    let cleaned = text.replace(',', " ");
    let mut month = None;
    let mut numbers = Vec::new();
    for part in cleaned
        .split([' ', '-', '/', '.'])
        .filter(|part| !part.is_empty())
    {
        if let Some(number) = month_number(part) {
            month = Some(number);
        } else if let Ok(number) = part.parse::<i32>() {
            numbers.push(number);
        }
    }
    let month = month?;
    let (day, year) = match numbers.as_slice() {
        [single] => (1, *single),
        [first, second] => {
            if *first > 31 {
                (*second, *first)
            } else {
                (*first, *second)
            }
        }
        [first, _, third] => {
            if *first > 31 {
                (*third, *first)
            } else {
                (*first, *third)
            }
        }
        _ => return None,
    };
    if !(1..=31).contains(&day) {
        return None;
    }
    let year = if year < 100 {
        read_year(&year.to_string())?
    } else {
        year
    };
    Some((year, month, u32::try_from(day).ok()?))
}

/// The month a name states, by its first three letters.
fn month_number(name: &str) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    let prefix: String = name.chars().take(3).collect();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    months
        .iter()
        .position(|month| *month == prefix)
        .and_then(|index| u32::try_from(index + 1).ok())
}

/// The fraction of a day a time text names.
pub(super) fn parse_time_text(text: &str) -> Option<f64> {
    let text = text.trim();
    let mut pieces = text.split_whitespace();
    let mut clock = None;
    let mut meridiem = None;
    for piece in &mut pieces {
        if piece.contains(':') {
            clock = Some(piece);
        } else if piece.eq_ignore_ascii_case("am") || piece.eq_ignore_ascii_case("pm") {
            meridiem = Some(piece.to_ascii_lowercase());
        }
    }
    let clock = clock?;
    let parts: Vec<&str> = clock.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut hour: f64 = parts[0].parse().ok()?;
    let minute: f64 = parts[1].parse().ok()?;
    let second: f64 = match parts.get(2) {
        Some(part) => part.parse().ok()?,
        None => 0.0,
    };
    if let Some(meridiem) = meridiem {
        if meridiem == "pm" && hour < 12.0 {
            hour += 12.0;
        } else if meridiem == "am" && (hour - 12.0).abs() < f64::EPSILON {
            hour = 0.0;
        }
    }
    dates::serial_of_time(hour, minute, second)
}
