//! The containers a font file arrives in, and the two obfuscated forms a package wraps one in.
//!
//! An sfnt states its version first: `0x00010000` for TrueType outlines, `OTTO` for CFF outlines, and
//! the two older spellings `true` and `typ1`, which are TrueType. `0x00020000` is a CFF2-flavoured
//! sfnt, which is refused by name — the CFF2 charstring format is a different program from the one
//! [`Cff`](super::Cff) reads and subsets, and a subsetter for it is a second decoder rather than a
//! flag.
//!
//! A collection (`ttcf`) states its version, how many faces it holds and where each one starts, and
//! every member is a whole sfnt at its own offset. Its count is a `u32`, so it is read as one, and
//! it is bounded by the vocabulary, because a document states the file and a header can claim
//! sixty-five thousand faces of nothing. A member's table offsets are counted from the start of the
//! file rather than from the member's own — which is what a standalone font's are too, its start
//! being the file's — so the directory is read the same way in both.
//!
//! The last two forms are not containers this parser opens: Word and PowerPoint store a font with
//! its first bytes XORed with a key the package states, so the bytes are not an sfnt until they are
//! put back. [`FaceFile::deobfuscate`] restores a Word-embedded font, whose first 32 bytes are
//! covered; [`FaceFile::deobfuscate_fntdata`] restores a presentation's, whose whole program is. The
//! key is the package's GUID, reversed byte by byte with each byte's nibbles swapped — the GUID as
//! the package writes its fields, little-endian.
//!
//! WOFF, WOFF2 and EOT are refused by name. A document does not state them — each is a delivery
//! wrapper rather than a font — and opening one would be a second decoder (a decompressor, a
//! brotli stream, a table directory rewritten) beside the sfnt reader this layer is.
//!
//! # The writer
//!
//! [`assemble`] is the one writer of an sfnt this crate has: it states the directory, aligns the
//! tables and writes `head.checksumAdjustment` last, so a program this engine produces and one it
//! reads are the same shape. [`truetype`] and [`cff`] lay a glyph set out in it — the `glyf`/`loca`
//! records or the CFF charstrings, beside the `head`, `hhea`, `hmtx` and `maxp` a reader needs — and
//! [`blank`] assembles the two empty glyphs a page answers with when nothing may be drawn, which is
//! also the program a survey answers a composite font with so that every one of its codes falls back
//! to the index the picture will draw at. Every count and offset is refused rather than clamped: a
//! program too large for the `u16` its own tables state is `None`, never a table that addresses the
//! wrong glyphs.

use std::collections::HashMap;
use std::sync::Arc;

use super::Face;
use super::FontError;
use super::tables::u32_at;
use crate::vocabulary::vocabulary;

/// A TrueType sfnt's version.
pub(crate) const TRUETYPE: u32 = 0x0001_0000;
/// A CFF-flavoured sfnt's version.
pub(crate) const OTTO: u32 = 0x4F54_544F;
/// A CFF2-flavoured sfnt's version.
pub(super) const CFF2: u32 = 0x0002_0000;
/// The version the two older TrueType spellings state: `true`.
pub(super) const TRUE: u32 = 0x7472_7565;
/// The version the two older TrueType spellings state: `typ1`.
pub(super) const TYP1: u32 = 0x7479_7031;
/// A collection's version.
pub(super) const TTCF: u32 = 0x7474_6366;
/// WOFF's version.
pub(super) const WOFF: u32 = 0x774F_4646;
/// WOFF2's version.
pub(super) const WOFF2: u32 = 0x774F_4632;

/// The bytes a Word-embedded font has obfuscated.
const WORD_BYTES: usize = 32;
/// The bytes of a font key: a GUID.
const KEY: usize = 16;

/// One font file: the container it states and the faces it holds.
pub(crate) struct FaceFile;

impl FaceFile {
    /// The faces `bytes` states: one for a plain sfnt, one per member for a collection.
    pub(crate) fn parse(bytes: &Arc<[u8]>) -> Result<Vec<Face>, FontError> {
        let bound = vocabulary().render.face_bytes_max;
        if bytes.len() > bound {
            return Err(FontError::Bound {
                what: "bytes",
                bound,
            });
        }
        Self::offsets(bytes)?
            .into_iter()
            .map(|offset| Face::parse(Arc::clone(bytes), offset))
            .collect()
    }

    /// Where the faces `bytes` states start, without parsing one of them: [`Self::offsets_by`] with
    /// the file in hand.
    pub(crate) fn offsets(bytes: &[u8]) -> Result<Vec<usize>, FontError> {
        Self::offsets_by(
            |at| u32_at(bytes, at),
            u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        )
    }

    /// Where the faces a file states start, from a reader of its big-endian `u32`s and the file's
    /// length: the same answer as [`Self::offsets`] without the file in hand, which is what a scan
    /// reads to know whether a file is a font at all and how many faces it holds.
    pub(crate) fn offsets_by(
        mut read: impl FnMut(usize) -> Option<u32>,
        len: u64,
    ) -> Result<Vec<usize>, FontError> {
        let version = read(0).ok_or(FontError::Malformed(
            "the file is shorter than a font's first four bytes",
        ))?;
        match version {
            TRUETYPE | OTTO | TRUE | TYP1 => Ok(vec![0]),
            CFF2 => Err(FontError::Form("CFF2")),
            TTCF => collection(&mut read),
            WOFF => Err(FontError::Form("WOFF")),
            WOFF2 => Err(FontError::Form("WOFF2")),
            // EOT states no version: its first four bytes are its own length, little-endian, which
            // is how a file that is one is told from a file that is nothing.
            _ if usize::try_from(version.swap_bytes())
                .is_ok_and(|length| u64::try_from(length).is_ok_and(|length| length == len)) =>
            {
                Err(FontError::Form("EOT"))
            }
            _ => Err(FontError::Form("not a font")),
        }
    }

    /// The bytes of a Word-embedded font: the first 32 bytes XORed with the key the package's GUID
    /// makes, and the rest as they stand.
    pub(crate) fn deobfuscate(bytes: &[u8], guid: &[u8; KEY]) -> Vec<u8> {
        let mut font = bytes.to_vec();
        let key = xor_key(guid);
        for (index, byte) in font.iter_mut().take(WORD_BYTES).enumerate() {
            if let Some(&mask) = key.get(index % KEY) {
                *byte ^= mask;
            }
        }
        font
    }

    /// The bytes of a presentation's embedded font (`fntdata`), whose whole program is XORed with the
    /// same key rather than its first 32 bytes.
    pub(crate) fn deobfuscate_fntdata(bytes: &[u8], guid: &[u8; KEY]) -> Vec<u8> {
        let mut font = bytes.to_vec();
        let key = xor_key(guid);
        for (index, byte) in font.iter_mut().enumerate() {
            if let Some(&mask) = key.get(index % KEY) {
                *byte ^= mask;
            }
        }
        font
    }
}

/// The XOR key a GUID makes: its sixteen bytes in reverse order, each byte's nibbles swapped.
fn xor_key(guid: &[u8; KEY]) -> [u8; KEY] {
    let mut key = [0_u8; KEY];
    for (index, byte) in guid.iter().rev().enumerate() {
        if let Some(slot) = key.get_mut(index) {
            *slot = byte.rotate_left(4);
        }
    }
    key
}

/// The offsets of the faces a collection states, one per member at its own offset.
///
/// A collection's header is the tag, the version, a `u32` count and one `u32` offset per member —
/// the same width in both versions, which differ only in whether a digital signature follows the
/// offsets. The count is a `u32`, so a file of sixty-five thousand members states one; the bound the
/// vocabulary sets is what keeps a header of nothing from asking for that many parses.
fn collection(read: &mut impl FnMut(usize) -> Option<u32>) -> Result<Vec<usize>, FontError> {
    let version = read(4).ok_or(FontError::Malformed("the collection header is truncated"))?;
    if !matches!(version, TRUETYPE | CFF2) {
        return Err(FontError::Form(
            "a collection version this engine does not read",
        ));
    }
    let count =
        usize::try_from(read(8).ok_or(FontError::Malformed("the collection header is truncated"))?)
            .map_err(|_| FontError::Malformed("a face count past the file"))?;
    let bound = vocabulary().render.collection_faces_max;
    if count > bound {
        return Err(FontError::Bound {
            what: "faces",
            bound,
        });
    }
    let mut offsets = Vec::with_capacity(count);
    for index in 0..count {
        let at = 12 + 4 * index;
        let offset = read(at).ok_or(FontError::Malformed(
            "the collection's face offsets are truncated",
        ))?;
        let offset = usize::try_from(offset)
            .map_err(|_| FontError::Malformed("a face offset past the file"))?;
        offsets.push(offset);
    }
    Ok(offsets)
}

/// The bytes of one sfnt table record: tag, checksum, offset and length.
const RECORD: usize = 16;
/// Tables and glyphs are aligned to this many bytes.
const ALIGN: usize = 4;
/// One `hmtx` entry, and one 32-bit word.
const WORD: usize = 4;
/// The first table's offset: the offset table and one record per table.
const DIRECTORY: usize = 12;

/// The sfnt program `version` and `tables` make: the directory, the tables, and `head`'s adjustment.
///
/// The one writer of an sfnt this crate has, so a program it produces and a program it reads are the
/// same shape: the directory states each table's checksum and offset, the tables are aligned, and
/// `head.checksumAdjustment` is written last over the file the tables make. `None` when a count or an
/// offset does not fit the field that states it, which the caller refuses rather than clamping into a
/// directory that addresses the wrong bytes.
pub(crate) fn assemble(version: u32, mut tables: Vec<([u8; 4], Vec<u8>)>) -> Option<Vec<u8>> {
    tables.sort_by_key(|table| table.0);
    let count = u16::try_from(tables.len()).ok()?;
    let record = u16::try_from(RECORD).expect("an sfnt record is sixteen bytes");
    // The offset table's search parameters, as the format states them: the largest power of two not
    // above the table count, and the bytes left over after that many records. An empty list states
    // zeroes rather than underflowing.
    let (search_range, entry_selector, range_shift) = match count.checked_ilog2() {
        Some(log) => {
            let power = 1_u16 << log;
            let search = power.checked_mul(record)?;
            (
                search,
                u16::try_from(log).expect("a log2 of a table count fits a u16"),
                count.checked_mul(record)?.checked_sub(search)?,
            )
        }
        None => (0, 0, 0),
    };

    let mut offsets = Vec::with_capacity(tables.len());
    let mut at = DIRECTORY + RECORD * tables.len();
    for (_, data) in &tables {
        offsets.push(u32::try_from(at).ok()?);
        at = (at + data.len()).next_multiple_of(ALIGN);
    }

    let mut program = Vec::with_capacity(at);
    program.extend_from_slice(&version.to_be_bytes());
    program.extend_from_slice(&count.to_be_bytes());
    program.extend_from_slice(&search_range.to_be_bytes());
    program.extend_from_slice(&entry_selector.to_be_bytes());
    program.extend_from_slice(&range_shift.to_be_bytes());
    for ((tag, data), &offset) in tables.iter().zip(&offsets) {
        program.extend_from_slice(tag);
        program.extend_from_slice(&checksum(data).to_be_bytes());
        program.extend_from_slice(&offset.to_be_bytes());
        program.extend_from_slice(&u32::try_from(data.len()).ok()?.to_be_bytes());
    }
    for ((_, data), &offset) in tables.iter().zip(&offsets) {
        program.resize(usize::try_from(offset).ok()?, 0);
        program.extend_from_slice(data);
    }
    program.resize(at, 0);

    // `head.checksumAdjustment` is what makes the whole program sum to the magic constant: the sum
    // of every word, with the field still zero, subtracted from it.
    if let Some(index) = tables.iter().position(|(tag, _)| tag == b"head") {
        let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&program));
        let at = usize::try_from(offsets[index]).ok()? + 8;
        if let Some(field) = program.get_mut(at..at + WORD) {
            field.copy_from_slice(&adjustment.to_be_bytes());
        }
    }
    Some(program)
}

/// A table's checksum: its bytes as big-endian words, summed, the last word zero-padded.
pub(crate) fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0_u32;
    for word in data.chunks(WORD) {
        let mut bytes = [0_u8; WORD];
        bytes[..word.len()].copy_from_slice(word);
        sum = sum.wrapping_add(u32::from_be_bytes(bytes));
    }
    sum
}

/// The bytes of `head` a program copies.
const HEAD: usize = 54;
/// The bytes of `hhea` a program copies.
const HHEA: usize = 36;
/// The bytes of `maxp` a `glyf` program copies.
const MAXP: usize = 32;
/// The bytes of `maxp` a CFF program states.
const MAXP_CFF: usize = 6;

/// The `glyf` and `loca` the glyphs `order` make, each composite's component ids rewritten to the
/// id `cids` gives the component. `None` when the outlines pass the `u32` a location states, which
/// is refused rather than clamped into a `loca` that addresses the wrong glyph.
fn glyf(face: &Face, order: &[u16], cids: &HashMap<u16, u16>) -> Option<(Vec<u8>, Vec<u32>)> {
    let mut glyf = Vec::new();
    let mut locations = Vec::with_capacity(order.len() + 1);
    locations.push(0_u32);
    for &glyph in order {
        let data = face.glyph_data(glyph);
        if face.is_composite(glyph) {
            let mut rewritten = data.to_vec();
            for component in face.components(glyph) {
                let cid = cids.get(&component.glyph).copied().unwrap_or(0);
                if let Some(field) = rewritten.get_mut(component.at..component.at + 2) {
                    field.copy_from_slice(&cid.to_be_bytes());
                }
            }
            glyf.extend_from_slice(&rewritten);
        } else {
            glyf.extend_from_slice(data);
        }
        glyf.resize(glyf.len().next_multiple_of(ALIGN), 0);
        locations.push(u32::try_from(glyf.len()).ok()?);
    }
    Some((glyf, locations))
}

/// The face's `head`, with `indexToLocFormat` stating the long offsets a `glyf` program writes and
/// the adjustment zeroed so the assembler can state it.
fn head(face: &Face, long_loca: bool) -> Vec<u8> {
    let mut head = face.table(*b"head").unwrap_or_default().to_vec();
    head.resize(HEAD, 0);
    head[8..12].fill(0);
    if long_loca {
        head[50..52].copy_from_slice(&1_i16.to_be_bytes());
    }
    head
}

/// The face's `hhea`, stating the metrics the program carries.
fn hhea(face: &Face, count: u16) -> Vec<u8> {
    let mut hhea = face.table(*b"hhea").unwrap_or_default().to_vec();
    hhea.resize(HHEA, 0);
    hhea[34..36].copy_from_slice(&count.to_be_bytes());
    hhea
}

/// The face's `maxp`, stating the glyphs the program carries and padded to [`MAXP`].
fn maxp(face: &Face, count: u16) -> Vec<u8> {
    let mut maxp = face.table(*b"maxp").unwrap_or_default().to_vec();
    maxp.resize(MAXP, 0);
    maxp[4..6].copy_from_slice(&count.to_be_bytes());
    maxp
}

/// The advance and left side bearing of every glyph the program carries.
fn hmtx(face: &Face, order: &[u16]) -> Vec<u8> {
    let mut hmtx = Vec::with_capacity(order.len() * WORD);
    for &glyph in order {
        let (advance, lsb) = face.metric(glyph);
        hmtx.extend_from_slice(&advance.to_be_bytes());
        hmtx.extend_from_slice(&lsb.to_be_bytes());
    }
    hmtx
}

/// A `glyf` program of `order`, with the hinting tables when the face states them: the one shape a
/// subset of a face and a pass program are both assembled in.
///
/// `count` is how many glyphs the program states, which is `order`'s own length: the caller has
/// already checked that it fits the `u16` every table that states a count states it in. `None` when
/// the directory or a table's own length does not fit the field that states it.
pub(crate) fn truetype(
    face: &Face,
    order: &[u16],
    count: u16,
    cids: &HashMap<u16, u16>,
    hinting: bool,
) -> Option<Vec<u8>> {
    let (glyf, locations) = glyf(face, order, cids)?;
    let mut loca = Vec::with_capacity(locations.len() * WORD);
    for offset in &locations {
        loca.extend_from_slice(&offset.to_be_bytes());
    }
    let mut tables = vec![
        (*b"glyf", glyf),
        (*b"head", head(face, true)),
        (*b"hhea", hhea(face, count)),
        (*b"hmtx", hmtx(face, order)),
        (*b"loca", loca),
        (*b"maxp", maxp(face, count)),
    ];
    if hinting {
        for tag in [b"cvt ", b"fpgm", b"prep"] {
            if let Some(data) = face.table(*tag) {
                tables.push((*tag, data.to_vec()));
            }
        }
    }
    assemble(TRUETYPE, tables)
}

/// The `maxp` a CFF program states: version 0.5, which is the glyph count and nothing else.
///
/// A CFF face's own `maxp` states the TrueType metrics a CFF outline has no use for, so truncating
/// one to this length would leave a version-1.0 table six bytes long — a malformed program rather
/// than a smaller one. The table is therefore written rather than copied.
fn maxp_cff(count: u16) -> Vec<u8> {
    let mut maxp = vec![0_u8; MAXP_CFF];
    maxp[0..4].copy_from_slice(&0x0000_5000_u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&count.to_be_bytes());
    maxp
}

/// A CFF program of `order`'s charstrings, inside the sfnt a page can address.
pub(crate) fn cff(face: &Face, order: &[u16], count: u16, program: Vec<u8>) -> Option<Vec<u8>> {
    let tables = vec![
        (*b"CFF ", program),
        (*b"head", head(face, false)),
        (*b"hhea", hhea(face, count)),
        (*b"hmtx", hmtx(face, order)),
        (*b"maxp", maxp_cff(count)),
    ];
    assemble(OTTO, tables)
}

/// A program that draws nothing: two empty glyphs, no character map, and the metrics a font must
/// state.
///
/// A font the file does not embed is answered by the renderer with one program for every one of its
/// codes, so a page whose codes must draw nothing — a font whose characters no face places, or one
/// whose face could not be read — is answered with this rather than with the renderer's own face. Its
/// two glyphs are empty, so every code it answers draws nothing; and because it states no character
/// map, the renderer falls back to the code's own glyph number for every one of them, which is the
/// index a survey reads the code's own fallback from.
pub(super) fn blank() -> Vec<u8> {
    // The two glyphs it states: the missing one and one empty glyph beside it, so a code that falls
    // back to index one draws nothing as well. Any code past them falls outside the program's own
    // glyphs, which draws nothing too.
    let glyphs = 2_usize;
    // `head`: version, the em, no box, and the long `loca` this program writes.
    let mut head = vec![0_u8; HEAD];
    head[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5_u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000_u16.to_be_bytes());
    head[50..52].copy_from_slice(&1_i16.to_be_bytes());
    // `hhea`: version, the vertical metrics and the two advances the program states.
    let mut hhea = vec![0_u8; HHEA];
    hhea[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&800_i16.to_be_bytes());
    hhea[6..8].copy_from_slice(&(-200_i16).to_be_bytes());
    hhea[34..36].copy_from_slice(&2_u16.to_be_bytes());
    // `maxp`: version and the glyphs.
    let mut maxp = vec![0_u8; MAXP];
    maxp[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&2_u16.to_be_bytes());
    assemble(
        TRUETYPE,
        vec![
            (*b"glyf", Vec::new()),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", vec![0; glyphs * WORD]),
            (*b"loca", vec![0; (glyphs + 1) * WORD]),
            (*b"maxp", maxp),
        ],
    )
    .expect("six tables and two glyphs fit an sfnt")
}
