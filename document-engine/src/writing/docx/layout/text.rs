//! How wide and how tall text is: the measurer the layout breaks lines and paginates with.
//!
//! # The data
//!
//! The tables beside the crate (`assets/docx-layout/`) are this project's own measurement of the
//! freely licensed font programs `assets/docx-layout/sources.json` records, reproducible from the
//! repository with the command that file states. `widths.json` states the Latin face's core widths,
//! its line height and its descent, one string per weight; `more_widths.json` states the characters
//! the core table does not; `arabic_widths.json` states the joined forms of the Arabic letters; and
//! `east_asian.json` states the East Asian fallback's line metrics. A table names the one face a
//! run with no face of its own is measured in, and, for every character that face cannot draw, the
//! fallback face that measured it, by index into the table's `fallback_fonts`.
//!
//! # The encoding
//!
//! A width is a number of thousandths of an em written in base-64 digits: two digits for a whole
//! thousandth in the core table, three for a tenth of a thousandth in the supplementary and Arabic
//! ones. `!` states no width, and `*` and two digits repeat the value before it. A supplementary
//! table's `fonts` string states, for every code point, the index of the fallback face that
//! measured it.
//!
//! # What a created document reaches
//!
//! A created document's runs name no font, so they measure in the one Latin face at the size the
//! paragraph's style chain states — ten points when neither the run nor the chain states one — and
//! bold is the only weight the runs reach, from the same face's bold string. East Asian characters
//! are measured in the East Asian fallback, whose line metrics are its own. The kerning and
//! ligature tables are never consulted: `measureTextWidthAsDrawn` is `measureTextWidth` whenever
//! the run asks for neither, and a created run asks for neither. Arabic letters are joined
//! whenever the face has an Arabic table, which it does, so a joined run is measured narrower than
//! the sum of its isolated letters.
//!
//! # No average width
//!
//! A character the tables state no width for is not given an average one: [`measure_text_width`]
//! answers nothing for it, so the layout stops. The page count and the contents numbers are then left
//! blank rather than filled in with a wrong number.
//!
//! # The characters that take no room
//!
//! A nonspacing mark and a default ignorable occupy no space by rule rather than by data: the
//! direction controls, the joiners, the deprecated formatting characters, the variation selectors
//! and the marks of every script take no room, so a document holding one gains no gap and does not
//! stop the layout. [`crate::font::unicode::takes_no_room`] is the one statement of that rule.
//!
//! # A face the engine does not carry
//!
//! A document that names a face other than the one this module measures in, or the East Asian
//! fallback, stops the layout ([`unknown_font`]) rather than being measured in an invented face.
//!
//! # Not ported
//!
//! The cloud-font list (`office-cloud-fonts.ts`), the font-file measurer and the kerning and
//! ligature tables are not read, because a created document cannot reach them: it names no font of
//! its own, embeds none, and states no kerning or ligature setting.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

// The invisible characters are the font layer's rule, not a list restated here.
use crate::font::unicode::takes_no_room;
// The two families a run with no face of its own is measured in: the font layer's, which the page
// view asks a set for, so the two halves cannot disagree about what "no face" means.
use crate::font::{
    DEFAULT_FAMILY as DEFAULT_FONT, FALLBACK_EAST_ASIAN_FAMILY as FALLBACK_EAST_ASIAN_FONT,
};

/// The size a run with no size of its own is measured at, in points.
const DEFAULT_SIZE: f64 = 10.0;

/// The thousandths of an em the width tables state a width in.
const THOUSANDTHS: f64 = 1000.0;

/// The distance between automatic tab stops, in points, from the layout constants data.
pub(crate) fn tab_stop() -> f64 {
    super::constants::value("TAB_STOP").expect("the layout data states the tab stop")
}

/// The digits the width tables are written in.
const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ+/";

/// A run's font, as the layout and the renderer read it: the face, its size, its weight and slant,
/// and the two settings that change how wide its characters are drawn.
#[derive(Clone, Debug, Default)]
pub(crate) struct Font {
    /// The face's name. An absent name is the default face.
    pub(crate) name: Option<String>,
    /// The size in points. An absent size is the default.
    pub(crate) size: Option<f64>,
    pub(crate) bold: bool,
    /// Whether the run is drawn slanted. The layout measures every run in the upright face's widths,
    /// so this changes no number here; the renderer draws the run with it.
    pub(crate) italic: bool,
    /// Letter spacing, in points, added to every character's own advance.
    pub(crate) character_spacing: f64,
    /// A character-scale percentage, as `w:w` states it: 100 draws text at its size.
    pub(crate) scale: f64,
    /// Whether the face is one of the East Asian faces, whose characters are an em or half an em wide
    /// and whose line metrics are their own.
    pub(crate) monospaced: bool,
}

impl Font {
    /// The face's name, or the default one.
    fn face(&self) -> &str {
        self.name.as_deref().unwrap_or(DEFAULT_FONT)
    }

    /// The size the run is measured at.
    pub(crate) fn size(&self) -> f64 {
        self.size.unwrap_or(DEFAULT_SIZE)
    }

    /// The character scale, as the fraction the reference multiplies by.
    fn scale_fraction(&self) -> f64 {
        if self.scale == 0.0 { 100.0 } else { self.scale }
    }
}

// ── the data ─────────────────────────────────────────────────────────────────────────────────────

/// The core width table, as the measurement command wrote it.
#[derive(Deserialize)]
struct WidthsData {
    ranges: Vec<[u32; 2]>,
    faces: Vec<FaceData>,
    fallback_fonts: Vec<FallbackFont>,
}

#[derive(Deserialize)]
struct FaceData {
    name: String,
    line_height: f64,
    descent: f64,
    regular: String,
    bold: String,
    /// The fallback face that measured each core-range character the face cannot draw, by
    /// [`Widths::index`], or `!` for one it draws itself.
    fonts: String,
}

/// The supplementary tables: the characters the core table does not state.
#[derive(Deserialize)]
struct MoreData {
    ranges: Vec<[u32; 2]>,
    faces: Vec<MoreFace>,
    fallback_fonts: Vec<FallbackFont>,
}

#[derive(Deserialize)]
struct MoreFace {
    name: String,
    classes: MoreClasses,
}

#[derive(Deserialize)]
struct MoreClasses {
    regular: MoreClass,
    bold: MoreClass,
}

#[derive(Deserialize)]
struct MoreClass {
    widths: String,
    fonts: String,
}

#[derive(Deserialize)]
struct FallbackFont {
    ascent: f64,
    descent: f64,
    gap: f64,
}

/// The Arabic tables: the letters and the ligatures Word joins, per face.
#[derive(Deserialize)]
struct ArabicData {
    letters: String,
    lam_alefs: String,
    faces: Vec<ArabicFace>,
}

#[derive(Deserialize)]
struct ArabicFace {
    /// The face's name, which the data states and the tables are checked against.
    name: String,
    regular: String,
    bold: String,
}

/// The East Asian fallback the layout measures Chinese, Japanese and Korean text in.
#[derive(Deserialize)]
struct EastAsianData {
    faces: Vec<EastAsianFace>,
}

#[derive(Deserialize)]
struct EastAsianFace {
    name: String,
    #[serde(rename = "lineHeight")]
    line_height: f64,
    descent: f64,
    #[serde(default)]
    monospaced: bool,
}

static EAST_ASIAN: LazyLock<EastAsianFace> = LazyLock::new(|| {
    let data: EastAsianData = serde_json::from_str(include_str!(
        "../../../../assets/docx-layout/east_asian.json"
    ))
    .expect("the East Asian face table is the measurement command's own output");
    one_face(data.faces, "the East Asian face table")
});

/// The East Asian face `name` names, or `None` for another face.
fn east_asian_face(name: &str) -> Option<&'static EastAsianFace> {
    EAST_ASIAN
        .name
        .eq_ignore_ascii_case(name)
        .then_some(&*EAST_ASIAN)
}

/// The one face a table states. The data is this project's own output, so a second face is a defect
/// in it rather than a caller's input.
fn one_face<T>(mut faces: Vec<T>, table: &str) -> T {
    assert_eq!(faces.len(), 1, "{table} states {} faces", faces.len());
    faces.pop().expect("a table states a face")
}

/// The face a run's East Asian text is drawn in: the reference's fallback, which is the one East
/// Asian face the table states.
pub(crate) fn east_asian_font(run: &Font) -> Font {
    Font {
        name: Some(FALLBACK_EAST_ASIAN_FONT.to_string()),
        monospaced: EAST_ASIAN.monospaced,
        ..run.clone()
    }
}

static WIDTHS: LazyLock<Widths> = LazyLock::new(|| {
    let data: WidthsData =
        serde_json::from_str(include_str!("../../../../assets/docx-layout/widths.json"))
            .expect("the width data is the measurement command's own output");
    let more: MoreData = serde_json::from_str(include_str!(
        "../../../../assets/docx-layout/more_widths.json"
    ))
    .expect("the supplementary width data is the measurement command's own output");
    let arabic: ArabicData = serde_json::from_str(include_str!(
        "../../../../assets/docx-layout/arabic_widths.json"
    ))
    .expect("the Arabic width data is the measurement command's own output");
    Widths::new(data, more, arabic)
});

/// The decoded tables: the one face's widths by code point, the supplementary ones, and the Arabic
/// ones.
struct Widths {
    index: HashMap<u32, usize>,
    more_index: HashMap<u32, usize>,
    face: Face,
    /// The faces the core table's characters the face cannot draw are measured in.
    core_fallback_fonts: Vec<FallbackFont>,
    /// The faces the supplementary table's characters are measured in.
    fallback_fonts: Vec<FallbackFont>,
    letters: String,
    lam_alefs: String,
}

/// The one face the tables state, decoded.
struct Face {
    name: String,
    line_height: f64,
    descent: f64,
    /// The core table's widths, by the index [`Widths::index`] states, one entry per weight.
    regular: Vec<Option<f64>>,
    bold: Vec<Option<f64>>,
    /// The fallback face that measured each core-range character, by [`Widths::index`].
    core_fonts: Vec<Option<usize>>,
    /// The supplementary tables, one per weight, decoded once.
    more: MoreStyles,
    /// The Arabic table, plain and bold, decoded once.
    arabic_regular: Vec<Option<f64>>,
    arabic_bold: Vec<Option<f64>>,
}

/// The supplementary face a character is drawn in, and its width there.
struct MoreDecoded {
    widths: Vec<Option<f64>>,
    fonts: Vec<Option<usize>>,
}

/// The supplementary tables, one per weight.
struct MoreStyles {
    regular: MoreDecoded,
    bold: MoreDecoded,
}

impl Face {
    /// The core table's widths in the run's weight.
    fn regular_or_bold(&self, bold: bool) -> &Vec<Option<f64>> {
        if bold { &self.bold } else { &self.regular }
    }
}

impl MoreStyles {
    /// The supplementary table the run's weight selects.
    fn class(&self, bold: bool) -> &MoreDecoded {
        if bold { &self.bold } else { &self.regular }
    }
}

impl Widths {
    fn new(data: WidthsData, more: MoreData, arabic: ArabicData) -> Self {
        let face_data = one_face(data.faces, "the core width table");
        let more_face = one_face(more.faces, "the supplementary width table");
        let arabic_face = one_face(arabic.faces, "the Arabic width table");
        // The three tables describe one face: a table that states another is a defect of the
        // measurement command, and measuring one face's widths against another's metrics would be
        // silently wrong.
        assert_eq!(
            more_face.name, face_data.name,
            "the supplementary width table states {}, not the core table's {}",
            more_face.name, face_data.name
        );
        assert_eq!(
            arabic_face.name, face_data.name,
            "the Arabic width table states {}, not the core table's {}",
            arabic_face.name, face_data.name
        );
        let index = data
            .ranges
            .iter()
            .flat_map(|[first, last]| *first..=*last)
            .enumerate()
            .map(|(at, code)| (code, at))
            .collect();
        let more_index = more
            .ranges
            .iter()
            .flat_map(|[first, last]| *first..=*last)
            .enumerate()
            .map(|(at, code)| (code, at))
            .collect();
        Self {
            index,
            more_index,
            face: Face {
                name: face_data.name,
                line_height: face_data.line_height,
                descent: face_data.descent,
                regular: decode(&face_data.regular),
                bold: decode(&face_data.bold),
                core_fonts: decode_tokens(&face_data.fonts, 1, |token| digit(token.as_bytes()[0])),
                more: MoreStyles::of(&more_face),
                arabic_regular: decode_arabic(&arabic_face.regular),
                arabic_bold: decode_arabic(&arabic_face.bold),
            },
            core_fallback_fonts: data.fallback_fonts,
            fallback_fonts: more.fallback_fonts,
            letters: arabic.letters,
            lam_alefs: arabic.lam_alefs,
        }
    }
}

impl MoreStyles {
    /// The supplementary tables a face states, decoded once.
    fn of(face: &MoreFace) -> Self {
        let class = |class: &MoreClass| MoreDecoded {
            widths: decode_tokens(&class.widths, 3, tenths),
            fonts: decode_tokens(&class.fonts, 1, |token| digit(token.as_bytes()[0])),
        };
        Self {
            regular: class(&face.classes.regular),
            bold: class(&face.classes.bold),
        }
    }
}

/// An Arabic table, decoded: three base-64 digits a tenth of a thousandth of an em.
fn decode_arabic(encoded: &str) -> Vec<Option<f64>> {
    decode_tokens(encoded, 3, tenths)
}

/// The value of one base-64 digit of a width string. The data states base-64 digits and nothing else,
/// so a byte that is not one is a defect in the data rather than a width.
fn digit(byte: u8) -> usize {
    DIGITS
        .iter()
        .position(|digit| *digit == byte)
        .unwrap_or_else(|| panic!("a width string holds {byte:#04x}, not a base-64 digit"))
}

/// Two base-64 digits' value.
fn two_digits(encoded: &[u8], at: usize) -> usize {
    let pair = encoded
        .get(at..at + 2)
        .unwrap_or_else(|| panic!("a width string ends inside a repeat count"));
    digit(pair[0]) * 64 + digit(pair[1])
}

/// Read a token string: tokens of `size` characters, `!` for no width, and `*` with two digits
/// repeating the value before it that many more times.
fn decode_tokens<T: Clone>(encoded: &str, size: usize, read: impl Fn(&str) -> T) -> Vec<Option<T>> {
    let bytes = encoded.as_bytes();
    let mut values = Vec::new();
    let mut last: Option<T> = None;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'*' {
            let count = two_digits(bytes, at + 1);
            values.extend(std::iter::repeat_n(last.clone(), count));
            at += 3;
        } else if bytes[at] == b'!' {
            last = None;
            values.push(None);
            at += 1;
        } else {
            last = Some(read(&encoded[at..(at + size).min(encoded.len())]));
            values.push(last.clone());
            at += size;
        }
    }
    values
}

/// Read a core face's widths: two base-64 digits a thousandth of an em.
#[expect(
    clippy::cast_precision_loss,
    reason = "a decoded width is a small whole number of thousandths of an em, exactly representable"
)]
fn decode(encoded: &str) -> Vec<Option<f64>> {
    decode_tokens(encoded, 2, |token| two_digits(token.as_bytes(), 0) as f64)
}

/// A three-digit token's width: tenths of a thousandth of an em, read as thousandths.
#[expect(
    clippy::cast_precision_loss,
    reason = "a decoded width is a small whole number of thousandths of an em, exactly representable"
)]
fn tenths(token: &str) -> f64 {
    (digit(token.as_bytes()[0]) as f64 * 4096.0 + two_digits(token.as_bytes(), 1) as f64) / 10.0
}

/// The number a table states for `character` in the weight `bold`, in thousandths of an em, with no
/// rule applied: the core table's, else the supplementary table's.
fn stated_by_table(face: &Face, bold: bool, more: &MoreDecoded, character: char) -> Option<f64> {
    let code = character as u32;
    if let Some(at) = WIDTHS.index.get(&code)
        && let Some(width) = face.regular_or_bold(bold).get(*at).copied().flatten()
    {
        return Some(width);
    }
    WIDTHS
        .more_index
        .get(&code)
        .and_then(|at| more.widths.get(*at).copied().flatten())
}

/// A character's width in thousandths of an em, or `None` when nothing measures it.
///
/// The order is the rule: a character that takes no room is zero, then the tables' stated numbers,
/// and a wide or half-width form is an em or half an em. A character none of those answer is not
/// given an average width: it has no width here.
fn stated_width(face: &Face, bold: bool, more: &MoreDecoded, character: char) -> Option<f64> {
    if takes_no_room(character) {
        return Some(0.0);
    }
    if let Some(width) = stated_by_table(face, bold, more, character) {
        return Some(width);
    }
    let code = character as u32;
    if is_wide(code) {
        return Some(THOUSANDTHS);
    }
    if is_half_width(code) {
        return Some(500.0);
    }
    None
}

/// The fallback face that measured `character`'s width in the weight `bold`, or `None` for one the
/// core face draws itself or that nothing states a width for: a core-range character the face cannot
/// draw is measured in one of the core table's fallbacks, and a supplementary one in the
/// supplementary table's.
fn fallback_font(character: char, bold: bool) -> Option<&'static FallbackFont> {
    let code = character as u32;
    WIDTHS
        .index
        .get(&code)
        .and_then(|at| WIDTHS.face.core_fonts.get(*at).copied().flatten())
        .and_then(|at| WIDTHS.core_fallback_fonts.get(at))
        .or_else(|| {
            WIDTHS
                .more_index
                .get(&code)
                .and_then(|at| {
                    WIDTHS
                        .face
                        .more
                        .class(bold)
                        .fonts
                        .get(*at)
                        .copied()
                        .flatten()
                })
                .and_then(|at| WIDTHS.fallback_fonts.get(at))
        })
}

/// The number the width tables state for `character` in the weight `bold`, in thousandths of an em,
/// with no rule applied: what the crate's tests hold the moves record's headings to.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub(crate) fn table_width(character: char, bold: bool) -> Option<f64> {
    stated_by_table(&WIDTHS.face, bold, WIDTHS.face.more.class(bold), character)
}

/// The number the Arabic table states for `character` in the joined `form` — isolated, final,
/// initial or medial, in that order — in the weight `bold`, in thousandths of an em: what the crate's
/// tests hold the moves record's Arabic heading to.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub(crate) fn arabic_width(character: char, form: usize, bold: bool) -> Option<f64> {
    let letter = WIDTHS
        .letters
        .chars()
        .position(|letter| letter == character)?;
    let table = if bold {
        &WIDTHS.face.arabic_bold
    } else {
        &WIDTHS.face.arabic_regular
    };
    table.get(form_index(letter, form)).copied().flatten()
}

/// The position of `letter`'s `form` in the Arabic table: four joined forms per letter, in the order
/// isolated, final, initial and medial.
fn form_index(letter: usize, form: usize) -> usize {
    letter * 4 + form
}

/// The width of a character of a monospaced East Asian face, in thousandths of an em: an em for
/// ideographs and the symbols of Japanese and Chinese, and half an em for the rest.
fn monospaced_width(character: char) -> f64 {
    let code = character as u32;
    if takes_no_room(character) {
        return 0.0;
    }
    if is_wide(code) || FULL_WIDTH_SYMBOLS.contains(&character) || (8592..=9983).contains(&code) {
        THOUSANDTHS
    } else {
        500.0
    }
}

/// The symbols a monospaced East Asian face draws a full em wide.
const FULL_WIDTH_SYMBOLS: &[char] = &[
    '§', '¨', '°', '±', '´', '¶', '×', '÷', '‐', '―', '‖', '‘', '’', '“', '”', '†', '‡', '‥', '…',
    '‰', '′', '″', '※', '℃', 'Å',
];

/// Whether a character is one Word draws an em wide: an ideograph, a full-width form, a Hangul
/// syllable or a compatibility ideograph.
fn is_wide(code: u32) -> bool {
    (4352..=4447).contains(&code)
        || (11904..=42191).contains(&code)
        || (44032..=55203).contains(&code)
        || (63744..=64255).contains(&code)
        || (65072..=65103).contains(&code)
        || (65280..=65376).contains(&code)
        || (65504..=65510).contains(&code)
        || code >= 127_744
}

/// Whether a character is a half-width form of a CJK one.
fn is_half_width(code: u32) -> bool {
    (65377..=65500).contains(&code)
}

// ── Arabic ───────────────────────────────────────────────────────────────────────────────────────

/// How a character joins the letters beside it: a dual-joining letter, a right-joining one, a
/// join-causing one, a transparent mark, or one of another script.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joining {
    Dual,
    Right,
    Cause,
    Transparent,
    Other,
}

fn joining_of(character: char) -> Joining {
    match character {
        '\u{0640}' | '\u{200D}' => Joining::Cause,
        '\u{200C}' | '\u{0621}' => Joining::Other,
        other if takes_no_room(other) => Joining::Transparent,
        other if "آأؤإاةدذرزوژ".contains(other) => Joining::Right,
        other if is_joined_letter(other) => Joining::Dual,
        _ => Joining::Other,
    }
}

/// Whether a character is one of Arabic's letters the widths have, or the tatweel.
fn is_joined_letter(character: char) -> bool {
    character == '\u{0640}' || WIDTHS.letters.contains(character)
}

/// The widths of the letters of text Word joins, by index, in thousandths of an em.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "an index into the text, stepped past the marks that join to the letter before it"
)]
fn joined_widths(characters: &[char], arabic: &[Option<f64>]) -> HashMap<usize, f64> {
    let joinings: Vec<Joining> = characters.iter().map(|c| joining_of(*c)).collect();
    let next_letter = |index: usize, step: isize| -> usize {
        let mut at = index as isize + step;
        while at >= 0
            && (at as usize) < joinings.len()
            && joinings[at as usize] == Joining::Transparent
        {
            at += step;
        }
        if at < 0 || at as usize >= joinings.len() {
            usize::MAX
        } else {
            at as usize
        }
    };
    // A joined form the table states no number for is left to the letter's own width: nothing here
    // invents one.
    let width = |at: usize| arabic.get(at).copied().flatten();
    let mut widths = HashMap::new();
    let ligatures = WIDTHS.letters.chars().count() * 4;
    for (index, character) in characters.iter().enumerate() {
        if !is_joined_letter(*character) {
            continue;
        }
        if *character == '\u{0640}' {
            if let Some(width) = width(ligatures + WIDTHS.lam_alefs.chars().count() * 2) {
                widths.insert(index, width);
            }
            continue;
        }
        let joining = joinings[index];
        let before = next_letter(index, -1);
        let after = next_letter(index, 1);
        let joins_before = matches!(joining, Joining::Dual | Joining::Right)
            && before != usize::MAX
            && matches!(joinings[before], Joining::Dual | Joining::Cause);
        let next = characters.get(after).copied();
        let alef = next
            .and_then(|next| WIDTHS.lam_alefs.chars().position(|c| c == next))
            .unwrap_or(usize::MAX);
        if *character == '\u{0644}' && alef != usize::MAX {
            // The alef is drawn inside the ligature, so it takes no room of its own.
            if let Some(width) = width(ligatures + alef * 2 + usize::from(joins_before)) {
                widths.insert(index, width);
                widths.insert(after, 0.0);
            }
            continue;
        }
        if widths.contains_key(&index) {
            continue;
        }
        let joins_after = joining == Joining::Dual
            && after != usize::MAX
            && matches!(
                joinings[after],
                Joining::Dual | Joining::Right | Joining::Cause
            );
        let form = match (joins_before, joins_after) {
            (true, true) => 3,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 0,
        };
        let Some(letter) = WIDTHS.letters.chars().position(|c| c == *character) else {
            continue;
        };
        if let Some(width) = width(form_index(letter, form)) {
            widths.insert(index, width);
        }
    }
    widths
}

// ── the measurer ─────────────────────────────────────────────────────────────────────────────────

/// How wide `text` is in `font`, in points, or `None` when a character of it has no stated width: the
/// layout stops rather than measuring it at a width nothing states. A tab moves to the next whole tab
/// stop, counted from the start of the line.
pub(crate) fn measure_text_width(text: &str, font: &Font, start: f64) -> Option<f64> {
    let face = &WIDTHS.face;
    let more = face.more.class(font.bold);
    let arabic = if font.bold {
        &face.arabic_bold
    } else {
        &face.arabic_regular
    };
    let size = font.size();
    let scale = font.scale_fraction();
    let characters: Vec<char> = text.chars().collect();
    let joined = characters
        .iter()
        .any(|character| is_joined_letter(*character))
        .then(|| joined_widths(&characters, arabic));
    let mut position = start;
    for (index, character) in characters.iter().enumerate() {
        if *character == '\t' {
            let stop = tab_stop();
            // The next whole tab stop, as the reference measures a tab.
            position = ((position / stop).floor() + 1.0) * stop;
            continue;
        }
        let width = if font.monospaced {
            monospaced_width(*character)
        } else {
            joined
                .as_ref()
                .and_then(|joined| joined.get(&index).copied())
                .or_else(|| stated_width(face, font.bold, more, *character))?
        };
        position += width * size * scale / 100_000.0 + font.character_spacing;
    }
    Some(position - start)
}

/// How tall a line of `font` is, in points.
pub(crate) fn measure_line_height(font: &Font) -> f64 {
    if let Some(face) = east_asian_face(font.face()) {
        return face.line_height * font.size() / THOUSANDTHS;
    }
    WIDTHS.face.line_height * font.size() / THOUSANDTHS
}

/// How far a line of `font` goes below its baseline, in points.
pub(crate) fn measure_descent(font: &Font) -> f64 {
    if let Some(face) = east_asian_face(font.face()) {
        return face.descent * font.size() / THOUSANDTHS;
    }
    WIDTHS.face.descent * font.size() / THOUSANDTHS
}

/// Whether the tables hold no widths for this face at all, so the layout stops rather than measuring
/// the run in a face the engine does not carry.
pub(crate) fn unknown_font(font: &Font) -> bool {
    let name = font.face();
    !(name.eq_ignore_ascii_case(&WIDTHS.face.name) || east_asian_face(name).is_some())
}

/// The line height of a run of text in `font`, where characters Word draws in another face make the
/// line taller. Undefined when the whole of it is drawn in the font's own face.
pub(crate) fn measure_text_height(text: &str, font: &Font) -> Option<f64> {
    if font.monospaced {
        // A monospaced East Asian face's line is its own, whatever the text.
        return None;
    }
    let size = font.size();
    let own = (
        measure_line_height(font) - measure_descent(font),
        measure_descent(font),
    );
    let mut tallest = own;
    let mut other = false;
    for character in text.chars() {
        if character.is_whitespace() || takes_no_room(character) {
            continue;
        }
        // The face that measured the character's width is the face the line is as tall as.
        let height = fallback_font(character, font.bold).map_or(own, |font| {
            (
                (font.ascent + font.gap) * size / THOUSANDTHS,
                font.descent * size / THOUSANDTHS,
            )
        });
        if height.0 > tallest.0 || height.1 > tallest.1 {
            other = true;
            tallest = (tallest.0.max(height.0), tallest.1.max(height.1));
        }
    }
    other.then_some(tallest.0 + tallest.1)
}

/// Whether the layout states a width for `character` in the weight `bold`: a table's, or one of the
/// rules' (a wide form, a half-width one, or no room at all). A character it does not is one that
/// stops the layout.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub(crate) fn states_width(character: char, bold: bool) -> bool {
    let face = &WIDTHS.face;
    stated_width(face, bold, face.more.class(bold), character).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_face_measures_a_created_documents_text() {
        // The reference's own measurement of a created document's text: Times New Roman at ten
        // points, because neither the run nor the style chain names a font.
        let font = Font::default();
        let width = measure_text_width("Hello world", &font, 0.0).expect("a stated width");
        assert!((width - 48.05).abs() < 1e-9);
        assert!((measure_line_height(&font) - 11.499_023_437_5).abs() < 1e-9);
    }

    #[test]
    fn a_joined_arabic_run_is_narrower_than_its_letters_alone() {
        // The property the Arabic case's first check reads: Word joins the letters, and the joined
        // forms are narrower than the sum of the isolated advances. The face is the one a created
        // document's runs are measured in — Times New Roman, because a created run names no font —
        // and it has an Arabic table, so the join is what the measurer sees.
        let font = Font::default();
        let joined = measure_text_width("بب", &font, 0.0).expect("a stated width");
        let separate = measure_text_width("ب", &font, 0.0).expect("a stated width") * 2.0;
        assert!(
            joined < separate,
            "{joined} is not narrower than {separate}"
        );
    }

    #[test]
    fn a_tab_moves_to_the_next_whole_stop() {
        // The tab stop the layout data states, not a literal: 36 points by default.
        let font = Font::default();
        let from_zero = measure_text_width("\t", &font, 0.0).expect("a tab is a stated stop");
        assert!((from_zero - tab_stop()).abs() < 1e-9, "{from_zero}");
        let from_ten = measure_text_width("\t", &font, 10.0).expect("a tab is a stated stop");
        assert!((from_ten - (tab_stop() - 10.0)).abs() < 1e-9, "{from_ten}");
    }

    #[test]
    fn a_character_nothing_measures_is_not_measured() {
        // U+2186 has no glyph in any program the tables were measured from, so it has no stated
        // width: the layout stops rather than taking an average one.
        let font = Font::default();
        assert_eq!(measure_text_width("\u{2186}", &font, 0.0), None);
        assert!(measure_text_width("Hello", &font, 0.0).is_some());
    }

    #[test]
    fn a_character_that_takes_no_room_gains_no_width() {
        // A direction control and a deprecated formatting character are default ignorables: the font
        // layer's rule makes them occupy no space, so they add no gap and are not a stop.
        let font = Font::default();
        let plain = measure_text_width("ab", &font, 0.0).expect("a stated width");
        for invisible in ['\u{200E}', '\u{206A}'] {
            let alone = invisible.to_string();
            let width = measure_text_width(&alone, &font, 0.0).expect("a stated width");
            assert!(width.abs() < 1e-9, "{invisible:?} takes {width}");
            let between = format!("a{invisible}b");
            let width = measure_text_width(&between, &font, 0.0).expect("a stated width");
            assert!((width - plain).abs() < 1e-9, "{invisible:?} adds {width}");
        }
    }

    #[test]
    fn a_face_the_engine_does_not_carry_is_unknown() {
        let calibri = Font {
            name: Some("Calibri".to_string()),
            ..Font::default()
        };
        assert!(unknown_font(&calibri));
        assert!(!unknown_font(&Font::default()));
    }
}
