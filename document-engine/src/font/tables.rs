//! The bounded reads every table is parsed with, and the three tables that state what a face is
//! called, how heavy it is, whether it is slanted, and what embedding its vendor permits.
//!
//! An sfnt is a directory of tables and a table is a run of big-endian fields at fixed offsets, so
//! reading one is arithmetic on offsets and nothing else. Every read here answers `None` past the
//! end of the bytes it is given instead of indexing them: a font is not the crate's asset — a
//! document supplies it — and the containment boundary catches a panic, not a wrong answer.
//!
//! `name`, `OS/2` and `post` are read here because they answer the same three questions of any face
//! and say nothing about outlines. A face whose `name` table is missing or unreadable is not
//! refused: it states no names, and [`Face`](super::Face) falls back to the PostScript name and then
//! to the empty string.

use super::FontError;
use crate::vocabulary::vocabulary;
use std::ops::Range;

/// The bytes of one sfnt table record: tag, checksum, offset and length.
const RECORD: usize = 16;
/// The bytes before the first record: the version, the table count and the search parameters.
const DIRECTORY: usize = 12;
/// The bytes of one `name` record: platform, encoding, language, name id, length and offset.
const NAME_RECORD: usize = 12;
/// Where the `name` table's records start, after its format, count and string offset.
const NAME_HEADER: usize = 6;

/// A big-endian `u8` at `at`.
pub(super) fn u8_at(data: &[u8], at: usize) -> Option<u8> {
    data.get(at).copied()
}

/// A big-endian `u16` at `at`.
pub(super) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(at..at.saturating_add(2))?.try_into().ok()?;
    Some(u16::from_be_bytes(bytes))
}

/// A big-endian `i16` at `at`.
pub(super) fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(u16::cast_signed)
}

/// A big-endian `u32` at `at`.
pub(super) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(at..at.saturating_add(4))?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

/// A big-endian 24-bit number at `at`, which is the width a character map's variation sequences
/// state a code point in.
pub(super) fn u24_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes: [u8; 3] = data.get(at..at.saturating_add(3))?.try_into().ok()?;
    Some(u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]))
}

/// A four-byte tag at `at`.
pub(super) fn tag_at(data: &[u8], at: usize) -> Option<[u8; 4]> {
    data.get(at..at.saturating_add(4))?.try_into().ok()
}

/// One table's record in an sfnt directory: its tag and where its bytes sit in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Table {
    pub(super) tag: [u8; 4],
    pub(super) offset: usize,
    pub(super) length: usize,
}

/// The tables the sfnt at `offset` states, in the order its directory states them.
///
/// A record whose bytes do not lie in the file is refused here rather than at every later read: the
/// directory is the one place that states where a table is, so a table past its file is a fact about
/// the file and not about the table.
///
/// A record's offset is counted from the start of the file — the file a standalone font is, and the
/// collection a member of one is — so it is read as it stands rather than from `offset`. That is the
/// format's own statement: a collection's members share one file, and a table two of them state is
/// one table.
pub(super) fn directory(bytes: &[u8], offset: usize) -> Result<Vec<Table>, FontError> {
    let count = usize::from(
        u16_at(bytes, offset.saturating_add(4))
            .ok_or(FontError::Malformed("the table directory is truncated"))?,
    );
    let bound = vocabulary().render.face_tables_max;
    if count > bound {
        return Err(FontError::Bound {
            what: "tables",
            bound,
        });
    }
    let mut tables = Vec::with_capacity(count);
    for index in 0..count {
        let at = offset
            .saturating_add(DIRECTORY)
            .saturating_add(RECORD.saturating_mul(index));
        let record = bytes
            .get(at..at.saturating_add(RECORD))
            .ok_or(FontError::Malformed("the table directory is truncated"))?;
        let tag =
            tag_at(record, 0).ok_or(FontError::Malformed("the table directory is truncated"))?;
        let start = usize::try_from(u32_at(record, 8).unwrap_or(0)).unwrap_or(usize::MAX);
        let length = usize::try_from(u32_at(record, 12).unwrap_or(0)).unwrap_or(usize::MAX);
        if bytes.get(start..start.saturating_add(length)).is_none() {
            return Err(FontError::Malformed("a table states bytes past the file"));
        }
        tables.push(Table {
            tag,
            offset: start,
            length,
        });
    }
    Ok(tables)
}

/// The range of `bytes` the table `tag` names, or `None` when the face does not state it or states
/// it past the file's end.
pub(super) fn range(bytes: &[u8], tables: &[Table], tag: [u8; 4]) -> Option<Range<usize>> {
    let table = tables.iter().find(|table| table.tag == tag)?;
    let end = table.offset.saturating_add(table.length);
    (end <= bytes.len()).then_some(table.offset..end)
}

/// The bytes of the table `tag` names, or `None` when the face does not state it.
pub(super) fn find<'a>(bytes: &'a [u8], tables: &[Table], tag: [u8; 4]) -> Option<&'a [u8]> {
    bytes.get(range(bytes, tables, tag)?)
}

/// The names a face states about itself, as its `name` table gives them.
#[derive(Default)]
pub(super) struct Names {
    pub(super) family: String,
    pub(super) subfamily: String,
    pub(super) postscript: String,
    /// The program's own version string, which the layout data's record states for every program it
    /// measures.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) version: String,
}

/// The name ids read: the family, the subfamily and the PostScript name.
const WANTED: [u16; 3] = [1, 2, 6];

/// The name id a program states its own version at.
#[cfg(any(test, feature = "test-support"))]
const VERSION_ID: u16 = 5;

/// Whether a record scoring `score` beats the one held for its name id.
fn better(best: Option<&(u8, String)>, score: u8) -> bool {
    best.is_none_or(|(seen, _)| score > *seen)
}

/// The names `table` states, one per id, taking the best record the table holds for each.
pub(super) fn names(table: &[u8]) -> Names {
    let count = u16_at(table, 2).unwrap_or(0);
    let storage = usize::from(u16_at(table, 4).unwrap_or(0));
    let mut best: [Option<(u8, String)>; 3] = [None, None, None];
    #[cfg(any(test, feature = "test-support"))]
    let mut version: Option<(u8, String)> = None;
    for index in 0..count {
        let at = NAME_HEADER.saturating_add(NAME_RECORD.saturating_mul(usize::from(index)));
        let id = u16_at(table, at.saturating_add(6)).unwrap_or(0);
        let platform = u16_at(table, at).unwrap_or(0);
        let encoding = u16_at(table, at.saturating_add(2)).unwrap_or(0);
        let language = u16_at(table, at.saturating_add(4)).unwrap_or(0);
        let length = usize::from(u16_at(table, at.saturating_add(8)).unwrap_or(0));
        let offset = usize::from(u16_at(table, at.saturating_add(10)).unwrap_or(0));
        let start = storage.saturating_add(offset);
        let Some(bytes) = table.get(start..start.saturating_add(length)) else {
            continue;
        };
        let score = score(platform, encoding, language);
        #[cfg(any(test, feature = "test-support"))]
        if id == VERSION_ID {
            if better(version.as_ref(), score) {
                version = Some((score, decode(platform, bytes)));
            }
            continue;
        }
        let Some(slot) = WANTED.iter().position(|wanted| *wanted == id) else {
            continue;
        };
        if !better(best[slot].as_ref(), score) {
            continue;
        }
        best[slot] = Some((score, decode(platform, bytes)));
    }
    let mut names = Names::default();
    let mut take = |slot: usize| best[slot].take().map_or_default(|(_, name)| name);
    names.family = take(0);
    names.subfamily = take(1);
    names.postscript = take(2);
    #[cfg(any(test, feature = "test-support"))]
    {
        names.version = version.map_or_default(|(_, version)| version);
    }
    names
}

/// How good a `name` record is for its id: a Windows Unicode record is the format's own statement of
/// the name and an English one the one a reader shows, while a Macintosh record is the last resort.
fn score(platform: u16, encoding: u16, language: u16) -> u8 {
    match platform {
        3 if encoding == 1 || encoding == 10 => {
            if language == 0x0409 {
                3
            } else {
                2
            }
        }
        3 | 0 => 1,
        _ => 0,
    }
}

/// The characters a `name` record states: UTF-16BE on every platform but the Macintosh's, whose
/// records state MacRoman.
fn decode(platform: u16, bytes: &[u8]) -> String {
    if platform == 1 {
        return bytes.iter().map(|byte| mac_roman(*byte)).collect();
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

/// The character a MacRoman byte states: ASCII below 0x80, and the Macintosh's own repertoire above
/// it, which is neither Latin-1 nor Windows-1252.
fn mac_roman(byte: u8) -> char {
    const HIGH: [char; 128] = [
        'Ä', 'Å', 'Ç', 'É', 'Ñ', 'Ö', 'Ü', 'á', 'à', 'â', 'ä', 'ã', 'å', 'ç', 'é', 'è', 'ê', 'ë',
        'í', 'ì', 'î', 'ï', 'ñ', 'ó', 'ò', 'ô', 'ö', 'õ', 'ú', 'ù', 'û', 'ü', '†', '°', '¢', '£',
        '§', '•', '¶', 'ß', '®', '©', '™', '´', '¨', '≠', 'Æ', 'Ø', '∞', '±', '≤', '≥', '¥', 'µ',
        '∂', '∑', '∏', 'π', '∫', 'ª', 'º', 'Ω', 'æ', 'ø', '¿', '¡', '¬', '√', 'ƒ', '≈', '∆', '«',
        '»', '…', '\u{a0}', 'À', 'Ã', 'Õ', 'Œ', 'œ', '–', '—', '“', '”', '‘', '’', '÷', '◊', 'ÿ',
        'Ÿ', '⁄', '€', '‹', '›', 'ﬁ', 'ﬂ', '‡', '·', '‚', '„', '‰', 'Â', 'Ê', 'Á', 'Ë', 'È', 'Í',
        'Î', 'Ï', 'Ì', 'Ó', 'Ô', '\u{f8ff}', 'Ò', 'Ú', 'Û', 'Ù', 'ı', 'ˆ', '˜', '¯', '˘', '˙', '˚',
        '¸', '˝', '˛', 'ˇ',
    ];
    if byte < 0x80 {
        return char::from(byte);
    }
    HIGH.get(usize::from(byte - 0x80))
        .copied()
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// What `OS/2` states about a face's weight and posture, and the vertical metrics it may state.
pub(super) struct Os2 {
    /// `fsSelection`: bit 0 states italic and bit 5 bold.
    pub(super) selection: u16,
    /// `fsType`: the embedding permissions the face's vendor grants.
    pub(super) fs_type: u16,
    pub(super) typo_ascender: i16,
    pub(super) typo_descender: i16,
    pub(super) x_height: Option<i16>,
    pub(super) cap_height: Option<i16>,
}

/// `fsSelection`'s italic bit.
const SELECTION_ITALIC: u16 = 0x0001;
/// `fsSelection`'s bold bit.
const SELECTION_BOLD: u16 = 0x0020;

impl Os2 {
    /// Whether `fsSelection` states the face is slanted.
    pub(super) fn italic(&self) -> bool {
        self.selection & SELECTION_ITALIC != 0
    }

    /// Whether `fsSelection` states the face is bold.
    pub(super) fn bold(&self) -> bool {
        self.selection & SELECTION_BOLD != 0
    }
}

/// The weight, posture and embedding permission `table` states. The vertical metrics are read when
/// the table is long enough to state them: `sTypoAscender` and its neighbours are version 1 fields,
/// and the x height and cap height are version 2's.
pub(super) fn os2(table: &[u8]) -> Os2 {
    Os2 {
        selection: u16_at(table, 62).unwrap_or(0),
        fs_type: u16_at(table, 8).unwrap_or(0),
        typo_ascender: i16_at(table, 68).unwrap_or(0),
        typo_descender: i16_at(table, 70).unwrap_or(0),
        x_height: i16_at(table, 86),
        cap_height: i16_at(table, 88),
    }
}

/// What `post` states about a face's posture.
pub(super) struct Post {
    /// The italic angle in 16.16 fixed point: nonzero for a slanted face.
    pub(super) italic_angle: i32,
}

/// The posture `table` states. `post` is optional, and a face that states none is upright.
pub(super) fn post(table: &[u8]) -> Post {
    Post {
        italic_angle: u32_at(table, 4).map_or(0, u32::cast_signed),
    }
}
