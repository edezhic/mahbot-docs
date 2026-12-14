//! Reading and spelling a cell address, and moving one for a shared formula.
//!
//! The A1 spelling is the only address the engine reads or writes: `$A$1` pins both parts, `A1`
//! pins neither, `A:A` is a whole column and `1:1` a whole row. [`parse_cell_ref`] is the one
//! reader of that spelling and [`format_area`] the one writer, so a reference a formula states, a
//! shared formula's follower and the range a spill mark prints are all spelled the same way.
//!
//! [`shift_formula`] moves a shared formula's references by an offset. It works on the lexer's
//! tokens and copies every byte the formula did not state as a reference, so a string that looks
//! like an address (`"A1"`), a defined name and a `$`-pinned part are left exactly as written.

use super::ast::{Area, CellRef};
use super::lexer::{self, Token};

/// The letters of a 1-based column: `1` is `A`.
#[must_use]
pub(crate) fn column_letters(column: u32) -> String {
    crate::support::column_letters(usize::try_from(column.saturating_sub(1)).unwrap_or(0))
}

/// The 1-based column a run of letters names: `A` is 1.
#[must_use]
pub(crate) fn column_index(letters: &str) -> Option<u32> {
    if letters.is_empty() || !letters.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    crate::support::column_index(letters).map(|index| index.saturating_add(1))
}

/// The cell a spelling names, or `None` when it is not an address.
///
/// A spelling with letters and no digits is not a cell — it may be a column of a whole-column
/// reference or a defined name — and one with digits and no letters is not one either. A
/// spelling outside Excel's grid (a column past `XFD`, a row past `support::GRID_ROWS`) is not an
/// address either: a name that merely looks like one (`ZZZ1`, `RATE1`) is a name, as Excel reads it.
#[must_use]
pub(crate) fn parse_cell_ref(text: &str) -> Option<CellRef> {
    let (column, column_absolute, rest) = take_column(text)?;
    let (row, row_absolute) = take_row(rest)?;
    Some(CellRef {
        column: Some(column),
        row: Some(row),
        column_absolute,
        row_absolute,
    })
}

/// The 1-based column a whole-column end names, and whether it is pinned.
#[must_use]
pub(crate) fn parse_column(text: &str) -> Option<(u32, bool)> {
    let (column, absolute, rest) = take_column(text)?;
    rest.is_empty().then_some((column, absolute))
}

/// The 1-based row a whole-row end names, and whether it is pinned.
#[must_use]
pub(crate) fn parse_row(text: &str) -> Option<(u32, bool)> {
    let (row, absolute) = take_row(text)?;
    Some((row, absolute))
}

/// The column at the start of `text`, and what is left of it.
fn take_column(text: &str) -> Option<(u32, bool, &str)> {
    let (absolute, rest) = match text.strip_prefix('$') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters == 0 {
        return None;
    }
    let column = column_index(&rest[..letters])?;
    if column > crate::support::GRID_COLUMNS {
        return None;
    }
    Some((column, absolute, &rest[letters..]))
}

/// The row at the start of `text`.
fn take_row(text: &str) -> Option<(u32, bool)> {
    let (absolute, rest) = match text.strip_prefix('$') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits != rest.len() {
        return None;
    }
    let row = rest
        .parse::<u32>()
        .ok()
        .filter(|row| (1..=crate::support::GRID_ROWS).contains(row))?;
    Some((row, absolute))
}

/// The area a spelling names: `A1`, `A1:B2`, `A:A`, `1:1`, either end pinned or not.
#[must_use]
pub(crate) fn parse_area(text: &str) -> Option<Area> {
    match text.split_once(':') {
        None => {
            let cell = parse_cell_ref(text)?;
            Some(Area::single(cell))
        }
        Some((first, last)) => Some(Area {
            first: parse_end(first)?,
            last: parse_end(last)?,
        }),
    }
}

/// One end of an area: a cell, a whole column or a whole row.
#[must_use]
pub(crate) fn parse_end(text: &str) -> Option<CellRef> {
    if let Some(cell) = parse_cell_ref(text) {
        return Some(cell);
    }
    if let Some((column, absolute)) = parse_column(text) {
        return Some(CellRef {
            column: Some(column),
            row: None,
            column_absolute: absolute,
            row_absolute: false,
        });
    }
    let (row, absolute) = parse_row(text)?;
    Some(CellRef {
        column: None,
        row: Some(row),
        column_absolute: false,
        row_absolute: absolute,
    })
}

/// The spelling of one end of an area.
#[must_use]
pub(crate) fn format_cell_ref(cell: &CellRef) -> String {
    let mut text = String::new();
    if let Some(column) = cell.column {
        if cell.column_absolute {
            text.push('$');
        }
        text.push_str(&column_letters(column));
    }
    if let Some(row) = cell.row {
        if cell.row_absolute {
            text.push('$');
        }
        text.push_str(&row.to_string());
    }
    text
}

/// The spelling of an area, which is what a spill mark names: `A1:C3`, `A:A`, `1:1`.
#[must_use]
pub(crate) fn format_area(area: &Area) -> String {
    if area.is_single() {
        return format_cell_ref(&area.first);
    }
    format!(
        "{}:{}",
        format_cell_ref(&area.first),
        format_cell_ref(&area.last)
    )
}

/// The formula text with every relative reference moved by `rows` and `cols`, which is how a shared
/// formula's follower is read as the expression it stands for.
///
/// The rewrite is token-level: a string, a function's name, a defined name and an absolute reference
/// are left as they are, and the lexer's spans keep every other byte where the file wrote it. A
/// relative reference shifted above row 1 or left of column A is held at the edge, as
/// [`CellRef::shift`] states. A whole-column end (`A:A`) is a reference too and moves with the
/// columns; a whole-row end (`1:1`) moves with the rows. A name that merely looks like an address
/// (`Table1`, `RATE1`) is not one and stays.
#[must_use]
pub(crate) fn shift_formula(text: &str, rows: i64, cols: i64) -> String {
    if rows == 0 && cols == 0 {
        return text.to_owned();
    }
    let Some(tokens) = lexer::lex(text) else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (index, token) in tokens.iter().enumerate() {
        let Some(shifted) = shifted_reference(&tokens, index, rows, cols) else {
            continue;
        };
        out.push_str(&text[cursor..token.start]);
        out.push_str(&shifted);
        cursor = token.end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// The spelling a token stands for after the move, or `None` when it is not a reference the move
/// changes.
fn shifted_reference(
    tokens: &[lexer::Spanned],
    index: usize,
    rows: i64,
    cols: i64,
) -> Option<String> {
    let Token::Ident(word) = &tokens[index].token else {
        return shifted_row(tokens, index, rows);
    };
    // A name followed by `(` is a function, not a cell.
    if tokens
        .get(index + 1)
        .is_some_and(|next| next.token == Token::LParen)
    {
        return None;
    }
    if let Some(cell) = parse_cell_ref(word) {
        return Some(format_cell_ref(&cell.shift(rows, cols)));
    }
    // A whole-column end is a column and no row: the lexer reads it as a bare word beside the
    // `:` that makes it one end of an area.
    if !beside_colon(tokens, index) {
        return None;
    }
    let (column, absolute) = parse_column(word)?;
    let cell = CellRef {
        column: Some(column),
        row: None,
        column_absolute: absolute,
        row_absolute: false,
    };
    Some(format_cell_ref(&cell.shift(0, cols)))
}

/// The spelling a bare number stands for after the move, when it is one end of a whole-row
/// reference: the lexer reads `1:1` as two numbers beside the `:` that makes them one area. A
/// number that is not a row of the grid, or that stands beside no `:`, is a number and stays.
fn shifted_row(tokens: &[lexer::Spanned], index: usize, rows: i64) -> Option<String> {
    let Token::Number(value) = &tokens[index].token else {
        return None;
    };
    if !beside_colon(tokens, index) {
        return None;
    }
    let cell = CellRef {
        column: None,
        row: Some(whole_row(*value)?),
        column_absolute: false,
        row_absolute: false,
    };
    Some(format_cell_ref(&cell.shift(rows, 0)))
}

/// A whole number as a 1-based row of the grid, when it is one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is held inside the row range just above"
)]
fn whole_row(value: f64) -> Option<u32> {
    if value < 1.0
        || value > f64::from(crate::support::GRID_ROWS)
        || value.fract().abs() > f64::EPSILON
    {
        return None;
    }
    Some(value as u32)
}

/// Whether the token at `index` stands beside the `:` that makes it one end of an area.
fn beside_colon(tokens: &[lexer::Spanned], index: usize) -> bool {
    let colon = |offset: usize| {
        tokens
            .get(offset)
            .is_some_and(|token| token.token == Token::Colon)
    };
    index.checked_sub(1).is_some_and(colon) || colon(index + 1)
}

#[cfg(test)]
mod tests {
    use super::{parse_cell_ref, shift_formula};

    #[test]
    fn an_address_outside_the_grid_is_a_name() {
        assert!(parse_cell_ref("XFD1048576").is_some());
        assert!(parse_cell_ref("A1").is_some());
        // A column past XFD and a row past Excel's last are names, not cells.
        assert!(parse_cell_ref("ZZZ1").is_none());
        assert!(parse_cell_ref("RATE1").is_none());
        assert!(parse_cell_ref("A1048577").is_none());
    }

    #[test]
    fn a_shared_formula_moves_its_relative_references() {
        assert_eq!(shift_formula("A1+B1", 0, 1), "B1+C1");
        assert_eq!(shift_formula("$A1+A$1+$A$1", 1, 1), "$A2+B$1+$A$1");
        assert_eq!(shift_formula("A1:A3", 1, 0), "A2:A4");
        // A string, a function's name and a defined name are not references.
        assert_eq!(shift_formula("\"A1\"+SUM(A1)", 1, 0), "\"A1\"+SUM(A2)");
        assert_eq!(
            shift_formula("Table1[Amount]+RATE1", 1, 1),
            "Table1[Amount]+RATE1"
        );
    }

    #[test]
    fn a_whole_column_end_moves_with_the_columns() {
        assert_eq!(shift_formula("A:A", 0, 1), "B:B");
        assert_eq!(shift_formula("SUM(A:A)", 0, 1), "SUM(B:B)");
        assert_eq!(shift_formula("$A:B", 0, 1), "$A:C");
        // A vertical move leaves a whole column where it is.
        assert_eq!(shift_formula("A:A", 1, 0), "A:A");
    }

    #[test]
    fn a_whole_row_end_moves_with_the_rows() {
        assert_eq!(shift_formula("SUM(1:1)", 1, 0), "SUM(2:2)");
        // A `$`-pinned row is absolute, so the move leaves it and its `$` as written.
        assert_eq!(shift_formula("SUM($1:$1)", 1, 0), "SUM($1:$1)");
        // A number beside no `:` is a number: only the reference of `A1+1` moves.
        assert_eq!(shift_formula("A1+1", 1, 0), "A2+1");
        assert_eq!(shift_formula("SUM(1,2)", 1, 0), "SUM(1,2)");
        // A number beside a `:` that names no row of the grid is not a whole-row end.
        assert_eq!(shift_formula("SUM(0:0)", 1, 0), "SUM(0:0)");
    }
}
