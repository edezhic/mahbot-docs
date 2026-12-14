//! The criterion a `SUMIF`/`COUNTIF` family call states, and the pattern a lookup matches a value
//! with: one comparison, read once.
//!
//! A criterion is a value, or text that starts with one of Excel's six comparison operators and
//! then states the value to compare against. The rest is read as a number when the whole of it
//! parses as one, as a logical value when it is `TRUE` or `FALSE`, as an error when it is an error
//! literal, and as text otherwise. Text that holds `*`, `?` or `~` is a pattern, matched
//! case-insensitively as Excel matches it, and `~` is how a pattern spells the character it would
//! otherwise stand for.
//!
//! The comparison is Excel's: numbers compare at fifteen significant digits ([`crate::number`]),
//! text ignores case, numbers sort below text and text below logical values, and an empty cell
//! stands for zero, the empty text or `FALSE` beside a value of that kind — which is why
//! `COUNTIF(range,0)` counts the blanks.
//!
//! A pattern is read into its parts once and matched against every cell of the walk, and what that
//! walk costs is charged before it starts, so a crafted pattern and a long text are uncomputed
//! rather than run for hours.

use crate::formula::Array;
use crate::formula::Value;
use crate::formula::eval::Evaluator;
use crate::formula::eval::compare_values;
use std::cmp::Ordering;

/// The comparison a criterion applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comparison {
    /// `=` or no operator at all.
    Equal,
    /// `<>`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
}

/// One criterion.
#[derive(Clone, Debug)]
pub(crate) struct Criterion {
    comparison: Comparison,
    /// The value the criterion compares against.
    value: Value,
    /// The pattern the criterion's text states, when it states one.
    pattern: Option<Pattern>,
}

impl Criterion {
    /// Read the criterion a call states.
    #[must_use]
    pub(crate) fn parse(criteria: &Value) -> Self {
        let Value::Text(text) = criteria else {
            return Self {
                comparison: Comparison::Equal,
                value: criteria.clone(),
                pattern: None,
            };
        };
        let (comparison, rest) = split(text);
        let value = read_value(rest);
        let pattern = match (&comparison, &value) {
            (Comparison::Equal | Comparison::NotEqual, Value::Text(text)) => Pattern::new(text),
            _ => None,
        };
        Self {
            comparison,
            value,
            pattern,
        }
    }

    /// What comparing `cell` against this criterion costs.
    #[must_use]
    pub(crate) fn cost(&self, cell: &Value) -> u64 {
        cell_cost(self.pattern.as_ref(), cell)
    }

    /// Whether `cell` satisfies the criterion.
    #[must_use]
    pub(crate) fn matches(&self, cell: &Value) -> bool {
        if let Some(pattern) = &self.pattern {
            let Value::Text(text) = cell else {
                return self.comparison == Comparison::NotEqual;
            };
            let hit = pattern.matches(text);
            return match self.comparison {
                Comparison::NotEqual => !hit,
                _ => hit,
            };
        }
        let Some(ordering) = compare_values(cell, &self.value) else {
            // Values Excel cannot order — an error against a number — match only themselves.
            return match self.comparison {
                Comparison::Equal => cell == &self.value,
                Comparison::NotEqual => cell != &self.value,
                _ => false,
            };
        };
        match self.comparison {
            Comparison::Equal => ordering == Ordering::Equal,
            Comparison::NotEqual => ordering != Ordering::Equal,
            Comparison::Less => ordering == Ordering::Less,
            Comparison::LessOrEqual => ordering != Ordering::Greater,
            Comparison::Greater => ordering == Ordering::Greater,
            Comparison::GreaterOrEqual => ordering != Ordering::Less,
        }
    }
}

/// A pattern, read into the parts the walk matches.
#[derive(Clone, Debug)]
pub(crate) struct Pattern {
    parts: Vec<Part>,
}

impl Pattern {
    /// The pattern `text` states, when it states one: a text that holds no `*`, `?` or `~` is
    /// compared rather than matched.
    #[must_use]
    pub(crate) fn new(text: &str) -> Option<Self> {
        text.contains(['*', '?', '~'])
            .then(|| Self { parts: parts(text) })
    }

    /// Whether `text` matches.
    #[must_use]
    pub(crate) fn matches(&self, text: &str) -> bool {
        matched(&self.parts, text)
    }
}

/// What comparing one cell against a pattern costs, in the engine's work unit: a text is folded
/// before it is compared, and a pattern is then walked over it once per part, so a crafted pattern
/// and a long text are charged what they take rather than run for hours.
fn cell_cost(pattern: Option<&Pattern>, cell: &Value) -> u64 {
    let Value::Text(text) = cell else {
        return 1;
    };
    let length = u64::try_from(text.len())
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    pattern.map_or(length, |pattern| {
        length.saturating_mul(
            u64::try_from(pattern.parts.len())
                .unwrap_or(u64::MAX)
                .saturating_add(1),
        )
    })
}

/// Charge what matching every one of `cells` against `pattern` costs, before the walk starts, and
/// answer whether the call can afford it.
#[must_use]
pub(crate) fn charge_walk<'a>(
    ev: &mut Evaluator<'_>,
    pattern: Option<&Pattern>,
    cells: impl IntoIterator<Item = &'a Value>,
) -> bool {
    let steps = cells.into_iter().fold(0u64, |sum, cell| {
        sum.saturating_add(cell_cost(pattern, cell))
    });
    ev.spend(steps)
}

/// [`charge_walk`] over one criteria range, matched against the criterion the call states with it.
#[must_use]
pub(crate) fn charge(ev: &mut Evaluator<'_>, cells: &Array, criterion: &Criterion) -> bool {
    charge_walk(ev, criterion.pattern.as_ref(), &cells.cells)
}

/// The comparison a criterion's text starts with, and the rest of it.
fn split(text: &str) -> (Comparison, &str) {
    for (prefix, comparison) in [
        ("<>", Comparison::NotEqual),
        ("<=", Comparison::LessOrEqual),
        (">=", Comparison::GreaterOrEqual),
        ("=", Comparison::Equal),
        ("<", Comparison::Less),
        (">", Comparison::Greater),
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return (comparison, rest);
        }
    }
    (Comparison::Equal, text)
}

/// The value a criterion's text states after its operator.
fn read_value(text: &str) -> Value {
    let text = text.trim();
    if text.is_empty() {
        return Value::Empty;
    }
    if let Ok(number) = text.parse::<f64>()
        && number.is_finite()
    {
        return Value::Number(number);
    }
    if text.eq_ignore_ascii_case("TRUE") {
        return Value::Bool(true);
    }
    if text.eq_ignore_ascii_case("FALSE") {
        return Value::Bool(false);
    }
    if let Some(error) = crate::formula::Error::from_literal(text) {
        return Value::Error(error);
    }
    Value::Text(text.to_owned())
}

/// Whether `text` matches the pattern's parts, case-insensitively, with `*` for any run, `?` for
/// one character and `~` escaping the character after it.
///
/// The match is one walk over the text, so it costs the text's length times the pattern's: a
/// crafted pattern cannot backtrack exponentially.
fn matched(pattern: &[Part], text: &str) -> bool {
    scan(pattern, &folded(text.chars()).0).0 == Some(0)
}

/// The leftmost character at which `pattern` matches a prefix of `text`, which is what `SEARCH`
/// answers with.
///
/// One walk answers every start at once, so the search costs the text's length times the
/// pattern's rather than the text's squared: the walk states, for every end position, the
/// leftmost start at which the pattern matches the text from there up to it. The answer is a
/// position in `text` itself, which is what the formula's caller sees, so the folded text's own
/// position is carried back to it.
#[must_use]
pub(crate) fn search(pattern: &str, text: &[char]) -> Option<usize> {
    let (characters, origin) = folded(text.iter().copied());
    scan(&parts(pattern), &characters)
        .1
        .map(|start| origin_of(&origin, start, text.len()))
}

/// The text as it is compared case-insensitively, and for each character of it the character it
/// came from: lowercasing can change the number of characters (`İ` is two characters lowercased),
/// so a position in the folded text is carried back through the second.
#[must_use]
pub(crate) fn folded(text: impl IntoIterator<Item = char>) -> (Vec<char>, Vec<usize>) {
    let text = text.into_iter();
    let (lower, _) = text.size_hint();
    let mut characters = Vec::with_capacity(lower);
    let mut origin = Vec::with_capacity(lower);
    for (index, character) in text.enumerate() {
        for lowered in character.to_lowercase() {
            characters.push(lowered);
            origin.push(index);
        }
    }
    (characters, origin)
}

/// The character of `text` a position in its folded form stands for. One at the very end of the
/// folded text is a position past the last character, which is the text's own length.
#[must_use]
pub(crate) fn origin_of(origin: &[usize], position: usize, len: usize) -> usize {
    origin.get(position).copied().unwrap_or(len)
}

/// The pattern's walk over `text`: the leftmost start of a match of the whole text, and the
/// leftmost start of a match of any of its prefixes.
///
/// `row[j]` is the leftmost start at which the pattern's first `j` parts match the text up to the
/// current character, so a `Char` or `?` reads the row above and a `*` takes the smaller of the
/// row above and the entry beside it — the star consuming one more character or none.
fn scan(parts: &[Part], text: &[char]) -> (Option<usize>, Option<usize>) {
    let width = parts.len() + 1;
    let mut previous: Vec<Option<usize>> = (0..width)
        .map(|count| {
            parts[..count]
                .iter()
                .all(|part| *part == Part::Star)
                .then_some(0)
        })
        .collect();
    let mut leftmost = previous[width - 1];
    let mut row = vec![None; width];
    for (index, character) in text.iter().enumerate() {
        row[0] = Some(index + 1);
        for count in 1..width {
            row[count] = match parts[count - 1] {
                Part::Char(expected) if expected == *character => previous[count - 1],
                Part::Any => previous[count - 1],
                Part::Star => smaller(row[count - 1], previous[count]),
                Part::Char(_) => None,
            };
        }
        leftmost = smaller(leftmost, row[width - 1]);
        std::mem::swap(&mut previous, &mut row);
    }
    (previous[width - 1], leftmost)
}

/// The smaller of two starts, either of which may be absent.
fn smaller(one: Option<usize>, other: Option<usize>) -> Option<usize> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.min(other)),
        (one, None) => one,
        (None, other) => other,
    }
}

/// One part of a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// One character, which the text must hold.
    Char(char),
    /// `?`: one character of any kind.
    Any,
    /// `*`: any run of characters.
    Star,
}

/// The parts a pattern states.
fn parts(pattern: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut characters = folded(pattern.chars()).0.into_iter();
    while let Some(character) = characters.next() {
        match character {
            '*' => {
                if !matches!(parts.last(), Some(Part::Star)) {
                    parts.push(Part::Star);
                }
            }
            '?' => parts.push(Part::Any),
            '~' => match characters.next() {
                Some(escaped) => parts.push(Part::Char(escaped)),
                None => parts.push(Part::Char('~')),
            },
            character => parts.push(Part::Char(character)),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::Criterion;
    use crate::formula::Value;

    fn matches(criteria: &str, cell: &Value) -> bool {
        Criterion::parse(&Value::Text(criteria.to_owned())).matches(cell)
    }

    #[test]
    fn an_operator_is_read_before_the_value() {
        assert!(matches(">5", &Value::Number(7.0)));
        assert!(!matches(">5", &Value::Number(5.0)));
        assert!(matches("<=5", &Value::Number(5.0)));
        assert!(matches("<>x", &Value::Text("y".to_owned())));
        assert!(!matches("<>x", &Value::Text("X".to_owned())));
        assert!(matches("x", &Value::Text("X".to_owned())));
    }

    /// `pattern` against `text` the slow way: every prefix, each one walked by the same parts.
    fn slow_search(pattern: &str, text: &str) -> Option<usize> {
        let characters: Vec<char> = text.chars().collect();
        (0..=characters.len()).find(|start| {
            (*start..=characters.len()).any(|end| {
                let candidate: String = characters[*start..end].iter().collect();
                wildcard_naive(pattern, &candidate)
            })
        })
    }

    /// One character of a pattern, escaped ones included.
    #[derive(Clone, Copy)]
    enum Piece {
        Star,
        Any,
        One(char),
    }

    /// A whole-text match, written without the walk [`super::scan`] uses, so the two agree only if
    /// the walk is right.
    fn wildcard_naive(pattern: &str, text: &str) -> bool {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut characters = pattern.chars().flat_map(char::to_lowercase);
        while let Some(character) = characters.next() {
            pieces.push(match character {
                '*' => Piece::Star,
                '?' => Piece::Any,
                '~' => match characters.next() {
                    Some(escaped) => Piece::One(escaped),
                    None => Piece::One('~'),
                },
                other => Piece::One(other),
            });
        }
        let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
        wildcard_over(&pieces, &text)
    }

    /// Whether `pieces` matches the whole of `text`.
    fn wildcard_over(pieces: &[Piece], text: &[char]) -> bool {
        match pieces.first() {
            None => text.is_empty(),
            Some(Piece::Star) => {
                (0..=text.len()).any(|taken| wildcard_over(&pieces[1..], &text[taken..]))
            }
            Some(Piece::Any) => !text.is_empty() && wildcard_over(&pieces[1..], &text[1..]),
            Some(Piece::One(expected)) => {
                text.first().is_some_and(|character| character == expected)
                    && wildcard_over(&pieces[1..], &text[1..])
            }
        }
    }

    #[test]
    fn the_walk_answers_what_a_slow_match_answers() {
        let patterns = [
            "a", "a*", "*a", "a*b", "*a*b*", "a?c", "*", "", "~*", "~?", "ab*ba",
        ];
        let texts = [
            "", "a", "ab", "ba", "abc", "axxb", "abba", "aXbXc", "*", "?", "abab",
        ];
        // A text that states no wildcard is compared rather than matched, so it states no pattern.
        for pattern in patterns {
            let Some(compiled) = super::Pattern::new(pattern) else {
                continue;
            };
            for text in texts {
                assert_eq!(
                    compiled.matches(text),
                    wildcard_naive(pattern, text),
                    "{pattern:?} against {text:?}"
                );
            }
        }
        for pattern in patterns {
            for text in texts {
                assert_eq!(
                    super::search(pattern, &text.chars().collect::<Vec<char>>()),
                    slow_search(pattern, text),
                    "searching {pattern:?} in {text:?}"
                );
            }
        }
    }

    #[test]
    fn a_pattern_matches_the_way_excel_matches_one() {
        assert!(matches("a*", &Value::Text("abc".to_owned())));
        assert!(matches("a?c", &Value::Text("abc".to_owned())));
        assert!(!matches("a?c", &Value::Text("abbc".to_owned())));
        assert!(matches("~*", &Value::Text("*".to_owned())));
        assert!(!matches("~*", &Value::Text("a".to_owned())));
    }

    /// A position `SEARCH` answers is a position in the text the formula wrote, even where
    /// lowercasing changes how many characters stand before it.
    #[test]
    fn a_search_position_counts_the_text_it_was_given() {
        let text: Vec<char> = "İİİabc".chars().collect();
        assert_eq!(super::search("b", &text), Some(4));
        assert_eq!(super::search("İ", &text), Some(0));
        assert_eq!(super::search("abc", &text), Some(3));
    }

    #[test]
    fn an_empty_cell_stands_for_zero_and_for_the_empty_text() {
        assert!(matches("0", &Value::Empty));
        assert!(matches("", &Value::Empty));
        assert!(!matches(">0", &Value::Empty));
    }
}
