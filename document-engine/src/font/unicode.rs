//! The character data a shaper and a line breaker read: a character's script, the slot of a run's
//! font it is drawn from, how it joins its neighbours, the class it combines in, whether it is a
//! mark or a default ignorable, its mirrored pair, and the grapheme clusters a slice of text falls
//! into.
//!
//! # Where the data comes from
//!
//! Everything here is Unicode's own statement, read through ICU's property data
//! (`icu_properties`) and the extended grapheme-cluster boundaries of `unicode_segmentation`. No
//! table of code-point ranges is kept here: a range restated in this crate is a second statement of
//! Unicode that goes stale on the next version.
//!
//! # The three slots
//!
//! [`Slot`] is the three font slots a Word or PowerPoint run states — the Latin face, the East Asian
//! face and the complex-script face — and a character is drawn from the slot its script belongs to.
//! A script outside those three takes the Latin slot: the slot is a choice of face a document
//! states, not a claim about a script, so a script the reference has no separate face for is drawn
//! with the run's Latin one.
//!
//! # What is never drawn
//!
//! [`is_default_ignorable`] answers the characters a face must never draw on its own: the zero-width
//! space and the joiners, the direction marks and the bidi embeddings, overrides and isolates, the
//! variation selectors, the tag characters and the soft hyphen. A variation selector selects the
//! glyph of the character before it and is not itself drawn, which is why it belongs to that
//! character's cluster rather than standing as a cluster of its own.

use icu_properties::props::{
    BidiClass, BidiMirroringGlyph, DefaultIgnorableCodePoint, GeneralCategory,
    IndicSyllabicCategory, JoiningType, Script, VariationSelector,
};
use icu_properties::{
    CodePointMapDataBorrowed, CodePointSetDataBorrowed, PropertyNamesLong,
    PropertyNamesLongBorrowed, PropertyNamesShort, PropertyNamesShortBorrowed, PropertyParser,
    PropertyParserBorrowed,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

// ── the property data, read once ────────────────────────────────────────────────────────────────
//
// Each is a borrowed view of ICU's compiled data, which is linked into the crate rather than loaded:
// a `const` rather than a lazy initialisation, because there is nothing to build and a lookup is a
// trie walk.

/// Each character's script.
const SCRIPTS: CodePointMapDataBorrowed<'static, Script> = CodePointMapDataBorrowed::new();
/// Each character's bidirectional class.
const BIDI_CLASSES: CodePointMapDataBorrowed<'static, BidiClass> = CodePointMapDataBorrowed::new();
/// Each character's joining type.
const JOINING_TYPES: CodePointMapDataBorrowed<'static, JoiningType> =
    CodePointMapDataBorrowed::new();
/// Each character's general category.
const CATEGORIES: CodePointMapDataBorrowed<'static, GeneralCategory> =
    CodePointMapDataBorrowed::new();
/// Each character's syllabic category, which is what an Indic syllable is built from.
const SYLLABICS: CodePointMapDataBorrowed<'static, IndicSyllabicCategory> =
    CodePointMapDataBorrowed::new();

/// Each character's mirrored pair, where it has one.
const MIRRORED: CodePointMapDataBorrowed<'static, BidiMirroringGlyph> =
    CodePointMapDataBorrowed::new();
/// The characters that are default ignorable.
const IGNORABLE: CodePointSetDataBorrowed<'static> =
    CodePointSetDataBorrowed::new::<DefaultIgnorableCodePoint>();
/// The characters that select a variation of the character before them.
const VARIATION_SELECTORS: CodePointSetDataBorrowed<'static> =
    CodePointSetDataBorrowed::new::<VariationSelector>();

/// The scripts' own names, which are the property value names ICU states: `Latin`, `Arabic`, `Han`,
/// `Thai`. A script is named rather than spelled in this crate, so a name a caller prints is the one
/// Unicode's `Scripts.txt` uses.
const SCRIPT_NAMES: PropertyNamesLongBorrowed<'static, Script> = PropertyNamesLong::new();

// ── the slot a character is drawn from ──────────────────────────────────────────────────────────

/// The slot of a run's font a character is drawn from.
///
/// A Word or PowerPoint run states up to three faces — its Latin one, its East Asian one and its
/// complex-script one — and a character is drawn from the slot its script belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Slot {
    /// The run's Latin face: the one every character outside the two slots below is drawn with.
    Latin,
    /// The run's East Asian face: Chinese, Japanese, Korean, and the punctuation that belongs to
    /// them.
    EastAsian,
    /// The run's complex-script face: the scripts that join their letters or reorder their marks.
    Complex,
}

/// The slot `character` is drawn from.
///
/// The East Asian slot is the reference's own class of East Asian characters
/// (`writing::docx::layout::breaks::is_east_asian`) — the class that also decides which of a run's
/// characters Word draws in the run's East Asian face — so the slot and the line breaker read one
/// statement of it. A character of that class is East Asian whatever script Unicode gives it, which
/// is what puts the CJK punctuation there: `「` is `Common` to Unicode and East Asian to a run.
///
/// The complex-script slot is the scripts a Word run's complex-script face is for: the right-to-left
/// scripts of the Middle East, every Indic script, the scripts of mainland and insular South-East
/// Asia, Tibetan, Ethiopic, Armenian, Georgian and Mongolian. Everything else — Latin, Greek,
/// Cyrillic, the symbols and the punctuation of the Latin slot — is drawn from the Latin face.
#[must_use]
pub(crate) fn slot(character: char) -> Slot {
    if crate::writing::docx::layout::breaks::is_east_asian(character) {
        return Slot::EastAsian;
    }
    if matches!(
        SCRIPTS.get(character),
        Script::Arabic
            | Script::Syriac
            | Script::Hebrew
            | Script::Thaana
            | Script::Nko
            | Script::Mandaic
            | Script::Devanagari
            | Script::Bengali
            | Script::Gurmukhi
            | Script::Gujarati
            | Script::Oriya
            | Script::Tamil
            | Script::Telugu
            | Script::Kannada
            | Script::Malayalam
            | Script::Sinhala
            | Script::Thai
            | Script::Lao
            | Script::Tibetan
            | Script::Myanmar
            | Script::Khmer
            | Script::Mongolian
            | Script::Ethiopic
            | Script::Armenian
            | Script::Georgian
    ) {
        return Slot::Complex;
    }
    Slot::Latin
}

// ── what the shaper asks of a character ─────────────────────────────────────────────────────────

/// The script `character` belongs to, by the name Unicode's `Scripts.txt` gives it.
///
/// ICU names every script value it states today, and a document must not depend on that: a value it
/// states no name for is named as the unknown script, which is what the shaper treats it as.
#[must_use]
pub(crate) fn script(character: char) -> &'static str {
    SCRIPT_NAMES
        .get(SCRIPTS.get(character))
        .unwrap_or("Unknown")
}

/// How a character joins the characters beside it, which decides the form of an Arabic or Syriac
/// letter: standing alone, joined to the one before it, joined to the one after it, joined to both,
/// joining its neighbours without taking a form of its own, or transparent to the joining.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Joining {
    /// A character that does not join at all.
    Non,
    /// Joined to the character before it only.
    Right,
    /// Joined to the character after it only.
    Left,
    /// Joined to the characters on both sides.
    Dual,
    /// Joins its neighbours to each other without being joined itself.
    JoinCausing,
    /// Transparent: a mark the joining looks through rather than stops at.
    Transparent,
}

/// How `character` joins its neighbours.
#[must_use]
pub(crate) fn joining(character: char) -> Joining {
    match JOINING_TYPES.get(character) {
        JoiningType::RightJoining => Joining::Right,
        JoiningType::LeftJoining => Joining::Left,
        JoiningType::DualJoining => Joining::Dual,
        JoiningType::JoinCausing => Joining::JoinCausing,
        JoiningType::Transparent => Joining::Transparent,
        _ => Joining::Non,
    }
}

/// Whether `character` is a mark: a nonspacing, spacing or enclosing combining mark, which belongs
/// to the character before it and never stands as a character of its own.
#[must_use]
pub(crate) fn is_mark(character: char) -> bool {
    matches!(
        CATEGORIES.get(character),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

/// Whether `character` is a mark drawn over the character before it: a nonspacing or enclosing mark,
/// which takes no advance of its own.
///
/// A spacing mark (`Mc`) is a mark a script draws beside its base — a Devanagari matra — and it
/// advances like one, which is why it is not one of these.
#[must_use]
pub(crate) fn is_nonspacing_mark(character: char) -> bool {
    matches!(
        CATEGORIES.get(character),
        GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark
    )
}

/// Whether `character` is a character rather than a code point a program maps for its own reasons: a
/// control (`Cc`), an unassigned code point (`Cn`), a surrogate (`Cs`) or a private-use one (`Co`).
///
/// The categories are Unicode's own, read from the same property data as every other property here.
/// A program may state an advance for such a code point, but that advance is the program's artefact
/// rather than a character's width, so the measurement command leaves such a code point out of the
/// tables it writes.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub(crate) fn is_character(character: char) -> bool {
    !matches!(
        CATEGORIES.get(character),
        GeneralCategory::Control
            | GeneralCategory::Unassigned
            | GeneralCategory::Surrogate
            | GeneralCategory::PrivateUse
    )
}

/// What a character is in the syllable the Indic scripts write, which is the unit their shaping
/// works on: a consonant, an independent vowel, a vowel sign, the sign that kills the inherent
/// vowel, the nukta, or a mark that belongs to the syllable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Syllabic {
    /// A consonant, which a syllable is built on.
    Consonant,
    /// An independent vowel, which stands as a syllable of its own.
    Vowel,
    /// A vowel sign, which belongs to the consonant before it and may be drawn before it.
    Sign,
    /// The sign that kills a consonant's inherent vowel and joins it to the consonant after it.
    Virama,
    /// The mark that changes a consonant's sound.
    Nukta,
    /// Any other mark of the syllable: a bindu, a visarga, a tone mark, a subjoined consonant.
    Mark,
    /// A character that is none of these.
    Other,
}

/// What `character` is in the syllable an Indic script writes.
///
/// The category is Unicode's `Indic_Syllabic_Category`, so the scripts' own signs are not listed
/// here: the property states which characters a syllable is built from in every script that writes
/// one, and a range restated in this crate would go stale the way [`slot`]'s would.
#[must_use]
pub(crate) fn syllabic(character: char) -> Syllabic {
    use IndicSyllabicCategory as Category;
    match SYLLABICS.get(character) {
        Category::Consonant
        | Category::ConsonantDead
        | Category::ConsonantHeadLetter
        | Category::ConsonantInitialPostfixed
        | Category::ConsonantPlaceholder
        | Category::ConsonantPrecedingRepha
        | Category::ConsonantPrefixed
        | Category::ConsonantWithStacker => Syllabic::Consonant,
        Category::Vowel | Category::VowelIndependent => Syllabic::Vowel,
        Category::VowelDependent => Syllabic::Sign,
        Category::Virama => Syllabic::Virama,
        Category::Nukta => Syllabic::Nukta,
        Category::Avagraha
        | Category::Bindu
        | Category::CantillationMark
        | Category::ConsonantFinal
        | Category::ConsonantKiller
        | Category::ConsonantMedial
        | Category::ConsonantSubjoined
        | Category::ConsonantSucceedingRepha
        | Category::GeminationMark
        | Category::InvisibleStacker
        | Category::Joiner
        | Category::ModifyingLetter
        | Category::NonJoiner
        | Category::PureKiller
        | Category::RegisterShifter
        | Category::ReorderingKiller
        | Category::SyllableModifier
        | Category::ToneLetter
        | Category::ToneMark
        | Category::Visarga => Syllabic::Mark,
        _ => Syllabic::Other,
    }
}

/// Whether `character` is default ignorable: a character a face must never draw on its own.
///
/// The property is Unicode's, so the list is not restated here. It holds the zero-width space and
/// the zero-width joiners, the left-to-right, right-to-left and Arabic letter marks, the bidi
/// embeddings, overrides and isolates, the variation selectors, the tag characters and the soft
/// hyphen. A variation selector selects the glyph of the character before it and is not itself
/// drawn.
#[must_use]
pub(crate) fn is_default_ignorable(character: char) -> bool {
    IGNORABLE.contains(character)
}

/// Whether `character` occupies no space of its own: a nonspacing mark or a default ignorable.
///
/// Such a character takes no room, so the layout answers zero for it by rule rather than by data,
/// and no table states a width for one.
#[must_use]
pub(crate) fn takes_no_room(character: char) -> bool {
    is_nonspacing_mark(character) || is_default_ignorable(character)
}

/// Whether `character` is a variation selector: a character that selects the glyph of the character
/// before it and is never drawn itself.
///
/// The property is Unicode's, so the two blocks it states — the selectors of the basic plane and the
/// supplementary ones a face's own variation table may reach — are not restated here.
#[must_use]
pub(crate) fn is_variation_selector(character: char) -> bool {
    VARIATION_SELECTORS.contains(character)
}

/// The character `character` is drawn as when the run it stands in runs right-to-left — `(` drawn
/// as `)` — and `character` itself when it has no mirrored form.
#[must_use]
pub(crate) fn mirror(character: char) -> char {
    MIRRORED.get(character).mirroring_glyph.unwrap_or(character)
}

/// Whether a character a face draws nothing for is one to name: a blank and a default ignorable are
/// never drawn, so a face that draws nothing for one has not failed to draw it.
#[must_use]
pub(crate) fn nameable(character: char) -> bool {
    !is_default_ignorable(character) && !character.is_whitespace()
}

/// The characters nothing drew, as one answer names them: each distinct character once, in the order
/// they were met, up to what a report prints, and the count of the distinct ones the cap left out.
///
/// A file's own `/ToUnicode` map may state a million characters and a page may draw in many faces, so
/// the list holds only what an answer names; membership is one bit per Unicode scalar value, which is
/// what makes the count past the cap a count of distinct characters without holding a million of them.
#[derive(Default)]
pub(crate) struct Undrawn {
    /// The characters the answer names, in the order they were met.
    listed: Vec<char>,
    /// The characters already met, one bit per Unicode scalar value, allocated on the first one.
    seen: Option<Box<[u64]>>,
}

/// The words a bitmap over every Unicode scalar value takes.
const SEEN_WORDS: usize = 0x11_0000 / u64::BITS as usize;

impl Extend<char> for Undrawn {
    fn extend<I: IntoIterator<Item = char>>(&mut self, characters: I) {
        for character in characters {
            self.insert(character);
        }
    }
}

impl Undrawn {
    /// Record `character`, if it is one a report names and is met for the first time.
    pub(crate) fn insert(&mut self, character: char) {
        if !nameable(character) || !self.first(character) {
            return;
        }
        if self.listed.len() < crate::vocabulary::vocabulary().render.report_names_max {
            self.listed.push(character);
        }
    }

    /// Whether `character` is met for the first time, marking it when it is.
    fn first(&mut self, character: char) -> bool {
        let seen = self
            .seen
            .get_or_insert_with(|| vec![0; SEEN_WORDS].into_boxed_slice());
        let value = character as usize;
        let word = &mut seen[value / u64::BITS as usize];
        let bit = 1_u64 << (value % u64::BITS as usize);
        let met = *word & bit == 0;
        *word |= bit;
        met
    }

    /// How many distinct characters the answer names, without taking them: a caller that states the
    /// count alone reads this rather than building the list it does not print.
    pub(crate) fn count(&self) -> usize {
        self.seen.as_ref().map_or(0, |seen| {
            seen.iter()
                .map(|word| word.count_ones() as usize)
                .sum::<usize>()
        })
    }

    /// What the answer carries: the characters named, flattened, and how many more there were.
    ///
    /// The count is the characters met less the ones named, read from the bitmap rather than kept
    /// beside the list: a character met twice is one bit, so the answer can neither double a count nor
    /// name a character twice, and nothing accumulates beyond one bit per character met. The bitmap is
    /// taken with the list, so a second call answers nothing rather than counting what it already
    /// answered as characters past the cap.
    pub(crate) fn take(&mut self) -> (Vec<String>, usize) {
        let listed = std::mem::take(&mut self.listed);
        let met = self.count();
        self.seen = None;
        let beyond = met.saturating_sub(listed.len());
        let listed = listed
            .into_iter()
            .map(|character| crate::support::one_line(character.to_string()))
            .collect();
        (listed, beyond)
    }
}

/// The tag a document names a script's face under: the ISO 15924 code ICU states for the script,
/// which is what DrawingML writes. A script ICU renames is still resolved, and no table here can
/// drift from the scripts the shaper names.
///
/// The East Asian groups are the exception — a document names one group's face under a tag no single
/// script states — and the caller tries those itself.
#[must_use]
pub(crate) fn iso_tag(script: &str) -> Option<&'static str> {
    static VALUES: PropertyParserBorrowed<'static, Script> = PropertyParser::new();
    static TAGS: PropertyNamesShortBorrowed<'static, Script> = PropertyNamesShort::new();
    TAGS.get(VALUES.get_strict(script)?)
}

// ── what the shaper is told the text is made of ────────────────────────────────────────────────

/// The bidirectional class of `character`, for the ordering that reads it.
#[must_use]
pub(super) fn bidi_class(character: char) -> BidiClass {
    BIDI_CLASSES.get(character)
}

/// Whether a script's words cannot be found without a dictionary this engine does not have.
///
/// UAX #14 gives these scripts line-break class SA: a line breaks between their *words*, and the
/// words are found by a dictionary rather than by spaces or by the shape of the characters. The
/// engine carries no dictionary for any of them, so a run of their letters is one unbreakable token
/// and [`super::r#break::unsegmented`] names it rather than pretending it was segmented.
#[must_use]
pub(crate) fn needs_dictionary(script: &str) -> bool {
    matches!(
        script,
        "Thai"
            | "Lao"
            | "Khmer"
            | "Myanmar"
            | "Tai_Le"
            | "Tai_Tham"
            | "Tai_Viet"
            | "New_Tai_Lue"
            | "Balinese"
            | "Batak"
            | "Buginese"
            | "Buhid"
            | "Cham"
            | "Hanunoo"
            | "Javanese"
            | "Kayah_Li"
            | "Lepcha"
            | "Limbu"
            | "Rejang"
            | "Sundanese"
            | "Syloti_Nagri"
            | "Tagalog"
            | "Tagbanwa"
    )
}

/// The extended grapheme clusters `characters` falls into, in order, as char-index ranges.
///
/// A cluster is what the standard draws as one character: a base character with the marks over it,
/// a Hangul syllable with its jamo, a flag made of two regional indicators. A mark never starts a
/// cluster, because its boundary is the one before it — which is why a face that draws a mark draws
/// it in the base's cluster rather than placing it by itself.
#[must_use]
pub(crate) fn clusters(characters: &[char]) -> Vec<Range<usize>> {
    let text: String = characters.iter().collect();
    let at = char_indices(&text);
    let mut found = Vec::new();
    let mut start = 0;
    for (byte, cluster) in text.grapheme_indices(true) {
        let end = at[byte] + cluster.chars().count();
        found.push(start..end);
        start = end;
    }
    found
}

/// The char index of every byte offset in `text`, one past the end included.
///
/// The algorithm that answers byte ranges — the bidirectional one, the grapheme-cluster one — is
/// defined over UTF-8 text, and the crate addresses characters by their index in a slice. This is
/// the one table both translations use, built once per text so a lookup is an index rather than a
/// walk.
pub(super) fn char_indices(text: &str) -> Vec<usize> {
    let mut at = vec![0; text.len() + 1];
    let mut index = 0;
    for (byte, character) in text.char_indices() {
        at[byte..byte + character.len_utf8()].fill(index);
        index += 1;
    }
    at[text.len()] = index;
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_met_twice_is_counted_once() {
        // The answer states how many characters no face draws, and a character met twice is one
        // character: the count is read from the bitmap, so a page that draws the same letter in two
        // faces cannot double it — and a character past the list's bound is still counted.
        let mut undrawn = Undrawn::default();
        for character in ['中', '中', '丁', '\u{3000}'] {
            undrawn.insert(character);
        }
        let (listed, beyond) = undrawn.take();
        assert_eq!(listed, ["中", "丁"], "a blank is not named");
        assert_eq!(beyond, 0);
        // A second take answers nothing rather than counting what it already answered.
        assert_eq!(undrawn.take(), (Vec::new(), 0));
    }

    #[test]
    fn the_characters_past_the_bound_are_counted_and_not_listed() {
        let mut undrawn = Undrawn::default();
        let characters: Vec<char> = (0..40_u32)
            .filter_map(|value| char::from_u32(0x4E00 + value))
            .collect();
        for character in &characters {
            undrawn.insert(*character);
        }
        let (listed, beyond) = undrawn.take();
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        assert_eq!(listed.len(), max);
        assert_eq!(beyond, characters.len() - max);
    }

    #[test]
    fn a_combining_mark_is_one_cluster_with_the_character_before_it() {
        let characters: Vec<char> = "e\u{0301}x".chars().collect();
        assert_eq!(clusters(&characters), vec![0..2, 2..3]);
        // The mark is a mark, and it is drawn over the base rather than beside it.
        assert!(is_mark(characters[1]));
        assert!(!is_mark(characters[0]));
        assert!(is_nonspacing_mark(characters[1]));
        assert!(!is_nonspacing_mark(characters[0]));
        // No cluster starts at the mark: its boundary is the one before the base.
        assert!(
            clusters(&characters)
                .iter()
                .all(|cluster| cluster.start != 1)
        );
    }

    #[test]
    fn a_face_that_draws_a_mark_draws_it_in_the_bases_cluster() {
        let characters: Vec<char> = "e\u{0301}".chars().collect();
        let found = clusters(&characters);
        assert_eq!(found.len(), 1);
        // A cluster is drawn with the face of the character it starts with, which is the base.
        assert_eq!(slot(characters[found[0].start]), Slot::Latin);
        // The mark states no script of its own, so it is the cluster that places it and not a
        // slot of its own.
        assert_eq!(script(characters[1]), "Inherited");
    }

    #[test]
    fn the_three_slots_are_the_scripts_a_run_states_a_face_for() {
        assert_eq!(slot('a'), Slot::Latin);
        assert_eq!(slot('Ж'), Slot::Latin);
        assert_eq!(slot('東'), Slot::EastAsian);
        assert_eq!(slot('あ'), Slot::EastAsian);
        assert_eq!(slot('한'), Slot::EastAsian);
        // CJK punctuation is `Common` to Unicode and East Asian to a run.
        assert_eq!(slot('「'), Slot::EastAsian);
        assert_eq!(slot('、'), Slot::EastAsian);
        assert_eq!(slot('א'), Slot::Complex);
        assert_eq!(slot('ع'), Slot::Complex);
        assert_eq!(slot('क'), Slot::Complex);
        assert_eq!(slot('ก'), Slot::Complex);
        assert_eq!(slot('א'), slot('א'));
    }

    #[test]
    fn a_script_is_named_the_way_unicode_names_it() {
        assert_eq!(script('a'), "Latin");
        assert_eq!(script('א'), "Hebrew");
        assert_eq!(script('ع'), "Arabic");
        assert_eq!(script('東'), "Han");
        assert_eq!(script('ก'), "Thai");
        // A digit is `Common` to Unicode: it belongs to no script of its own.
        assert_eq!(script('7'), "Common");
        // A code point outside every script is named as the unknown one rather than refused: the
        // shaper reads this on a per-character path, and a document must not depend on ICU naming
        // every value it states.
        assert_eq!(script('\u{0378}'), "Unknown");
    }

    #[test]
    fn every_script_whose_words_need_a_dictionary_is_named_the_way_unicode_names_it() {
        // The names `needs_dictionary` matches are the names ICU answers, so a spelling that drifted
        // would silently stop matching; each one is checked against a letter of its own script.
        for (character, name) in [
            ('ก', "Thai"),
            ('ກ', "Lao"),
            ('ក', "Khmer"),
            ('က', "Myanmar"),
            ('ᥐ', "Tai_Le"),
            ('ᦀ', "New_Tai_Lue"),
            ('ᨠ', "Tai_Tham"),
            ('ꪀ', "Tai_Viet"),
            ('ᬅ', "Balinese"),
            ('ᯀ', "Batak"),
            ('ᨀ', "Buginese"),
            ('ᝀ', "Buhid"),
            ('ꨀ', "Cham"),
            ('ᜠ', "Hanunoo"),
            ('ꦄ', "Javanese"),
            ('꤀', "Kayah_Li"),
            ('ᰀ', "Lepcha"),
            ('ᤀ', "Limbu"),
            ('ꤰ', "Rejang"),
            ('ᮃ', "Sundanese"),
            ('ꠀ', "Syloti_Nagri"),
            ('ᜀ', "Tagalog"),
            ('ᝠ', "Tagbanwa"),
        ] {
            assert_eq!(script(character), name);
            assert!(needs_dictionary(name), "{name} needs a dictionary");
        }
        assert!(!needs_dictionary("Latin"));
        assert!(!needs_dictionary("Hebrew"));
    }

    #[test]
    fn the_joiners_and_direction_marks_are_never_drawn_and_the_letters_beside_them_are() {
        for character in [
            '\u{200B}',  // zero-width space
            '\u{200C}',  // zero-width non-joiner
            '\u{200D}',  // zero-width joiner
            '\u{200E}',  // left-to-right mark
            '\u{200F}',  // right-to-left mark
            '\u{061C}',  // Arabic letter mark
            '\u{202A}',  // left-to-right embedding
            '\u{202E}',  // right-to-left override
            '\u{2066}',  // left-to-right isolate
            '\u{2069}',  // pop directional isolate
            '\u{FE0F}',  // variation selector 16
            '\u{E0100}', // variation selector supplement
            '\u{E0041}', // a tag character
            '\u{00AD}',  // soft hyphen
        ] {
            assert!(
                is_default_ignorable(character),
                "U+{:04X}",
                character as u32
            );
        }
        assert!(!is_default_ignorable('a'));
        assert!(!is_default_ignorable('א'));
    }

    #[test]
    fn a_bracket_mirrors_and_a_letter_does_not() {
        assert_eq!(mirror('('), ')');
        assert_eq!(mirror(')'), '(');
        assert_eq!(mirror('['), ']');
        assert_eq!(mirror('«'), '»');
        assert_eq!(mirror('a'), 'a');
        assert_eq!(mirror('א'), 'א');
    }

    #[test]
    fn a_joining_type_is_the_letters_form() {
        // An Arabic letter that joins on both sides, and one that joins only to the right.
        assert_eq!(joining('ب'), Joining::Dual);
        assert_eq!(joining('ا'), Joining::Right);
        assert_eq!(joining('\u{0640}'), Joining::JoinCausing); // the tatweel
        assert_eq!(joining('\u{064E}'), Joining::Transparent); // a fatha
        assert_eq!(joining('a'), Joining::Non);
    }
}
