//! The formula grammar: a recursive-descent parser from the lexer's tokens to one [`Expr`].
//!
//! Excel's precedence, loosest first: the reference operators `,` (union) and a space
//! (intersection), then comparison (`=`, `<>`, `<`, `<=`, `>`, `>=`), then `&`, then `+`/`-`, then
//! `*`/`/`, then `^`, then unary `+`/`-`, then the postfix `%`. `^` associates to the left as
//! Excel's does, so `2^3^2` is `64`. `:` is the tightest reference operator and folds two written
//! ends into one area; a comma inside a call separates arguments rather than unioning, which is
//! why a union an argument states is written in brackets.
//!
//! The parse never panics and never guesses: text past the engine's length bound, an expression
//! nested past its nesting bound and a call stating more arguments than its bound each answer a
//! [`ParseError`] carrying the vocabulary's reason, and a token the grammar cannot place is
//! [`Uncomputed::Syntax`]. Nesting is counted as the parse descends — a bracket, a call's argument,
//! an array constant, an implicit-intersection `@`, a sign and each postfix operator is one level —
//! so a crafted formula is refused before the recursion can exhaust the stack. A call applied to a
//! call's result, as `=LAMBDA(x,x+1)(4)` writes one, is the unimplemented function's reason when the
//! inner call names a function this engine does not implement, and syntax otherwise: Excel's
//! lambda-calling syntax is a function the engine has not got, not text it cannot read.

use super::Uncomputed;
use super::ast::{
    Area, BinaryOp, CellRef, Expr, Reference, SheetScope, StructuredItem, StructuredSpec, UnaryOp,
};
use super::lexer::{self, Spanned, Token};
use super::refs;
use crate::vocabulary::vocabulary;

/// Why a formula could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParseError {
    /// The vocabulary's reason for it.
    pub(crate) uncomputed: Uncomputed,
}

impl ParseError {
    /// The syntax reason, which is what every unreadable formula answers.
    fn syntax() -> Self {
        Self {
            uncomputed: Uncomputed::Syntax,
        }
    }
}

/// Parse `text` into one expression.
///
/// A leading `=` is the formula's own marker and is dropped; everything after it is the
/// expression.
pub(crate) fn parse(text: &str) -> Result<Expr, ParseError> {
    if text.chars().count() > vocabulary().engine.formula_text_chars_max {
        return Err(ParseError {
            uncomputed: Uncomputed::Text,
        });
    }
    let mut parser = Parser {
        tokens: lexer::lex(text).ok_or_else(ParseError::syntax)?,
        index: 0,
        depth: 0,
    };
    // The marker the text may begin with is not an operator here.
    if parser.peek() == &Token::Eq {
        parser.index += 1;
    }
    let expression = parser.expression()?;
    // A call applied to a call's result is Excel's lambda-calling syntax, which this engine has no
    // function for: the inner name is named when it is a function the engine does not implement,
    // and the text is syntax when it is anything else.
    if parser.peek() == &Token::LParen {
        return Err(match &expression {
            Expr::Call { name, .. } if !super::manifest::is_implemented(name) => ParseError {
                uncomputed: Uncomputed::Function(super::base_name(name).to_ascii_uppercase()),
            },
            _ => ParseError::syntax(),
        });
    }
    if parser.peek() != &Token::Eof {
        return Err(ParseError::syntax());
    }
    Ok(expression)
}

/// One parse in progress.
struct Parser {
    tokens: Vec<Spanned>,
    index: usize,
    depth: usize,
}

impl Parser {
    /// The token the parse stands on.
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.index)
            .map_or(&Token::Eof, |token| &token.token)
    }

    /// Whether whitespace stood before the token the parse stands on.
    fn spaced(&self) -> bool {
        self.tokens
            .get(self.index)
            .is_some_and(|token| token.spaced)
    }

    /// Take the token the parse stands on.
    fn bump(&mut self) -> Token {
        let token = self.peek().clone();
        if self.index < self.tokens.len() {
            self.index += 1;
        }
        token
    }

    /// Whether the parse stands on `token`, taking it when it does.
    fn eat(&mut self, token: &Token) -> bool {
        if self.peek() == token {
            self.index += 1;
            return true;
        }
        false
    }

    /// Descend one level, refusing past the engine's nesting bound.
    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > vocabulary().engine.formula_nesting_max {
            return Err(ParseError {
                uncomputed: Uncomputed::Depth,
            });
        }
        Ok(())
    }

    /// Ascend one level.
    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// One expression, at the loosest level the grammar states.
    fn expression(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.comparison()?;
        while self.peek() == &Token::Comma {
            self.bump();
            let right = self.comparison()?;
            left = Expr::Binary(BinaryOp::Union, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// A comparison, which binds tighter than a union.
    fn comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.concatenation()?;
        loop {
            let operator = match self.peek() {
                Token::Eq => BinaryOp::Eq,
                Token::Ne => BinaryOp::Ne,
                Token::Lt => BinaryOp::Lt,
                Token::Le => BinaryOp::Le,
                Token::Gt => BinaryOp::Gt,
                Token::Ge => BinaryOp::Ge,
                _ => return Ok(left),
            };
            self.bump();
            let right = self.concatenation()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
    }

    /// `&`
    fn concatenation(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.additive()?;
        while self.peek() == &Token::Ampersand {
            self.bump();
            let right = self.additive()?;
            left = Expr::Binary(BinaryOp::Concat, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// `+` and `-`
    fn additive(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.multiplicative()?;
        loop {
            let operator = match self.peek() {
                Token::Plus => BinaryOp::Add,
                Token::Minus => BinaryOp::Sub,
                _ => return Ok(left),
            };
            self.bump();
            let right = self.multiplicative()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
    }

    /// `*` and `/`
    fn multiplicative(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.power()?;
        loop {
            let operator = match self.peek() {
                Token::Star => BinaryOp::Mul,
                Token::Slash => BinaryOp::Div,
                _ => return Ok(left),
            };
            self.bump();
            let right = self.power()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
    }

    /// `^`, which Excel associates to the left.
    fn power(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.unary()?;
        while self.peek() == &Token::Caret {
            self.bump();
            let right = self.unary()?;
            left = Expr::Binary(BinaryOp::Pow, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// A unary sign, which binds tighter than `^` as Excel's does: `-2^2` is `4`.
    fn unary(&mut self) -> Result<Expr, ParseError> {
        let operator = match self.peek() {
            Token::Plus => UnaryOp::Plus,
            Token::Minus => UnaryOp::Minus,
            _ => return self.postfix(),
        };
        self.bump();
        self.sign(operator)
    }

    /// The operand of a sign already read. A chain of signs is a chain of nesting levels, so each
    /// one is counted and a formula of a few thousand of them is refused rather than descended.
    fn sign(&mut self, operator: UnaryOp) -> Result<Expr, ParseError> {
        self.enter()?;
        let operand = self.unary();
        self.leave();
        Ok(Expr::Unary(operator, Box::new(operand?)))
    }

    /// The postfix operators, which bind tighter than any prefix operator: the spill `#` and the
    /// percent sign. Each one is a nesting level, so a chain of them is counted as it grows.
    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expression = self.primary()?;
        let mut levels = 0usize;
        let result = loop {
            let wrap: fn(Box<Expr>) -> Expr = match self.peek() {
                Token::Hash => Expr::Spill,
                Token::Percent => Expr::Percent,
                _ => break Ok(expression),
            };
            if let Err(error) = self.enter() {
                break Err(error);
            }
            levels += 1;
            self.bump();
            expression = wrap(Box::new(expression));
        };
        for _ in 0..levels {
            self.leave();
        }
        result
    }

    /// The tightest level: a range, and the intersection a space between two of them states.
    fn primary(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.range()?;
        // A space between two references is Excel's intersection operator, which binds looser than
        // `:` and tighter than every arithmetic operator.
        while matches!(
            self.peek(),
            Token::Ident(_) | Token::Sheet(_) | Token::SheetSpan(_, _)
        ) && self.spaced()
        {
            let right = self.range()?;
            left = Expr::Binary(BinaryOp::Intersect, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// An atom and the `:` operator that joins it to another end.
    fn range(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.primary_atom()?;
        while self.peek() == &Token::Colon {
            self.bump();
            let right = self.primary_atom()?;
            left = fold_range(left, right);
        }
        Ok(left)
    }

    /// One atom: a literal, a name, a reference, a call, an array constant, or a bracket.
    fn primary_atom(&mut self) -> Result<Expr, ParseError> {
        let token = self.bump();
        match token {
            Token::Number(value) => Ok(Expr::Number(value)),
            Token::Text(text) => Ok(Expr::Text(text)),
            Token::Bool(value) => Ok(Expr::Bool(value)),
            Token::Error(error) => Ok(Expr::Error(error)),
            Token::Ident(word) => self.ident(word),
            Token::Sheet(name) => self.qualified(SheetScope::One(name)),
            Token::SheetSpan(first, last) => self.qualified(SheetScope::Span(first, last)),
            Token::Structured(table, spec) => Ok(Expr::Structured {
                table,
                spec: parse_structured(&spec),
            }),
            Token::ExternalBook => {
                self.external();
                Ok(Expr::External)
            }
            Token::LParen => {
                self.enter()?;
                let inner = self.expression()?;
                self.leave();
                if !self.eat(&Token::RParen) {
                    return Err(ParseError::syntax());
                }
                Ok(inner)
            }
            Token::LBrace => self.array_constant(),
            Token::At => {
                self.enter()?;
                let inner = self.primary();
                self.leave();
                Ok(Expr::Implicit(Box::new(inner?)))
            }
            Token::Plus => self.sign(UnaryOp::Plus),
            Token::Minus => self.sign(UnaryOp::Minus),
            _ => Err(ParseError::syntax()),
        }
    }

    /// The sheet and the area that follow a workbook's name, which this stage reads and does not
    /// keep: every reference into another workbook is uncomputed.
    fn external(&mut self) {
        if matches!(self.peek(), Token::Sheet(_) | Token::SheetSpan(_, _)) {
            self.bump();
        }
        if matches!(self.peek(), Token::Ident(_) | Token::Number(_)) {
            self.bump();
        }
        if self.peek() == &Token::Colon {
            self.bump();
            if matches!(self.peek(), Token::Ident(_) | Token::Number(_)) {
                self.bump();
            }
        }
    }

    /// A bare word: a call when a bracket follows, otherwise a reference or a name.
    fn ident(&mut self, word: String) -> Result<Expr, ParseError> {
        if self.peek() == &Token::LParen {
            return self.call(word);
        }
        if let Some(cell) = refs::parse_cell_ref(&word) {
            return Ok(Expr::Ref(Reference {
                sheet: SheetScope::Current,
                area: Area::single(cell),
            }));
        }
        // `A:A` reaches the range operator with an end that is a column and no row.
        if let Some((column, absolute)) = refs::parse_column(&word)
            && self.peek() == &Token::Colon
        {
            let end = CellRef {
                column: Some(column),
                row: None,
                column_absolute: absolute,
                row_absolute: false,
            };
            return Ok(Expr::Ref(Reference {
                sheet: SheetScope::Current,
                area: Area {
                    first: end,
                    last: end,
                },
            }));
        }
        Ok(Expr::Name(word))
    }

    /// A reference that names its sheet first.
    fn qualified(&mut self, sheet: SheetScope) -> Result<Expr, ParseError> {
        let mut area = match self.bump() {
            Token::Ident(word) => {
                if let Some(cell) = refs::parse_cell_ref(&word) {
                    Area::single(cell)
                } else if self.peek() == &Token::Colon {
                    let Some(first) = refs::parse_end(&word) else {
                        return Err(ParseError::syntax());
                    };
                    Area { first, last: first }
                } else {
                    // A bare column-like word after `Sheet!` is not a whole-column reference; only
                    // `A:A` is, so the formula is uncomputable rather than misread as a column.
                    return Err(ParseError::syntax());
                }
            }
            // A whole-row reference's first end is a number.
            Token::Number(value) => match whole_row(value) {
                Some(row) => {
                    let end = row_end(row);
                    Area {
                        first: end,
                        last: end,
                    }
                }
                None => return Err(ParseError::syntax()),
            },
            _ => return Err(ParseError::syntax()),
        };
        if self.peek() == &Token::Colon {
            self.bump();
            area.last = self.end()?;
        }
        Ok(Expr::Ref(Reference { sheet, area }))
    }

    /// One end of a range.
    fn end(&mut self) -> Result<CellRef, ParseError> {
        match self.bump() {
            Token::Ident(word) => refs::parse_end(&word).ok_or_else(ParseError::syntax),
            Token::Number(value) => whole_row(value).map(row_end).ok_or_else(ParseError::syntax),
            _ => Err(ParseError::syntax()),
        }
    }

    /// A function call.
    fn call(&mut self, name: String) -> Result<Expr, ParseError> {
        self.bump();
        let mut args = Vec::new();
        if !self.eat(&Token::RParen) {
            loop {
                if args.len() >= vocabulary().engine.formula_arguments_max {
                    return Err(ParseError {
                        uncomputed: Uncomputed::Arguments,
                    });
                }
                // An omitted argument, as `IF(A1,,2)` states one.
                if self.peek() == &Token::Comma || self.peek() == &Token::RParen {
                    args.push(Expr::Empty);
                } else {
                    self.enter()?;
                    args.push(self.comparison()?);
                    self.leave();
                }
                if self.eat(&Token::Comma) {
                    continue;
                }
                if self.eat(&Token::RParen) {
                    break;
                }
                return Err(ParseError::syntax());
            }
        }
        // Excel stores the implicit-intersection `@` and the spill `#` as calls behind future
        // names, so a workbook Excel wrote spells them this way and reads as the operator it means.
        if args.len() == 1 {
            match super::base_name(&name).to_ascii_uppercase().as_str() {
                "SINGLE" => return Ok(Expr::Implicit(Box::new(args.remove(0)))),
                "ANCHORARRAY" => return Ok(Expr::Spill(Box::new(args.remove(0)))),
                _ => {}
            }
        }
        Ok(Expr::Call { name, args })
    }

    /// An array constant: `{1,2;3,4}`.
    fn array_constant(&mut self) -> Result<Expr, ParseError> {
        self.enter()?;
        let mut rows = Vec::new();
        let mut row = Vec::new();
        if self.eat(&Token::RBrace) {
            self.leave();
            return Ok(Expr::Array(Vec::new()));
        }
        loop {
            row.push(self.unary()?);
            match self.bump() {
                Token::Comma => {}
                Token::Semicolon => {
                    rows.push(std::mem::take(&mut row));
                }
                Token::RBrace => {
                    rows.push(row);
                    self.leave();
                    return Ok(Expr::Array(rows));
                }
                _ => return Err(ParseError::syntax()),
            }
        }
    }
}

/// The end of a whole-row reference.
fn row_end(row: u32) -> CellRef {
    CellRef {
        column: None,
        row: Some(row),
        column_absolute: false,
        row_absolute: false,
    }
}

/// A range whose left end is one written end folds into one reference; anything else keeps the
/// range operator, which the evaluator applies to the two references it is given.
fn fold_range(left: Expr, right: Expr) -> Expr {
    // A whole-row reference is two numbers: `1:1`.
    if let (Expr::Number(first), Expr::Number(last)) = (&left, &right)
        && let (Some(first), Some(last)) = (whole_row(*first), whole_row(*last))
    {
        return Expr::Ref(Reference {
            sheet: SheetScope::Current,
            area: Area {
                first: row_end(first),
                last: row_end(last),
            },
        });
    }
    // The right end may have been read as a reference, as a bare column, or as a number.
    let end = match &right {
        Expr::Ref(Reference { area, .. }) => Some(area.last),
        Expr::Name(word) => refs::parse_end(word),
        Expr::Number(value) => whole_row(*value).map(row_end),
        _ => None,
    };
    match (left, end) {
        (Expr::Ref(Reference { sheet, area }), Some(end)) if area.first == area.last => {
            Expr::Ref(Reference {
                sheet,
                area: Area {
                    first: area.first,
                    last: end,
                },
            })
        }
        (left, _) => Expr::Binary(BinaryOp::Range, Box::new(left), Box::new(right)),
    }
}

/// A whole number as a 1-based row, when it is one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is held inside the row range just above"
)]
fn whole_row(value: f64) -> Option<u32> {
    if value < 1.0 || value > f64::from(u32::MAX) || value.fract().abs() > f64::EPSILON {
        return None;
    }
    Some(value as u32)
}

/// The structure a structured reference's brackets state.
fn parse_structured(spec: &str) -> StructuredSpec {
    let mut item = StructuredItem::Data;
    let mut columns = Vec::new();
    let mut this_row = false;
    for part in spec.split(',') {
        let part = part
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim();
        if let Some(name) = part.strip_prefix('@') {
            this_row = true;
            columns.push(name.trim().to_owned());
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "#all" => item = StructuredItem::All,
            "#headers" => item = StructuredItem::Headers,
            "#totals" => item = StructuredItem::Totals,
            "#data" => item = StructuredItem::Data,
            "#this row" => this_row = true,
            other if other.starts_with('#') => {}
            _ => columns.push(part.to_owned()),
        }
    }
    if this_row {
        item = StructuredItem::ThisRow;
    }
    StructuredSpec { item, columns }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::formula::Uncomputed;
    use crate::formula::ast::{
        Area, BinaryOp, Expr, Reference, SheetScope, StructuredItem, UnaryOp,
    };
    use crate::vocabulary::vocabulary;

    /// The expression `text` parses to.
    fn parsed(text: &str) -> Expr {
        match parse(text) {
            Ok(expression) => expression,
            Err(error) => panic!("{text} does not parse: {error:?}"),
        }
    }

    /// The reason `text` is refused.
    fn refused(text: &str) -> Uncomputed {
        match parse(text) {
            Ok(expression) => panic!("{text} parsed as {expression:?}"),
            Err(error) => error.uncomputed,
        }
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        assert_eq!(
            parsed("1+2*7"),
            Expr::Binary(
                BinaryOp::Add,
                Box::new(Expr::Number(1.0)),
                Box::new(Expr::Binary(
                    BinaryOp::Mul,
                    Box::new(Expr::Number(2.0)),
                    Box::new(Expr::Number(7.0)),
                )),
            )
        );
    }

    #[test]
    fn a_comparison_is_the_loosest_operator() {
        assert_eq!(
            parsed("1+1=2"),
            Expr::Binary(
                BinaryOp::Eq,
                Box::new(Expr::Binary(
                    BinaryOp::Add,
                    Box::new(Expr::Number(1.0)),
                    Box::new(Expr::Number(1.0)),
                )),
                Box::new(Expr::Number(2.0)),
            )
        );
    }

    #[test]
    fn a_power_associates_to_the_left_and_a_sign_binds_tighter_than_it() {
        assert_eq!(
            parsed("2^7^2"),
            Expr::Binary(
                BinaryOp::Pow,
                Box::new(Expr::Binary(
                    BinaryOp::Pow,
                    Box::new(Expr::Number(2.0)),
                    Box::new(Expr::Number(7.0)),
                )),
                Box::new(Expr::Number(2.0)),
            )
        );
        // Excel reads `-2^2` as four, so the sign is applied first.
        assert_eq!(
            parsed("-2^2"),
            Expr::Binary(
                BinaryOp::Pow,
                Box::new(Expr::Unary(UnaryOp::Minus, Box::new(Expr::Number(2.0)))),
                Box::new(Expr::Number(2.0)),
            )
        );
    }

    #[test]
    fn a_percent_is_a_postfix_operator() {
        assert_eq!(parsed("20%"), Expr::Percent(Box::new(Expr::Number(20.0))));
    }

    #[test]
    fn a_chain_of_signs_is_counted_against_the_nesting_bound() {
        let nesting = vocabulary().engine.formula_nesting_max;
        assert!(parse(&format!("{}1", "-".repeat(nesting))).is_ok());
        assert_eq!(
            refused(&format!("{}1", "-".repeat(nesting.saturating_add(1)))),
            Uncomputed::Depth
        );
    }

    #[test]
    fn a_chain_of_postfix_operators_is_counted_against_the_nesting_bound() {
        let nesting = vocabulary().engine.formula_nesting_max;
        assert!(parse(&format!("1{}", "%".repeat(nesting))).is_ok());
        assert_eq!(
            refused(&format!("1{}", "%".repeat(nesting.saturating_add(1)))),
            Uncomputed::Depth
        );
    }

    #[test]
    fn thousands_of_signs_or_percentages_are_refused_rather_than_descended() {
        assert_eq!(
            refused(&format!("{}1", "-".repeat(8_000))),
            Uncomputed::Depth
        );
        assert_eq!(
            refused(&format!("1{}", "%".repeat(8_000))),
            Uncomputed::Depth
        );
    }

    #[test]
    fn every_spelling_of_a_reference_is_read() {
        let cell = |column: u32, row: u32| {
            Expr::Ref(Reference {
                sheet: SheetScope::Current,
                area: Area::single(crate::formula::ast::CellRef {
                    column: Some(column),
                    row: Some(row),
                    column_absolute: false,
                    row_absolute: false,
                }),
            })
        };
        assert_eq!(parsed("A1"), cell(1, 1));
        match parsed("A1:B2") {
            Expr::Ref(Reference { area, .. }) => {
                assert_eq!(area.first.column, Some(1));
                assert_eq!(area.last.row, Some(2));
            }
            other => panic!("a range parsed as {other:?}"),
        }
        match parsed("A:A") {
            Expr::Ref(Reference { area, .. }) => {
                assert_eq!(area.first.column, Some(1));
                assert_eq!(area.first.row, None);
            }
            other => panic!("a whole column parsed as {other:?}"),
        }
        match parsed("1:1") {
            Expr::Ref(Reference { area, .. }) => {
                assert_eq!(area.first.row, Some(1));
                assert_eq!(area.first.column, None);
            }
            other => panic!("a whole row parsed as {other:?}"),
        }
        match parsed("'My Sheet'!$A$1") {
            Expr::Ref(Reference { sheet, area }) => {
                assert_eq!(sheet, SheetScope::One("My Sheet".to_owned()));
                assert!(area.first.column_absolute && area.first.row_absolute);
            }
            other => panic!("a quoted sheet parsed as {other:?}"),
        }
        match parsed("Sheet1:Sheet3!A1") {
            Expr::Ref(Reference { sheet, .. }) => assert_eq!(
                sheet,
                SheetScope::Span("Sheet1".to_owned(), "Sheet3".to_owned())
            ),
            other => panic!("a sheet span parsed as {other:?}"),
        }
        match parsed("'Sheet 1:Sheet 3'!A1") {
            Expr::Ref(Reference { sheet, .. }) => assert_eq!(
                sheet,
                SheetScope::Span("Sheet 1".to_owned(), "Sheet 3".to_owned())
            ),
            other => panic!("a quoted sheet span parsed as {other:?}"),
        }
    }

    #[test]
    fn an_array_constant_keeps_its_rows() {
        match parsed("{1,2;3,4}") {
            Expr::Array(rows) => {
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
            }
            other => panic!("an array constant parsed as {other:?}"),
        }
    }

    #[test]
    fn a_call_separates_its_arguments_with_commas() {
        match parsed("SUM(A1:A2,3)") {
            Expr::Call { name, args } => {
                assert_eq!(name, "SUM");
                assert_eq!(args.len(), 2);
            }
            other => panic!("a call parsed as {other:?}"),
        }
        // A union is written in brackets inside a call.
        match parsed("SUM((A1,B1))") {
            Expr::Call { args, .. } => {
                assert_eq!(args.len(), 1);
                assert!(matches!(args[0], Expr::Binary(BinaryOp::Union, _, _)));
            }
            other => panic!("a union parsed as {other:?}"),
        }
    }

    #[test]
    fn the_reference_operators_read_as_they_are_written() {
        assert!(matches!(
            parsed("A1#"),
            Expr::Spill(inner) if matches!(*inner, Expr::Ref(_))
        ));
        assert!(matches!(
            parsed("@A1"),
            Expr::Implicit(inner) if matches!(*inner, Expr::Ref(_))
        ));
        assert!(matches!(
            parsed("A1:B2 B1:C2"),
            Expr::Binary(BinaryOp::Intersect, _, _)
        ));
    }

    #[test]
    fn a_structured_and_a_foreign_reference_are_named() {
        match parsed("Table1[[#Headers],[Col]]") {
            Expr::Structured { table, spec } => {
                assert_eq!(table, "Table1");
                assert_eq!(spec.item, StructuredItem::Headers);
                assert_eq!(spec.columns, vec!["Col".to_owned()]);
            }
            other => panic!("a structured reference parsed as {other:?}"),
        }
        assert_eq!(parsed("[Book1.xlsx]Sheet1!A1"), Expr::External);
        assert_eq!(refused("Sheet1!Tax"), Uncomputed::Syntax);
    }

    #[test]
    fn a_call_of_a_calls_result_names_the_function_the_engine_lacks() {
        assert_eq!(
            refused("LAMBDA(x,x+1)(4)"),
            Uncomputed::Function("LAMBDA".to_owned())
        );
        assert_eq!(
            refused("=LAMBDA(x,x+1)(4)"),
            Uncomputed::Function("LAMBDA".to_owned())
        );
        assert_eq!(refused("SUM(1)(2)"), Uncomputed::Syntax);
    }

    #[test]
    fn a_formula_the_grammar_cannot_place_is_the_syntax_reason() {
        assert_eq!(refused("1+"), Uncomputed::Syntax);
        assert_eq!(refused("SUM("), Uncomputed::Syntax);
        assert_eq!(refused("\"unterminated"), Uncomputed::Syntax);
        assert_eq!(refused("1 2 3"), Uncomputed::Syntax);
    }

    #[test]
    fn a_formula_past_a_bound_is_refused_rather_than_parsed() {
        let max = vocabulary().engine.formula_text_chars_max;
        let long = "1+".repeat(max);
        assert_eq!(refused(&long), Uncomputed::Text);
        let nesting = vocabulary().engine.formula_nesting_max;
        let deep = format!("{}1{}", "(".repeat(nesting + 1), ")".repeat(nesting + 1));
        assert_eq!(refused(&deep), Uncomputed::Depth);
        let arguments = vocabulary().engine.formula_arguments_max;
        let many = "1,".repeat(arguments) + "1";
        assert_eq!(refused(&format!("SUM({many})")), Uncomputed::Arguments);
    }
}
