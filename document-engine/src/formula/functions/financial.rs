//! Money: the present and future value of a stream of payments, the rate that makes one, and the
//! depreciation of an asset.
//!
//! These are Excel's own functions, and they keep its sign convention: money paid out is negative
//! and money received is positive, so a loan's `PV` is positive and its `PMT` negative. A rate
//! that has no answer — `RATE` that does not converge, `IRR` with no sign change — is `#NUM!`
//! rather than a number the iteration happened to stop at.

use super::{both, four, number, number_or, three};
use crate::formula::Error;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;

/// A money answer, or `#NUM!` when it is not a finite double.
fn money(value: f64) -> Value {
    if value.is_finite() {
        Value::Number(value)
    } else {
        Value::Error(Error::Num)
    }
}

/// The growth of one unit of money over `nper` periods at `rate`.
fn growth(rate: f64, nper: f64) -> f64 {
    (1.0 + rate).powf(nper)
}

/// `FV(rate, nper, pmt, [pv], [type])`
pub(super) fn fv(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, nper, pmt) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let pv = match number_or(args, 3, 0.0, ev) {
        Ok(pv) => pv,
        Err(error) => return error,
    };
    let kind = match number_or(args, 4, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    let answer = if rate == 0.0 {
        -(pv + pmt * nper)
    } else {
        let g = growth(rate, nper);
        -(pv * g + pmt * (1.0 + rate * kind) * (g - 1.0) / rate)
    };
    money(answer)
}

/// `PV(rate, nper, pmt, [fv], [type])`
pub(super) fn pv(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, nper, pmt) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 3, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 4, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    let answer = if rate == 0.0 {
        -(future + pmt * nper)
    } else {
        let g = growth(rate, nper);
        -(future + pmt * (1.0 + rate * kind) * (g - 1.0) / rate) / g
    };
    money(answer)
}

/// `PMT(rate, nper, pv, [fv], [type])`
pub(super) fn pmt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, nper, present) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 3, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 4, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    if nper == 0.0 {
        return Value::Error(Error::Div0);
    }
    let answer = if rate == 0.0 {
        -(present + future) / nper
    } else {
        let g = growth(rate, nper);
        let denominator = (1.0 + rate * kind) * (g - 1.0);
        if denominator == 0.0 {
            return Value::Error(Error::Div0);
        }
        -(present * g + future) * rate / denominator
    };
    money(answer)
}

/// `NPER(rate, pmt, pv, [fv], [type])`
pub(super) fn nper(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, pmt, present) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 3, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 4, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    if rate == 0.0 {
        if pmt == 0.0 {
            return Value::Error(Error::Div0);
        }
        return money(-(present + future) / pmt);
    }
    let payment = pmt * (1.0 + rate * kind);
    let numerator = payment - future * rate;
    let denominator = present * rate + payment;
    if denominator == 0.0 || rate <= -1.0 {
        return Value::Error(Error::Num);
    }
    let ratio = numerator / denominator;
    if ratio <= 0.0 {
        return Value::Error(Error::Num);
    }
    money(ratio.ln() / (1.0 + rate).ln())
}

/// The future value of a payment stream, which is what `RATE` solves.
fn future_value(rate: f64, nper: f64, pmt: f64, pv: f64, kind: f64) -> f64 {
    if rate == 0.0 {
        pv + pmt * nper
    } else {
        let g = growth(rate, nper);
        pv * g + pmt * (1.0 + rate * kind) * (g - 1.0) / rate
    }
}

/// `RATE(nper, pmt, pv, [fv], [type], [guess])`
pub(super) fn rate(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (nper, pmt, present) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 3, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 4, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    let guess = match number_or(args, 5, 0.1, ev) {
        Ok(guess) => guess,
        Err(error) => return error,
    };
    let function = |rate: f64| future_value(rate, nper, pmt, present, kind) + future;
    match solve(guess, function) {
        Some(rate) => money(rate),
        None => Value::Error(Error::Num),
    }
}

/// `IPMT(rate, per, nper, pv, [fv], [type])`
pub(super) fn ipmt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, per, nper, present) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 4, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 5, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    if per < 1.0 || per > nper {
        return Value::Error(Error::Num);
    }
    match interest(rate, per, nper, present, future, kind) {
        Some(answer) => money(answer),
        None => Value::Error(Error::Num),
    }
}

/// The interest part of one payment.
fn interest(rate: f64, per: f64, nper: f64, present: f64, future: f64, kind: f64) -> Option<f64> {
    if rate == 0.0 {
        return Some(0.0);
    }
    let payment = if nper == 0.0 {
        return None;
    } else {
        let g = growth(rate, nper);
        -(present * g + future) * rate / ((1.0 + rate * kind) * (g - 1.0))
    };
    let exponent = if kind == 0.0 { per - 1.0 } else { per - 2.0 };
    if exponent < 0.0 {
        return Some(0.0);
    }
    let g = growth(rate, exponent);
    Some(-(present * g + payment * (g - 1.0) / rate) * rate)
}

/// `PPMT(rate, per, nper, pv, [fv], [type])`
pub(super) fn ppmt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, per, nper, present) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let future = match number_or(args, 4, 0.0, ev) {
        Ok(future) => future,
        Err(error) => return error,
    };
    let kind = match number_or(args, 5, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    if per < 1.0 || per > nper || nper == 0.0 {
        return Value::Error(Error::Num);
    }
    let payment = if rate == 0.0 {
        -(present + future) / nper
    } else {
        let g = growth(rate, nper);
        -(present * g + future) * rate / ((1.0 + rate * kind) * (g - 1.0))
    };
    let Some(interest) = interest(rate, per, nper, present, future, kind) else {
        return Value::Error(Error::Num);
    };
    money(payment - interest)
}

/// `NPV(rate, value1, ...)`
pub(super) fn npv(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let rate = match number(args, 0, ev) {
        Ok(rate) => rate,
        Err(error) => return error,
    };
    if rate <= -1.0 {
        return Value::Error(Error::Num);
    }
    let values = match super::aggregation(super::slice_from(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    money(net_present(rate, &values))
}

/// The net present value of a stream, the first value one period away.
fn net_present(rate: f64, values: &[f64]) -> f64 {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let period = u32::try_from(index).map_or(0.0, f64::from) + 1.0;
            value / growth(rate, period)
        })
        .sum()
}

/// `IRR(values, [guess])`
pub(super) fn irr(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Error(Error::Value);
    }
    let values = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let guess = match number_or(args, 1, 0.1, ev) {
        Ok(guess) => guess,
        Err(error) => return error,
    };
    if values.len() < 2
        || !values.iter().any(|value| *value > 0.0)
        || !values.iter().any(|value| *value < 0.0)
    {
        return Value::Error(Error::Num);
    }
    let function = |rate: f64| net_present(rate, &values);
    match solve(guess, function).or_else(|| bisect(function)) {
        Some(rate) => money(rate),
        None => Value::Error(Error::Num),
    }
}

/// `MIRR(values, finance_rate, reinvest_rate)`
pub(super) fn mirr(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.is_empty() {
        return Value::Error(Error::Value);
    }
    let values = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let (finance, reinvest) = match both(number(args, 1, ev), number(args, 2, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let count = values.len();
    if count < 2 {
        return Value::Error(Error::Num);
    }
    let mut positive = 0.0;
    let mut negative = 0.0;
    for (index, value) in values.iter().enumerate() {
        let remaining = u32::try_from(count - 1 - index).map_or(0.0, f64::from);
        if *value > 0.0 {
            positive += value * growth(reinvest, remaining);
        } else {
            negative += value / growth(finance, u32::try_from(index).map_or(0.0, f64::from));
        }
    }
    if negative == 0.0 || positive == 0.0 {
        return Value::Error(Error::Div0);
    }
    let periods = u32::try_from(count - 1).map_or(1.0, f64::from);
    money((positive / -negative).powf(1.0 / periods) - 1.0)
}

/// `XNPV(rate, values, dates)`
pub(super) fn xnpv(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.len() < 3 {
        return Value::Error(Error::Value);
    }
    let rate = match number(args, 0, ev) {
        Ok(rate) => rate,
        Err(error) => return error,
    };
    let values = match super::aggregation(&args[1..2], ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let dates = match super::aggregation(&args[2..3], ev) {
        Ok(dates) => dates,
        Err(error) => return error,
    };
    match dated_present(rate, &values, &dates) {
        Some(answer) => money(answer),
        None => Value::Error(Error::Num),
    }
}

/// The present value of a dated stream, the first date the base.
fn dated_present(rate: f64, values: &[f64], dates: &[f64]) -> Option<f64> {
    if rate <= -1.0 || values.len() != dates.len() || values.is_empty() {
        return None;
    }
    let base = dates.first().copied()?;
    Some(
        values
            .iter()
            .zip(dates)
            .map(|(value, date)| value / growth(rate, (date - base) / 365.0))
            .sum(),
    )
}

/// `XIRR(values, dates, [guess])`
pub(super) fn xirr(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if args.len() < 2 {
        return Value::Error(Error::Value);
    }
    let values = match super::aggregation(super::slice_upto(args, 1), ev) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let dates = match super::aggregation(&args[1..2], ev) {
        Ok(dates) => dates,
        Err(error) => return error,
    };
    let guess = match number_or(args, 2, 0.1, ev) {
        Ok(guess) => guess,
        Err(error) => return error,
    };
    if values.len() != dates.len()
        || !values.iter().any(|value| *value > 0.0)
        || !values.iter().any(|value| *value < 0.0)
    {
        return Value::Error(Error::Num);
    }
    let function = |rate: f64| dated_present(rate, &values, &dates).unwrap_or(f64::NAN);
    match solve(guess, function).or_else(|| bisect(function)) {
        Some(rate) => money(rate),
        None => Value::Error(Error::Num),
    }
}

/// `SLN(cost, salvage, life)`
pub(super) fn sln(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (cost, salvage, life) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if life == 0.0 {
        return Value::Error(Error::Div0);
    }
    money((cost - salvage) / life)
}

/// `SYD(cost, salvage, life, per)`
pub(super) fn syd(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (cost, salvage, life, period) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if life <= 0.0 || period < 1.0 || period > life {
        return Value::Error(Error::Num);
    }
    let answer = (cost - salvage) * (life - period + 1.0) * 2.0 / (life * (life + 1.0));
    money(answer)
}

/// `DB(cost, salvage, life, period, [month])`
pub(super) fn db(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (cost, salvage, life, period) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let month = match number_or(args, 4, 12.0, ev) {
        Ok(month) => month,
        Err(error) => return error,
    };
    if cost <= 0.0 || life <= 0.0 || period < 1.0 || month < 1.0 || month > 12.0 {
        return Value::Error(Error::Num);
    }
    // Excel rounds the rate to three decimal places before depreciating with it.
    let rate = 1.0 - (salvage / cost).powf(1.0 / life);
    let scale = 10f64.powi(3);
    let rate = (rate * scale).round() / scale;
    let mut value = cost;
    let mut depreciation = 0.0;
    for step in 1..=super::whole(period) {
        depreciation = if step == 1 {
            cost * rate * month / 12.0
        } else {
            value * rate
        };
        value -= depreciation;
    }
    money(depreciation)
}

/// `DDB(cost, salvage, life, period, [factor])`
pub(super) fn ddb(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (cost, salvage, life, period) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let factor = match number_or(args, 4, 2.0, ev) {
        Ok(factor) => factor,
        Err(error) => return error,
    };
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period < 1.0 || factor <= 0.0 {
        return Value::Error(Error::Num);
    }
    let rate = factor / life;
    let mut value = cost;
    let mut depreciation = 0.0;
    for _ in 1..=super::whole(period) {
        depreciation = (value * rate).min(value - salvage).max(0.0);
        value -= depreciation;
    }
    money(depreciation)
}

/// `EFFECT(nominal_rate, npery)`
pub(super) fn effect(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (nominal, periods) = match both(number(args, 0, ev), number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let periods = super::whole(periods);
    if nominal <= 0.0 || periods < 1 {
        return Value::Error(Error::Num);
    }
    let periods = u32::try_from(periods).map_or(1.0, f64::from);
    money((1.0 + nominal / periods).powf(periods) - 1.0)
}

/// `NOMINAL(effect_rate, npery)`
pub(super) fn nominal(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (effective, periods) = match both(number(args, 0, ev), number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let periods = super::whole(periods);
    if effective <= 0.0 || periods < 1 {
        return Value::Error(Error::Num);
    }
    let periods = u32::try_from(periods).map_or(1.0, f64::from);
    money(((1.0 + effective).powf(1.0 / periods) - 1.0) * periods)
}

/// `CUMIPMT(rate, nper, pv, start_period, end_period, type)`
pub(super) fn cumipmt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    cumulative(args, ev, true)
}

/// `CUMPRINC(rate, nper, pv, start_period, end_period, type)`
pub(super) fn cumprinc(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    cumulative(args, ev, false)
}

/// `CUMIPMT` and `CUMPRINC`, which sum the two parts of the payments.
fn cumulative(args: &[Operand], ev: &mut Evaluator<'_>, interest_part: bool) -> Value {
    let (rate, nper, present) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let (start, end) = match both(number(args, 3, ev), number(args, 4, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let kind = match number_or(args, 5, 0.0, ev) {
        Ok(kind) => kind,
        Err(error) => return error,
    };
    let (start, end) = (super::whole(start), super::whole(end));
    if rate <= 0.0 || nper <= 0.0 || present <= 0.0 || start < 1 || end < start {
        return Value::Error(Error::Num);
    }
    let payment = if rate == 0.0 {
        -present / nper
    } else {
        let g = growth(rate, nper);
        -present * g * rate / ((1.0 + rate * kind) * (g - 1.0))
    };
    let mut total = 0.0;
    for period in start..=end {
        let period_value = u32::try_from(period).map_or(0.0, f64::from);
        if period_value > nper {
            return Value::Error(Error::Num);
        }
        let Some(interest) = interest(rate, period_value, nper, present, 0.0, kind) else {
            return Value::Error(Error::Num);
        };
        total += if interest_part {
            interest
        } else {
            payment - interest
        };
    }
    money(total)
}

/// `ISPMT(rate, per, nper, pv)`
pub(super) fn ispmt(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, per, nper, present) = match four(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
        number(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if nper == 0.0 {
        return Value::Error(Error::Div0);
    }
    money(present * rate * (per / nper - 1.0))
}

/// `DOLLARDE(fractional_dollar, fraction)`
pub(super) fn dollarde(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (amount, fraction) = match both(number(args, 0, ev), number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let fraction = super::whole(fraction);
    if fraction < 1 {
        return Value::Error(Error::Num);
    }
    let fraction = u32::try_from(fraction).map_or(1.0, f64::from);
    let places = fraction.log10().ceil();
    let integer = amount.trunc();
    let remainder = amount - integer;
    money(integer + remainder * 10f64.powf(places) / fraction)
}

/// `DOLLARFR(decimal_dollar, fraction)`
pub(super) fn dollarfr(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (amount, fraction) = match both(number(args, 0, ev), number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let fraction = super::whole(fraction);
    if fraction < 1 {
        return Value::Error(Error::Num);
    }
    let fraction = u32::try_from(fraction).map_or(1.0, f64::from);
    let places = fraction.log10().ceil();
    let integer = amount.trunc();
    let remainder = amount - integer;
    money(integer + remainder * fraction / 10f64.powf(places))
}

/// `RRI(nper, pv, fv)`
pub(super) fn rri(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (nper, present, future) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if nper <= 0.0 || present == 0.0 || future / present <= 0.0 {
        return Value::Error(Error::Num);
    }
    money((future / present).powf(1.0 / nper) - 1.0)
}

/// `PDURATION(rate, pv, fv)`
pub(super) fn pduration(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (rate, present, future) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if rate <= 0.0 || present <= 0.0 || future <= 0.0 {
        return Value::Error(Error::Num);
    }
    money((future.ln() - present.ln()) / (1.0 + rate).ln())
}

/// `TBILLEQ(settlement, maturity, discount)`
pub(super) fn tbilleq(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (settlement, maturity, discount) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let days = maturity - settlement;
    if days <= 0.0 || discount <= 0.0 {
        return Value::Error(Error::Num);
    }
    let denominator = 360.0 - discount * days;
    if denominator <= 0.0 {
        return Value::Error(Error::Num);
    }
    money(365.0 * discount / denominator)
}

/// `TBILLPRICE(settlement, maturity, discount)`
pub(super) fn tbillprice(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (settlement, maturity, discount) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let days = maturity - settlement;
    if days <= 0.0 || discount <= 0.0 {
        return Value::Error(Error::Num);
    }
    money(100.0 * (1.0 - discount * days / 360.0))
}

/// `TBILLYIELD(settlement, maturity, price)`
pub(super) fn tbillyield(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (settlement, maturity, price) = match three(
        number(args, 0, ev),
        number(args, 1, ev),
        number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let days = maturity - settlement;
    if days <= 0.0 || price <= 0.0 || price >= 100.0 {
        return Value::Error(Error::Num);
    }
    money((100.0 - price) / price * 360.0 / days)
}

/// A root of `function`, by Newton's method from `guess`.
fn solve(guess: f64, function: impl Fn(f64) -> f64) -> Option<f64> {
    let mut rate = guess;
    for _ in 0..100 {
        let value = function(rate);
        if !value.is_finite() {
            return None;
        }
        let step = 1e-6 * rate.abs().max(1e-3);
        let derivative = (function(rate + step) - function(rate - step)) / (2.0 * step);
        if derivative == 0.0 || !derivative.is_finite() {
            return None;
        }
        let next = rate - value / derivative;
        if !next.is_finite() || next <= -1.0 {
            return None;
        }
        if (next - rate).abs() < 1e-12 {
            return Some(next);
        }
        rate = next;
    }
    None
}

/// A root of `function` by halving the interval that holds a sign change.
fn bisect(function: impl Fn(f64) -> f64) -> Option<f64> {
    let mut low = -0.999_999;
    let mut high = 10.0;
    let mut low_value = function(low);
    let high_value = function(high);
    if !low_value.is_finite() || !high_value.is_finite() || low_value * high_value > 0.0 {
        return None;
    }
    for _ in 0..200 {
        let middle = f64::midpoint(low, high);
        let value = function(middle);
        if value == 0.0 || (high - low).abs() < 1e-12 {
            return Some(middle);
        }
        if low_value * value < 0.0 {
            high = middle;
        } else {
            low = middle;
            low_value = value;
        }
    }
    Some(f64::midpoint(low, high))
}
