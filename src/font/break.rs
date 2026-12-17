//! Where a line may break inside one paragraph's text.
//!
//! # The rule
//!
//! 1. The writer's own ported rules decide first: [`crate::writing::docx::layout::breaks::breaks`]
//!    answers the indices a new line may start at, and this module takes that set rather than
//!    copying the rule. The port is the rule's one home, and its own doc states what a created
//!    document does not reach.
//! 2. The prohibitions the port does not carry are applied as data
//!    (`assets/linebreak/kinsoku.json`): the line-start and line-end prohibitions Chinese and Japanese
//!    typesetting states, which the port could not reach because the layout gates them on a
//!    run's East Asian language and a created document's runs state none. A break is removed where
//!    the character after it may not start a line, where the character before it may not end one,
//!    and wherever the character after it is a mark or a default ignorable: a mark belongs to the
//!    character before it and an ignorable is not drawn at all, so no line can begin with either.
//!    A soft hyphen is the one ignorable that states a break of its own: a line may start after it,
//!    and the caller draws the hyphen from the run's own face when the line breaks there.
//! 3. A script whose words need a dictionary this engine has not is broken only where 1 and 2
//!    allow, which inside a run of its own letters is nowhere: Thai, Lao, Khmer, Myanmar and the Tai
//!    scripts state their word boundaries through a dictionary rather than through spaces, and this
//!    engine carries no dictionary for any of them. [`unsegmented`] names the first such run on a
//!    line, so the render can say once per page that those words were not found rather than break
//!    the line somewhere arbitrary or leave it running off the page.
//!
//! # What this does not answer
//!
//! A break opportunity is where a line *may* start, not where one must end: fitting the text into a
//! measure is the caller's, and so is the hyphenation of a word this module leaves whole.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use super::unicode;

/// The two prohibition lists, as the data file states them.
#[derive(serde::Deserialize)]
struct Kinsoku {
    /// The characters that may not start a line.
    may_not_start: Vec<[u32; 2]>,
    /// The characters that may not end a line.
    may_not_end: Vec<[u32; 2]>,
}

static KINSOKU: LazyLock<Kinsoku> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/linebreak/kinsoku.json"))
        .expect("the line-break prohibitions are the data file's own statement")
});

/// Whether `character` falls in one of the code-point ranges a prohibition list states.
fn prohibits(ranges: &[[u32; 2]], character: char) -> bool {
    let code = character as u32;
    ranges
        .iter()
        .any(|[first, last]| (*first..=*last).contains(&code))
}

/// The char indices a new line may start at inside one paragraph's text. Every one is at least one: a
/// line may not start before the paragraph's first character, so a break always leaves the line it
/// breaks a character to carry.
///
/// `ideographs` is whether the document breaks between Chinese and Japanese characters, which its
/// settings part states; the rule that reads it is the Word layout's, not this module's.
#[must_use]
pub(crate) fn opportunities(characters: &[char], ideographs: bool) -> BTreeSet<usize> {
    let mut found = crate::writing::docx::layout::breaks::breaks(characters, ideographs);
    for index in 1..characters.len() {
        if characters[index - 1] == '\u{00AD}' {
            found.insert(index);
        }
    }
    found.retain(|&index| {
        let before = characters[index - 1];
        let after = characters[index];
        !(unicode::is_mark(after)
            || unicode::is_default_ignorable(after)
            || prohibits(&KINSOKU.may_not_start, after)
            || prohibits(&KINSOKU.may_not_end, before))
    });
    found
}

/// The first script on the line whose words this engine could not find, or `None` when every run of
/// such a script is broken inside.
///
/// A run is the longest stretch of characters of one dictionary script, and it is unsegmented when
/// it holds more than one character and no break opportunity falls inside it — which, since no
/// letter of these scripts is a character the rules break at, is every such run: the spaces and
/// zero-width spaces that would split one belong to no script of their own. A single character is
/// not a word whose boundaries were missed, so it is not named.
#[must_use]
pub(crate) fn unsegmented(characters: &[char]) -> Option<&'static str> {
    // The ideograph setting only adds breaks around East Asian characters, and the letters of a
    // dictionary script are not East Asian characters, so this answer is the same in either mode.
    let found = opportunities(characters, true);
    let mut start = 0;
    while start < characters.len() {
        let name = unicode::script(characters[start]);
        if !unicode::needs_dictionary(name) {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < characters.len() && unicode::script(characters[end]) == name {
            end += 1;
        }
        if end - start > 1 && !(start + 1..end).any(|index| found.contains(&index)) {
            return Some(name);
        }
        start = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> BTreeSet<usize> {
        opportunities(&text.chars().collect::<Vec<_>>(), true)
    }

    #[test]
    fn chinese_and_japanese_characters_may_break_between_each_other() {
        let breaks = found("東アジア");
        for index in 1..4 {
            assert!(breaks.contains(&index), "a line may start at {index}");
        }
    }

    #[test]
    fn a_line_may_not_start_with_a_closing_bracket_or_end_with_an_opening_one() {
        // ア」イ: the port breaks before and after the bracket; the prohibition takes back the
        // break that would begin a line with 」.
        assert_eq!(found("ア」イ"), BTreeSet::from([2]));
        // ア「イ: and the one that would end a line with 「.
        assert_eq!(found("ア「イ"), BTreeSet::from([1]));
        // 東「ア」ア: what is left is a line starting after 東 and one starting after 」.
        assert_eq!(found("東「ア」ア"), BTreeSet::from([1, 4]));
    }

    #[test]
    fn korean_syllables_may_not_break_between_each_other() {
        assert!(found("한글").is_empty());
    }

    #[test]
    fn a_default_ignorable_may_not_start_a_line() {
        // The port breaks after each zero-width space; a line cannot begin with one, so only the
        // break before `b` stands.
        assert_eq!(found("a\u{200B}\u{200B}b"), BTreeSet::from([3]));
    }

    #[test]
    fn a_thai_word_is_named_as_unsegmented_and_a_latin_one_is_not() {
        assert_eq!(
            unsegmented(&"ภาษาไทย".chars().collect::<Vec<_>>()),
            Some("Thai")
        );
        assert_eq!(unsegmented(&"hello".chars().collect::<Vec<_>>()), None);
        assert_eq!(
            unsegmented(&"hello ภาษาไทย".chars().collect::<Vec<_>>()),
            Some("Thai")
        );
        // One character is not a word whose boundaries were missed.
        assert_eq!(unsegmented(&"ก".chars().collect::<Vec<_>>()), None);
    }

    #[test]
    fn a_soft_hyphen_is_a_break_opportunity() {
        let characters: Vec<char> = "hy\u{00AD}phen".chars().collect();
        assert!(opportunities(&characters, true).contains(&3));
        assert!(!opportunities(&"ab".chars().collect::<Vec<_>>(), true).contains(&1));
    }
}
