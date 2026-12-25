//! Turning a formula's text into tokens: the one place the formula's own spelling is read.
//!
//! The lexer is a scanner over characters, not a regular expression over strings, so a quote, a
//! bracket or a sheet name is read the way the format writes it and nothing inside a string can be
//! mistaken for an operator. Every token carries the byte span it was read from, which is what lets
//! a shared formula be rewritten in place ([`refs::shift_formula`](super::refs::shift_formula))
//! without touching a byte the formula did not state as a reference, and whether whitespace came
//! before it, which is what tells Excel's intersection operator (`A1:B2 B1:C2`) from two operands.
//!
//! A token the scanner cannot read ends the whole scan with `None`: the parser turns that into the
//! vocabulary's syntax reason, so a malformed formula is uncomputed and named rather than guessed
//! at.

use super::Error;

/// One token of a formula.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token {
    /// A number literal, already parsed.
    Number(f64),
    /// A text literal, its doubled quotes resolved.
    Text(String),
    /// A logical literal.
    Bool(bool),
    /// An error literal.
    Error(Error),
    /// A bare word: a function's name, a defined name, or a cell reference.
    Ident(String),
    /// A sheet name followed by `!`.
    Sheet(String),
    /// Two sheet names joined by `:`, followed by `!`.
    SheetSpan(String, String),
    /// A table's name and the brackets that follow it, the outer brackets removed.
    Structured(String, String),
    /// A workbook's name in brackets: `[Book1.xlsx]`.
    ExternalBook,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `:`
    Colon,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `^`
    Caret,
    /// `&`
    Ampersand,
    /// `%`
    Percent,
    /// `#`
    Hash,
    /// `@`
    At,
    /// `=`
    Eq,
    /// `<>`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// The end of the text.
    Eof,
}

/// One token and where it was read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spanned {
    /// The token itself.
    pub(crate) token: Token,
    /// The byte offset its first character stands at.
    pub(crate) start: usize,
    /// The byte offset just past its last character.
    pub(crate) end: usize,
    /// Whether whitespace stood before it.
    pub(crate) spaced: bool,
}

/// Every token of `text`, ending with [`Token::Eof`], or `None` when the text holds something the
/// scanner cannot read.
#[must_use]
pub(crate) fn lex(text: &str) -> Option<Vec<Spanned>> {
    let mut lexer = Lexer { text, index: 0 };
    let mut tokens = Vec::new();
    loop {
        let spaced = lexer.skip_space();
        let start = lexer.index;
        let Some(first) = lexer.peek() else {
            tokens.push(Spanned {
                token: Token::Eof,
                start,
                end: start,
                spaced,
            });
            return Some(tokens);
        };
        let token = lexer.token(first)?;
        tokens.push(Spanned {
            token,
            start,
            end: lexer.index,
            spaced,
        });
    }
}

/// The spans of the tokens whose text a writer must copy as it stands: a table's structured
/// reference, whose `#` and `@` are the table's own rather than the operators they spell outside
/// one, and an error literal, whose `#` starts it.
///
/// The writer that stores a formula ([`stored_formula`](crate::writing::xlsx::stored_formula))
/// asks here rather than deciding for itself which characters are operators, so the two cannot
/// disagree. `None` when the text holds something the scanner cannot read.
#[must_use]
pub(crate) fn verbatim(text: &str) -> Option<Vec<(usize, usize)>> {
    Some(
        lex(text)?
            .into_iter()
            .filter(|spanned| matches!(spanned.token, Token::Structured(..) | Token::Error(_)))
            .map(|spanned| (spanned.start, spanned.end))
            .collect(),
    )
}

/// The scanner's position in the text it reads.
struct Lexer<'a> {
    text: &'a str,
    index: usize,
}

impl Lexer<'_> {
    /// The character the scanner stands on.
    fn peek(&self) -> Option<char> {
        self.text[self.index..].chars().next()
    }

    /// The character after the one the scanner stands on.
    fn peek_second(&self) -> Option<char> {
        let mut characters = self.text[self.index..].chars();
        characters.next();
        characters.next()
    }

    /// Take the character the scanner stands on.
    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.index += character.len_utf8();
        Some(character)
    }

    /// Skip whitespace, answering whether any stood there.
    fn skip_space(&mut self) -> bool {
        let start = self.index;
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
        self.index > start
    }

    /// One token, whose first character is `first`.
    fn token(&mut self, first: char) -> Option<Token> {
        match first {
            _ if first.is_ascii_digit()
                || (first == '.' && self.peek_second().is_some_and(|c| c.is_ascii_digit())) =>
            {
                self.number()
            }
            '"' => self.text_literal(),
            '\'' => self.quoted_name(),
            '[' => self.external_book(),
            '#' => self.hash(),
            _ if is_word_start(first) => self.word(),
            '(' => Some(self.punctuation(Token::LParen)),
            ')' => Some(self.punctuation(Token::RParen)),
            '{' => Some(self.punctuation(Token::LBrace)),
            '}' => Some(self.punctuation(Token::RBrace)),
            ',' => Some(self.punctuation(Token::Comma)),
            ';' => Some(self.punctuation(Token::Semicolon)),
            ':' => Some(self.punctuation(Token::Colon)),
            '+' => Some(self.punctuation(Token::Plus)),
            '-' => Some(self.punctuation(Token::Minus)),
            '*' => Some(self.punctuation(Token::Star)),
            '/' => Some(self.punctuation(Token::Slash)),
            '^' => Some(self.punctuation(Token::Caret)),
            '&' => Some(self.punctuation(Token::Ampersand)),
            '%' => Some(self.punctuation(Token::Percent)),
            '@' => Some(self.punctuation(Token::At)),
            '=' => Some(self.punctuation(Token::Eq)),
            '<' => {
                self.bump();
                match self.peek() {
                    Some('>') => {
                        self.bump();
                        Some(Token::Ne)
                    }
                    Some('=') => {
                        self.bump();
                        Some(Token::Le)
                    }
                    _ => Some(Token::Lt),
                }
            }
            '>' => {
                self.bump();
                if self.peek() == Some('=') {
                    self.bump();
                    Some(Token::Ge)
                } else {
                    Some(Token::Gt)
                }
            }
            _ => None,
        }
    }

    /// A token that is its own character.
    fn punctuation(&mut self, token: Token) -> Token {
        self.bump();
        token
    }

    /// A number literal: digits, an optional fraction and an optional exponent.
    fn number(&mut self) -> Option<Token> {
        let start = self.index;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        if self.peek() == Some('.') {
            self.bump();
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.bump();
            }
        }
        if self.peek().is_some_and(|c| c == 'e' || c == 'E') {
            let exponent = self.index;
            self.bump();
            if self.peek().is_some_and(|c| c == '+' || c == '-') {
                self.bump();
            }
            if self.peek().is_none_or(|c| !c.is_ascii_digit()) {
                self.index = exponent;
            } else {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.bump();
                }
            }
        }
        self.text[start..self.index]
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(Token::Number)
    }

    /// A text literal, with `""` standing for one quote.
    fn text_literal(&mut self) -> Option<Token> {
        self.bump();
        let mut text = String::new();
        loop {
            match self.bump()? {
                '"' if self.peek() == Some('"') => {
                    self.bump();
                    text.push('"');
                }
                '"' => return Some(Token::Text(text)),
                character => text.push(character),
            }
        }
    }

    /// A quoted sheet name followed by `!`, or a quoted name standing for nothing readable.
    fn quoted_name(&mut self) -> Option<Token> {
        let name = self.quoted_text()?;
        let drive_path = name.as_bytes().get(1) == Some(&b':')
            && matches!(name.as_bytes().get(2), Some(b'\\' | b'/'));
        if !drive_path && let Some((first, second)) = name.split_once(':') {
            let saved = self.index;
            self.skip_space();
            if self.peek() == Some('!') {
                self.bump();
                return Some(Token::SheetSpan(first.to_string(), second.to_string()));
            }
            self.index = saved;
        }
        Some(self.qualified(name))
    }

    /// The text a quoted name holds, with `''` standing for one quote.
    fn quoted_text(&mut self) -> Option<String> {
        self.bump();
        let mut name = String::new();
        loop {
            match self.bump()? {
                '\'' if self.peek() == Some('\'') => {
                    self.bump();
                    name.push('\'');
                }
                '\'' => return Some(name),
                character => name.push(character),
            }
        }
    }

    /// A workbook's name in brackets, read and not kept: `[Book1.xlsx]`.
    fn external_book(&mut self) -> Option<Token> {
        self.bump();
        while self.bump()? != ']' {}
        Some(Token::ExternalBook)
    }

    /// An error literal, or the spill operator when no literal starts here.
    fn hash(&mut self) -> Option<Token> {
        let rest = &self.text[self.index..];
        let literal = Error::LITERALS
            .iter()
            .map(|(literal, _)| *literal)
            .filter(|literal| {
                rest.len() >= literal.len() && rest[..literal.len()].eq_ignore_ascii_case(literal)
            })
            .max_by_key(|literal| literal.len());
        match literal {
            Some(literal) => {
                self.index += literal.len();
                Error::from_literal(literal).map(Token::Error)
            }
            None => Some(self.punctuation(Token::Hash)),
        }
    }

    /// A word: a function's name, a name, or a cell reference — and, when a bracket follows it
    /// directly, a structured reference's table name.
    fn word(&mut self) -> Option<Token> {
        let start = self.index;
        while self.peek().is_some_and(is_word_character) {
            self.bump();
        }
        let word = self.text[start..self.index].to_owned();
        if self.peek() == Some('[') {
            let spec = self.brackets()?;
            return Some(Token::Structured(word, spec));
        }
        // `TRUE()` and `FALSE()` are calls, so a word followed by `(` stays a name.
        let after = self.index;
        self.skip_space();
        let call = self.peek() == Some('(');
        self.index = after;
        if !call && word.eq_ignore_ascii_case("TRUE") {
            return Some(Token::Bool(true));
        }
        if !call && word.eq_ignore_ascii_case("FALSE") {
            return Some(Token::Bool(false));
        }
        Some(self.qualified(word))
    }

    /// The text inside one balanced bracket group, the outer brackets removed.
    fn brackets(&mut self) -> Option<String> {
        self.bump();
        let mut depth = 1usize;
        let mut spec = String::new();
        loop {
            match self.bump()? {
                '[' => {
                    depth += 1;
                    spec.push('[');
                }
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(spec);
                    }
                    spec.push(']');
                }
                character => spec.push(character),
            }
        }
    }

    /// `word` when it names a sheet, or the bare word. The scanner's position is restored on every
    /// path that is not a sheet name, so the whitespace a following token is told about is the
    /// whitespace that actually stood before it.
    fn qualified(&mut self, word: String) -> Token {
        let saved = self.index;
        self.skip_space();
        match self.peek() {
            Some('!') => {
                self.bump();
                Token::Sheet(word)
            }
            Some(':') => {
                self.bump();
                self.skip_space();
                let second = match self.peek() {
                    Some('\'') => self.quoted_text(),
                    Some(character) if is_word_start(character) => {
                        let start = self.index;
                        while self.peek().is_some_and(is_word_character) {
                            self.bump();
                        }
                        Some(self.text[start..self.index].to_owned())
                    }
                    _ => None,
                };
                let span = second.and_then(|second| {
                    self.skip_space();
                    if self.peek() == Some('!') {
                        self.bump();
                        Some(Token::SheetSpan(word.clone(), second))
                    } else {
                        None
                    }
                });
                if let Some(span) = span {
                    span
                } else {
                    self.index = saved;
                    Token::Ident(word)
                }
            }
            _ => {
                self.index = saved;
                Token::Ident(word)
            }
        }
    }
}

/// Whether `character` may begin a word.
fn is_word_start(character: char) -> bool {
    character.is_alphabetic() || matches!(character, '_' | '\\' | '$')
}

/// Whether `character` may stand inside a word. The full stop is a function name's own
/// (`ERROR.TYPE`) and a backslash is a defined name's.
///
/// A name may be written in any script, which is what makes this the one statement of what a name
/// holds: the writer that stores a formula asks here rather than deciding by the ASCII range.
pub(crate) fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '.' | '\\' | '$')
}
