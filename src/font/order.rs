//! The bidirectional algorithm (UAX #9) over a paragraph's characters: which way a paragraph runs,
//! the visual runs it falls into, and the order the characters of one run are drawn in.
//!
//! # What a paragraph's direction is
//!
//! [`base`] answers a paragraph's base direction: the direction the document states for it, else
//! the direction of its first strong character, else left-to-right. A paragraph of digits or of
//! punctuation alone has no strong character, so it runs left-to-right unless the document says
//! otherwise.
//!
//! # What a visual run is
//!
//! [`visual`] splits a paragraph into runs of one embedding level each, in the order they are drawn.
//! A run's level is even when it runs left-to-right and odd when it runs right-to-left, and the
//! runs of an odd level appear in reverse of their logical order — which is what puts the Hebrew
//! run of `abc אב` after the Latin one while the Hebrew letters inside it still read right-to-left.
//!
//! # What is not here
//!
//! The characters of a run in the order they are drawn are not this module's: `set`'s placer mirrors
//! the text it shapes and walks a right-to-left run's glyphs backwards, which is where the direction
//! of a run meets the glyphs it is drawn as.
//!
//! # Why the ranges are char indices
//!
//! The algorithm is defined over UTF-8 text and answers byte ranges, and this crate addresses
//! characters by their index in a slice. The text is built once, and one table maps a byte offset
//! back to a char index ([`super::unicode::char_indices`]), so no caller sees a byte offset and no
//! range is recomputed per run.

use super::unicode;
use icu_properties::props::BidiClass;
use std::ops::Range;
use unicode_bidi::{BidiInfo, Level};

/// The direction a paragraph or a run of text runs in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
}

impl Direction {
    /// The direction `character` runs in, or `None` when it is neutral: a digit, a space or a
    /// punctuation mark takes the direction of the text around it rather than stating one.
    #[must_use]
    pub(crate) fn of(character: char) -> Option<Direction> {
        match unicode::bidi_class(character) {
            BidiClass::LeftToRight => Some(Direction::Ltr),
            BidiClass::RightToLeft | BidiClass::ArabicLetter => Some(Direction::Rtl),
            _ => None,
        }
    }
}

/// A paragraph's base direction: what the document states, else the first strong character's, else
/// left-to-right.
#[must_use]
pub(crate) fn base(characters: &[char], stated: Option<Direction>) -> Direction {
    stated
        .or_else(|| {
            characters
                .iter()
                .find_map(|character| Direction::of(*character))
        })
        .unwrap_or(Direction::Ltr)
}

/// One run of characters at one level, in visual order, as char-index ranges.
pub(crate) struct Visual {
    /// The embedding level the run sits at: even for left-to-right, odd for right-to-left.
    pub level: u8,
    /// The characters of the run, as a range of the slice they came from.
    pub range: Range<usize>,
}

/// The visual runs of one paragraph or line, in visual order.
#[must_use]
pub(crate) fn visual(characters: &[char], base: Direction) -> Vec<Visual> {
    let text: String = characters.iter().collect();
    let at = unicode::char_indices(&text);
    let level = match base {
        Direction::Ltr => Level::ltr(),
        Direction::Rtl => Level::rtl(),
    };
    let bidi = BidiInfo::new(&text, Some(level));
    let mut found = Vec::new();
    for paragraph in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            found.push(Visual {
                level: levels[run.start].number(),
                range: at[run.start]..at[run.end],
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn characters(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn a_hebrew_or_arabic_paragraph_with_no_stated_direction_runs_right_to_left() {
        assert_eq!(
            base(&characters("\u{05D0}\u{05D1}\u{05D2}"), None),
            Direction::Rtl
        );
        assert_eq!(
            base(&characters("\u{0623}\u{0628}\u{062C}"), None),
            Direction::Rtl
        );
        assert_eq!(base(&characters("abc"), None), Direction::Ltr);
        // A paragraph of digits has no strong character, so it runs left to right.
        assert_eq!(base(&characters("12345"), None), Direction::Ltr);
        // A stated direction wins over the first strong character's.
        assert_eq!(
            base(&characters("abc"), Some(Direction::Rtl)),
            Direction::Rtl
        );
        assert_eq!(
            base(&characters("\u{05D0}\u{05D1}"), Some(Direction::Ltr)),
            Direction::Ltr
        );
    }

    #[test]
    fn a_digit_is_neutral_and_a_letter_states_a_direction() {
        assert_eq!(Direction::of('7'), None);
        assert_eq!(Direction::of(' '), None);
        assert_eq!(Direction::of('('), None);
        assert_eq!(Direction::of('a'), Some(Direction::Ltr));
        assert_eq!(Direction::of('\u{05D0}'), Some(Direction::Rtl));
        assert_eq!(Direction::of('\u{0623}'), Some(Direction::Rtl));
    }

    #[test]
    fn a_hebrew_run_follows_the_latin_one_and_sits_at_an_odd_level() {
        let text = characters("abc \u{05D0}\u{05D1}");
        let runs = visual(&text, base(&text, None));
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].range, 0..4);
        assert_eq!(runs[0].level % 2, 0);
        assert_eq!(runs[1].range, 4..6);
        assert_eq!(runs[1].level % 2, 1);
        // The Latin run draws as it stands: its own characters, in their own order.
        assert_eq!(&text[runs[0].range.clone()], characters("abc "));
    }

    #[test]
    fn a_right_to_left_run_is_one_run_at_an_odd_level() {
        let text = characters("\u{05D0}(\u{05D1}");
        let runs = visual(&text, base(&text, None));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].level % 2, 1);
        assert_eq!(runs[0].range, 0..3);
        // The bracket is mirrored where the placer draws the run, so the two letters stand in one
        // run whose characters are the document's own.
        assert_eq!(unicode::mirror(text[1]), ')');
    }
}
