//! The one grammar of an A1 cell address: optional `$` markers, letters and digits.
//!
//! A caller names the acceptance it reads by ([`Accept`]) — a cell, a whole column or row, whether
//! a marker is allowed, and whether the grid bounds hold — and the grammar is stated once here.

use crate::support::{GRID_COLUMNS, GRID_ROWS};

/// How a `$` marker is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Markers {
    /// Read and reported on the part.
    Reported,
    /// Refused anywhere in the address.
    Refused,
    /// A leading `$` refuses; `$` and letters after the column are skipped, a row marker ignored.
    Tolerated,
}

/// How a grid bound is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grid {
    /// Outside the grid is refused.
    Refuse,
    /// Outside the grid is clamped to it.
    Clamp,
    /// The grid is not applied.
    Ignore,
}

/// What one caller accepts from the address grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Accept {
    /// Marker handling.
    markers: Markers,
    /// Whether a lowercase column is accepted.
    lowercase: bool,
    /// Whether a leading `+` before the row digits is accepted.
    plus: bool,
    /// Grid bound handling.
    grid: Grid,
}

impl Accept {
    /// The formula reader: `$` reported, in-grid only.
    pub(crate) const FORMULA: Self = Self {
        markers: Markers::Reported,
        lowercase: true,
        plus: false,
        grid: Grid::Refuse,
    };
    /// The spreadsheet reader: no `$`, a leading `+`, any `u32`.
    pub(crate) const READING: Self = Self {
        markers: Markers::Refused,
        lowercase: true,
        plus: true,
        grid: Grid::Ignore,
    };
    /// The spreadsheet renderer: tolerated markers, clamped to the grid.
    pub(crate) const RENDER: Self = Self {
        markers: Markers::Tolerated,
        lowercase: true,
        plus: true,
        grid: Grid::Clamp,
    };
    /// The spreadsheet editor: no `$`, shape only — the editor checks its sheet grid itself.
    pub(crate) const EDIT: Self = Self {
        markers: Markers::Refused,
        lowercase: true,
        plus: false,
        grid: Grid::Ignore,
    };
    /// A shift token: `$` reported, any `u32`.
    pub(crate) const SHIFT: Self = Self {
        markers: Markers::Reported,
        lowercase: true,
        plus: false,
        grid: Grid::Ignore,
    };
    /// Template fill: uppercase letters and digits only.
    pub(crate) const FILL: Self = Self {
        markers: Markers::Refused,
        lowercase: false,
        plus: false,
        grid: Grid::Ignore,
    };
}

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
    /// The acceptance the address was parsed under, which its grid bounds read.
    accept: Accept,
}

impl Address<'_> {
    /// The zero-based column this address names, under its acceptance's grid.
    pub(crate) fn column(&self) -> Option<u32> {
        let index = column_index(self.column.as_ref()?.text)?;
        match self.accept.grid {
            Grid::Refuse => (index < GRID_COLUMNS).then_some(index),
            Grid::Clamp => Some(index.min(GRID_COLUMNS - 1)),
            Grid::Ignore => Some(index),
        }
    }

    /// The one-based row this address names, under its acceptance's grid.
    pub(crate) fn row(&self) -> Option<u32> {
        let row = row_number(self.row.as_ref()?.text)?;
        match self.accept.grid {
            Grid::Refuse => (1..=GRID_ROWS).contains(&row).then_some(row),
            Grid::Clamp => Some(row.clamp(1, GRID_ROWS)),
            Grid::Ignore => Some(row),
        }
    }

    /// The zero-based column and one-based row this address names.
    pub(crate) fn cell(&self) -> Option<(u32, u32)> {
        Some((self.column()?, self.row()?))
    }

    /// Whether every part it names lies inside the grid its acceptance refuses.
    fn accepted(&self) -> bool {
        match self.accept.grid {
            Grid::Refuse => {
                (self.column.is_none() || self.column().is_some())
                    && (self.row.is_none() || self.row().is_some())
            }
            Grid::Clamp | Grid::Ignore => true,
        }
    }
}

/// An address naming both a column and a row.
pub(crate) fn parse_cell(text: &str, accept: Accept) -> Option<Address<'_>> {
    let address = parse(text, accept)?;
    (address.column.is_some() && address.row.is_some()).then_some(address)
}

/// An address naming a cell, a whole column or a whole row.
pub(crate) fn parse(text: &str, accept: Accept) -> Option<Address<'_>> {
    if accept.markers == Markers::Refused && text.contains('$') {
        return None;
    }
    if accept.markers == Markers::Tolerated {
        return parse_tolerated(text, accept);
    }
    let mut rest = text;
    let column = take_column(&mut rest, accept);
    let row = take_row(&mut rest, accept);
    if rest.is_empty() && (column.is_some() || row.is_some()) {
        let address = Address {
            column,
            row,
            accept,
        };
        address.accepted().then_some(address)
    } else {
        None
    }
}

/// The tolerated shape: no leading `$`, letters and `$` after the column skipped.
fn parse_tolerated(text: &str, accept: Accept) -> Option<Address<'_>> {
    if text.starts_with('$') {
        return None;
    }
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let column = if letters == 0 {
        None
    } else {
        Some(Part {
            text: &text[..letters],
            absolute: false,
        })
    };
    let mut rest = text[letters..]
        .trim_start_matches(|character: char| character.is_ascii_alphabetic() || character == '$');
    let row = take_row(&mut rest, accept);
    if rest.is_empty() && (column.is_some() || row.is_some()) {
        let address = Address {
            column,
            row,
            accept,
        };
        address.accepted().then_some(address)
    } else {
        None
    }
}

/// The column part at the start of `rest`, if one is written there; a `$` before it marks it
/// absolute.
fn take_column<'a>(rest: &mut &'a str, accept: Accept) -> Option<Part<'a>> {
    let (absolute, body) = rest
        .strip_prefix('$')
        .map_or((false, *rest), |body| (true, body));
    let letters = body.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters == 0 {
        return None;
    }
    let (text, tail) = body.split_at(letters);
    if !accept.lowercase && text.bytes().any(|byte| byte.is_ascii_lowercase()) {
        return None;
    }
    *rest = tail;
    Some(Part { text, absolute })
}

/// The row part at the start of `rest`, if one is written there; a `$` before it marks it absolute.
fn take_row<'a>(rest: &mut &'a str, accept: Accept) -> Option<Part<'a>> {
    let (absolute, body) = rest
        .strip_prefix('$')
        .map_or((false, *rest), |body| (true, body));
    let body = if accept.plus {
        body.strip_prefix('+').unwrap_or(body)
    } else {
        body
    };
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
fn column_index(letters: &str) -> Option<u32> {
    let number = fold_column(letters, |index, digit| {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let digit = u32::try_from(digit).unwrap_or(u32::MAX);
        Some(usize::try_from(index.saturating_mul(26).saturating_add(digit)).unwrap_or(usize::MAX))
    })?;
    Some(u32::try_from(number.saturating_sub(1)).unwrap_or(u32::MAX))
}

/// The zero-based column a reference's leading letters name, or `None` if it starts with no letter.
pub(crate) fn leading_column(reference: &str) -> Option<u32> {
    let letters = reference
        .bytes()
        .take_while(u8::is_ascii_alphabetic)
        .count();
    if letters == 0 {
        return None;
    }
    column_index(&reference[..letters])
}

/// The zero-based column a run of letters names, or `None` when it is empty, not letters, or
/// past `usize`.
pub(crate) fn column_value(letters: &str) -> Option<usize> {
    let number = fold_column(letters, |index, digit| {
        index.checked_mul(26)?.checked_add(digit)
    })?;
    Some(number - 1)
}

/// The 1-based row a run of digits names, checked against `u32`.
fn row_number(digits: &str) -> Option<u32> {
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
        let address = parse_cell("$A$1", Accept::FORMULA).expect("a pinned cell");
        assert_eq!(address.column.as_ref().map(|part| part.text), Some("A"));
        assert!(address.column.as_ref().is_some_and(|part| part.absolute));
        assert_eq!(address.row.as_ref().map(|part| part.text), Some("1"));
        assert!(address.row.as_ref().is_some_and(|part| part.absolute));
        assert!(
            parse_cell("A", Accept::FORMULA).is_none(),
            "a column is not a cell"
        );
        assert!(
            parse_cell("$A1B", Accept::FORMULA).is_none(),
            "trailing text is not an address"
        );
        assert!(
            parse("A:A", Accept::FORMULA).is_none(),
            "a range is not one address"
        );
    }

    #[test]
    fn the_grammar_accepts_lowercase_and_refuses_a_missing_part() {
        let address = parse_cell("b12", Accept::FORMULA).expect("lowercase letters are letters");
        assert_eq!(address.column.as_ref().map(|part| part.text), Some("b"));
        assert_eq!(column_index("b"), Some(1));
        assert!(parse("$", Accept::FORMULA).is_none());
        assert!(parse("1$", Accept::FORMULA).is_none());
        assert!(parse("A$1$", Accept::FORMULA).is_none());
        assert_eq!(column_letters(27), "AB");
        assert_eq!(column_value("AB"), Some(27));
        assert!(column_value("A1").is_none());
    }

    #[test]
    fn each_caller_keeps_its_own_acceptance() {
        let pinned = parse_cell("$A$1", Accept::FORMULA).expect("a pinned cell");
        assert!(pinned.column.as_ref().is_some_and(|part| part.absolute));
        assert!(
            parse_cell("XFE1", Accept::FORMULA).is_none(),
            "past the grid"
        );
        assert!(
            parse_cell("A1048577", Accept::FORMULA).is_none(),
            "past the grid"
        );
        assert!(
            parse("XFE", Accept::FORMULA).is_none(),
            "a column past the grid"
        );
        let edge = parse_cell("XFD1048576", Accept::FORMULA).expect("the last cell");
        assert_eq!(edge.cell(), Some((GRID_COLUMNS - 1, GRID_ROWS)));

        assert!(parse_cell("$A1", Accept::READING).is_none());
        let plus = parse_cell("A+1", Accept::READING).expect("a leading plus");
        assert_eq!(plus.cell(), Some((0, 1)));
        let zero = parse_cell("A0", Accept::READING).expect("a zero row");
        assert_eq!(zero.cell(), Some((0, 0)));
        let wide = parse_cell("ZZZZ1", Accept::READING).expect("past the grid");
        assert_eq!(wide.cell(), Some((475_253, 1)));
        assert!(
            parse_cell("A4294967296", Accept::READING)
                .and_then(|address| address.cell())
                .is_none()
        );

        let marked = parse_cell("B$$12", Accept::RENDER).expect("tolerated markers");
        assert_eq!(marked.cell(), Some((1, 12)));
        assert!(parse_cell("$B12", Accept::RENDER).is_none());
        let clamped = parse_cell("ZZZZZZ1", Accept::RENDER).expect("past the grid");
        assert_eq!(clamped.cell(), Some((GRID_COLUMNS - 1, 1)));
        let low = parse_cell("B0", Accept::RENDER).expect("before the grid");
        assert_eq!(low.cell(), Some((1, 1)));

        assert!(parse_cell("$A1", Accept::EDIT).is_none());
        assert!(parse_cell("A+1", Accept::EDIT).is_none());
        let edit = parse_cell("a1", Accept::EDIT).expect("lowercase");
        assert_eq!(edit.cell(), Some((0, 1)));
        assert!(
            parse_cell("XFE1", Accept::EDIT).is_some(),
            "the editor checks its sheet grid itself"
        );

        let shifted = parse_cell("$A$1", Accept::SHIFT).expect("a pinned cell");
        assert!(shifted.column.as_ref().is_some_and(|part| part.absolute));
        assert!(shifted.row.as_ref().is_some_and(|part| part.absolute));
        assert!(parse_cell("A+1", Accept::SHIFT).is_none());
        let column = parse("ZZZZ", Accept::SHIFT).expect("a column");
        assert!(column.column().is_some());

        assert!(parse_cell("A1", Accept::FILL).is_some());
        assert!(parse_cell("a1", Accept::FILL).is_none());
        assert!(parse_cell("A+1", Accept::FILL).is_none());
        assert!(parse_cell("$A1", Accept::FILL).is_none());
    }

    #[test]
    fn leading_letters_name_a_column() {
        assert_eq!(leading_column("B12"), Some(1));
        assert_eq!(leading_column("$A1"), None);
        assert_eq!(leading_column("1A"), None);
        assert_eq!(leading_column("A1B2"), Some(0));
    }
}
