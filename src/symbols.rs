//! The legacy symbol faces: the table that maps a Wingdings, Wingdings 2, Wingdings 3, Webdings or
//! Symbol code to the character the face draws.
//!
//! The table is the crate's own copy of Unicode's mapping data; a code is a slot of the face, either
//! its own byte below 0x100 or the private-use code 0xF000 + slot some documents state. A target in
//! the private-use area has no drawn character and answers `None`, so the caller draws a box and
//! names the code.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::font::name::fold_face;

/// The embedded table of the five legacy symbol faces.
const TABLE: &str = include_str!("../assets/symbols/table.json");
/// The uppercase hexadecimal digits a slot key is written in.
const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// The legacy symbol faces' mapping table.
#[derive(Deserialize)]
pub struct Symbols {
    /// Each canonical face's slot-to-target map, keyed by two-digit uppercase hexadecimal slot.
    faces: BTreeMap<String, BTreeMap<String, String>>,
    /// Each canonical family's folded name, built once so a lookup folds only the queried name.
    #[serde(skip)]
    keys: BTreeMap<String, String>,
}

impl Symbols {
    /// The canonical family name of `face`, or `None` when it is not one of the five legacy faces.
    #[must_use]
    pub fn family(&self, face: &str) -> Option<&str> {
        let key = fold_face(face);
        self.keys.get(&key).map(String::as_str)
    }

    /// Whether `face` is one of the five legacy symbol faces.
    #[must_use]
    pub fn is_face(&self, face: &str) -> bool {
        self.family(face).is_some()
    }

    /// The character `face` draws for `code`, or `None` when the face, the slot or the target names
    /// no drawn character.
    ///
    /// `code` is either a slot below 0x100 or its private-use spelling 0xF000..=0xF0FF. A target in
    /// the private-use area has no drawn character and falls to the box rule.
    #[must_use]
    pub fn map(&self, face: &str, code: u16) -> Option<char> {
        let family = self.family(face)?;
        self.map_family(family, code)
    }

    /// The character canonical `family` draws for `code`.
    pub(crate) fn map_family(&self, family: &str, code: u16) -> Option<char> {
        let slot = slot(code)?;
        let key = [HEX[usize::from(slot >> 4)], HEX[usize::from(slot & 0x0F)]];
        let target = self
            .faces
            .get(family)?
            .get(std::str::from_utf8(&key).ok()?)?;
        let value = u32::from_str_radix(target, 16).ok()?;
        if (0xE000..=0xF8FF).contains(&value) {
            return None;
        }
        char::from_u32(value)
    }

    /// The symbol slot a character of run or cell text states, or `None` when it is ordinary text.
    #[must_use]
    pub fn character_code(&self, character: char) -> Option<u16> {
        character_code_impl(character)
    }
    /// The text a run drawn in `face` reads as when the table already knows its canonical `family`.
    #[must_use]
    pub fn reading_run_family(&self, face: &str, family: &str, text: &str) -> String {
        self.reading_run_in(face, Some(family), text)
    }

    /// The text a run drawn in `face` reads as when the table already knows its canonical `family`,
    /// with the face spelling inside each unknown-symbol mark folded for comparison.
    #[must_use]
    pub fn comparison_run_family(&self, face: &str, family: &str, text: &str) -> String {
        self.reading_run_with(face, Some(family), text, true)
    }

    /// The unknown-symbol mark for `face` and `code`, with the face spelling folded for comparison.
    #[must_use]
    pub fn folded_mark(&self, face: &str, code: &str) -> String {
        mark_display(&self.face_key(face), code)
    }

    pub(crate) fn reading_run_in(&self, face: &str, family: Option<&str>, text: &str) -> String {
        self.reading_run_with(face, family, text, false)
    }

    fn reading_run_with(&self, face: &str, family: Option<&str>, text: &str, fold: bool) -> String {
        let display = face_display(face);
        let mark_face = if fold {
            self.face_key(&display)
        } else {
            display
        };
        let mut out = String::with_capacity(text.len());
        for character in text.chars() {
            match character_code_impl(character) {
                Some(code) => {
                    if let Some(mapped) = family.and_then(|family| self.map_family(family, code)) {
                        out.push(mapped);
                    } else {
                        let printed = printed_code(Some(code));
                        out.push_str(&mark_display(&mark_face, &printed));
                    }
                }
                None => out.push(character),
            }
        }
        out
    }

    /// The five canonical family names the table states.
    pub fn faces(&self) -> impl Iterator<Item = &str> + '_ {
        self.faces.keys().map(String::as_str)
    }

    /// A face's comparison key: its table family when the table knows it, else its own folded name.
    #[must_use]
    pub fn face_key(&self, face: &str) -> String {
        fold_face(self.family(face).unwrap_or(face))
    }
}

/// The embedded table, parsed once.
///
/// # Panics
///
/// The embedded file is part of this crate, so a table that does not parse is a defect here, never
/// caller input.
#[must_use]
pub fn symbols() -> &'static Symbols {
    static SYMBOLS: OnceLock<Symbols> = OnceLock::new();
    SYMBOLS.get_or_init(|| {
        let mut table: Symbols = serde_json::from_str(TABLE)
            .expect("the embedded symbol table must be a valid statement of the legacy faces");
        table.keys = table
            .faces
            .keys()
            .map(|family| (fold_face(family), family.clone()))
            .collect();
        table
    })
}

/// What a `w:rFonts` states about a legacy symbol face: a symbol face, or an ordinary face that
/// overrides an inherited one.
#[derive(Clone)]
pub(crate) enum FaceStatement {
    Ordinary,
    Symbol(String),
}

/// The statement a `w:rFonts` makes from its attributes: `None` when it states no face at all.
pub(crate) fn rfonts_statement<'a>(
    mut attr: impl FnMut(&str) -> Option<&'a str>,
) -> Option<FaceStatement> {
    let stated = DOCX_FONT_SLOTS.iter().any(|(name, theme)| {
        attr(name).is_some_and(|value| !value.trim().is_empty())
            || attr(theme).is_some_and(|value| !value.trim().is_empty())
    });
    stated.then(
        || match first_symbol_face(DOCX_FONT_SLOTS.iter().map(|(name, _)| attr(name))) {
            Some(face) => FaceStatement::Symbol(face),
            None => FaceStatement::Ordinary,
        },
    )
}

/// The slot `code` states, or `None` when it names neither a low slot nor its private-use spelling.
pub(crate) fn slot(code: u16) -> Option<u8> {
    if code < 0x100 {
        u8::try_from(code).ok()
    } else if (0xF000..=0xF0FF).contains(&code) {
        u8::try_from(code - 0xF000).ok()
    } else {
        None
    }
}

/// The Word font attributes in slot order, with the theme reference each may carry instead.
const DOCX_FONT_SLOTS: [(&str, &str); 4] = [
    ("w:ascii", "w:asciiTheme"),
    ("w:hAnsi", "w:hAnsiTheme"),
    ("w:eastAsia", "w:eastAsiaTheme"),
    ("w:cs", "w:cstheme"),
];

/// The first legacy symbol face among `names`, in the order the document states them.
fn first_symbol_face<'a>(names: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    names
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|face| !face.is_empty() && symbols().is_face(face))
        .map(str::to_owned)
}

/// The 16-bit code a `w:sym` `w:char` states, hex with an optional `0x` prefix.
pub(crate) fn parse_sym_code(value: Option<&str>) -> Option<u16> {
    let value = value?.trim();
    let hex = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);
    u16::from_str_radix(hex, 16).ok()
}

fn character_code_impl(character: char) -> Option<u16> {
    if character.is_control() || character == '\u{AD}' {
        return None;
    }
    let code = u16::try_from(u32::from(character)).ok()?;
    slot(code).map(|_| code)
}

/// The private-use character a document states for `slot`.
pub(crate) fn slot_char(slot: u8) -> char {
    char::from_u32(0xF000 + u32::from(slot)).expect("a symbol slot is a Unicode scalar value")
}

/// A face name as a printed sentence carries it: trimmed, its control characters folded and its
/// length bounded, or `?` when the document names none.
pub(crate) fn face_display(face: &str) -> String {
    let trimmed = face.trim();
    if trimmed.is_empty() {
        "?".to_string()
    } else {
        let max = crate::vocabulary::vocabulary().engine.part_fault_chars_max;
        crate::support::truncate(&crate::support::sentence_value(trimmed.to_string()), max)
    }
}

/// The code a mark prints for an unknown symbol: four uppercase hexadecimal digits, or `?` when the
/// document states no readable code.
pub(crate) fn printed_code(code: Option<u16>) -> String {
    code.map_or_else(|| "?".to_string(), |code| format!("{code:04X}"))
}

/// The displayed face and printed code of an unknown symbol, from the document's face and stored
/// code.
pub(crate) fn mark_parts(face: &str, code: Option<u16>) -> (String, String) {
    (face_display(face), printed_code(code))
}

/// The sentence an unknown symbol code is named with, for the face `face` and the stored 16-bit
/// `code`.
pub(crate) fn mark(face: &str, code: u16) -> String {
    let (face, code) = mark_parts(face, Some(code));
    mark_display(&face, &code)
}

/// The mark for a symbol element whose code is missing or unreadable.
pub(crate) fn mark_missing(face: &str) -> String {
    let (face, code) = mark_parts(face, None);
    mark_display(&face, &code)
}

/// The unknown-symbol mark for an already folded face name and printed code.
pub(crate) fn mark_display(face: &str, code: &str) -> String {
    crate::vocabulary::vocabulary()
        .marks
        .format("symbol_unknown", &[("face", face), ("code", code)])
}

/// The text one stored 16-bit symbol code reads as: the character the face maps it to, an ordinary
/// character outside the slot domain, or the mark naming an unknown code.
pub(crate) fn reading_text(face: &str, code: Option<u16>) -> String {
    let table = symbols();
    let family = table.family(face);
    let Some(code) = code else {
        return mark_missing(face);
    };
    if slot(code).is_some() {
        if let Some(character) = family.and_then(|family| table.map_family(family, code)) {
            return character.to_string();
        }
        return mark(face, code);
    }
    char::from_u32(u32::from(code))
        .map_or_else(|| mark_missing(face), |character| character.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_name_folds_to_its_canonical_family() {
        let table = symbols();
        assert_eq!(table.family("Wingdings-Regular"), Some("Wingdings"));
        assert_eq!(table.family("Wing-dings"), Some("Wingdings"));
        assert_eq!(table.family("ABCDEF+Wingdings2"), Some("Wingdings 2"));
        assert_eq!(table.family("Wingdings 3"), Some("Wingdings 3"));
        assert_eq!(table.family("Symbol"), Some("Symbol"));
        assert_eq!(table.family("Apple Symbols"), None);
        assert_eq!(table.family("Noto Sans Symbols"), None);
    }

    #[test]
    fn a_soft_hyphen_and_a_control_are_not_symbol_slots() {
        let table = symbols();
        assert_eq!(table.character_code('\u{AD}'), None);
        assert_eq!(table.character_code('\n'), None);
        assert_eq!(table.character_code('\u{FC}'), Some(0xFC));
    }

    #[test]
    fn a_code_maps_through_its_slot_and_a_private_use_target_has_no_character() {
        let table = symbols();
        assert_eq!(table.map("Wingdings", 0xF0), Some('\u{21E8}'));
        assert_eq!(table.map("Wingdings", 0xF0F0), Some('\u{21E8}'));
        assert_eq!(table.map("Symbol", 0x6D), Some('\u{3BC}'));
        assert_eq!(table.map("Symbol", 0xF06D), Some('\u{3BC}'));
        assert_eq!(table.map("Symbol", 0x60), None);
        assert_eq!(table.map("Wingdings", 0x00), None);
    }
}
