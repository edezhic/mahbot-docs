//! The text a list counter, a page number or a note reference states in the format its level,
//! section or note properties name.

use crate::vocabulary::vocabulary;

/// The text a counter value states in `format`, and the format that had to fall back to decimal
/// when the engine cannot write it.
pub(crate) fn format_counter(value: i64, format: &str) -> (String, Option<String>) {
    let number = value.max(0).cast_unsigned();
    let decimal = || (number.to_string(), Some(format.to_string()));
    let (text, fallback) = match format {
        "decimal" | "" | "decimalHalfWidth" => (number.to_string(), None),
        "decimalZero" => (format!("{number:02}"), None),
        "decimalFullWidth" | "decimalFullWidth2" => (full_width(number), None),
        "upperRoman" => {
            roman(number).map_or_else(decimal, |text| (text.to_ascii_uppercase(), None))
        }
        "lowerRoman" => {
            roman(number).map_or_else(decimal, |text| (text.to_ascii_lowercase(), None))
        }
        "upperLetter" => {
            letters(number).map_or_else(decimal, |text| (text.to_ascii_uppercase(), None))
        }
        "lowerLetter" => letters(number).map_or_else(decimal, |text| (text, None)),
        "russianLower" => sequence(number, RUSSIAN).map_or_else(decimal, |text| (text, None)),
        "russianUpper" => {
            sequence(number, RUSSIAN).map_or_else(decimal, |text| (text.to_uppercase(), None))
        }
        "hebrew1" => hebrew_numeral(number).map_or_else(decimal, |text| (text, None)),
        "hebrew2" => hebrew_letters(number).map_or_else(decimal, |text| (text, None)),
        "thaiLetters" => sequence(number, THAI).map_or_else(decimal, |text| (text, None)),
        "hindiVowels" => sequence(number, HINDI_VOWELS).map_or_else(decimal, |text| (text, None)),
        "hindiConsonants" => {
            sequence(number, HINDI_CONSONANTS).map_or_else(decimal, |text| (text, None))
        }
        "arabicAlpha" => sequence(number, ARABIC_ALPHA).map_or_else(decimal, |text| (text, None)),
        "arabicAbjad" => sequence(number, ARABIC_ABJAD).map_or_else(decimal, |text| (text, None)),
        "ordinal" => (ordinal(number), None),
        "hex" => (format!("{number:X}"), None),
        "chicago" => (chicago(number), None),
        "numberInDash" => (format!("- {number} -"), None),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" => {
            enclosed(number, 0x2460).map_or_else(decimal, |text| (text, None))
        }
        "decimalEnclosedParen" => {
            enclosed(number, 0x2474).map_or_else(decimal, |text| (text, None))
        }
        "decimalEnclosedFullstop" => {
            enclosed(number, 0x2488).map_or_else(decimal, |text| (text, None))
        }
        "bullet" => ("•".to_string(), None),
        "none" => (String::new(), None),
        _ => decimal(),
    };
    (text, fallback)
}

/// The printed label of page number `value` in `format`, and the format that had to fall back to
/// decimal when the engine cannot write it.
pub(crate) fn page_label(value: u64, format: Option<&str>) -> (String, Option<String>) {
    let format = format.unwrap_or("decimal");
    format_counter(i64::try_from(value).unwrap_or(i64::MAX), format)
}

/// A note id as both a part's definitions and the body's references spell it: trimmed, and in
/// canonical decimal when it is a number, so `" 09 "` and `"9"` name the same note.
pub(crate) fn note_id(raw: &str) -> String {
    let raw = raw.trim();
    raw.parse::<i64>()
        .map_or_else(|_| raw.to_owned(), |id| id.to_string())
}

/// Whether a notes part entry is a note definition rather than a separator: a note's type is absent
/// or `normal`, and its canonical id is non-negative.
pub(crate) fn keeps_note_definition(id: &str, type_attr: Option<&str>) -> bool {
    type_attr.is_none_or(|value| value == "normal") && keeps_comment_id(id)
}

/// Whether a comment id names a comment both halves read: a non-negative integer.
pub(crate) fn keeps_comment_id(id: &str) -> bool {
    id.parse::<i64>().is_ok_and(|id| id >= 0)
}

/// When a note's number restarts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NoteRestart {
    #[default]
    Continuous,
    EachSect,
    EachPage,
}

/// The note-numbering properties a settings or section part states, each absent when it states none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NoteOverrides {
    pub(crate) format: Option<String>,
    pub(crate) restart: Option<NoteRestart>,
    pub(crate) start: Option<i64>,
}

impl NoteOverrides {
    /// Apply the stated properties over `numbering`.
    pub(crate) fn apply(&self, numbering: &mut NoteNumbering) {
        if let Some(format) = &self.format {
            numbering.format.clone_from(format);
        }
        if let Some(restart) = self.restart {
            numbering.restart = restart;
        }
        if let Some(start) = self.start {
            numbering.start = start;
        }
    }

    /// Apply one property element's name and value.
    pub(crate) fn apply_element(&mut self, element: &str, value: Option<&str>) {
        match element {
            "numFmt" => {
                if let Some(value) = value {
                    self.format = Some(value.to_owned());
                }
            }
            "numRestart" => {
                self.restart = Some(match value {
                    Some("eachSect") => NoteRestart::EachSect,
                    Some("eachPage") => NoteRestart::EachPage,
                    _ => NoteRestart::Continuous,
                });
            }
            "numStart" => {
                if let Some(start) = value.and_then(|value| value.trim().parse::<i64>().ok()) {
                    // A note number is never negative: a stated negative start begins at zero.
                    self.start = Some(start.max(0));
                }
            }
            _ => {}
        }
    }
}

/// How a note kind is numbered: the format it writes, where its counter restarts and the value it
/// starts at. A footnote defaults to decimal, an endnote to lower roman, both continuous from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NoteNumbering {
    pub(crate) format: String,
    pub(crate) restart: NoteRestart,
    pub(crate) start: i64,
}

impl NoteNumbering {
    pub(crate) fn new(footnote: bool) -> Self {
        Self {
            format: if footnote { "decimal" } else { "lowerRoman" }.to_owned(),
            restart: NoteRestart::Continuous,
            start: 1,
        }
    }

    /// Apply one child of `w:footnotePr`/`w:endnotePr`: its format, restart rule or start value.
    pub(crate) fn apply(&mut self, element: &str, value: Option<&str>) {
        let mut overrides = NoteOverrides::default();
        overrides.apply_element(element, value);
        overrides.apply(self);
    }

    /// The text a note numbered `value` is drawn as, and the stated format when it fell back to
    /// decimal.
    pub(crate) fn text_fallback(&self, value: i64) -> (String, Option<String>) {
        format_counter(value, &self.format)
    }

    /// The text a note numbered `value` is drawn as.
    pub(crate) fn text(&self, value: i64) -> String {
        self.text_fallback(value).0
    }
}

/// Decimal digits written as the full-width forms.
fn full_width(value: u64) -> String {
    value
        .to_string()
        .chars()
        .map(|digit| {
            digit
                .to_digit(10)
                .and_then(|digit| char::from_u32(0xFF10 + digit))
                .unwrap_or(digit)
        })
        .collect()
}

/// The enclosed form of `value` when the Unicode block at `base` holds it, else decimal.
fn enclosed(value: u64, base: u32) -> Option<String> {
    if !(1..=20).contains(&value) {
        return None;
    }
    u32::try_from(value - 1)
        .ok()
        .and_then(|offset| base.checked_add(offset))
        .and_then(char::from_u32)
        .map(|character| character.to_string())
}

/// The number of times a counter's mark repeats, clamped to the engine's repeated-mark bound.
fn repeats(value: u64, span: u64) -> usize {
    let bound = vocabulary().engine.repeated_mark_max;
    usize::try_from(((value - 1) / span + 1).min(bound)).unwrap_or(0)
}

/// The Chicago footnote marks: `*`, `†`, `‡`, `§`, repeated.
fn chicago(value: u64) -> String {
    const MARKS: [char; 4] = ['*', '†', '‡', '§'];
    if value == 0 {
        return "0".to_string();
    }
    let index = ((value - 1) % 4) as usize;
    std::iter::repeat_n(MARKS[index], repeats(value, 4)).collect()
}

/// A Roman numeral for `value`, or `None` outside the range the notation writes.
fn roman(value: u64) -> Option<String> {
    if value == 0 || value > 3999 {
        return None;
    }
    let mut n = value;
    let mut out = String::new();
    for (amount, glyph) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while n >= amount {
            out.push_str(glyph);
            n -= amount;
        }
    }
    Some(out)
}

/// A lettered counter: `a`..`z`, then `aa`, `bb`, ... as Word numbers its letters.
fn letters(value: u64) -> Option<String> {
    sequence(value, "abcdefghijklmnopqrstuvwxyz")
}
/// The Russian alphabet Word's Russian formats count through.
const RUSSIAN: &str = "абвгдежзиклмнопрстуфхцчшщыэюя";
/// The Hebrew alphabet Word's `hebrew2` format counts through.
const HEBREW: &str = "אבגדהוזחטיכלמנסעפצקרשת";
/// The Thai alphabet Word's `thaiLetters` format counts through.
const THAI: &str = "กขคฆงจฉชซฌญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮ";
/// The Hindi vowels Word's `hindiVowels` format counts through.
const HINDI_VOWELS: &str = "अआइईउऊऋएऐओऔ";
/// The Hindi consonants Word's `hindiConsonants` format counts through.
const HINDI_CONSONANTS: &str = "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह";
/// The Arabic alphabetic sequence Word's `arabicAlpha` format counts through.
const ARABIC_ALPHA: &str = "أبتثجحخدذرزسشصضطظعغفقكلمنهوي";
/// The Arabic abjad sequence Word's `arabicAbjad` format counts through.
const ARABIC_ABJAD: &str = "أبجدهوزحطيكلمنسعفصقرشتثخذضظغ";
/// The Hebrew `hebrew2` counter: the alphabet, with a `ת` for each pass before the letter.
fn hebrew_letters(value: u64) -> Option<String> {
    if value == 0 {
        return None;
    }
    let span = u64::try_from(HEBREW.chars().count()).ok()?;
    let index = usize::try_from((value - 1) % span).ok()?;
    let letter = HEBREW.chars().nth(index)?;
    let passes = (value - 1) / span;
    let bound = vocabulary().engine.repeated_mark_max;
    let passes = usize::try_from(passes.min(bound)).ok()?;
    let mut out = "ת".repeat(passes);
    out.push(letter);
    Some(out)
}
/// A lettered counter over `alphabet`, repeating each letter once per pass as Word does.
fn sequence(value: u64, alphabet: &str) -> Option<String> {
    if value == 0 {
        return None;
    }
    let span = u64::try_from(alphabet.chars().count()).ok()?;
    let index = usize::try_from((value - 1) % span).ok()?;
    let letter = alphabet.chars().nth(index)?;
    Some(std::iter::repeat_n(letter, repeats(value, span)).collect())
}
/// The Hebrew numerals Word's `hebrew1` format writes, without the punctuation marks.
fn hebrew_numeral(value: u64) -> Option<String> {
    const FIFTEEN: u64 = 15;
    const SIXTEEN: u64 = 16;
    const HUNDREDS: &[&str] = &["", "ק", "ר", "ש", "ת", "תק", "תר", "תש", "תת", "תתק"];
    const TENS: &[&str] = &["", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ"];
    const ONES: &[&str] = &["", "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט"];
    if value == 0 {
        return Some("0".to_string());
    }
    let radix = u64::try_from(TENS.len()).ok()?;
    let hundred = radix.checked_mul(radix)?;
    let limit = hundred.checked_mul(radix)?.checked_sub(1)?;
    if value > limit {
        return None;
    }
    let rest = value % hundred;
    let tens_ones = match rest {
        FIFTEEN => "טו".to_string(),
        SIXTEEN => "טז".to_string(),
        _ => format!(
            "{}{}",
            TENS[usize::try_from(rest / radix).ok()?],
            ONES[usize::try_from(rest % radix).ok()?]
        ),
    };
    Some(format!(
        "{}{}",
        HUNDREDS[usize::try_from(value / hundred).ok()?],
        tens_ones
    ))
}

/// An ordinal: `1st`, `2nd`, `3rd`, `4th`, and the teens that end in `th`.
fn ordinal(value: u64) -> String {
    let suffix = match value % 100 {
        11..=13 => "th",
        _ => match value % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        },
    };
    format!("{value}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_formats_write_the_text_their_counter_states() {
        assert_eq!(format_counter(27, "upperLetter"), ("AA".to_string(), None));
        assert_eq!(format_counter(28, "lowerLetter"), ("bb".to_string(), None));
        assert_eq!(
            format_counter(12, "decimalFullWidth"),
            ("１２".to_string(), None)
        );
        assert_eq!(
            format_counter(1, "decimalEnclosedCircle"),
            ("①".to_string(), None)
        );
        assert_eq!(format_counter(2, "chicago"), ("†".to_string(), None));
        assert_eq!(
            format_counter(3, "cardinalText"),
            ("3".to_string(), Some("cardinalText".to_string()))
        );
        assert_eq!(format_counter(3, "russianLower"), ("в".to_string(), None));
        assert_eq!(format_counter(3, "russianUpper"), ("В".to_string(), None));
        assert_eq!(format_counter(3, "hebrew1"), ("ג".to_string(), None));
        assert_eq!(format_counter(3, "hebrew2"), ("ג".to_string(), None));
        assert_eq!(format_counter(15, "hebrew1"), ("טו".to_string(), None));
        assert_eq!(format_counter(23, "hebrew2"), ("תא".to_string(), None));
        assert_eq!(format_counter(1, "thaiLetters"), ("ก".to_string(), None));
        assert_eq!(format_counter(1, "hindiVowels"), ("अ".to_string(), None));
        assert_eq!(
            format_counter(1, "hindiConsonants"),
            ("क".to_string(), None)
        );
        assert_eq!(format_counter(1, "arabicAlpha"), ("أ".to_string(), None));
        assert_eq!(format_counter(1, "arabicAbjad"), ("أ".to_string(), None));
        assert_eq!(
            format_counter(1, "chineseCounting"),
            ("1".to_string(), Some("chineseCounting".to_string()))
        );
        assert_eq!(
            format_counter(21, "decimalEnclosedCircle"),
            ("21".to_string(), Some("decimalEnclosedCircle".to_string()))
        );
    }

    #[test]
    fn a_huge_counter_returns_a_bounded_repeated_mark() {
        let max = usize::try_from(vocabulary().engine.repeated_mark_max).expect("a small bound");
        assert_eq!(chicago(u64::MAX).chars().count(), max);
        assert_eq!(letters(u64::MAX).expect("letters").chars().count(), max);
    }

    #[test]
    fn page_labels_write_the_stated_formats_and_name_a_fallback() {
        assert_eq!(page_label(4, Some("decimal")).0, "4");
        assert_eq!(page_label(4, Some("upperRoman")).0, "IV");
        assert_eq!(page_label(4, Some("lowerRoman")).0, "iv");
        assert_eq!(page_label(27, Some("upperLetter")).0, "AA");
        assert_eq!(page_label(21, Some("ordinal")).0, "21st");
        assert_eq!(
            page_label(27, Some("chineseCounting")).1.as_deref(),
            Some("chineseCounting")
        );
    }
}
