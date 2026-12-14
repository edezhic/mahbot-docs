//! The functions a formula calls: one dispatcher, one module per family, and the coercions every
//! family shares.
//!
//! [`call`] is the only way in. It is reached only for a name
//! [`IMPLEMENTED`](crate::formula::manifest::IMPLEMENTED) holds, so a name it does not know is a
//! defect rather than a formula's mistake; the fallback is `#NAME?` because that is what a reader
//! sees when a name is not a function.
//!
//! The coercions are Excel's, stated once here: a number is a number, an empty cell is zero, a
//! logical value is one or zero, and text is a number only when the whole of it parses. An
//! aggregation reads a reference as the numbers it holds and ignores the rest; a value inside an
//! array contributes its numbers and its logical values and ignores its text; only an argument the
//! formula writes as a single value is coerced — `SUM({TRUE,FALSE})` is 1, `SUM({"2"})` is 0,
//! `SUM("2")` is 2 and `SUM(A1:A2)` over the same two cells is 0. An error anywhere in the
//! arguments a function reads is that function's answer, which is why every family starts by
//! looking for one.
//!
//! A function the manifest lists as lifting answers one value per element when an argument is an
//! array: `ABS(A1:A3)` is three values and `ROUND(A1:A3/3,2)` three rounded ones, over the shape
//! the arguments broadcast to. [`call`] applies that rule, so a lifting function's own body reads
//! scalars and there is one lifting rule rather than one per family. A function that takes a single
//! value in a position a caller may write an array in — `LARGE`'s rank, `COUNTIF`'s criterion,
//! `VLOOKUP`'s lookup value — lifts that position through [`lift_over`], which leaves the arguments
//! it reads whole as they stand.
//!
//! A function that cannot answer because of the engine rather than the formula — `TODAY` with no
//! moment stated — traps the reason on the evaluator and answers an error value, so the whole cell
//! is uncomputed and named rather than showing a made-up number.

mod database;
mod dates;
mod dynamic;
mod engineering;
mod financial;
mod logic;
mod lookup;
mod maths;
mod statistics;
mod text;

use super::eval::{Evaluator, Operand, Outcome, logical_of, numeric_value, parse_number, text_of};
use super::{Array, Error, Value};

/// Evaluate the call `name` with `args`.
///
/// A function [`LIFTS`](crate::formula::manifest::LIFTS) declares answers one value per element
/// when an argument is an array: the arguments are read as values, and the function itself is
/// dispatched once per element of the shape they broadcast to. A function whose scalar positions a
/// caller may write an array in answers the same way through [`lift_over`]. Every other function is
/// dispatched once, over its arguments.
///
/// The answer is an [`Outcome`] because two functions answer a reference rather than a value:
/// `INDIRECT` and `OFFSET` name cells, and a caller that wants the cells gets them.
///
/// A value answer is [`Value::sanitized`], so a function never answers a number a double cannot
/// state: an aggregate that overflows is `#NUM!`, as it is in Excel, rather than an infinity.
pub(crate) fn call(name: &str, args: &[Operand], ev: &mut Evaluator<'_>) -> Outcome {
    // The name is put in capitals once, here: a lifted call would otherwise allocate one per element.
    let name = name.to_ascii_uppercase();
    match name.as_str() {
        "INDIRECT" => return lookup::indirect(args, ev),
        "OFFSET" => return lookup::offset(args, ev),
        _ => {}
    }
    Outcome::Value(answer(&name, args, ev).sanitized())
}

/// [`call`]'s answer before it is held to a number a double can state: the lift, then the dispatcher.
fn answer(name: &str, args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    if !super::manifest::lifts(name) {
        return dispatch(name, args, ev);
    }
    let values: Vec<Value> = args.iter().map(|argument| argument.array(ev)).collect();
    let operands = |cells: &[&Value]| -> Vec<Operand> {
        cells
            .iter()
            .enumerate()
            .map(|(index, cell)| {
                Operand::ready(
                    Outcome::Value((*cell).clone()),
                    args.get(index).is_some_and(Operand::given),
                )
            })
            .collect()
    };
    if !values.iter().any(|value| matches!(value, Value::Array(_))) {
        let read: Vec<&Value> = values.iter().collect();
        return dispatch(name, &operands(&read), ev);
    }
    broadcast(&values, ev, |cells, ev| {
        dispatch(name, &operands(cells), ev)
    })
}

/// One answer per element of the shape the arguments at `scalars` broadcast to, every other
/// argument read as the call stated it.
///
/// This is Excel's rule for a position that takes a single value where a caller may write an array:
/// `LARGE(A1:A3,{1,2})` is two answers and `COUNTIF(A1:A3,{">1",">2"})` two counts, each computed
/// with the array-valued arguments whole. A position a function does not name here is read as the
/// call stated it, which is what makes `LARGE(A1:A3,1)` one answer.
pub(super) fn lift_over(
    args: &[Operand],
    scalars: &[usize],
    ev: &mut Evaluator<'_>,
    mut body: impl FnMut(&[Operand], &mut Evaluator<'_>) -> Value,
) -> Value {
    let values: Vec<Value> = scalars
        .iter()
        .map(|&at| {
            args.get(at)
                .map_or(Value::Empty, |argument| argument.array(ev))
        })
        .collect();
    if !values.iter().any(|value| matches!(value, Value::Array(_))) {
        return body(args, ev);
    }
    // The call as stated, with a scalar position left empty for the element to fill: the array a
    // position holds is never copied per element, which is what `LARGE(range,SEQUENCE(1048576))`
    // would otherwise do a million times.
    let mut operands: Vec<Operand> = args
        .iter()
        .enumerate()
        .map(|(index, argument)| {
            if scalars.contains(&index) {
                Operand::ready(Outcome::Value(Value::Empty), argument.given())
            } else {
                argument.clone()
            }
        })
        .collect();
    broadcast(&values, ev, |cells, ev| {
        for (index, &at) in scalars.iter().enumerate() {
            if let (Some(operand), Some(cell)) = (operands.get_mut(at), cells.get(index)) {
                *operand = Operand::ready(Outcome::Value((*cell).clone()), args[at].given());
            }
        }
        body(&operands, ev)
    })
}

/// [`super::eval::build_array`] as a function answers it: a refusal is trapped — so the cell reports
/// the bound it passed rather than a value — and answers `#VALUE!`.
pub(super) fn build(
    ev: &mut Evaluator<'_>,
    shape: (u32, u32),
    mut cell: impl FnMut(&mut Evaluator<'_>, u32, u32) -> Value,
) -> Value {
    match super::eval::build_array(ev, shape, |ev, row, column| Ok(cell(ev, row, column))) {
        Ok(value) => value,
        Err(uncomputed) => {
            ev.trap(uncomputed);
            Value::Error(Error::Value)
        }
    }
}

/// `apply` over the shape `values` broadcast to, or `#VALUE!` when no shape holds them all.
///
/// The shape is held to the engine's array bound and charged to its work bound, so a call over an
/// array costs what the array costs however the function reads it.
pub(super) fn broadcast(
    values: &[Value],
    ev: &mut Evaluator<'_>,
    mut apply: impl FnMut(&[&Value], &mut Evaluator<'_>) -> Value,
) -> Value {
    debug_assert!(
        values.iter().any(|value| matches!(value, Value::Array(_))),
        "a broadcast is reached only when an argument is an array"
    );
    let Some(shape) = broadcast_shape(values) else {
        return Value::Error(Error::Value);
    };
    build(ev, shape, |ev, row, column| {
        let picked: Vec<&Value> = values
            .iter()
            .map(|value| element(value, row, column, shape.0, shape.1))
            .collect();
        // One element's answer is one value: a function that answers a block per element —
        // `INDEX`, `CHOOSE` and the lookups — stacks it in its own arm rather than here.
        match apply(&picked, ev) {
            Value::Array(_) => Value::Error(Error::Value),
            answer => answer,
        }
    })
}

/// The shape every one of `values` can share, or `None` when no shape holds them all.
fn broadcast_shape(values: &[Value]) -> Option<(u32, u32)> {
    let mut shape = (1u32, 1u32);
    for value in values {
        if let Value::Array(array) = value {
            shape = super::eval::shape(shape, (array.rows, array.cols))?;
        }
    }
    Some(shape)
}

/// The element `value` contributes to the cell at `row` and `column` of a `rows`×`cols` shape.
fn element(value: &Value, row: u32, column: u32, rows: u32, cols: u32) -> &Value {
    match value {
        Value::Array(array) => super::eval::element(array, row, column, rows, cols),
        other => other,
    }
}

/// The dispatcher: one arm per function that answers a value, by the name in capitals [`call`] put
/// it in. The two that answer a reference — `INDIRECT` and `OFFSET` — are [`call`]'s own arms.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per function is the dispatcher's whole shape"
)]
fn dispatch(name: &str, args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match name {
        "ABS" => maths::abs(args, ev),
        "ACOS" => maths::acos(args, ev),
        "ACOSH" => maths::acosh(args, ev),
        "ADDRESS" => lookup::address(args, ev),
        "AND" => logic::and(args, ev),
        "ARABIC" => maths::arabic(args, ev),
        "ARRAYTOTEXT" => text::arraytotext(args, ev),
        "ASIN" => maths::asin(args, ev),
        "ASINH" => maths::asinh(args, ev),
        "ATAN" => maths::atan(args, ev),
        "ATAN2" => maths::atan2(args, ev),
        "ATANH" => maths::atanh(args, ev),
        "AVEDEV" => statistics::avedev(args, ev),
        "AVERAGE" => statistics::average(args, ev),
        "AVERAGEIF" => statistics::averageif(args, ev),
        "AVERAGEIFS" => statistics::averageifs(args, ev),
        "BASE" => maths::base(args, ev),
        "BIN2DEC" => engineering::bin2dec(args, ev),
        "BIN2HEX" => engineering::bin2hex(args, ev),
        "BIN2OCT" => engineering::bin2oct(args, ev),
        "BITAND" => engineering::bitand(args, ev),
        "BITLSHIFT" => engineering::bitlshift(args, ev),
        "BITOR" => engineering::bitor(args, ev),
        "BITRSHIFT" => engineering::bitrshift(args, ev),
        "BITXOR" => engineering::bitxor(args, ev),
        "CEILING" => maths::ceiling(args, ev),
        "CEILING.MATH" => maths::ceiling_math(args, ev),
        "CEILING.PRECISE" => maths::ceiling_precise(args, ev),
        "CELL" => logic::cell(args, ev),
        "CHAR" => text::char_(args, ev),
        "CHOOSE" => lookup::choose(args, ev),
        "CHOOSECOLS" => dynamic::choosecols(args, ev),
        "CHOOSEROWS" => dynamic::chooserows(args, ev),
        "CLEAN" => text::clean(args, ev),
        "CODE" => text::code(args, ev),
        "COLUMN" => lookup::column(args, ev),
        "COLUMNS" => lookup::columns(args, ev),
        "COMBIN" => maths::combin(args, ev),
        "COMBINA" => maths::combina(args, ev),
        "COMPLEX" => engineering::complex(args, ev),
        "CONCAT" => text::concat(args, ev),
        "CONCATENATE" => text::concatenate(args, ev),
        "CORREL" => statistics::correl(args, ev),
        "COS" => maths::cos(args, ev),
        "COSH" => maths::cosh(args, ev),
        "COUNT" => statistics::count(args, ev),
        "COUNTA" => statistics::counta(args, ev),
        "COUNTBLANK" => statistics::countblank(args, ev),
        "COUNTIF" => statistics::countif(args, ev),
        "COUNTIFS" => statistics::countifs(args, ev),
        "COVARIANCE.P" => statistics::covariance_p(args, ev),
        "COVARIANCE.S" => statistics::covariance_s(args, ev),
        "CUMIPMT" => financial::cumipmt(args, ev),
        "CUMPRINC" => financial::cumprinc(args, ev),
        "DATE" => dates::date(args, ev),
        "DATEDIF" => dates::datedif(args, ev),
        "DATEVALUE" => dates::datevalue(args, ev),
        "DAVERAGE" => database::daverage(args, ev),
        "DAY" => dates::day(args, ev),
        "DAYS" => dates::days(args, ev),
        "DAYS360" => dates::days360(args, ev),
        "DB" => financial::db(args, ev),
        "DCOUNT" => database::dcount(args, ev),
        "DCOUNTA" => database::dcounta(args, ev),
        "DDB" => financial::ddb(args, ev),
        "DEC2BIN" => engineering::dec2bin(args, ev),
        "DEC2HEX" => engineering::dec2hex(args, ev),
        "DEC2OCT" => engineering::dec2oct(args, ev),
        "DECIMAL" => maths::decimal(args, ev),
        "DEGREES" => maths::degrees(args, ev),
        "DELTA" => engineering::delta(args, ev),
        "DEVSQ" => statistics::devsq(args, ev),
        "DGET" => database::dget(args, ev),
        "DMAX" => database::dmax(args, ev),
        "DMIN" => database::dmin(args, ev),
        "DOLLAR" => text::dollar(args, ev),
        "DOLLARDE" => financial::dollarde(args, ev),
        "DOLLARFR" => financial::dollarfr(args, ev),
        "DPRODUCT" => database::dproduct(args, ev),
        "DROP" => dynamic::drop_(args, ev),
        "DSTDEV" => database::dstdev(args, ev),
        "DSTDEVP" => database::dstdevp(args, ev),
        "DSUM" => database::dsum(args, ev),
        "DVAR" => database::dvar(args, ev),
        "DVARP" => database::dvarp(args, ev),
        "EDATE" => dates::edate(args, ev),
        "EFFECT" => financial::effect(args, ev),
        "EOMONTH" => dates::eomonth(args, ev),
        "ERF" => engineering::erf(args, ev),
        "ERFC" => engineering::erfc(args, ev),
        "ERROR.TYPE" => logic::error_type(args, ev),
        "EVEN" => maths::even(args, ev),
        "EXACT" => text::exact(args, ev),
        "EXP" => maths::exp(args, ev),
        "EXPAND" => dynamic::expand(args, ev),
        "FACT" => maths::fact(args, ev),
        "FACTDOUBLE" => maths::factdouble(args, ev),
        "FALSE" => Value::Bool(false),
        "FILTER" => dynamic::filter(args, ev),
        "FIND" => text::find(args, ev),
        "FIXED" => text::fixed(args, ev),
        "FLOOR" => maths::floor(args, ev),
        "FLOOR.MATH" => maths::floor_math(args, ev),
        "FLOOR.PRECISE" => maths::floor_precise(args, ev),
        "FORECAST" | "FORECAST.LINEAR" => statistics::forecast(args, ev),
        "FORMULATEXT" => lookup::formulatext(args, ev),
        "FREQUENCY" => statistics::frequency(args, ev),
        "FV" => financial::fv(args, ev),
        "GCD" => maths::gcd(args, ev),
        "GEOMEAN" => statistics::geomean(args, ev),
        "GESTEP" => engineering::gestep(args, ev),
        "HARMEAN" => statistics::harmean(args, ev),
        "HEX2BIN" => engineering::hex2bin(args, ev),
        "HEX2DEC" => engineering::hex2dec(args, ev),
        "HEX2OCT" => engineering::hex2oct(args, ev),
        "HLOOKUP" => lookup::hlookup(args, ev),
        "HOUR" => dates::hour(args, ev),
        "HSTACK" => dynamic::hstack(args, ev),
        "IF" => logic::if_(args, ev),
        "IFERROR" => logic::iferror(args, ev),
        "IFNA" => logic::ifna(args, ev),
        "IFS" => logic::ifs(args, ev),
        "IMABS" => engineering::imabs(args, ev),
        "IMAGINARY" => engineering::imaginary(args, ev),
        "IMCONJUGATE" => engineering::imconjugate(args, ev),
        "IMCOS" => engineering::imcos(args, ev),
        "IMDIV" => engineering::imdiv(args, ev),
        "IMEXP" => engineering::imexp(args, ev),
        "IMLN" => engineering::imln(args, ev),
        "IMLOG10" => engineering::imlog10(args, ev),
        "IMLOG2" => engineering::imlog2(args, ev),
        "IMPOWER" => engineering::impower(args, ev),
        "IMPRODUCT" => engineering::improduct(args, ev),
        "IMREAL" => engineering::imreal(args, ev),
        "IMSIN" => engineering::imsin(args, ev),
        "IMSQRT" => engineering::imsqrt(args, ev),
        "IMSUB" => engineering::imsub(args, ev),
        "IMSUM" => engineering::imsum(args, ev),
        "IMTAN" => engineering::imtan(args, ev),
        "INDEX" => lookup::index(args, ev),
        "INFO" => logic::info(args, ev),
        "INT" => maths::int(args, ev),
        "INTERCEPT" => statistics::intercept(args, ev),
        "IPMT" => financial::ipmt(args, ev),
        "IRR" => financial::irr(args, ev),
        "ISBLANK" => logic::isblank(args, ev),
        "ISERROR" => logic::iserror(args, ev),
        "ISEVEN" => logic::iseven(args, ev),
        "ISFORMULA" => logic::isformula(args, ev),
        "ISLOGICAL" => logic::islogical(args, ev),
        "ISNA" => logic::isna(args, ev),
        "ISNONTEXT" => logic::isnontext(args, ev),
        "ISNUMBER" => logic::isnumber(args, ev),
        "ISO.CEILING" => maths::iso_ceiling(args, ev),
        "ISODD" => logic::isodd(args, ev),
        "ISOWEEKNUM" => dates::isoweeknum(args, ev),
        "ISPMT" => financial::ispmt(args, ev),
        "ISREF" => logic::isref(args, ev),
        "ISTEXT" => logic::istext(args, ev),
        "LARGE" => statistics::large(args, ev),
        "LCM" => maths::lcm(args, ev),
        "LEFT" => text::left(args, ev),
        "LEN" => text::len(args, ev),
        "LET" => logic::let_(args, ev),
        "LN" => maths::ln(args, ev),
        "LOG" => maths::log(args, ev),
        "LOG10" => maths::log10(args, ev),
        "LOOKUP" => lookup::lookup(args, ev),
        "LOWER" => text::lower(args, ev),
        "MATCH" => lookup::match_(args, ev),
        "MAX" => statistics::max(args, ev),
        "MAXIFS" => statistics::maxifs(args, ev),
        "MEDIAN" => statistics::median(args, ev),
        "MID" => text::mid(args, ev),
        "MIN" => statistics::min(args, ev),
        "MINIFS" => statistics::minifs(args, ev),
        "MINUTE" => dates::minute(args, ev),
        "MIRR" => financial::mirr(args, ev),
        "MOD" => maths::mod_(args, ev),
        "MODE" | "MODE.SNGL" => statistics::mode_sngl(args, ev),
        "MODE.MULT" => statistics::mode_mult(args, ev),
        "MONTH" => dates::month(args, ev),
        "MROUND" => maths::mround(args, ev),
        "MULTINOMIAL" => maths::multinomial(args, ev),
        "N" => logic::n(args, ev),
        "NA" => Value::Error(Error::Na),
        "NETWORKDAYS" => dates::networkdays(args, ev),
        "NETWORKDAYS.INTL" => dates::networkdays_intl(args, ev),
        "NOMINAL" => financial::nominal(args, ev),
        "NOT" => logic::not(args, ev),
        "NOW" => dates::now(args, ev),
        "NPER" => financial::nper(args, ev),
        "NPV" => financial::npv(args, ev),
        "NUMBERVALUE" => text::numbervalue(args, ev),
        "OCT2BIN" => engineering::oct2bin(args, ev),
        "OCT2DEC" => engineering::oct2dec(args, ev),
        "OCT2HEX" => engineering::oct2hex(args, ev),
        "ODD" => maths::odd(args, ev),
        "OR" => logic::or(args, ev),
        "PDURATION" => financial::pduration(args, ev),
        "PEARSON" => statistics::pearson(args, ev),
        "PERCENTILE" | "PERCENTILE.INC" => statistics::percentile_inc(args, ev),
        "PERCENTILE.EXC" => statistics::percentile_exc(args, ev),
        "PERCENTRANK" | "PERCENTRANK.INC" => statistics::percentrank_inc(args, ev),
        "PERCENTRANK.EXC" => statistics::percentrank_exc(args, ev),
        "PERMUT" => maths::permut(args, ev),
        "PERMUTATIONA" => maths::permutationa(args, ev),
        "PI" => maths::pi(args, ev),
        "PMT" => financial::pmt(args, ev),
        "POWER" => maths::power(args, ev),
        "PPMT" => financial::ppmt(args, ev),
        "PRODUCT" => maths::product(args, ev),
        "PROPER" => text::proper(args, ev),
        "PV" => financial::pv(args, ev),
        "QUARTILE" | "QUARTILE.INC" => statistics::quartile_inc(args, ev),
        "QUARTILE.EXC" => statistics::quartile_exc(args, ev),
        "QUOTIENT" => maths::quotient(args, ev),
        "RADIANS" => maths::radians(args, ev),
        "RAND" => Value::Number(ev.random()),
        "RANDARRAY" => dynamic::randarray(args, ev),
        "RANDBETWEEN" => maths::randbetween(args, ev),
        "RANK" | "RANK.EQ" => statistics::rank_eq(args, ev),
        "RANK.AVG" => statistics::rank_avg(args, ev),
        "RATE" => financial::rate(args, ev),
        "REPLACE" => text::replace(args, ev),
        "REPT" => text::rept(args, ev),
        "RIGHT" => text::right(args, ev),
        "ROMAN" => maths::roman(args, ev),
        "ROUND" => maths::round(args, ev),
        "ROUNDDOWN" => maths::rounddown(args, ev),
        "ROUNDUP" => maths::roundup(args, ev),
        "ROW" => lookup::row(args, ev),
        "ROWS" => lookup::rows(args, ev),
        "RRI" => financial::rri(args, ev),
        "RSQ" => statistics::rsq(args, ev),
        "SEARCH" => text::search(args, ev),
        "SECOND" => dates::second(args, ev),
        "SEQUENCE" => dynamic::sequence(args, ev),
        "SERIESSUM" => maths::seriesum(args, ev),
        "SHEET" => logic::sheet(args, ev),
        "SHEETS" => logic::sheets(args, ev),
        "SIGN" => maths::sign(args, ev),
        "SIN" => maths::sin(args, ev),
        "SINH" => maths::sinh(args, ev),
        "SLN" => financial::sln(args, ev),
        "SLOPE" => statistics::slope(args, ev),
        "SMALL" => statistics::small(args, ev),
        "SORT" => dynamic::sort(args, ev),
        "SORTBY" => dynamic::sortby(args, ev),
        "SQRT" => maths::sqrt(args, ev),
        "SQRTPI" => maths::sqrtpi(args, ev),
        "STDEV" | "STDEV.S" => statistics::stdev_s(args, ev),
        "STDEV.P" | "STDEVP" => statistics::stdev_p(args, ev),
        "STDEVA" => statistics::stdeva(args, ev),
        "STDEVPA" => statistics::stdevpa(args, ev),
        "SUBSTITUTE" => text::substitute(args, ev),
        "SUBTOTAL" => maths::subtotal(args, ev),
        "SUM" => statistics::sum(args, ev),
        "SUMIF" => statistics::sumif(args, ev),
        "SUMIFS" => statistics::sumifs(args, ev),
        "SUMPRODUCT" => statistics::sumproduct(args, ev),
        "SUMSQ" => maths::sumsq(args, ev),
        "SUMX2MY2" => maths::sumx2my2(args, ev),
        "SUMX2PY2" => maths::sumx2py2(args, ev),
        "SUMXMY2" => maths::sumxmy2(args, ev),
        "SWITCH" => logic::switch(args, ev),
        "SYD" => financial::syd(args, ev),
        "T" => text::t(args, ev),
        "TAN" => maths::tan(args, ev),
        "TANH" => maths::tanh(args, ev),
        "TAKE" => dynamic::take(args, ev),
        "TBILLEQ" => financial::tbilleq(args, ev),
        "TBILLPRICE" => financial::tbillprice(args, ev),
        "TBILLYIELD" => financial::tbillyield(args, ev),
        "TEXT" => text::text(args, ev),
        "TEXTAFTER" => text::textafter(args, ev),
        "TEXTBEFORE" => text::textbefore(args, ev),
        "TEXTJOIN" => text::textjoin(args, ev),
        "TEXTSPLIT" => text::textsplit(args, ev),
        "TIME" => dates::time(args, ev),
        "TIMEVALUE" => dates::timevalue(args, ev),
        "TOCOL" => dynamic::tocol(args, ev),
        "TODAY" => dates::today(args, ev),
        "TOROW" => dynamic::torow(args, ev),
        "TRANSPOSE" => dynamic::transpose(args, ev),
        "TRIM" => text::trim(args, ev),
        "TRUE" => Value::Bool(true),
        "TRUNC" => maths::trunc(args, ev),
        "TYPE" => logic::type_(args, ev),
        "UNICHAR" => text::unichar(args, ev),
        "UNICODE" => text::unicode(args, ev),
        "UNIQUE" => dynamic::unique(args, ev),
        "UPPER" => text::upper(args, ev),
        "VALUE" => text::value(args, ev),
        "VALUETOTEXT" => text::valuetotext(args, ev),
        "VAR" | "VAR.S" => statistics::var_s(args, ev),
        "VAR.P" | "VARP" => statistics::var_p(args, ev),
        "VARA" => statistics::vara(args, ev),
        "VARPA" => statistics::varpa(args, ev),
        "VLOOKUP" => lookup::vlookup(args, ev),
        "VSTACK" => dynamic::vstack(args, ev),
        "WEEKDAY" => dates::weekday(args, ev),
        "WEEKNUM" => dates::weeknum(args, ev),
        "WORKDAY" => dates::workday(args, ev),
        "WORKDAY.INTL" => dates::workday_intl(args, ev),
        "WRAPCOLS" => dynamic::wrapcols(args, ev),
        "WRAPROWS" => dynamic::wraprows(args, ev),
        "XIRR" => financial::xirr(args, ev),
        "XLOOKUP" => lookup::xlookup(args, ev),
        "XMATCH" => lookup::xmatch(args, ev),
        "XNPV" => financial::xnpv(args, ev),
        "XOR" => logic::xor(args, ev),
        "YEAR" => dates::year(args, ev),
        "YEARFRAC" => dates::yearfrac(args, ev),
        _ => Value::Error(Error::Name),
    }
}

/// Whether the function decides for itself which of its arguments to evaluate: `IF` and its kin take
/// one branch, `CHOOSE` one argument, `XLOOKUP`'s fallback and `FILTER`'s and `TEXTBEFORE`'s are read
/// only where they answer. Every other function is handed its arguments already evaluated.
#[must_use]
pub(crate) fn is_lazy(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "IF" | "IFERROR"
            | "IFNA"
            | "IFS"
            | "LET"
            | "CHOOSE"
            | "ISREF"
            | "ISFORMULA"
            | "XLOOKUP"
            | "FILTER"
            | "TEXTBEFORE"
            | "TEXTAFTER"
    )
}

/// Argument `index` as a scalar, or [`Value::Empty`] when the call omits it.
pub(super) fn value(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Value {
    args.get(index)
        .map_or(Value::Empty, |argument| argument.value(ev))
}

/// Argument `index` as a value, a reference materialised into an array.
pub(super) fn cells(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Value {
    args.get(index)
        .map_or(Value::Empty, |argument| argument.array(ev))
}

/// Whether the call states argument `index`.
pub(super) fn given(args: &[Operand], index: usize) -> bool {
    args.get(index).is_some_and(Operand::given)
}

/// Argument `index` as a number.
pub(super) fn number(args: &[Operand], index: usize, ev: &mut Evaluator<'_>) -> Result<f64, Value> {
    numeric_value(&value(args, index, ev)).map_err(Value::Error)
}

/// Argument `index` as a number, or `default` when the call omits it; a given argument that errors
/// answers its own error.
pub(super) fn number_or(
    args: &[Operand],
    index: usize,
    default: f64,
    ev: &mut Evaluator<'_>,
) -> Result<f64, Value> {
    if given(args, index) {
        number(args, index, ev)
    } else {
        Ok(default)
    }
}

/// Argument `index` as a value, or `default` when the call omits it; a given argument's own error
/// is its answer.
pub(super) fn value_or(
    args: &[Operand],
    index: usize,
    default: Value,
    ev: &mut Evaluator<'_>,
) -> Value {
    if given(args, index) {
        value(args, index, ev)
    } else {
        default
    }
}

/// Several arguments' results as one, or the first error exactly as the argument stated it.
///
/// The families answer a `Value`, so `?` cannot carry an argument's error out of them; gathering
/// two, three or four results here turns them into one the call site's single `match` returns,
/// and the error it returns is the argument's own rather than `#VALUE!`.
pub(super) fn both<A, B>(left: Result<A, Value>, right: Result<B, Value>) -> Result<(A, B), Value> {
    Ok((left?, right?))
}

/// The three-argument form of [`both`].
pub(super) fn three<A, B, C>(
    first: Result<A, Value>,
    second: Result<B, Value>,
    third: Result<C, Value>,
) -> Result<(A, B, C), Value> {
    Ok((first?, second?, third?))
}

/// The four-argument form of [`both`].
pub(super) fn four<A, B, C, D>(
    first: Result<A, Value>,
    second: Result<B, Value>,
    third: Result<C, Value>,
    fourth: Result<D, Value>,
) -> Result<(A, B, C, D), Value> {
    Ok((first?, second?, third?, fourth?))
}

/// Argument `index` as text.
pub(super) fn string(
    args: &[Operand],
    index: usize,
    ev: &mut Evaluator<'_>,
) -> Result<String, Value> {
    text_of(&value(args, index, ev)).map_err(Value::Error)
}

/// Argument `index` as a logical value.
pub(super) fn logical(
    args: &[Operand],
    index: usize,
    ev: &mut Evaluator<'_>,
) -> Result<bool, Value> {
    logical_of(&value(args, index, ev)).map_err(Value::Error)
}

/// Every cell of `value`, flattened in row-major order.
pub(super) fn flat(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(array) => array.cells.iter().collect(),
        value => vec![value],
    }
}

/// A value as an array, a scalar becoming one cell.
#[must_use]
pub(super) fn as_array(value: &Value) -> Array {
    match value {
        Value::Array(array) => array.clone(),
        value => Array::single(value.clone()),
    }
}

/// A value as an array, taken rather than copied where it already is one.
#[must_use]
pub(super) fn into_array(value: Value) -> Array {
    match value {
        Value::Array(array) => array,
        value => Array::single(value),
    }
}

/// `value` as a whole number of rows or columns, saturating rather than panicking.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is held inside the index range just above"
)]
pub(super) fn whole(value: f64) -> i64 {
    if !value.is_finite() || value.abs() > 1.0e15 {
        return 0;
    }
    value.trunc() as i64
}

/// A count as an array dimension, at least one.
#[must_use]
pub(super) fn dimension(value: f64) -> u32 {
    let value = whole(value);
    u32::try_from(value.max(0)).unwrap_or(0)
}

/// The numbers an aggregation reads, by Excel's rules: a reference contributes the numbers it holds
/// and nothing else; a value inside an array contributes its numbers and its logical values, one or
/// zero, and a text value is ignored; and an argument the formula writes as a single value is
/// coerced. An error anywhere is the answer. So `SUM({TRUE,FALSE})` is 1, `SUM({"2"})` is 0,
/// `SUM("2")` is 2 and `SUM(A1:A2)` over the same two cells is 0.
pub(super) fn aggregation(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<Vec<f64>, Value> {
    let mut numbers = Vec::new();
    for argument in args {
        let reference = argument.reference();
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Err(Value::Error(error));
        }
        let arrayed = matches!(value, Value::Array(_));
        for cell in flat(&value) {
            match cell {
                Value::Number(number) => numbers.push(*number),
                Value::Error(error) => return Err(Value::Error(*error)),
                Value::Bool(flag) if arrayed && !reference => {
                    numbers.push(if *flag { 1.0 } else { 0.0 });
                }
                Value::Empty => {}
                _ if arrayed || reference => {}
                other => match numeric_value(other) {
                    Ok(number) => numbers.push(number),
                    Err(error) => return Err(Value::Error(error)),
                },
            }
        }
    }
    Ok(numbers)
}

/// The numbers an `…A` aggregation reads: text counts as zero and a logical value as one or zero,
/// which is what Excel's `AVERAGEA`, `STDEVA` and their kin do.
pub(super) fn aggregation_a(args: &[Operand], ev: &mut Evaluator<'_>) -> Result<Vec<f64>, Value> {
    let mut numbers = Vec::new();
    for argument in args {
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Err(Value::Error(error));
        }
        for cell in flat(&value) {
            match cell {
                Value::Number(number) => numbers.push(*number),
                Value::Bool(value) => numbers.push(if *value { 1.0 } else { 0.0 }),
                Value::Text(text) => numbers.push(parse_number(text).unwrap_or(0.0)),
                Value::Error(error) => return Err(Value::Error(*error)),
                Value::Empty => {}
                Value::Array(array) => numbers.push(numeric_value(array.get(1, 1)).unwrap_or(0.0)),
            }
        }
    }
    Ok(numbers)
}

/// The pairs of numbers two same-shaped arguments hold, skipping a pair either side is not numeric.
pub(super) fn pairs(
    args: &[Operand],
    ev: &mut Evaluator<'_>,
    first: usize,
    second: usize,
) -> Result<Vec<(f64, f64)>, Value> {
    let left = as_array(&cells(args, first, ev));
    let right = as_array(&cells(args, second, ev));
    // An argument's own error is the answer, and it is answered before the two shapes are compared:
    // `CORREL(#DIV/0!, A1:A4)` is `#DIV/0!` rather than the `#N/A` a shape mismatch would give.
    if let Some(error) = left.cells.iter().chain(&right.cells).find_map(Value::error) {
        return Err(Value::Error(error));
    }
    if (left.rows, left.cols) != (right.rows, right.cols) {
        return Err(Value::Error(Error::Na));
    }
    let mut pairs = Vec::new();
    for (left, right) in left.cells.iter().zip(&right.cells) {
        if let (Value::Number(left), Value::Number(right)) = (left, right) {
            pairs.push((*left, *right));
        } else if let Some(error) = left.error().or_else(|| right.error()) {
            return Err(Value::Error(error));
        }
    }
    Ok(pairs)
}

/// `apply` to one value as a number.
pub(super) fn numeric_one(value: &Value, apply: &impl Fn(f64) -> Result<f64, Error>) -> Value {
    match numeric_value(value) {
        Ok(number) => match apply(number) {
            Ok(answer) => Value::Number(answer),
            Err(error) => Value::Error(error),
        },
        Err(error) => Value::Error(error),
    }
}

/// `apply` to two values as numbers.
pub(super) fn numeric_one2(
    left: &Value,
    right: &Value,
    apply: &impl Fn(f64, f64) -> Result<f64, Error>,
) -> Value {
    match (numeric_value(left), numeric_value(right)) {
        (Ok(left), Ok(right)) => match apply(left, right) {
            Ok(answer) => Value::Number(answer),
            Err(error) => Value::Error(error),
        },
        (Err(error), _) | (_, Err(error)) => Value::Error(error),
    }
}

/// The arguments from `first` on, or none when the call states fewer.
pub(super) fn slice_from(args: &[Operand], first: usize) -> &[Operand] {
    args.get(first..).unwrap_or(&[])
}

/// The arguments before `last`, or all of them when the call states fewer.
pub(super) fn slice_upto(args: &[Operand], last: usize) -> &[Operand] {
    args.get(..last).unwrap_or(args)
}

#[cfg(test)]
mod tests {
    use super::{call, is_lazy};
    use crate::FormulaInput;
    use crate::formula::Error;
    use crate::formula::Value;
    use crate::formula::book::{Book, Cell, FormulaCell, Sheet};
    use crate::formula::eval::Evaluator;
    use crate::formula::eval::Outcome;
    use std::collections::HashMap;

    /// A workbook holding `values` as plain cells and `formulas` as formula cells.
    fn workbook(values: &[((u32, u32), Value)], formulas: &[((u32, u32), &str)]) -> Book {
        let mut cells = HashMap::new();
        for (position, value) in values {
            cells.insert(
                *position,
                Cell {
                    stated: Some(value.clone()),
                    formula: None,
                },
            );
        }
        for (position, text) in formulas {
            cells.insert(
                *position,
                Cell {
                    stated: None,
                    formula: Some(FormulaCell {
                        text: (*text).to_owned(),
                        shared: None,
                        array: None,
                        dynamic: false,
                        data_table: None,
                        table: false,
                    }),
                },
            );
        }
        let mut book = Book::default();
        book.by_name.insert("sheet1".to_owned(), 0);
        book.sheets.push(Sheet {
            name: "Sheet1".to_owned(),
            part: String::new(),
            macro_sheet: false,
            cells,
        });
        book
    }

    /// The value a formula answers.
    fn answer(text: &str) -> Value {
        let book = workbook(&[], &[((1, 1), text)]);
        crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
            .cell(1, 1)
            .and_then(|cell| cell.value.clone())
            .unwrap_or(Value::Empty)
    }

    /// The number a formula answers, which must be one.
    fn number(text: &str) -> f64 {
        match answer(text) {
            Value::Number(number) => number,
            other => panic!("{text} answered {other:?}"),
        }
    }

    /// Whether a formula's answer is a number close to `expected`.
    fn close(text: &str, expected: f64) {
        let answer = number(text);
        assert!(
            (answer - expected).abs() < 1e-6,
            "{text} answered {answer}, expected {expected}"
        );
    }

    #[test]
    fn every_implemented_name_reaches_a_function() {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        for name in crate::formula::manifest::IMPLEMENTED {
            let outcome = call(name, &[], &mut ev);
            assert!(
                !matches!(outcome, Outcome::Value(Value::Error(Error::Name))),
                "{name} is implemented and not dispatched"
            );
        }
    }

    #[test]
    fn the_lazy_names_are_the_ones_that_choose_their_arguments() {
        for name in [
            "IF",
            "IFERROR",
            "IFNA",
            "IFS",
            "LET",
            "CHOOSE",
            "ISREF",
            "ISFORMULA",
            "XLOOKUP",
            "FILTER",
            "TEXTBEFORE",
            "TEXTAFTER",
        ] {
            assert!(is_lazy(name), "{name} decides what to evaluate");
        }
        for name in ["SUM", "SWITCH"] {
            assert!(!is_lazy(name), "{name} is handed its arguments");
        }
    }

    #[test]
    fn the_aggregations_answer_their_ordinary_cases() {
        assert_eq!(number("SUM(1,2,3)"), 6.0);
        assert_eq!(number("AVERAGE(1,2,3)"), 2.0);
        assert_eq!(number("MIN(3,1,2)"), 1.0);
        assert_eq!(number("MAX(3,1,2)"), 3.0);
        assert_eq!(number("COUNT(1,\"x\",TRUE)"), 1.0);
        assert_eq!(number("COUNTA(1,\"x\",TRUE)"), 3.0);
        assert_eq!(number("COUNTBLANK({1;\"\";2})"), 1.0);
        assert_eq!(number("PRODUCT(2,3,4)"), 24.0);
        assert_eq!(number("SUMSQ(3,4)"), 25.0);
        assert_eq!(number("SUBTOTAL(9,1,2,3)"), 6.0);
        assert_eq!(number("SUBTOTAL(109,1,2,3)"), 6.0);
    }

    /// A function that overflows answers `#NUM!` at its own call, so a comparison over it sees the
    /// error rather than an infinity no part could hold.
    #[test]
    fn a_function_that_overflows_answers_num() {
        for text in [
            "SUMSQ(1E200,1E200)",
            "PRODUCT(1E308,1E308)",
            "CEILING(1E308,1E-300)",
            "VAR(1E308,1E308)",
            "IF(SUMSQ(1E200,1E200)>0,\"x\",\"y\")",
        ] {
            assert_eq!(answer(text), Value::Error(Error::Num), "{text}");
        }
    }

    /// The lifting list says what a function does with an array: one that maps answers a value per
    /// element, and one that aggregates takes the whole of what it is given.
    #[test]
    fn the_lifting_list_separates_mapping_functions_from_aggregating_ones() {
        assert_eq!(number("GCD({12,18,24})"), 6.0);
        assert_eq!(number("LCM({4,6})"), 12.0);
        assert_eq!(number("MULTINOMIAL({2,3})"), 10.0);
        match answer("ADDRESS({1,2},1)") {
            Value::Array(array) => {
                assert_eq!((array.rows, array.cols), (1, 2));
                assert_eq!(array.get(1, 1), &Value::Text("$A$1".to_owned()));
                assert_eq!(array.get(1, 2), &Value::Text("$A$2".to_owned()));
            }
            other => panic!("ADDRESS over an array answered {other:?}"),
        }
    }

    /// An array in an argument answers one answer per element: a position a function reads as a
    /// single value gives one value per element — `LARGE(A1:A3,{1,2})` is two ranks — and a
    /// function that answers a block gives one block per element, `XLOOKUP(1,A1:A3,B1:C3)` a row.
    #[test]
    fn an_array_argument_answers_one_answer_per_element() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((1, 3), Value::Number(3.0)),
            ((2, 1), Value::Number(10.0)),
            ((2, 2), Value::Number(20.0)),
            ((2, 3), Value::Number(30.0)),
            ((3, 1), Value::Number(100.0)),
            ((3, 2), Value::Number(200.0)),
            ((3, 3), Value::Number(300.0)),
        ];
        for (text, expected) in [
            ("SUM(COUNTIF(A1:A3,{\">1\",\">2\"}))", 3.0),
            ("SUM(SUMIF(A1:A3,{\">1\",\">2\"}))", 8.0),
            ("SUM(MAXIFS(B1:B3,A1:A3,{1,2}))", 30.0),
            ("SUM(LARGE(A1:A3,{1,2}))", 5.0),
            ("SUM(SMALL(A1:A3,{1,2}))", 3.0),
            ("SUM(PERCENTILE(A1:A3,{0.5,1}))", 5.0),
            ("SUM(QUARTILE(A1:A3,{1,3}))", 4.0),
            ("SUM(INDEX(A1:A3,{1,2}))", 3.0),
            ("SUM(INDEX(A1:B3,{1;2}))", 33.0),
            ("SUM(INDEX(A1:B3,0,{1,2}))", 66.0),
            ("SUM(MATCH({1,2},A1:A3,0))", 3.0),
            ("SUM(VLOOKUP({1,2},A1:B3,2,FALSE))", 30.0),
            ("SUM(VLOOKUP(2,A1:B3,{1,2},FALSE))", 22.0),
            ("SUM(HLOOKUP(10,A1:B3,{1,2},FALSE))", 30.0),
            ("SUM(XLOOKUP({1,2},A1:A3,B1:B3))", 30.0),
            ("SUM(XLOOKUP(1,A1:A3,B1:C3))", 110.0),
            ("SUM(XLOOKUP({1,2},A1:A3,B1:C3))", 330.0),
            ("SUM(CHOOSE({1;2},A1:A3,B1:B3))", 66.0),
            ("SUM(ROW(A1:A3))", 6.0),
            ("SUM(COLUMN(A1:C1))", 6.0),
            ("SUM(ROW(INDIRECT(\"A1:A3\")))", 6.0),
        ] {
            let book = workbook(&values, &[((1, 5), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(1, 5)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(Value::Number(expected)), "{text}");
        }
    }

    /// Every function that answers a stack of blocks holds the stack to the array bound as it
    /// grows: an index naming a whole array per element, a vertical lookup, a horizontal one, an
    /// extended one and a choice each name a million blocks over a table wide enough that the stack
    /// would pass the bound, so each answers a reason rather than allocating.
    #[test]
    fn a_stack_past_the_bound_is_uncomputed() {
        for text in [
            "SUM(INDEX(A1:B100,SEQUENCE(100000)*0))",
            "SUM(VLOOKUP(SEQUENCE(1000000),A1:B1,{1,2},FALSE))",
            "SUM(HLOOKUP(SEQUENCE(1000000),A1:A2,{1;2},FALSE))",
            "SUM(_xlfn.XLOOKUP(SEQUENCE(1000000),A1:A2,B1:C1))",
            "CHOOSE(SEQUENCE(100000)^0,SEQUENCE(300,300))",
            "LET(x,SEQUENCE(100000),CHOOSE(SEQUENCE(100000)^0,x))",
        ] {
            let book = workbook(
                &[((1, 1), Value::Number(1.0)), ((1, 2), Value::Number(2.0))],
                &[((4, 1), text)],
            );
            let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
            let cell = computed.sheets[0].cell(4, 1);
            assert_eq!(cell.and_then(|cell| cell.value.clone()), None, "{text}");
            assert_eq!(
                cell.and_then(|cell| cell.uncomputed.clone()),
                Some(crate::formula::Uncomputed::Array),
                "{text}"
            );
        }
    }

    /// A name a `LET` binds takes what it is given: a range binding is the range, so a total over it
    /// covers every cell and an average divides by all of them, and a binding of an array answers
    /// the array rather than the corner an implicit intersection would take.
    #[test]
    fn a_let_binding_takes_the_value_it_is_given() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((1, 3), Value::Number(3.0)),
            ((1, 4), Value::Number(4.0)),
        ];
        for (text, expected) in [
            ("LET(r,A1:A4,SUM(r))", Value::Number(10.0)),
            ("LET(r,A1:A4,AVERAGE(r))", Value::Number(2.5)),
            ("LET(r,A1:A4,SUM(r))+1", Value::Number(11.0)),
            (
                "LET(x,A1:A3,x)",
                Value::Array(super::Array {
                    rows: 3,
                    cols: 1,
                    cells: vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)],
                }),
            ),
        ] {
            let book = workbook(&values, &[((2, 5), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(2, 5)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(expected), "{text}");
        }
    }

    /// The approximate modes of `XLOOKUP` and `XMATCH` are the next larger value for one and the
    /// next smaller for minus one; a negative multiple rounds by its own rule, `CEILING` away from
    /// zero and `FLOOR` toward it; a sort index is a position rather than an order; and ranges that
    /// do not line up are refused rather than read past.
    #[test]
    fn the_approximate_modes_negative_multiples_and_ranges_that_must_line_up() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((1, 3), Value::Number(3.0)),
            ((1, 4), Value::Number(4.0)),
            ((2, 1), Value::Number(10.0)),
            ((2, 2), Value::Number(20.0)),
            ((2, 3), Value::Number(30.0)),
            ((2, 4), Value::Number(40.0)),
        ];
        for (text, expected) in [
            ("_xlfn.XLOOKUP(2.5,A1:A4,B1:B4,,1)", Value::Number(30.0)),
            ("_xlfn.XLOOKUP(2.5,A1:A4,B1:B4,,-1)", Value::Number(20.0)),
            ("_xlfn.XMATCH(2.5,A1:A4,1)", Value::Number(3.0)),
            ("_xlfn.XMATCH(2.5,A1:A4,-1)", Value::Number(2.0)),
            ("CEILING(-2.5,-1)", Value::Number(-3.0)),
            ("CEILING(-2.1,-1)", Value::Number(-3.0)),
            ("FLOOR(-2.5,-1)", Value::Number(-2.0)),
            ("SUMIFS(B1:B4,A1:A3,\">1\")", Value::Error(Error::Value)),
            (
                "COUNTIFS(A1:A4,\">1\",B1:B3,\">0\")",
                Value::Error(Error::Value),
            ),
            ("SORT(A1:A4,-1)", Value::Error(Error::Value)),
        ] {
            let book = workbook(&values, &[((4, 5), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(4, 5)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(expected), "{text}");
        }
    }

    /// An error in `SWITCH`'s expression is the answer, as it is for `IF`: no case equals an error,
    /// so the default would otherwise stand where the workbook states a refusal.
    #[test]
    fn a_switch_on_an_error_answers_the_error() {
        assert_eq!(
            answer("SWITCH(#N/A,1,\"a\",\"b\")"),
            Value::Error(Error::Na)
        );
        assert_eq!(
            answer("SWITCH(2,1,\"a\",2,\"b\",\"c\")"),
            Value::Text("b".to_owned())
        );
    }

    /// `TEXTBEFORE` and `TEXTAFTER` cut the text where a match really is: the position is found in
    /// the folded text and carried back to the characters the original holds, so a character whose
    /// lowercase is two characters (`İ`) is cut at and not sliced past.
    #[test]
    fn an_ignore_case_match_is_cut_where_the_original_text_holds_it() {
        assert_eq!(
            answer("TEXTBEFORE(\"İx\",\"x\",1,1)"),
            Value::Text("İ".to_owned())
        );
        assert_eq!(
            answer("TEXTAFTER(\"İx\",\"x\",1,1)"),
            Value::Text(String::new())
        );
        assert_eq!(
            answer("TEXTAFTER(\"aXb\",\"x\",1,1)"),
            Value::Text("b".to_owned())
        );
        assert_eq!(
            answer("TEXTBEFORE(\"aXb\",\"x\",1,1)"),
            Value::Text("a".to_owned())
        );
        // A delimiter found inside a character whose lowercase is longer than it: the match ends
        // inside `İ`, so nothing stands before it and nothing after it.
        assert_eq!(
            answer("TEXTBEFORE(\"İ\",\"i\",1,1)"),
            Value::Text(String::new())
        );
        assert_eq!(
            answer("TEXTAFTER(\"İ\",\"i\",1,1)"),
            Value::Text(String::new())
        );
        assert_eq!(
            answer("TEXTAFTER(\"xİ\",\"i\",1,1)"),
            Value::Text(String::new())
        );
        assert_eq!(
            answer("TEXTBEFORE(\"xİ\",\"i\",1,1)"),
            Value::Text("x".to_owned())
        );
    }

    /// A line's digest is the line's, not the concatenation of its values: two lines that spell the
    /// same text digest differently, so a column of such lines cannot fall back to the scan the
    /// digest exists to avoid.
    #[test]
    fn a_line_digest_separates_lines_that_spell_the_same_text() {
        use super::dynamic::line_digest;
        let left = [Value::Text("a".to_owned()), Value::Text("bc".to_owned())];
        let right = [Value::Text("ab".to_owned()), Value::Text("c".to_owned())];
        assert_ne!(line_digest(&left), line_digest(&right));
    }

    /// A lookup reads what it answers for a value it does not find only when one is not found: a
    /// fallback that reads the clock neither computes nor draws where every value is found.
    #[test]
    fn a_lookup_reads_its_fallback_only_when_it_misses() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((2, 1), Value::Number(10.0)),
            ((2, 2), Value::Number(20.0)),
        ];
        let book = workbook(
            &values,
            &[
                ((4, 1), "_xlfn.XLOOKUP(1,A1:A2,B1:B2,TODAY())"),
                ((4, 2), "_xlfn.XLOOKUP(9,A1:A2,B1:B2,TODAY())"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let found = computed.sheets[0].cell(4, 1).expect("the found value");
        assert_eq!(found.value, Some(Value::Number(10.0)));
        assert_eq!(found.uncomputed, None);
        let missing = computed.sheets[0].cell(4, 2).expect("the miss");
        assert_eq!(missing.value, None);
        assert_eq!(
            missing.uncomputed,
            Some(crate::formula::Uncomputed::Volatile)
        );

        // A fallback that draws a random number draws none where the lookup finds its value, so a
        // workbook whose lookup hits answers the same later values as one whose lookup states none.
        let stated = FormulaInput {
            moment: None,
            seed: Some(7),
        };
        let with_fallback = workbook(
            &values,
            &[
                ((4, 1), "_xlfn.XLOOKUP(1,A1:A2,B1:B2,RAND())"),
                ((4, 2), "RAND()"),
            ],
        );
        let without = workbook(&values, &[((4, 1), "10"), ((4, 2), "RAND()")]);
        let a = crate::formula::eval::evaluate(&with_fallback, &stated);
        let b = crate::formula::eval::evaluate(&without, &stated);
        assert_eq!(
            a.sheets[0].cell(4, 2).and_then(|cell| cell.value.clone()),
            b.sheets[0].cell(4, 2).and_then(|cell| cell.value.clone())
        );
    }

    /// `LET` states name/value pairs and then the calculation: an argument list that does not end in
    /// one is `#VALUE!`, as Excel answers it, rather than the last value the pairs happen to leave.
    #[test]
    fn a_let_argument_list_that_does_not_end_in_a_calculation_is_the_value_error() {
        for text in ["LET(a,1,b,2)", "LET(a,1)", "LET(a,1,b,2,c,3,d,4)"] {
            let book = workbook(&[], &[((1, 1), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(Value::Error(Error::Value)), "{text}");
        }
        let book = workbook(&[], &[((1, 1), "LET(a,1,a+1)")]);
        let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
            .cell(1, 1)
            .and_then(|cell| cell.value.clone());
        assert_eq!(cell, Some(Value::Number(2.0)));
    }

    /// A sum range of another shape is anchored at the corner it states and covers the criteria
    /// range's shape, which is Excel's rule: `SUMIF(A1:A4,">2",B1)` sums `B2:B4`.
    #[test]
    fn a_sum_range_of_another_shape_is_anchored_at_its_corner() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((1, 3), Value::Number(3.0)),
            ((1, 4), Value::Number(4.0)),
            ((2, 1), Value::Number(10.0)),
            ((2, 2), Value::Number(20.0)),
            ((2, 3), Value::Number(30.0)),
            ((2, 4), Value::Number(40.0)),
        ];
        for (text, expected) in [
            ("SUMIF(A1:A4,\">2\",B1)", Value::Number(70.0)),
            ("AVERAGEIF(A1:A4,\">2\",B1)", Value::Number(35.0)),
            ("SUMIF(A1:A4,\">2\",B1:B4)", Value::Number(70.0)),
            // Anchored at B2, the sum range covers B2:B5: the matching rows are 3 and 4.
            ("SUMIF(A1:A4,\">2\",B2)", Value::Number(40.0)),
        ] {
            let book = workbook(&values, &[((4, 5), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(4, 5)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(expected), "{text}");
        }
    }

    /// An error in the criterion position is the call's answer, as Excel answers it, rather than a
    /// criterion no cell matches.
    #[test]
    fn an_error_in_the_criterion_position_is_the_answer() {
        let values = [
            ((1u32, 1u32), Value::Number(1.0)),
            ((1, 2), Value::Number(2.0)),
            ((2, 1), Value::Number(10.0)),
            ((2, 2), Value::Number(20.0)),
        ];
        for text in [
            "SUMIF(A1:A2,NA(),B1:B2)",
            "COUNTIF(A1:A2,NA())",
            "AVERAGEIF(A1:A2,NA(),B1:B2)",
            "MAXIFS(B1:B2,A1:A2,NA())",
            "SUMIFS(B1:B2,A1:A2,NA())",
        ] {
            let book = workbook(&values, &[((4, 5), text)]);
            let cell = crate::formula::eval::evaluate(&book, &FormulaInput::default()).sheets[0]
                .cell(4, 5)
                .and_then(|cell| cell.value.clone());
            assert_eq!(cell, Some(Value::Error(Error::Na)), "{text}");
        }
    }

    /// An argument the call leaves empty is the function's default rather than a zero.
    #[test]
    fn an_argument_the_call_leaves_empty_is_the_default() {
        close("LOG(8)", 8f64.log10());
        close("LOG(8,)", 8f64.log10());
        close("LOG(8,2)", 3.0);
    }

    /// A text value inside an array is ignored, a logical value inside one counts, and only a text
    /// argument the formula writes as a single value is coerced.
    #[test]
    fn text_inside_an_array_is_ignored_where_a_text_argument_is_coerced() {
        assert_eq!(number("SUM({1,\"x\",3})"), 4.0);
        assert_eq!(number("SUM({1,\"2\",3})"), 4.0);
        assert_eq!(number("SUM(\"2\")"), 2.0);
        assert_eq!(number("SUM({TRUE,FALSE,TRUE})"), 2.0);
    }

    /// Counting skips an error a reference holds, where a total refuses it.
    #[test]
    fn counting_skips_an_error_a_total_refuses() {
        let book = workbook(
            &[
                ((1, 1), Value::Number(1.0)),
                ((1, 2), Value::Error(Error::Div0)),
                ((1, 3), Value::Number(3.0)),
            ],
            &[
                ((2, 1), "COUNT(A1:A3)"),
                ((2, 2), "COUNTBLANK(A1:A3)"),
                ((2, 3), "SUM(A1:A3)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let sheet = &computed.sheets[0];
        let value =
            |column: u32, row: u32| sheet.cell(column, row).and_then(|cell| cell.value.clone());
        assert_eq!(value(2, 1), Some(Value::Number(2.0)));
        assert_eq!(value(2, 2), Some(Value::Number(0.0)));
        assert_eq!(value(2, 3), Some(Value::Error(Error::Div0)));
    }

    /// A branch that is a range is a value, so it spills rather than intersecting to its first cell;
    /// a choice whose condition or index is an array answers one value per element.
    #[test]
    fn a_range_branch_and_an_array_choice_answer_per_element() {
        let book = workbook(
            &[
                ((1, 1), Value::Number(1.0)),
                ((1, 2), Value::Number(2.0)),
                ((1, 3), Value::Number(3.0)),
            ],
            &[
                ((2, 1), "SUM(IF(TRUE,A1:A3,0))"),
                ((2, 2), "SUM(IFERROR(1/0,A1:A3))"),
                ((2, 3), "SUM(IF(A1>0,A1:A3,0))"),
                ((2, 4), "CHOOSE({1,2},10,20)"),
                ((2, 5), "TAKE({1,2,3},,2)"),
                ((2, 6), "DROP({1,2,3},,1)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let sheet = &computed.sheets[0];
        let value = |row: u32| {
            sheet
                .cell(2, row)
                .and_then(|cell| cell.value.clone())
                .unwrap_or(Value::Empty)
        };
        assert_eq!(value(1), Value::Number(6.0));
        assert_eq!(value(2), Value::Number(6.0));
        assert_eq!(value(3), Value::Number(6.0));
        assert_eq!(
            value(4),
            Value::Array(crate::formula::Array {
                rows: 1,
                cols: 2,
                cells: vec![Value::Number(10.0), Value::Number(20.0)],
            })
        );
        assert_eq!(
            value(5),
            Value::Array(crate::formula::Array {
                rows: 1,
                cols: 2,
                cells: vec![Value::Number(1.0), Value::Number(2.0)],
            })
        );
        assert_eq!(
            value(6),
            Value::Array(crate::formula::Array {
                rows: 1,
                cols: 2,
                cells: vec![Value::Number(2.0), Value::Number(3.0)],
            })
        );
    }

    /// What the engine cannot know about the caller's environment is uncomputed and named, never
    /// answered with an error Excel does not show for it.
    #[test]
    fn a_cell_or_workbook_fact_the_engine_cannot_know_is_named() {
        let book = workbook(&[], &[((1, 1), "CELL(\"filename\")")]);
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(crate::formula::Uncomputed::Environment)
        );
        assert_eq!(answer("CELL(\"row\")"), Value::Number(1.0));
        assert_eq!(answer("INFO(\"numfile\")"), Value::Number(1.0));
    }

    #[test]
    fn the_statistical_family_answers_its_ordinary_cases() {
        // Excel's own example: STDEV.S is the sample deviation, STDEV.P the population one.
        close(
            "STDEV.S(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)",
            27.463_915_72,
        );
        close(
            "STDEV.P(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)",
            26.054_558_14,
        );
        close(
            "VAR.S(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)",
            754.266_666_7,
        );
        close(
            "VAR.P(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)",
            678.84,
        );
        assert_eq!(number("MEDIAN(1,2,3,4)"), 2.5);
        assert_eq!(number("MODE(1,2,2,3)"), 2.0);
        assert_eq!(number("LARGE({3;1;2},2)"), 2.0);
        assert_eq!(number("SMALL({3;1;2},2)"), 2.0);
        assert_eq!(number("RANK(2,{3;1;2})"), 2.0);
        close("PERCENTILE({1;2;3;4},0.5)", 2.5);
        close("QUARTILE({1;2;3;4},2)", 2.5);
        close("CORREL({1;2;3},{2;4;6})", 1.0);
        close("SLOPE({2;4;6},{1;2;3})", 2.0);
        close("INTERCEPT({2;4;6},{1;2;3})", 0.0);
        close("FORECAST(4,{2;4;6},{1;2;3})", 8.0);
        close("GEOMEAN(1,2,4)", 2.0);
        close("HARMEAN(1,2,4)", 12.0 / 7.0);
        close("DEVSQ(1,2,3)", 2.0);
        close("AVEDEV(1,2,3)", 2.0 / 3.0);
        assert_eq!(number("COUNTIF({1;2;3},\">1\")"), 2.0);
        assert_eq!(number("SUMIF({1;2;3},\">1\")"), 5.0);
        assert_eq!(number("AVERAGEIF({1;2;3},\">1\")"), 2.5);
        assert_eq!(number("MAXIFS({1;2;3},{1;2;3},\">1\")"), 3.0);
        assert_eq!(number("MINIFS({1;2;3},{1;2;3},\">1\")"), 2.0);
    }

    #[test]
    fn the_mathematical_family_answers_its_ordinary_cases() {
        close("SIN(0)", 0.0);
        close("COS(0)", 1.0);
        close("ATAN2(1,1)", std::f64::consts::FRAC_PI_4);
        close("EXP(0)", 1.0);
        close("LN(1)", 0.0);
        close("LOG(100)", 2.0);
        close("LOG(8,2)", 3.0);
        close("LOG10(1000)", 3.0);
        close("SQRTPI(4)", (4.0 * std::f64::consts::PI).sqrt());
        close("PI()", std::f64::consts::PI);
        assert_eq!(number("FACT(5)"), 120.0);
        assert_eq!(number("FACTDOUBLE(7)"), 105.0);
        assert_eq!(number("COMBIN(5,2)"), 10.0);
        assert_eq!(number("COMBINA(4,2)"), 10.0);
        assert_eq!(number("PERMUT(5,2)"), 20.0);
        assert_eq!(number("PERMUTATIONA(3,2)"), 9.0);
        assert_eq!(number("GCD(12,18)"), 6.0);
        assert_eq!(number("LCM(4,6)"), 12.0);
        assert_eq!(number("MROUND(10,3)"), 9.0);
        assert_eq!(number("CEILING(2.5,1)"), 3.0);
        assert_eq!(number("CEILING.MATH(-2.5)"), -2.0);
        assert_eq!(number("CEILING.PRECISE(-2.5,1)"), -2.0);
        assert_eq!(number("FLOOR(2.5,1)"), 2.0);
        assert_eq!(number("FLOOR.MATH(-2.5)"), -2.0);
        assert_eq!(number("FLOOR.PRECISE(-2.5,1)"), -3.0);
        assert_eq!(number("ISO.CEILING(-2.5,1)"), -2.0);
        assert_eq!(number("TRUNC(2.7)"), 2.0);
        assert_eq!(number("SIGN(-3)"), -1.0);
        assert_eq!(number("EVEN(3)"), 4.0);
        assert_eq!(number("ODD(2)"), 3.0);
        close("DEGREES(PI())", 180.0);
        close("RADIANS(180)", std::f64::consts::PI);
        assert_eq!(number("SUMX2MY2({1;2;3},{2;3;4})"), -15.0);
        assert_eq!(number("SUMX2PY2({1;2;3},{2;3;4})"), 43.0);
        assert_eq!(number("SUMXMY2({1;2;3},{2;3;4})"), 3.0);
        assert_eq!(number("SERIESSUM(2,1,1,{1;1;1})"), 14.0);
        assert_eq!(number("QUOTIENT(7,2)"), 3.0);
        assert_eq!(number("MULTINOMIAL(2,3)"), 10.0);
        assert_eq!(answer("ROMAN(2024)"), Value::Text("MMXXIV".to_owned()));
        assert_eq!(number("ARABIC(\"MMXXIV\")"), 2024.0);
        assert_eq!(answer("BASE(255,16)"), Value::Text("FF".to_owned()));
        assert_eq!(number("DECIMAL(\"FF\",16)"), 255.0);
    }

    #[test]
    fn the_text_family_answers_its_ordinary_cases() {
        assert_eq!(
            answer("TEXTJOIN(\"-\",TRUE,1,2,3)"),
            Value::Text("1-2-3".to_owned())
        );
        assert_eq!(answer("UPPER(\"aBc\")"), Value::Text("ABC".to_owned()));
        assert_eq!(answer("LOWER(\"aBc\")"), Value::Text("abc".to_owned()));
        assert_eq!(
            answer("PROPER(\"hello world\")"),
            Value::Text("Hello World".to_owned())
        );
        assert_eq!(answer("TRIM(\"  a  b  \")"), Value::Text("a b".to_owned()));
        assert_eq!(answer("CLEAN(\"a\u{1}b\")"), Value::Text("ab".to_owned()));
        assert_eq!(answer("T(123)"), Value::Text(String::new()));
        assert_eq!(answer("T(\"x\")"), Value::Text("x".to_owned()));
        close("NUMBERVALUE(\"2.500,27\",\",\",\".\")", 2500.27);
        close("VALUE(\"$1,234.50\")", 1234.5);
        assert_eq!(
            answer("SUBSTITUTE(\"a-b-c\",\"-\",\"+\")"),
            Value::Text("a+b+c".to_owned())
        );
        assert_eq!(answer("REPT(\"ab\",2)"), Value::Text("abab".to_owned()));
        assert_eq!(answer("EXACT(\"a\",\"A\")"), Value::Bool(false));
        assert_eq!(answer("LEFT(\"hello\",2)"), Value::Text("he".to_owned()));
        assert_eq!(answer("RIGHT(\"hello\",2)"), Value::Text("lo".to_owned()));
        assert_eq!(answer("MID(\"hello\",2,3)"), Value::Text("ell".to_owned()));
        assert_eq!(number("FIND(\"l\",\"hello\")"), 3.0);
        assert_eq!(number("SEARCH(\"L\",\"hello\")"), 3.0);
        assert_eq!(
            answer("REPLACE(\"hello\",2,3,\"i\")"),
            Value::Text("hio".to_owned())
        );
        assert_eq!(number("LEN(\"hello\")"), 5.0);
        assert_eq!(answer("CONCAT(\"a\",\"b\")"), Value::Text("ab".to_owned()));
        assert_eq!(answer("UNICHAR(65)"), Value::Text("A".to_owned()));
        assert_eq!(number("UNICODE(\"A\")"), 65.0);
        assert_eq!(answer("CHAR(65)"), Value::Text("A".to_owned()));
        assert_eq!(number("CODE(\"A\")"), 65.0);
        assert_eq!(
            answer("TEXTBEFORE(\"a-b-c\",\"-\")"),
            Value::Text("a".to_owned())
        );
        assert_eq!(
            answer("TEXTAFTER(\"a-b-c\",\"-\")"),
            Value::Text("b-c".to_owned())
        );
        assert_eq!(
            answer("ARRAYTOTEXT({1,2;3,4})"),
            Value::Text("1, 2, 3, 4".to_owned())
        );
        assert_eq!(answer("VALUETOTEXT(\"x\")"), Value::Text("x".to_owned()));
        assert_eq!(
            answer("VALUETOTEXT(\"x\",1)"),
            Value::Text("\"x\"".to_owned())
        );
        match answer("TEXTSPLIT(\"a,b\",\",\")") {
            Value::Array(array) => {
                assert_eq!((array.rows, array.cols), (1, 2));
                assert_eq!(array.get(1, 1), &Value::Text("a".to_owned()));
                assert_eq!(array.get(1, 2), &Value::Text("b".to_owned()));
            }
            other => panic!("TEXTSPLIT answered {other:?}"),
        }
    }

    #[test]
    fn the_logical_and_information_family_answers_its_ordinary_cases() {
        assert_eq!(answer("XOR(TRUE,FALSE,FALSE)"), Value::Bool(true));
        assert_eq!(answer("XOR(TRUE,TRUE,FALSE)"), Value::Bool(false));
        assert_eq!(answer("IFNA(NA(),1)"), Value::Number(1.0));
        assert_eq!(answer("IFNA(2,1)"), Value::Number(2.0));
        assert_eq!(answer("ISNONTEXT(1)"), Value::Bool(true));
        assert_eq!(answer("ISNONTEXT(\"x\")"), Value::Bool(false));
        assert_eq!(number("TYPE(\"x\")"), 2.0);
        assert_eq!(number("TYPE({1,2})"), 64.0);
        assert_eq!(number("ERROR.TYPE(NA())"), 7.0);
        assert_eq!(number("N(TRUE)"), 1.0);
        assert_eq!(number("SHEET()"), 1.0);
        assert_eq!(number("SHEETS()"), 1.0);
        assert_eq!(number("INFO(\"numfile\")"), 1.0);
    }

    #[test]
    fn the_lookup_family_answers_its_ordinary_cases() {
        let book = workbook(
            &[
                ((1, 2), Value::Number(1.0)),
                ((2, 2), Value::Text("one".to_owned())),
                ((1, 3), Value::Number(2.0)),
                ((2, 3), Value::Text("two".to_owned())),
                ((1, 4), Value::Number(3.0)),
                ((2, 4), Value::Text("three".to_owned())),
            ],
            &[
                ((4, 1), "VLOOKUP(2,A2:B4,2,FALSE)"),
                ((4, 2), "VLOOKUP(2.5,A2:B4,2,TRUE)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        assert_eq!(
            computed.sheets[0]
                .cell(4, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Text("two".to_owned()))
        );
        assert_eq!(
            computed.sheets[0]
                .cell(4, 2)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Text("two".to_owned()))
        );
        assert_eq!(
            answer("XLOOKUP(2,{1;2;3},{\"a\";\"b\";\"c\"})"),
            Value::Text("b".to_owned())
        );
        assert_eq!(
            answer("MATCH(\"b*\",{\"apple\";\"banana\"},0)"),
            Value::Number(2.0)
        );
        assert_eq!(
            answer("VLOOKUP(\"b*\",{\"apple\",1;\"banana\",2},2,FALSE)"),
            Value::Number(2.0)
        );
        assert_eq!(number("INDEX({1,2;3,4},2,2)"), 4.0);
        assert_eq!(number("ROWS({1,2;3,4})"), 2.0);
        assert_eq!(number("COLUMNS({1,2;3,4})"), 2.0);
        assert_eq!(answer("CHOOSE(2,\"a\",\"b\")"), Value::Text("b".to_owned()));
        assert_eq!(
            answer("FORMULATEXT(B1)"),
            Value::Error(crate::formula::Error::Na)
        );
    }

    #[test]
    fn an_array_function_spills_into_the_cells_beside_it() {
        let book = workbook(&[], &[((1, 1), "SEQUENCE(2,2)")]);
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let cell = |column, row| computed.sheets[0].cell(column, row);
        assert!(matches!(
            cell(1, 1).and_then(|cell| cell.value.clone()),
            Some(Value::Array(_))
        ));
        assert_eq!(
            cell(2, 1).and_then(|cell| cell.value.clone()),
            Some(Value::Number(2.0))
        );
        assert_eq!(
            cell(1, 2).and_then(|cell| cell.value.clone()),
            Some(Value::Number(3.0))
        );
        assert_eq!(
            cell(2, 2).and_then(|cell| cell.value.clone()),
            Some(Value::Number(4.0))
        );
        assert!(cell(2, 1).is_some_and(|cell| cell.spill));
        assert_eq!(computed.sheets[0].spills[0].anchor, (1, 1));
    }

    #[test]
    fn the_dynamic_family_spills_its_arrays() {
        match answer("SEQUENCE(2,2)") {
            Value::Array(array) => {
                assert_eq!((array.rows, array.cols), (2, 2));
                assert_eq!(array.get(2, 2), &Value::Number(4.0));
            }
            other => panic!("SEQUENCE answered {other:?}"),
        }
        match answer("SORT({3;1;2})") {
            Value::Array(array) => {
                assert_eq!(array.get(1, 1), &Value::Number(1.0));
                assert_eq!(array.get(3, 1), &Value::Number(3.0));
            }
            other => panic!("SORT answered {other:?}"),
        }
        match answer("UNIQUE({1;1;2})") {
            Value::Array(array) => assert_eq!(array.rows, 2),
            other => panic!("UNIQUE answered {other:?}"),
        }
        // A line is found by the digest of its values: `-0` and `0` are one value and the text `1`
        // is another, so the digest neither merges two lines nor splits one.
        match answer("UNIQUE({0;-0;\"1\";1})") {
            Value::Array(array) => {
                assert_eq!(array.rows, 3);
                assert_eq!(array.get(1, 1), &Value::Number(0.0));
                assert_eq!(array.get(2, 1), &Value::Text("1".to_owned()));
                assert_eq!(array.get(3, 1), &Value::Number(1.0));
            }
            other => panic!("UNIQUE answered {other:?}"),
        }
        match answer("FILTER({1;2;3},{TRUE;FALSE;TRUE})") {
            Value::Array(array) => {
                assert_eq!(array.rows, 2);
                assert_eq!(array.get(1, 1), &Value::Number(1.0));
                assert_eq!(array.get(2, 1), &Value::Number(3.0));
            }
            other => panic!("FILTER answered {other:?}"),
        }
        match answer("HSTACK({1;2},{3;4})") {
            Value::Array(array) => assert_eq!((array.rows, array.cols), (2, 2)),
            other => panic!("HSTACK answered {other:?}"),
        }
        match answer("TOCOL({1,2;3,4})") {
            Value::Array(array) => assert_eq!((array.rows, array.cols), (4, 1)),
            other => panic!("TOCOL answered {other:?}"),
        }
        match answer("WRAPROWS({1;2;3},2)") {
            Value::Array(array) => assert_eq!((array.rows, array.cols), (2, 2)),
            other => panic!("WRAPROWS answered {other:?}"),
        }
        match answer("EXPAND({1},2,2,0)") {
            Value::Array(array) => {
                assert_eq!((array.rows, array.cols), (2, 2));
                assert_eq!(array.get(2, 2), &Value::Number(0.0));
            }
            other => panic!("EXPAND answered {other:?}"),
        }
    }

    #[test]
    fn an_argument_error_is_the_functions_own_answer() {
        let book = workbook(
            &[((2, 2), Value::Error(crate::formula::Error::Na))],
            &[
                ((1, 1), "ROUND(B2,2)"),
                ((2, 1), "MOD(B2,2)"),
                ((3, 1), "POWER(B2,2)"),
                ((4, 1), "DATE(2024,1,B2)"),
                ((5, 1), "IPMT(0.1,1,10,B2)"),
                ((6, 1), "ABS(B2)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        for column in 1..=6 {
            assert_eq!(
                computed.sheets[0]
                    .cell(column, 1)
                    .and_then(|cell| cell.value.clone()),
                Some(Value::Error(crate::formula::Error::Na)),
                "column {column} did not carry the argument's error"
            );
        }
    }

    #[test]
    fn the_date_family_answers_its_ordinary_cases() {
        // 2024-01-31 is serial 45322 in the 1900 system.
        assert_eq!(number("DATE(2024,1,31)"), 45322.0);
        assert_eq!(number("DATEVALUE(\"2024-01-31\")"), 45322.0);
        assert_eq!(number("DATEDIF(DATE(2024,1,1),DATE(2025,3,15),\"Y\")"), 1.0);
        assert_eq!(
            number("DATEDIF(DATE(2024,1,1),DATE(2025,3,15),\"M\")"),
            14.0
        );
        assert_eq!(number("EOMONTH(DATE(2024,1,15),0)"), 45322.0);
        assert_eq!(number("EDATE(DATE(2024,1,31),1)"), 45351.0);
        assert_eq!(number("WEEKDAY(DATE(2024,1,1))"), 2.0);
        assert_eq!(number("WEEKNUM(DATE(2024,1,1))"), 1.0);
        assert_eq!(number("ISOWEEKNUM(DATE(2024,1,1))"), 1.0);
        // The 1900 system's zero date is a day of nothing — `1900-01-00` — and the week it falls in
        // is the last of 1899 rather than a refusal.
        assert_eq!(number("ISOWEEKNUM(0)"), 52.0);
        assert_eq!(number("DAYS(DATE(2024,1,31),DATE(2024,1,1))"), 30.0);
        assert_eq!(number("DAYS360(DATE(2024,1,1),DATE(2024,12,31))"), 360.0);
        assert_eq!(number("NETWORKDAYS(DATE(2024,1,1),DATE(2024,1,7))"), 5.0);
        assert_eq!(number("WORKDAY(DATE(2024,1,5),1)"), 45299.0);
        close("YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),1)", 182.0 / 366.0);
    }

    #[test]
    fn the_financial_family_answers_its_ordinary_cases() {
        close("FV(0.05,10,-100)", 1_257.789_253_554);
        close("PV(0.05,10,-100)", 772.173_492_485);
        close("PMT(0.1,10,1000)", -162.745_394);
        close("NPER(0.1,-162.745394,1000)", 10.0);
        close("RATE(10,-162.745394,1000)", 0.1);
        close("NPV(0.1,100,100)", 173.553_719);
        close("IRR({-100;110})", 0.1);
        close("MIRR({-100;50;60},0.1,0.1)", 0.072_380_529);
        close("SLN(1000,100,5)", 180.0);
        close("SYD(1000,100,5,1)", 300.0);
        close("DDB(1000,100,5,1)", 400.0);
        close("EFFECT(0.1,12)", 0.104_713_067);
        close("NOMINAL(0.104713067,12)", 0.1);
        close("ISPMT(0.1,0,10,10000)", -1000.0);
        close("DOLLARDE(1.02,16)", 1.125);
        close("DOLLARFR(1.125,16)", 1.02);
        close("RRI(10,1000,2000)", 0.071_773_463);
        close("PDURATION(0.1,1000,2000)", 7.272_540_897);
        close(
            "TBILLPRICE(DATE(2024,1,1),DATE(2024,7,1),0.05)",
            97.472_222_2,
        );
    }

    #[test]
    fn the_engineering_family_answers_its_ordinary_cases() {
        assert_eq!(answer("DEC2HEX(255)"), Value::Text("FF".to_owned()));
        assert_eq!(number("HEX2DEC(\"FF\")"), 255.0);
        assert_eq!(answer("DEC2BIN(5)"), Value::Text("101".to_owned()));
        assert_eq!(number("BIN2DEC(\"101\")"), 5.0);
        assert_eq!(answer("DEC2OCT(8)"), Value::Text("10".to_owned()));
        assert_eq!(number("OCT2DEC(\"10\")"), 8.0);
        assert_eq!(number("BITAND(6,3)"), 2.0);
        assert_eq!(number("BITOR(6,3)"), 7.0);
        assert_eq!(number("BITXOR(6,3)"), 5.0);
        assert_eq!(number("BITLSHIFT(3,2)"), 12.0);
        assert_eq!(number("BITRSHIFT(12,2)"), 3.0);
        assert_eq!(number("DELTA(2,2)"), 1.0);
        assert_eq!(number("GESTEP(5,4)"), 1.0);
        close("ERF(1)", 0.842_700_793);
        close("ERFC(1)", 0.157_299_207);
        assert_eq!(answer("COMPLEX(3,4)"), Value::Text("3+4i".to_owned()));
        close("IMABS(\"3+4i\")", 5.0);
        assert_eq!(answer("IMREAL(\"3+4i\")"), Value::Number(3.0));
        assert_eq!(answer("IMAGINARY(\"3+4i\")"), Value::Number(4.0));
        assert_eq!(
            answer("IMCONJUGATE(\"3+4i\")"),
            Value::Text("3-4i".to_owned())
        );
        assert_eq!(
            answer("IMSUM(\"3+4i\",\"1-2i\")"),
            Value::Text("4+2i".to_owned())
        );
        assert_eq!(
            answer("IMSUB(\"3+4i\",\"1+2i\")"),
            Value::Text("2+2i".to_owned())
        );
        assert_eq!(
            answer("IMPRODUCT(\"1+i\",\"1-i\")"),
            Value::Text("2".to_owned())
        );
        assert_eq!(
            answer("IMDIV(\"1+i\",\"1-i\")"),
            Value::Text("i".to_owned())
        );
        assert_eq!(answer("IMSQRT(\"-4\")"), Value::Text("2i".to_owned()));
    }

    #[test]
    fn the_database_family_answers_its_ordinary_cases() {
        let book = workbook(
            &[
                ((1, 1), Value::Text("Tree".to_owned())),
                ((2, 1), Value::Text("Height".to_owned())),
                ((1, 2), Value::Text("Apple".to_owned())),
                ((2, 2), Value::Number(18.0)),
                ((1, 3), Value::Text("Pear".to_owned())),
                ((2, 3), Value::Number(12.0)),
                ((1, 4), Value::Text("Apple".to_owned())),
                ((2, 4), Value::Number(14.0)),
                ((1, 6), Value::Text("Tree".to_owned())),
                ((1, 7), Value::Text("Apple".to_owned())),
            ],
            &[
                ((4, 1), "DSUM(A1:B4,\"Height\",A6:A7)"),
                ((4, 2), "DCOUNT(A1:B4,\"Height\",A6:A7)"),
                ((4, 3), "DAVERAGE(A1:B4,\"Height\",A6:A7)"),
                ((4, 4), "DMAX(A1:B4,\"Height\",A6:A7)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let cell = |column: u32, row: u32| {
            computed.sheets[0]
                .cell(column, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(cell(4, 1), Some(Value::Number(32.0)));
        assert_eq!(cell(4, 2), Some(Value::Number(2.0)));
        assert_eq!(cell(4, 3), Some(Value::Number(16.0)));
        assert_eq!(cell(4, 4), Some(Value::Number(18.0)));
    }

    #[test]
    fn the_money_spellings_and_cell_information_answer_their_ordinary_cases() {
        assert_eq!(
            answer("DOLLAR(1234.567,2)"),
            Value::Text("$1,234.57".to_owned())
        );
        assert_eq!(
            answer("FIXED(1234.567,2)"),
            Value::Text("1,234.57".to_owned())
        );
        assert_eq!(
            answer("FIXED(1234.567,2,TRUE)"),
            Value::Text("1234.57".to_owned())
        );
        assert_eq!(
            answer("ADDRESS(2,3,4,FALSE)"),
            Value::Text("R[1]C[2]".to_owned())
        );
        let book = workbook(
            &[((2, 2), Value::Number(5.0))],
            &[
                ((1, 1), "CELL(\"address\",B2)"),
                ((1, 2), "CELL(\"row\",B2)"),
                ((1, 3), "CELL(\"type\",B2)"),
                ((1, 4), "CELL(\"contents\",B2)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        let cell = |row: u32| {
            computed.sheets[0]
                .cell(1, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(cell(1), Some(Value::Text("$B$2".to_owned())));
        assert_eq!(cell(2), Some(Value::Number(2.0)));
        assert_eq!(cell(3), Some(Value::Text("v".to_owned())));
        assert_eq!(cell(4), Some(Value::Number(5.0)));
    }

    #[test]
    fn the_sorting_and_frequency_functions_shape_their_answers() {
        match answer("SORTBY({1;2;3},{3;1;2})") {
            Value::Array(array) => {
                assert_eq!(array.rows, 3);
                assert_eq!(array.get(1, 1), &Value::Number(2.0));
                assert_eq!(array.get(2, 1), &Value::Number(3.0));
                assert_eq!(array.get(3, 1), &Value::Number(1.0));
            }
            other => panic!("SORTBY answered {other:?}"),
        }
        match answer("FREQUENCY({1;2;3;4},{2;3})") {
            Value::Array(array) => {
                assert_eq!(array.rows, 3);
                assert_eq!(array.get(1, 1), &Value::Number(2.0));
                assert_eq!(array.get(2, 1), &Value::Number(1.0));
                assert_eq!(array.get(3, 1), &Value::Number(1.0));
            }
            other => panic!("FREQUENCY answered {other:?}"),
        }
    }

    #[test]
    fn an_r1c1_reference_is_read_relative_to_the_formula_cell() {
        let book = workbook(
            &[((2, 2), Value::Number(42.0)), ((2, 1), Value::Number(7.0))],
            &[
                ((3, 3), "INDIRECT(\"R[-1]C[-1]\",FALSE)"),
                ((4, 3), "INDIRECT(\"R1C2\",FALSE)"),
                ((5, 3), "INDIRECT(\"R\",FALSE)"),
            ],
        );
        let computed = crate::formula::eval::evaluate(&book, &FormulaInput::default());
        assert_eq!(
            computed.sheets[0]
                .cell(3, 3)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(42.0))
        );
        assert_eq!(
            computed.sheets[0]
                .cell(4, 3)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(7.0))
        );
        assert_eq!(
            computed.sheets[0]
                .cell(5, 3)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Error(crate::formula::Error::Ref))
        );
    }
}
