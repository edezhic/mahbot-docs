//! The one grammar of an A1 cell address: optional `$` markers, letters and digits.
//!
//! A caller decides which parts it accepts — a cell, a whole column or row, whether a marker is
//! allowed, and whether the grid bounds hold — from the parts this module answers. The grammar
//! itself is stated once here.

use crate::support::{GRID_COLUMNS, GRID_ROWS};

/// One part of an address: its text as written and whether a `$` pins it.
pub(crate) struct Part<'a> {
    /// The letters or digits, without the marker.
    pub(crate) text: &'a str,
    /// Whether a `$` stands before the text.
    pub(crate) absolute: bool,
}

/// One end of an address: a column, a row, or both.
pub(crate) struct Address<'a> {
    /// The column part, when the address names one.
    pub(crate) column: Option<Part<'a>>,
    /// The row part, when the address names one.
    pub(crate) row: Option<Part<'a>>,
}

impl Address<'_> {
    /// Whether either part is pinned.
    pub(crate) fn absolute(&self) -> bool {
        self.column.as_ref().is_some_and(|part| part.absolute)
            || self.row.as_ref().is_some_and(|part| part.absolute)
    }

    /// The 1-based column the letters name, checked against the sheet grid.
    pub(crate) fn column_in_grid(&self) -> Option<u32> {
        let column = column_number(self.column.as_ref()?.text)?;
        (column <= GRID_COLUMNS).then_some(column)
    }

    /// The 1-based row the digits name, checked against the sheet grid.
    pub(crate) fn row_in_grid(&self) -> Option<u32> {
        let row = row_number(self.row.as_ref()?.text)?;
        (1..=GRID_ROWS).contains(&row).then_some(row)
    }
}

/// An address naming both a column and a row.
pub(crate) fn parse_cell(text: &str) -> Option<Address<'_>> {
    let address = parse(text)?;
    (address.column.is_some() && address.row.is_some()).then_some(address)
}

/// An address naming a cell, a whole column or a whole row.
pub(crate) fn parse(text: &str) -> Option<Address<'_>> {
    let mut rest = text;
    let column = take_column(&mut rest);
    let row = take_row(&mut rest);
    if rest.is_empty() && (column.is_some() || row.is_some()) {
        Some(Address { column, row })
    } else {
        None
    }
}

/// The column part at the start of `rest`, if one is written there.
fn take_column<'a>(rest: &mut &'a str) -> Option<Part<'a>> {
    let (absolute, body) = rest
        .strip_prefix('$')
        .map_or((false, *rest), |body| (true, body));
    let letters = body.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters == 0 {
        return None;
    }
    let (text, tail) = body.split_at(letters);
    *rest = tail;
    Some(Part { text, absolute })
}

/// The row part at the start of `rest`, if one is written there.
fn take_row<'a>(rest: &mut &'a str) -> Option<Part<'a>> {
    let (absolute, body) = rest
        .strip_prefix('$')
        .map_or((false, *rest), |body| (true, body));
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let (text, tail) = body.split_at(digits);
    *rest = tail;
    Some(Part { text, absolute })
}

/// Fold a run of letters into its one-based column number, with `step` deciding overflow.
fn fold_column(
    letters: &str,
    mut step: impl FnMut(usize, usize) -> Option<usize>,
) -> Option<usize> {
    if letters.is_empty() || !letters.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    let mut number = 0usize;
    for byte in letters.bytes() {
        let digit = usize::from(byte.to_ascii_uppercase() - b'A') + 1;
        number = step(number, digit)?;
    }
    Some(number)
}

/// The zero-based column a run of letters names (`A` -> `0`), saturating past `u32`: a reader
/// that does not bound the grid still answers a column for any run of letters.
pub(crate) fn column_index(letters: &str) -> Option<u32> {
    let number = fold_column(letters, |index, digit| {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let digit = u32::try_from(digit).unwrap_or(u32::MAX);
        Some(usize::try_from(index.saturating_mul(26).saturating_add(digit)).unwrap_or(usize::MAX))
    })?;
    Some(u32::try_from(number.saturating_sub(1)).unwrap_or(u32::MAX))
}

/// The zero-based column a run of letters names, or `None` when it is empty, not letters, or
/// past `usize`.
pub(crate) fn column_value(letters: &str) -> Option<usize> {
    let number = fold_column(letters, |index, digit| {
        index.checked_mul(26)?.checked_add(digit)
    })?;
    Some(number - 1)
}

/// The 1-based column a run of letters names, checked against `u32`.
pub(crate) fn column_number(letters: &str) -> Option<u32> {
    let index = column_value(letters)?;
    u32::try_from(index).ok()?.checked_add(1)
}

/// The 1-based row a run of digits names, checked against `u32`.
pub(crate) fn row_number(digits: &str) -> Option<u32> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The letters of a zero-based column (`0` is `A`).
pub(crate) fn column_letters(mut index: usize) -> String {
    let mut letters: Vec<char> = Vec::new();
    loop {
        let digit = b'A' + u8::try_from(index % 26).unwrap_or(0);
        letters.push(char::from(digit));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.reverse();
    letters.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_states_its_markers_and_its_parts() {
        let address = parse_cell("$A$1").expect("a pinned cell");
        assert_eq!(address.column.as_ref().map(|part| part.text), Some("A"));
        assert!(address.column.as_ref().is_some_and(|part| part.absolute));
        assert_eq!(address.row.as_ref().map(|part| part.text), Some("1"));
        assert!(address.row.as_ref().is_some_and(|part| part.absolute));
        assert!(address.absolute());
        assert!(parse_cell("A").is_none(), "a column is not a cell");
        assert!(
            parse_cell("$A1B").is_none(),
            "trailing text is not an address"
        );
        assert!(parse("A:A").is_none(), "a range is not one address");
    }

    #[test]
    fn the_grammar_accepts_lowercase_and_refuses_a_missing_part() {
        let address = parse_cell("b12").expect("lowercase letters are letters");
        assert_eq!(address.column.as_ref().map(|part| part.text), Some("b"));
        assert_eq!(column_index("b"), Some(1));
        assert!(parse("$").is_none());
        assert!(parse("1$").is_none());
        assert!(parse("A$1$").is_none());
        assert_eq!(column_letters(27), "AB");
        assert_eq!(column_value("AB"), Some(27));
        assert!(column_value("A1").is_none());
    }
}
