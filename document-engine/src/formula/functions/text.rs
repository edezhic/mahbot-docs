//! Text: cutting it, joining it, changing its case, and reading a number out of it.
//!
//! Positions are characters, not bytes: `MID("héllo",2,1)` is `é`, and a surrogate pair counts as
//! one character, because that is how Excel counts and what a reader expects. `FIND` compares case
//! and takes its wildcards literally; `SEARCH` ignores case and reads `*`, `?` and `~` as patterns,
//! which is the one difference between them. `TEXT` asks
//! [`numfmt::display`](crate::numfmt::display) for the format's own rendering, so a
//! cell's text and a formula's `TEXT` cannot disagree about what a format means.

use super::{both, flat, four, given, number_or, string, three};
use crate::formula::Error;
use crate::formula::Value;
use crate::formula::criteria::{folded, origin_of};
use crate::formula::eval::Evaluator;
use crate::formula::eval::Operand;
use crate::formula::eval::parse_number;
use crate::numfmt;

/// `LEN(text)`
pub(super) fn len(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => Value::Number(f64::from(
            u32::try_from(text.chars().count()).unwrap_or(u32::MAX),
        )),
        Err(error) => error,
    }
}

/// `LEFT(text, [count])`
pub(super) fn left(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let count = match number_or(args, 1, 1.0, ev) {
        Ok(count) => count,
        Err(error) => return error,
    };
    if count < 0.0 {
        return Value::Error(Error::Value);
    }
    let count = usize::try_from(super::whole(count)).unwrap_or(0);
    Value::Text(text.chars().take(count).collect())
}

/// `RIGHT(text, [count])`
pub(super) fn right(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let count = match number_or(args, 1, 1.0, ev) {
        Ok(count) => count,
        Err(error) => return error,
    };
    if count < 0.0 {
        return Value::Error(Error::Value);
    }
    let count = usize::try_from(super::whole(count)).unwrap_or(0);
    let characters: Vec<char> = text.chars().collect();
    let start = characters.len().saturating_sub(count);
    Value::Text(characters[start..].iter().collect())
}

/// `MID(text, start, count)`
pub(super) fn mid(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (text, start, count) = match three(
        string(args, 0, ev),
        super::number(args, 1, ev),
        super::number(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if start < 1.0 || count < 0.0 {
        return Value::Error(Error::Value);
    }
    let start = usize::try_from(super::whole(start))
        .unwrap_or(1)
        .saturating_sub(1);
    let count = usize::try_from(super::whole(count)).unwrap_or(0);
    Value::Text(text.chars().skip(start).take(count).collect())
}

/// `UPPER(text)`
pub(super) fn upper(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => Value::Text(text.to_uppercase()),
        Err(error) => error,
    }
}

/// `LOWER(text)`
pub(super) fn lower(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => Value::Text(text.to_lowercase()),
        Err(error) => error,
    }
}

/// `TRIM(text)`, which also collapses runs of spaces inside the text.
pub(super) fn trim(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => Value::Text(text.split_whitespace().collect::<Vec<_>>().join(" ")),
        Err(error) => error,
    }
}

/// `CONCAT(...)` and `CONCATENATE(...)`
pub(super) fn concat(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut out = String::new();
    for argument in args {
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Value::Error(error);
        }
        for cell in flat(&value) {
            match crate::formula::eval::text_of(cell) {
                Ok(text) => out.push_str(&text),
                Err(error) => return Value::Error(error),
            }
            if crate::formula::eval::too_long(&out) {
                return Value::Error(Error::Value);
            }
        }
    }
    crate::formula::eval::bounded_text(out)
}

/// `CONCATENATE(text, …)`: each argument is one value, so a range argument contributes the cell it
/// intersects rather than every cell it holds. That is `CONCAT`'s rule and not this one: Excel's
/// `CONCATENATE` predates the ranges `CONCAT` reads.
pub(super) fn concatenate(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let mut out = String::new();
    for index in 0..args.len() {
        let value = super::value(args, index, ev);
        if let Some(error) = value.error() {
            return Value::Error(error);
        }
        match crate::formula::eval::text_of(&value) {
            Ok(text) => out.push_str(&text),
            Err(error) => return Value::Error(error),
        }
        if crate::formula::eval::too_long(&out) {
            return Value::Error(Error::Value);
        }
    }
    crate::formula::eval::bounded_text(out)
}

/// `TEXTJOIN(delimiter, ignore_empty, …)`
pub(super) fn textjoin(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let delimiter = match string(args, 0, ev) {
        Ok(delimiter) => delimiter,
        Err(error) => return error,
    };
    let ignore_empty = match super::logical(args, 1, ev) {
        Ok(value) => value,
        Err(error) => return error,
    };
    let mut out = String::new();
    let mut joined = false;
    for argument in args.iter().skip(2) {
        let value = argument.array(ev);
        if let Some(error) = value.error() {
            return Value::Error(error);
        }
        for cell in flat(&value) {
            let text = match crate::formula::eval::text_of(cell) {
                Ok(text) => text,
                Err(error) => return Value::Error(error),
            };
            if ignore_empty && text.is_empty() {
                continue;
            }
            if joined {
                out.push_str(&delimiter);
            }
            out.push_str(&text);
            joined = true;
            if crate::formula::eval::too_long(&out) {
                return Value::Error(Error::Value);
            }
        }
    }
    crate::formula::eval::bounded_text(out)
}

/// `SUBSTITUTE(text, old, new, [instance])`
pub(super) fn substitute(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (text, old, new) = match three(
        string(args, 0, ev),
        string(args, 1, ev),
        string(args, 2, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if old.is_empty() {
        return super::super::eval::bounded_text(text);
    }
    // No stated instance replaces every occurrence, which is the same walk with no instance to
    // stop at.
    let instance = if given(args, 3) {
        match super::number(args, 3, ev) {
            Ok(instance) => super::whole(instance),
            Err(error) => return error,
        }
    } else {
        0
    };
    if given(args, 3) && instance < 1 {
        return Value::Error(Error::Value);
    }
    let mut seen = 0i64;
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(position) = rest.find(&old) {
        seen += 1;
        out.push_str(&rest[..position]);
        if instance == 0 || seen == instance {
            out.push_str(&new);
        } else {
            out.push_str(&old);
        }
        if crate::formula::eval::too_long(&out) {
            return Value::Error(Error::Value);
        }
        rest = &rest[position + old.len()..];
    }
    out.push_str(rest);
    super::super::eval::bounded_text(out)
}

/// `REPLACE(text, start, count, new)`
pub(super) fn replace(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (text, start, count, new) = match four(
        string(args, 0, ev),
        super::number(args, 1, ev),
        super::number(args, 2, ev),
        string(args, 3, ev),
    ) {
        Ok(values) => values,
        Err(error) => return error,
    };
    if start < 1.0 || count < 0.0 {
        return Value::Error(Error::Value);
    }
    let start = usize::try_from(super::whole(start))
        .unwrap_or(1)
        .saturating_sub(1);
    let count = usize::try_from(super::whole(count)).unwrap_or(0);
    let characters: Vec<char> = text.chars().collect();
    let mut out: String = characters.iter().take(start).collect();
    out.push_str(&new);
    out.extend(characters.iter().skip(start.saturating_add(count)));
    super::super::eval::bounded_text(out)
}

/// `REPT(text, count)`
pub(super) fn rept(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (text, count) = match both(string(args, 0, ev), super::number(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let count = super::whole(count);
    if count < 0 {
        return Value::Error(Error::Value);
    }
    // A repeat longer than a cell may hold is refused rather than allocated.
    let length = u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
    let total = length.saturating_mul(u64::try_from(count).unwrap_or(u64::MAX));
    if total
        > u64::try_from(
            crate::vocabulary::vocabulary()
                .engine
                .formula_text_output_max,
        )
        .unwrap_or(u64::MAX)
    {
        return Value::Error(Error::Value);
    }
    super::super::eval::bounded_text(text.repeat(usize::try_from(count).unwrap_or(0)))
}

/// `EXACT(left, right)`, which compares case.
pub(super) fn exact(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let (left, right) = match both(string(args, 0, ev), string(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    Value::Bool(left == right)
}

/// `FIND(find, within, [start])`
pub(super) fn find(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    position(args, ev, false)
}

/// `SEARCH(find, within, [start])`
pub(super) fn search(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    position(args, ev, true)
}

/// `FIND` and `SEARCH`, which differ in case and in whether a pattern is one.
fn position(args: &[Operand], ev: &mut Evaluator<'_>, pattern: bool) -> Value {
    let (find, within) = match both(string(args, 0, ev), string(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let start = match number_or(args, 2, 1.0, ev) {
        Ok(start) => start,
        Err(error) => return error,
    };
    if start < 1.0 {
        return Value::Error(Error::Value);
    }
    let start = usize::try_from(super::whole(start))
        .unwrap_or(1)
        .saturating_sub(1);
    let characters: Vec<char> = within.chars().collect();
    if start > characters.len() {
        return Value::Error(Error::Value);
    }
    let found = if pattern {
        // The search costs the text it reads times the pattern it looks for, which is what it is
        // charged: a crafted pair is uncomputed rather than run for hours.
        let steps = u64::try_from(characters.len().saturating_sub(start).saturating_add(1))
            .unwrap_or(u64::MAX)
            .saturating_mul(
                u64::try_from(find.chars().count())
                    .unwrap_or(u64::MAX)
                    .saturating_add(1),
            );
        if !ev.spend(steps) {
            return Value::Error(Error::Value);
        }
        crate::formula::criteria::search(&find, &characters[start..])
    } else {
        let haystack: String = characters[start..].iter().collect();
        haystack
            .find(&find)
            .map(|byte| haystack[..byte].chars().count())
    };
    match found {
        Some(offset) => Value::Number(f64::from(
            u32::try_from(start.saturating_add(offset).saturating_add(1)).unwrap_or(u32::MAX),
        )),
        None => Value::Error(Error::Value),
    }
}

/// `CHAR(code)`
pub(super) fn char_(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let code = match super::number(args, 0, ev) {
        Ok(code) => code,
        Err(error) => return error,
    };
    let code = super::whole(code);
    let byte = u32::try_from(code).ok();
    match byte.and_then(char::from_u32) {
        Some(character) if byte.is_some_and(|code| (1..=u32::from(u8::MAX)).contains(&code)) => {
            Value::Text(character.to_string())
        }
        _ => Value::Error(Error::Value),
    }
}

/// `CODE(text)`
pub(super) fn code(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => match text.chars().next() {
            Some(character) => Value::Number(f64::from(u32::from(character))),
            None => Value::Error(Error::Value),
        },
        Err(error) => error,
    }
}

/// `UNICHAR(code)`
pub(super) fn unichar(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let code = match super::number(args, 0, ev) {
        Ok(code) => code,
        Err(error) => return error,
    };
    let code = super::whole(code);
    match u32::try_from(code).ok().and_then(char::from_u32) {
        Some(character) => Value::Text(character.to_string()),
        None => Value::Error(Error::Value),
    }
}

/// `UNICODE(text)`
pub(super) fn unicode(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => match text.chars().next() {
            Some(character) => Value::Number(f64::from(u32::from(character))),
            None => Value::Error(Error::Value),
        },
        Err(error) => error,
    }
}

/// `VALUE(text)`
pub(super) fn value(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = super::value(args, 0, ev);
    if let Value::Number(number) = value {
        return Value::Number(number);
    }
    if let Some(error) = value.error() {
        return Value::Error(error);
    }
    let Ok(text) = crate::formula::eval::text_of(&value) else {
        return Value::Error(Error::Value);
    };
    if let Some(number) = parse_number(&text) {
        return Value::Number(number);
    }
    if let Some(number) = parse_money(&text) {
        return Value::Number(number);
    }
    if let Some(serial) = super::dates::parse_date_text(&text, ev.date1904()) {
        return Value::Number(serial);
    }
    if let Some(fraction) = super::dates::parse_time_text(&text) {
        return Value::Number(fraction);
    }
    Value::Error(Error::Value)
}

/// `TEXT(value, format)`
pub(super) fn text(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let format = match string(args, 1, ev) {
        Ok(format) => format,
        Err(error) => return error,
    };
    if numfmt::is_general(0, Some(&format)) {
        return Value::Text(crate::number::general(number));
    }
    match numfmt::display(number, 0, Some(&format), ev.date1904()) {
        Some(text) => Value::Text(text),
        None => Value::Text(crate::number::general(number)),
    }
}

/// `PROPER(text)`
pub(super) fn proper(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => {
            let mut out = String::with_capacity(text.len());
            let mut starting = true;
            for character in text.chars() {
                if character.is_alphabetic() {
                    if starting {
                        out.extend(character.to_uppercase());
                    } else {
                        out.extend(character.to_lowercase());
                    }
                    starting = false;
                } else {
                    out.push(character);
                    starting = true;
                }
            }
            Value::Text(out)
        }
        Err(error) => error,
    }
}

/// `CLEAN(text)`, which drops the control characters a cell cannot show.
pub(super) fn clean(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match string(args, 0, ev) {
        Ok(text) => Value::Text(text.chars().filter(|character| *character >= ' ').collect()),
        Err(error) => error,
    }
}

/// `T(value)`, which keeps text and answers empty text for anything else.
pub(super) fn t(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    match super::value(args, 0, ev) {
        Value::Text(text) => Value::Text(text),
        Value::Error(error) => Value::Error(error),
        _ => Value::Text(String::new()),
    }
}

/// `NUMBERVALUE(text, [decimal_separator], [group_separator])`
pub(super) fn numbervalue(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let separator = |args: &[Operand], index: usize, ev: &mut Evaluator<'_>, default: &str| {
        if given(args, index) {
            match string(args, index, ev) {
                Ok(text) if text.chars().count() == 1 => Ok(text),
                Ok(_) => Err(Value::Error(Error::Value)),
                Err(error) => Err(error),
            }
        } else {
            Ok(default.to_owned())
        }
    };
    let decimal = match separator(args, 1, ev, ".") {
        Ok(text) => text,
        Err(error) => return error,
    };
    let group = match separator(args, 2, ev, ",") {
        Ok(text) => text,
        Err(error) => return error,
    };
    if decimal == group {
        return Value::Error(Error::Value);
    }
    let mut cleaned = String::new();
    let mut percents = 0i32;
    let mut seen_decimal = false;
    for character in text.chars() {
        if character.is_whitespace() {
            continue;
        }
        if character == '%' {
            percents = percents.saturating_add(1);
            continue;
        }
        let text = character.to_string();
        if text == decimal {
            if seen_decimal {
                continue;
            }
            cleaned.push('.');
            seen_decimal = true;
        } else if text != group {
            cleaned.push(character);
        }
    }
    if cleaned.is_empty() {
        return Value::Number(0.0);
    }
    match cleaned.parse::<f64>() {
        Ok(value) if value.is_finite() => {
            Value::Number(value / 10f64.powi(percents.saturating_mul(2)))
        }
        _ => Value::Error(Error::Value),
    }
}

/// `DOLLAR(number, [decimals])`
pub(super) fn dollar(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let decimals = match number_or(args, 1, 2.0, ev) {
        Ok(decimals) => super::whole(decimals),
        Err(error) => return error,
    };
    match money(number, decimals, true, true) {
        Some(text) => Value::Text(text),
        None => Value::Error(Error::Value),
    }
}

/// `FIXED(number, [decimals], [no_commas])`
pub(super) fn fixed(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let number = match super::number(args, 0, ev) {
        Ok(number) => number,
        Err(error) => return error,
    };
    let decimals = match number_or(args, 1, 2.0, ev) {
        Ok(decimals) => super::whole(decimals),
        Err(error) => return error,
    };
    let commas = if given(args, 2) {
        match super::logical(args, 2, ev) {
            Ok(no_commas) => !no_commas,
            Err(error) => return error,
        }
    } else {
        true
    };
    match money(number, decimals, commas, false) {
        Some(text) => Value::Text(text),
        None => Value::Error(Error::Value),
    }
}

/// A number as a money amount, with or without the currency mark and the group separators.
fn money(number: f64, decimals: i64, commas: bool, currency: bool) -> Option<String> {
    let decimals = decimals.clamp(0, 15);
    let places = usize::try_from(decimals).unwrap_or(0);
    let fraction = if places == 0 {
        String::new()
    } else {
        format!(".{}", "0".repeat(places))
    };
    let integer = if commas { "#,##0" } else { "0" };
    let body = format!("{integer}{fraction}");
    let code = if currency {
        format!("\"$\"{body};(\"$\"{body})")
    } else {
        body
    };
    numfmt::display(number, 0, Some(&code), false)
}

/// `TEXTBEFORE(text, delimiter, [instance], [match_mode], [match_end], [if_not_found])`
pub(super) fn textbefore(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    before_after(args, ev, true)
}

/// `TEXTAFTER(text, delimiter, [instance], [match_mode], [match_end], [if_not_found])`
pub(super) fn textafter(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    before_after(args, ev, false)
}

/// `TEXTBEFORE` and `TEXTAFTER`.
fn before_after(args: &[Operand], ev: &mut Evaluator<'_>, before: bool) -> Value {
    let (text, delimiter) = match both(string(args, 0, ev), string(args, 1, ev)) {
        Ok(values) => values,
        Err(error) => return error,
    };
    let instance = match number_or(args, 2, 1.0, ev) {
        Ok(instance) if instance != 0.0 => super::whole(instance),
        Ok(_) => return Value::Error(Error::Value),
        Err(error) => return error,
    };
    let ignore_case = match number_or(args, 3, 0.0, ev) {
        Ok(mode) => super::whole(mode) == 1,
        Err(error) => return error,
    };
    let match_end = match number_or(args, 4, 0.0, ev) {
        Ok(end) => super::whole(end) != 0,
        Err(error) => return error,
    };
    if delimiter.is_empty() {
        return super::value_or(args, 5, Value::Error(Error::Na), ev);
    }
    let characters: Vec<char> = text.chars().collect();
    let Some(positions) = occurrences(&characters, &delimiter, ignore_case, ev) else {
        return Value::Error(Error::Value);
    };
    let found = if instance > 0 {
        positions
            .get(usize::try_from(instance).unwrap_or(1).saturating_sub(1))
            .copied()
    } else {
        positions
            .len()
            .checked_sub(usize::try_from(-instance).unwrap_or(1))
            .and_then(|index| positions.get(index).copied())
    };
    match found {
        Some((start, end)) => {
            if before {
                Value::Text(characters[..start].iter().collect())
            } else {
                Value::Text(characters[end..].iter().collect())
            }
        }
        None if match_end => {
            if before {
                Value::Text(text)
            } else {
                Value::Text(String::new())
            }
        }
        None => super::value_or(args, 5, Value::Error(Error::Na), ev),
    }
}

/// The ranges of characters at which `delimiter` occurs in `text`: the two ends are what
/// `TEXTBEFORE` and `TEXTAFTER` cut at. `None` when the walk is past the work bound, which is what
/// a text and a delimiter of a million characters each would otherwise make of it.
fn occurrences(
    text: &[char],
    delimiter: &str,
    ignore_case: bool,
    ev: &mut Evaluator<'_>,
) -> Option<Vec<(usize, usize)>> {
    let needle: Vec<char> = if ignore_case {
        folded(delimiter.chars()).0
    } else {
        delimiter.chars().collect()
    };
    // The text as it is searched, and for each character of it the character of `text` it came
    // from: lowercasing can change the number of characters, so a match found in the folded text
    // is carried back to the characters the original holds.
    let (folded_text, origin) = if ignore_case {
        folded(text.iter().copied())
    } else {
        (Vec::new(), Vec::new())
    };
    let searched: &[char] = if ignore_case { &folded_text } else { text };
    if needle.is_empty() || needle.len() > searched.len() {
        return Some(Vec::new());
    }
    // One comparison per position and delimiter character, charged before the walk starts as
    // `SEARCH` charges its own.
    let steps = u64::try_from(searched.len())
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::try_from(needle.len()).unwrap_or(u64::MAX));
    if !ev.spend(steps) {
        return None;
    }
    let mut positions = Vec::new();
    for start in 0..=searched.len().saturating_sub(needle.len()) {
        if searched[start..start + needle.len()] == needle[..] {
            let end = start.saturating_add(needle.len());
            positions.push(if ignore_case {
                // A start is carried back through the character it begins in, and an end through
                // the character it ends in: folding can make one character two, so the two ends of
                // a match need not be in the same character.
                (
                    origin_of(&origin, start, text.len()),
                    origin_of(&origin, end.saturating_sub(1), text.len()).saturating_add(1),
                )
            } else {
                (start, end)
            });
        }
    }
    Some(positions)
}

/// `TEXTSPLIT(text, col_delimiter, [row_delimiter], [ignore_empty], [match_mode], [pad_with])`
pub(super) fn textsplit(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let text = match string(args, 0, ev) {
        Ok(text) => text,
        Err(error) => return error,
    };
    let column = if given(args, 1) {
        match string(args, 1, ev) {
            Ok(delimiter) => Some(delimiter),
            Err(error) => return error,
        }
    } else {
        None
    };
    let row = if given(args, 2) {
        match string(args, 2, ev) {
            Ok(delimiter) => Some(delimiter),
            Err(error) => return error,
        }
    } else {
        None
    };
    let ignore_empty = if given(args, 3) {
        match super::logical(args, 3, ev) {
            Ok(ignore) => ignore,
            Err(error) => return error,
        }
    } else {
        false
    };
    let ignore_case = match number_or(args, 4, 0.0, ev) {
        Ok(mode) => super::whole(mode) == 1,
        Err(error) => return error,
    };
    let pad = super::value_or(args, 5, Value::Error(Error::Na), ev);
    let rows: Vec<String> = match &row {
        Some(delimiter) if !delimiter.is_empty() => {
            let Some(parts) = split(&text, delimiter, ignore_empty, ignore_case, ev) else {
                return Value::Error(Error::Value);
            };
            parts
        }
        _ => vec![text],
    };
    let mut columns: Vec<Vec<String>> = Vec::with_capacity(rows.len());
    for line in &rows {
        let parts = match &column {
            Some(delimiter) if !delimiter.is_empty() => {
                let Some(parts) = split(line, delimiter, ignore_empty, ignore_case, ev) else {
                    return Value::Error(Error::Value);
                };
                parts
            }
            _ => vec![line.clone()],
        };
        columns.push(parts);
    }
    let width = columns.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 || columns.is_empty() {
        return Value::Error(Error::Calc);
    }
    let lines = u32::try_from(columns.len()).unwrap_or(1);
    let width = u32::try_from(width).unwrap_or(1);
    // The split's grid is the lines it found by the widest of them, and a pad fills the holes: the
    // builder holds the shape to the array bound and charges every cell it makes and every text.
    super::build(ev, (lines, width), |_, row, column| {
        let line = &columns[usize::try_from(row - 1).unwrap_or(0)];
        line.get(usize::try_from(column - 1).unwrap_or(0))
            .map_or(pad.clone(), |part| Value::Text(part.clone()))
    })
}

/// `text` split on `delimiter`, dropping empty parts when `ignore_empty`, and matching without case
/// when `ignore_case`: a delimiter is found in the folded text and cut where the original holds it,
/// as `TEXTBEFORE` and `TEXTAFTER` cut. `None` when the walk is past the work bound.
fn split(
    text: &str,
    delimiter: &str,
    ignore_empty: bool,
    ignore_case: bool,
    ev: &mut Evaluator<'_>,
) -> Option<Vec<String>> {
    let mut parts: Vec<String> = if ignore_case {
        let characters: Vec<char> = text.chars().collect();
        let positions = occurrences(&characters, delimiter, true, ev)?;
        let mut parts = Vec::with_capacity(positions.len().saturating_add(1));
        let mut at = 0usize;
        for (start, end) in positions {
            // A match the fold carried back inside the one before it is the same delimiter, and a
            // cut narrower than the one it follows is the delimiter's own first character.
            let (start, end) = (start.max(at), end.max(start.max(at)));
            parts.push(characters[at..start].iter().collect());
            at = end;
        }
        parts.push(characters[at..].iter().collect());
        parts
    } else {
        text.split(delimiter).map(str::to_owned).collect()
    };
    if ignore_empty {
        parts.retain(|part| !part.is_empty());
    }
    Some(parts)
}

/// `ARRAYTOTEXT(array, [format])`
pub(super) fn arraytotext(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let array = super::as_array(&super::cells(args, 0, ev));
    let strict = match number_or(args, 1, 0.0, ev) {
        Ok(format) => super::whole(format) != 0,
        Err(error) => return error,
    };
    let mut out = String::new();
    if strict {
        out.push('{');
        for row in 1..=array.rows {
            if row > 1 {
                out.push(';');
            }
            for column in 1..=array.cols {
                if column > 1 {
                    out.push(',');
                }
                out.push_str(&strict_text(array.get(row, column)));
                if crate::formula::eval::too_long(&out) {
                    return Value::Error(Error::Value);
                }
            }
        }
        out.push('}');
    } else {
        for (index, cell) in array.cells.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            out.push_str(&concise_text(cell));
            if crate::formula::eval::too_long(&out) {
                return Value::Error(Error::Value);
            }
        }
    }
    crate::formula::eval::bounded_text(out)
}

/// `VALUETOTEXT(value, [format])`
pub(super) fn valuetotext(args: &[Operand], ev: &mut Evaluator<'_>) -> Value {
    let value = super::value(args, 0, ev);
    let strict = match number_or(args, 1, 0.0, ev) {
        Ok(format) => super::whole(format) != 0,
        Err(error) => return error,
    };
    crate::formula::eval::bounded_text(if strict {
        strict_text(&value)
    } else {
        concise_text(&value)
    })
}

/// A value as the concise text `ARRAYTOTEXT` and `VALUETOTEXT` write.
fn concise_text(value: &Value) -> String {
    match value {
        Value::Empty => String::new(),
        Value::Number(number) => crate::number::general(*number),
        Value::Text(text) => text.clone(),
        Value::Bool(value) => if *value { "TRUE" } else { "FALSE" }.to_owned(),
        Value::Error(error) => error.literal().to_owned(),
        Value::Array(array) => array
            .cells
            .iter()
            .map(concise_text)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// A value as the strict text `ARRAYTOTEXT` and `VALUETOTEXT` write: text quoted, a logical value
/// as its word.
fn strict_text(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("\"{}\"", text.replace('"', "\"\"")),
        other => concise_text(other),
    }
}

/// The number a text states when it is a money amount: the currency mark and group separators
/// dropped, and a parenthesised amount read as negative.
fn parse_money(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let (negative, trimmed) = match (trimmed.strip_prefix('('), trimmed.strip_suffix(')')) {
        (Some(rest), _) | (_, Some(rest)) => (true, rest),
        _ => (false, trimmed),
    };
    let mut cleaned = String::new();
    for character in trimmed.chars() {
        match character {
            '$' | '€' | '£' | '¥' | ',' | ' ' | '\u{a0}' => {}
            character => cleaned.push(character),
        }
    }
    if cleaned.is_empty() {
        return None;
    }
    let value = cleaned
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())?;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::text;
    use crate::FormulaInput;
    use crate::formula::Value;
    use crate::formula::book::Book;
    use crate::formula::dates;
    use crate::formula::eval::{Evaluator, Operand, Outcome};

    /// `TEXT(number, format)`.
    fn formatted(number: f64, format: &str) -> Value {
        let book = Book::default();
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let args = [
            Operand::ready(Outcome::Value(Value::Number(number)), true),
            Operand::ready(Outcome::Value(Value::Text(format.to_owned())), true),
        ];
        text(&args, &mut ev)
    }

    /// A date is spelled as the format code states it and a fraction is laid out as Excel lays one
    /// out, so `TEXT` answers what the cell beside it would show.
    #[test]
    fn text_spells_a_date_and_a_fraction_the_way_the_format_does() {
        let date = dates::serial_of_date(2024.0, 1.0, 5.0, false).expect("a date");
        assert_eq!(formatted(date, "dddd"), Value::Text("Friday".to_owned()));
        assert_eq!(formatted(1.5, "# ?/?"), Value::Text("1 1/2".to_owned()));
    }

    /// `TEXTSPLIT`'s fifth argument decides whether a delimiter matches without case, and the
    /// default is the case-sensitive match.
    #[test]
    fn a_split_matches_its_delimiter_without_case_when_the_mode_says_so() {
        let split = |mode: Option<f64>| {
            let book = Book::default();
            let input = FormulaInput::default();
            let mut ev = Evaluator::new(&book, &input, 0);
            let mut args = vec![
                Operand::ready(Outcome::Value(Value::Text("aXbXc".to_owned())), true),
                Operand::ready(Outcome::Value(Value::Text("x".to_owned())), true),
                Operand::ready(Outcome::Value(Value::Empty), false),
                Operand::ready(Outcome::Value(Value::Empty), false),
            ];
            args.push(match mode {
                Some(mode) => Operand::ready(Outcome::Value(Value::Number(mode)), true),
                None => Operand::ready(Outcome::Value(Value::Empty), false),
            });
            super::textsplit(&args, &mut ev)
        };
        let Value::Array(parts) = split(Some(1.0)) else {
            panic!("a split answers an array");
        };
        assert_eq!(parts.rows, 1);
        assert_eq!(parts.cols, 3);
        assert_eq!(parts.get(1, 1), &Value::Text("a".to_owned()));
        assert_eq!(parts.get(1, 3), &Value::Text("c".to_owned()));
        // Without the mode, the delimiter is the case the text states.
        let Value::Array(parts) = split(None) else {
            panic!("a split answers an array");
        };
        assert_eq!((parts.rows, parts.cols), (1, 1));
    }
}
