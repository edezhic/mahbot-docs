//! The CFF table: the program a CFF-flavoured sfnt draws with, and the subset a produced PDF
//! embeds.
//!
//! A CFF is a header and a run of INDEXes — the name, the Top DICT, the strings, the global subrs,
//! the charstrings — with the charset, the encoding, the private dict and, for a CID-keyed font,
//! the FDArray and FDSelect reached through offsets the Top DICT states. Each glyph's outline is a
//! charstring: a program for the format's own stack machine, which draws through the global and
//! local subroutines by number. This parser reads the structure and never runs a charstring: a
//! glyph draws something when its charstring is not empty, and what it draws is the rasteriser's
//! business, not the file layer's.
//!
//! Metrics do not come from here. A CFF-flavoured sfnt still states `head`, `hhea`, `hmtx` and
//! `maxp`, so [`Face`](super::Face) reads a glyph's advance and the em from those tables whichever
//! outline format the face uses.
//!
//! [`Cff::subset`] writes a bare CFF program — not an sfnt — carrying exactly the glyphs a caller
//! names, in the order it names them. A bare program is the smaller form and the one a PDF states
//! for a `/Subtype /CIDFontType0C` font file. The global and local subroutines are shared by every
//! charstring in the font and are small, so they are carried verbatim and their numbering is
//! preserved; the private dict that holds a font's local subrs is carried with them as one run, so
//! the dict's own `Subrs` offset stays valid and neither is re-encoded. The charset is rewritten as
//! format 0 — a CID-keyed font's entry is the glyph's own index in the subset, which is the CID a
//! produced PDF draws it with, and a name-keyed font's is the SID its original charset states — and
//! the FDSelect as format 3, both of which state every glyph one by one; the Top DICT and each Font
//! DICT are re-encoded with their offsets moved. A non-CID font stays non-CID and
//! keeps the encoding it states; a CID-keyed font keeps its Font DICTs and the subrs they name.
//!
//! Every count and offset is checked against the bytes present, and every read is bounded: a CFF
//! arrives inside a document, so it is not trusted. Nothing here recurses.

use super::FontError;
use super::Glyph;
use super::box_ring;
use super::tables::{u8_at, u16_at};
use crate::vocabulary::vocabulary;

/// The Top DICT operator that states the charset's offset.
const OP_CHARSET: u16 = 15;
/// The Top DICT operator that states the encoding's offset.
const OP_ENCODING: u16 = 16;
/// The Top DICT operator that states the charstrings' offset.
const OP_CHARSTRINGS: u16 = 17;
/// The Top DICT and Font DICT operator that states a private dict's size and offset.
const OP_PRIVATE: u16 = 18;
/// The private dict operator that states its local subrs' offset.
const OP_SUBRS: u16 = 19;
/// The escaped Top DICT operator `ROS`, which states that the font is CID-keyed.
const OP_ROS: u16 = 0x0c1e;
/// The escaped Top DICT operator that states the Font DICT INDEX's offset.
const OP_FDARRAY: u16 = 0x0c24;
/// The escaped Top DICT operator that states the FDSelect's offset.
const OP_FDSELECT: u16 = 0x0c25;

/// A CFF table, parsed.
pub(crate) struct Cff {
    /// The font's header, verbatim.
    header: Vec<u8>,
    /// The Name INDEX, verbatim.
    names: Vec<u8>,
    /// The String INDEX, verbatim: the strings the charsets' SIDs name.
    strings: Vec<u8>,
    /// The Global Subr INDEX, verbatim.
    global_subrs: Vec<u8>,
    /// The Top DICT's entries, in the order the font states them.
    top: Dict,
    /// The SID or CID of every glyph after the missing one, from the charset.
    charset: Vec<u16>,
    /// The encoding the font states at an offset, verbatim, or `None` when it names a standard one.
    encoding: Option<Vec<u8>>,
    /// Every glyph's charstring, in glyph order.
    charstrings: Vec<Vec<u8>>,
    /// The private dict and the local subrs it states, as one run.
    private: Option<Vec<u8>>,
    /// Each Font DICT of a CID-keyed font, with the private run it states.
    fds: Vec<FontDict>,
    /// The Font DICT each glyph draws with, from the FDSelect.
    select: Vec<u8>,
    /// Whether the Top DICT states `ROS`.
    cid: bool,
}

/// One Font DICT of a CID-keyed font, and the private dict it states.
struct FontDict {
    dict: Dict,
    private: Option<Vec<u8>>,
}

/// A DICT's entries, in the order it states them.
type Dict = Vec<Entry>;

/// One entry of a DICT: its operator and the operands it states.
#[derive(Clone)]
struct Entry {
    /// The operator: its own byte, or `0x0c00 | second` for an escaped one.
    operator: u16,
    operands: Vec<Operand>,
}

/// One DICT operand: an integer, or a real or fixed-point number kept as the font encodes it.
#[derive(Clone)]
enum Operand {
    Integer(i32),
    /// A number nothing this layer reads: its bytes are kept and written back as stated rather than
    /// decoded and re-encoded.
    Stated(Vec<u8>),
}

impl Cff {
    /// The CFF table `data` states.
    pub(crate) fn parse(data: &[u8]) -> Result<Self, FontError> {
        let header_size =
            usize::from(u8_at(data, 2).ok_or(FontError::Malformed("the CFF header is truncated"))?);
        let header = data
            .get(..header_size)
            .ok_or(FontError::Malformed("the CFF header is truncated"))?
            .to_vec();
        let names_at = header_size;
        let (_, after) =
            index(data, names_at).ok_or(FontError::Malformed("the CFF name index is truncated"))?;
        let names = data.get(names_at..after).unwrap_or_default().to_vec();
        let (top_items, after) = index(data, after)
            .ok_or(FontError::Malformed("the CFF top dict index is truncated"))?;
        let top = dict(top_items.first().map_or(&[], Vec::as_slice));
        let strings_at = after;
        let (_, after) = index(data, strings_at)
            .ok_or(FontError::Malformed("the CFF string index is truncated"))?;
        let strings = data.get(strings_at..after).unwrap_or_default().to_vec();
        let subrs_at = after;
        let (_, after) = index(data, subrs_at).ok_or(FontError::Malformed(
            "the CFF global subr index is truncated",
        ))?;
        let global_subrs = data.get(subrs_at..after).unwrap_or_default().to_vec();

        let charstrings_at = offset(&top, OP_CHARSTRINGS).ok_or(FontError::Malformed(
            "the CFF top dict states no charstrings",
        ))?;
        let (charstrings, _) = index(data, charstrings_at)
            .ok_or(FontError::Malformed("the CFF charstrings are truncated"))?;
        let bound = vocabulary().render.face_glyphs_max;
        if charstrings.len() > bound {
            return Err(FontError::Bound {
                what: "glyphs",
                bound,
            });
        }
        let glyphs = u16::try_from(charstrings.len()).unwrap_or(u16::MAX);

        // The charset states the SID — or, in a CID-keyed font, the CID — of every glyph after the
        // missing one; a font that states none states the identity, which is the format's default.
        let charset = match offset(&top, OP_CHARSET) {
            Some(at) => charset(data, at, glyphs)
                .ok_or(FontError::Malformed("the CFF charset is truncated"))?,
            None => (1..glyphs).collect(),
        };
        // An encoding of 0 or 1 names a standard one, which the subset keeps as the number it
        // states; anything else is a table at that offset, which it carries.
        let encoding = match offset(&top, OP_ENCODING) {
            Some(at) if at > 1 => Some(
                encoding(data, at).ok_or(FontError::Malformed("the CFF encoding is truncated"))?,
            ),
            _ => None,
        };
        let private = private_dict(data, &top);
        let cid = entry(&top, OP_ROS).is_some();
        let (fds, select) = if cid {
            let array_at = offset(&top, OP_FDARRAY)
                .ok_or(FontError::Malformed("the CFF states no font dict index"))?;
            let (items, _) = index(data, array_at)
                .ok_or(FontError::Malformed("the CFF font dict index is truncated"))?;
            let fds = items
                .iter()
                .map(|item| {
                    let dict = dict(item);
                    let private = private_dict(data, &dict);
                    FontDict { dict, private }
                })
                .collect();
            let select_at = offset(&top, OP_FDSELECT)
                .ok_or(FontError::Malformed("the CFF states no fdselect"))?;
            let select = fd_select(data, select_at, glyphs)
                .ok_or(FontError::Malformed("the CFF fdselect is truncated"))?;
            (fds, select)
        } else {
            (Vec::new(), Vec::new())
        };

        Ok(Self {
            header,
            names,
            strings,
            global_subrs,
            top,
            charset,
            encoding,
            charstrings,
            private,
            fds,
            select,
            cid,
        })
    }

    /// A glyph's charstring, empty when the font does not describe the glyph.
    pub(crate) fn charstring(&self, glyph: u16) -> &[u8] {
        self.charstrings
            .get(usize::from(glyph))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether the glyph draws anything: a charstring of no bytes draws nothing.
    pub(crate) fn glyph_has_outline(&self, glyph: u16) -> bool {
        !self.charstring(glyph).is_empty()
    }

    /// Whether the font is CID-keyed, whose embedded form is a CID font program.
    pub(crate) fn is_cid(&self) -> bool {
        self.cid
    }

    /// The bare CFF program carrying `glyphs`, in the order they are stated.
    ///
    /// The caller puts the missing glyph first, as the `glyf` subsetter does: the charset and the
    /// FDSelect state every glyph after it. This is the program a produced PDF states as
    /// `/FontFile3` for a CFF face, where a `glyf` face's subset is an sfnt. `None` when a glyph count
    /// does not fit the `u16` the charset or the FDSelect states it in, which is refused rather than
    /// clamped into a program that addresses the wrong glyph.
    pub(crate) fn subset(&self, glyphs: &[Glyph], units_per_em: u16) -> Option<Vec<u8>> {
        self.subset_of(glyphs, units_per_em, true)
    }

    /// The bare CFF program carrying `glyphs` with every glyph named `.notdef`.
    ///
    /// This is the form a pass program takes: a reader addresses it by index alone, so a glyph name
    /// must not take it anywhere. A name-keyed font keeps no name at all here, which is what makes the
    /// index the renderer falls back to the only thing that decides what a code draws.
    pub(crate) fn subset_nameless(&self, glyphs: &[Glyph], units_per_em: u16) -> Option<Vec<u8>> {
        self.subset_of(glyphs, units_per_em, false)
    }

    /// The bare CFF program carrying `glyphs`, with the names of a name-keyed font kept or dropped.
    fn subset_of(&self, glyphs: &[Glyph], units_per_em: u16, named: bool) -> Option<Vec<u8>> {
        // A box the engine draws has no charstring of the face's: its own is written here.
        let boxes: Vec<Vec<u8>> = glyphs
            .iter()
            .map(|glyph| match glyph {
                Glyph::Face(_) => Vec::new(),
                Glyph::Box(advance) => box_charstring(units_per_em, *advance),
            })
            .collect();
        let charstrings: Vec<&[u8]> = glyphs
            .iter()
            .zip(&boxes)
            .map(|(glyph, boxed)| match glyph {
                Glyph::Face(glyph) => self.charstring(*glyph),
                Glyph::Box(_) => boxed,
            })
            .collect();
        let charstrings = index_bytes(&charstrings);
        let charset = self.subset_charset(glyphs, named)?;
        let fd_select = if self.is_cid() {
            Some(self.subset_fd_select(glyphs)?)
        } else {
            None
        };

        // Where every section after the Top DICT lands is the Top DICT's own encoded length plus the
        // sizes of what comes before it, and each of those offsets is an operand whose encoding
        // width depends on its value. The layout is therefore solved by repeating it with the length
        // the last pass produced; it settles in a pass or two, because an offset only moves by the
        // width it itself gained.
        let mut top_len = 0;
        let mut assembled = self.assemble(top_len, &charstrings, &charset, fd_select.as_deref());
        for _ in 0..16 {
            let length = assembled.0.len();
            if length == top_len {
                break;
            }
            top_len = length;
            assembled = self.assemble(top_len, &charstrings, &charset, fd_select.as_deref());
        }
        Some(assembled.1)
    }

    /// The subset's encoded Top DICT and the program it makes, for a Top DICT of `top_len` bytes.
    fn assemble(
        &self,
        top_len: usize,
        charstrings: &[u8],
        charset: &[u8],
        fd_select: Option<&[u8]>,
    ) -> (Vec<u8>, Vec<u8>) {
        let mut at = self.header.len()
            + self.names.len()
            + index_size(top_len)
            + self.strings.len()
            + self.global_subrs.len();
        let charset_at = at;
        at += charset.len();
        let encoding_at = self.encoding.as_ref().map(|encoding| {
            let here = at;
            at += encoding.len();
            here
        });
        let select_at = fd_select.map(|select| {
            let here = at;
            at += select.len();
            here
        });
        let charstrings_at = at;
        at += charstrings.len();
        let private_at = self.private.as_ref().map(|private| {
            let here = at;
            at += private.len();
            here
        });
        let mut fd_privates_at = Vec::with_capacity(self.fds.len());
        for fd in &self.fds {
            fd_privates_at.push(at);
            at += fd.private.as_ref().map_or(0, Vec::len);
        }
        let array_at = at;

        // Each Font DICT states its own private dict by size and offset; only the offset moves.
        let fds: Vec<Vec<u8>> = self
            .fds
            .iter()
            .zip(&fd_privates_at)
            .map(|(fd, &private_at)| {
                let mut dict = fd.dict.clone();
                if let Some(size) = operand(&fd.dict, OP_PRIVATE, 0) {
                    set(&mut dict, OP_PRIVATE, operands(size, private_at));
                }
                encode(&dict)
            })
            .collect();
        let fd_array: Vec<&[u8]> = fds.iter().map(Vec::as_slice).collect();
        let fd_array = index_bytes(&fd_array);

        let mut top = self.top.clone();
        set(&mut top, OP_CHARSTRINGS, operands_at(charstrings_at));
        set(&mut top, OP_CHARSET, operands_at(charset_at));
        if let Some(encoding_at) = encoding_at {
            set(&mut top, OP_ENCODING, operands_at(encoding_at));
        }
        if let Some(select_at) = select_at {
            set(&mut top, OP_FDSELECT, operands_at(select_at));
        }
        if self.is_cid() {
            set(&mut top, OP_FDARRAY, operands_at(array_at));
        }
        if let (Some(private), Some(private_at)) = (&self.private, private_at) {
            let size = operand(&self.top, OP_PRIVATE, 0)
                .unwrap_or(i32::try_from(private.len()).unwrap_or(i32::MAX));
            set(&mut top, OP_PRIVATE, operands(size, private_at));
        }
        let top = encode(&top);

        let mut program = Vec::with_capacity(array_at + fd_array.len());
        program.extend_from_slice(&self.header);
        program.extend_from_slice(&self.names);
        program.extend_from_slice(&index_bytes(&[&top]));
        program.extend_from_slice(&self.strings);
        program.extend_from_slice(&self.global_subrs);
        program.extend_from_slice(charset);
        if let Some(encoding) = &self.encoding {
            program.extend_from_slice(encoding);
        }
        if let Some(select) = fd_select {
            program.extend_from_slice(select);
        }
        program.extend_from_slice(charstrings);
        if let Some(private) = &self.private {
            program.extend_from_slice(private);
        }
        for fd in &self.fds {
            if let Some(private) = &fd.private {
                program.extend_from_slice(private);
            }
        }
        if self.is_cid() {
            program.extend_from_slice(&fd_array);
        }
        (top, program)
    }

    /// The charset of the subset, as format 0: one entry per glyph after the missing one.
    ///
    /// A CID-keyed font's entry is the glyph's own index in the subset, because that is the CID a
    /// produced PDF draws it with: the file's `/W` array, its `/ToUnicode` map and its Identity-H
    /// codes are all indexed by the subset's own order, and a charset that stated the original CIDs
    /// would send a reader to a glyph the subset does not carry. A name-keyed font keeps the SIDs its
    /// original charset states, which name the glyphs rather than number them, unless `named` is
    /// false: then every entry is `.notdef`, so no name leads anywhere. `None` when a glyph's index
    /// does not fit the `u16` an entry states.
    fn subset_charset(&self, glyphs: &[Glyph], named: bool) -> Option<Vec<u8>> {
        let mut charset = Vec::with_capacity(1 + 2 * glyphs.len());
        charset.push(0);
        for (index, &source) in glyphs.iter().enumerate().skip(1) {
            let entry = if self.is_cid() {
                u16::try_from(index).ok()?
            } else if named {
                match source {
                    Glyph::Face(glyph) => usize::from(glyph)
                        .checked_sub(1)
                        .and_then(|index| self.charset.get(index).copied())
                        .unwrap_or(0),
                    Glyph::Box(_) => 0,
                }
            } else {
                0
            };
            charset.extend_from_slice(&entry.to_be_bytes());
        }
        Some(charset)
    }

    /// The FDSelect of the subset, as format 3: one range per run of glyphs that share a font dict.
    /// `None` when a range's first glyph or the count of ranges does not fit the `u16` it is stated in.
    fn subset_fd_select(&self, glyphs: &[Glyph]) -> Option<Vec<u8>> {
        let mut ranges: Vec<(u16, u8)> = Vec::new();
        for (index, &source) in glyphs.iter().enumerate() {
            let fd = match source {
                Glyph::Face(glyph) => self.select.get(usize::from(glyph)).copied().unwrap_or(0),
                Glyph::Box(_) => 0,
            };
            if ranges.last().is_none_or(|(_, last)| *last != fd) {
                ranges.push((u16::try_from(index).ok()?, fd));
            }
        }
        let mut select = Vec::with_capacity(3 + 3 * ranges.len() + 2);
        select.push(3);
        select.extend_from_slice(&u16::try_from(ranges.len()).ok()?.to_be_bytes());
        for (first, fd) in &ranges {
            select.extend_from_slice(&first.to_be_bytes());
            select.push(*fd);
        }
        select.extend_from_slice(&u16::try_from(glyphs.len()).ok()?.to_be_bytes());
        Some(select)
    }
}

/// The charstring of the engine's box in a face of `units_per_em`: the outer contour clockwise and
/// the inner one counter-clockwise, so the non-zero winding rule leaves the box hollow. Empty when
/// no box fits the face's units, which draws nothing and keeps its advance.
///
/// A Type 2 charstring closes a contour when the next `rmoveto` starts, so neither rectangle needs
/// a closing operator; the `endchar` ends the glyph. No width is stated: an OpenType program's
/// advance is its `hmtx` entry, which the program states for the box.
fn box_charstring(units_per_em: u16, advance: u16) -> Vec<u8> {
    let Some([outer, inner]) = box_ring(units_per_em, advance) else {
        return Vec::new();
    };
    let mut code = Vec::new();
    // The pen starts at the origin, and a Type 2 coordinate is a delta from where the last operator
    // left it, so the second rectangle's `rmoveto` is counted from the first rectangle's last corner.
    let (mut x, mut y) = (0_i32, 0_i32);
    for (rect, clockwise) in [(outer, true), (inner, false)] {
        let [left, bottom, right, top] = rect;
        let corners = if clockwise {
            [(left, bottom), (left, top), (right, top), (right, bottom)]
        } else {
            [(left, bottom), (right, bottom), (right, top), (left, top)]
        };
        for (index, &(at_x, at_y)) in corners.iter().enumerate() {
            let (Ok(dx), Ok(dy)) = (i16::try_from(at_x - x), i16::try_from(at_y - y)) else {
                return Vec::new();
            };
            number(&mut code, dx);
            number(&mut code, dy);
            // `rmoveto` starts the contour, `rlineto` draws the three sides that follow it.
            code.push(if index == 0 { 21 } else { 5 });
            (x, y) = (at_x, at_y);
        }
    }
    code.push(14);
    code
}

/// One operand of a Type 2 charstring: the one-byte form for a small integer, and the three-byte
/// `28` form for anything a font's units reach.
fn number(code: &mut Vec<u8>, value: i16) {
    if (-107..=107).contains(&i32::from(value)) {
        code.push(u8::try_from(i32::from(value) + 139).unwrap_or(139));
    } else {
        code.push(28);
        code.extend_from_slice(&value.to_be_bytes());
    }
}

/// The entry `operator` names, if the DICT states it.
fn entry(dict: &Dict, operator: u16) -> Option<&Entry> {
    dict.iter().find(|entry| entry.operator == operator)
}

/// The integer operand `index` of the entry `operator` states.
fn operand(dict: &Dict, operator: u16, index: usize) -> Option<i32> {
    match entry(dict, operator)?.operands.get(index)? {
        Operand::Integer(value) => Some(*value),
        Operand::Stated(_) => None,
    }
}

/// The offset operand `index` of the entry `operator` states.
fn offset(dict: &Dict, operator: u16) -> Option<usize> {
    usize::try_from(operand(dict, operator, 0)?).ok()
}

/// The operands of an entry that states one offset.
fn operands_at(offset: usize) -> Vec<Operand> {
    vec![Operand::Integer(i32::try_from(offset).unwrap_or(i32::MAX))]
}

/// The operands of an entry that states a size and an offset.
fn operands(size: i32, offset: usize) -> Vec<Operand> {
    vec![
        Operand::Integer(size),
        Operand::Integer(i32::try_from(offset).unwrap_or(i32::MAX)),
    ]
}

/// The entry `operator` of `dict` replaced, or the entry added when the dict states none.
fn set(dict: &mut Dict, operator: u16, operands: Vec<Operand>) {
    if let Some(entry) = dict.iter_mut().find(|entry| entry.operator == operator) {
        entry.operands = operands;
    } else {
        dict.push(Entry { operator, operands });
    }
}

/// The charset at `at`: the SID or CID of every glyph after the missing one.
fn charset(data: &[u8], at: usize, glyphs: u16) -> Option<Vec<u16>> {
    let count = usize::from(glyphs);
    let format = u8_at(data, at)?;
    let mut sids = Vec::with_capacity(count.saturating_sub(1));
    match format {
        0 => {
            for glyph in 1..count {
                sids.push(u16_at(data, at.checked_add(1 + 2 * (glyph - 1))?)?);
            }
        }
        1 | 2 => {
            // A range states the first SID and how many follow it: one byte's worth in format 1,
            // two in format 2.
            let stride = if format == 1 { 3 } else { 4 };
            let mut glyph = 1;
            let mut range = at.checked_add(1)?;
            while glyph < count {
                let first = u16_at(data, range)?;
                let left = if format == 1 {
                    usize::from(u8_at(data, range.checked_add(2)?)?)
                } else {
                    usize::from(u16_at(data, range.checked_add(2)?)?)
                };
                for step in 0..=left {
                    if glyph >= count {
                        break;
                    }
                    sids.push(first.wrapping_add(u16::try_from(step).unwrap_or(u16::MAX)));
                    glyph += 1;
                }
                range = range.checked_add(stride)?;
            }
        }
        _ => return None,
    }
    Some(sids)
}

/// The encoding at `at`, as the bytes it states, including any supplement it carries.
fn encoding(data: &[u8], at: usize) -> Option<Vec<u8>> {
    let format = u8_at(data, at)?;
    let mut length = match format & 0x7f {
        0 => 1 + 1 + usize::from(u8_at(data, at.checked_add(1)?)?),
        1 => 1 + 1 + 2 * usize::from(u8_at(data, at.checked_add(1)?)?),
        _ => return None,
    };
    if format & 0x80 != 0 {
        let count = usize::from(u8_at(data, at.checked_add(length)?)?);
        length += 1 + 3 * count;
    }
    data.get(at..at.checked_add(length)?).map(<[u8]>::to_vec)
}

/// The private dict `dict` states, with the local subrs it names, as one run.
///
/// The subrs sit at an offset the private dict itself states, counted from the dict's start, so the
/// run keeps that offset valid and neither the dict nor the subrs is re-encoded.
fn private_dict(data: &[u8], parent: &Dict) -> Option<Vec<u8>> {
    let size = offset(parent, OP_PRIVATE)?;
    let at = usize::try_from(operand(parent, OP_PRIVATE, 1)?).ok()?;
    let stated = at.checked_add(size)?;
    let mut end = stated;
    let stated_dict = dict(data.get(at..stated)?);
    if let Some(subrs) = offset(&stated_dict, OP_SUBRS)
        && let Some((_, after)) = index(data, at.checked_add(subrs)?)
    {
        end = end.max(after);
    }
    data.get(at..end).map(<[u8]>::to_vec)
}

/// The font dict each glyph draws with, from the FDSelect at `at`.
fn fd_select(data: &[u8], at: usize, glyphs: u16) -> Option<Vec<u8>> {
    let count = usize::from(glyphs);
    match u8_at(data, at)? {
        0 => (0..count)
            .map(|glyph| u8_at(data, at.checked_add(1 + glyph)?))
            .collect(),
        3 => {
            let ranges = usize::from(u16_at(data, at.checked_add(1)?)?);
            let mut select = vec![0_u8; count];
            for index in 0..ranges {
                // A range states its first glyph and its font dict; where it ends is where the next
                // one starts, and the last ends at the sentinel that closes the table.
                let range = at.checked_add(3)?.checked_add(3 * index)?;
                let first = usize::from(u16_at(data, range)?);
                let fd = u8_at(data, range.checked_add(2)?)?;
                let end = usize::from(u16_at(data, range.checked_add(3)?)?).min(count);
                for glyph in first..end {
                    if let Some(slot) = select.get_mut(glyph) {
                        *slot = fd;
                    }
                }
            }
            Some(select)
        }
        _ => None,
    }
}

/// The end of the INDEX at `at`.
fn index(data: &[u8], at: usize) -> Option<(Vec<Vec<u8>>, usize)> {
    let count = usize::from(u16_at(data, at)?);
    if count == 0 {
        return Some((Vec::new(), at.checked_add(2)?));
    }
    let size = usize::from(u8_at(data, at.checked_add(2)?)?);
    if !(1..=4).contains(&size) {
        return None;
    }
    let offsets_at = at.checked_add(3)?;
    let data_at = offsets_at.checked_add(size.checked_mul(count.checked_add(1)?)?)?;
    let mut offsets = Vec::with_capacity(count + 1);
    for index in 0..=count {
        offsets.push(read_offset(
            data,
            offsets_at.checked_add(size.checked_mul(index)?)?,
            size,
        )?);
    }
    let mut items = Vec::with_capacity(count);
    for window in offsets.windows(2) {
        let start = data_at.checked_add(window.first().copied()?.checked_sub(1)?)?;
        let end = data_at.checked_add(window.get(1).copied()?.checked_sub(1)?)?;
        items.push(data.get(start..end)?.to_vec());
    }
    let end = data_at.checked_add(offsets.last().copied()?.checked_sub(1)?)?;
    Some((items, end))
}

/// A big-endian offset of `size` bytes at `at`.
fn read_offset(data: &[u8], at: usize, size: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(size)?)?;
    Some(
        bytes
            .iter()
            .fold(0_usize, |offset, byte| (offset << 8) | usize::from(*byte)),
    )
}

/// The bytes of one INDEX holding `items`.
fn index_bytes(items: &[&[u8]]) -> Vec<u8> {
    if items.is_empty() {
        return vec![0, 0];
    }
    let length: usize = items.iter().map(|item| item.len()).sum();
    let size = offset_size(length + 1);
    let mut out = Vec::with_capacity(index_size(length));
    out.extend_from_slice(&u16::try_from(items.len()).unwrap_or(u16::MAX).to_be_bytes());
    out.push(u8::try_from(size).unwrap_or(1));
    let mut offset = 1_usize;
    write_offset(&mut out, offset, size);
    for item in items {
        offset += item.len();
        write_offset(&mut out, offset, size);
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

/// The bytes of one INDEX holding a single object of `length` bytes.
fn index_size(length: usize) -> usize {
    2 + 1 + 2 * offset_size(length + 1) + length
}

/// The bytes an offset of at most `value` needs.
fn offset_size(value: usize) -> usize {
    if value < 0x100 {
        1
    } else if value < 0x1_0000 {
        2
    } else if value < 0x100_0000 {
        3
    } else {
        4
    }
}

/// An offset written big-endian in `size` bytes.
fn write_offset(out: &mut Vec<u8>, offset: usize, size: usize) {
    for index in (0..size).rev() {
        out.push(u8::try_from((offset >> (8 * index)) & 0xff).unwrap_or(0));
    }
}

/// The bytes of one DICT: its operands, then the operator each belongs to.
fn encode(dict: &Dict) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in dict {
        for operand in &entry.operands {
            match operand {
                Operand::Integer(value) => integer(&mut out, *value),
                Operand::Stated(bytes) => out.extend_from_slice(bytes),
            }
        }
        if entry.operator & 0x0c00 == 0x0c00 {
            out.push(12);
            out.push(u8::try_from(entry.operator & 0xff).unwrap_or(0));
        } else {
            out.push(u8::try_from(entry.operator).unwrap_or(0));
        }
    }
    out
}

/// One integer, in the shortest encoding the format states for it.
fn integer(out: &mut Vec<u8>, value: i32) {
    if (-107..=107).contains(&value) {
        out.push(u8::try_from(value + 139).unwrap_or(0));
    } else if (108..=1131).contains(&value) {
        let value = value - 108;
        out.push(u8::try_from(value / 256 + 247).unwrap_or(0));
        out.push(u8::try_from(value % 256).unwrap_or(0));
    } else if (-1131..=-108).contains(&value) {
        let value = -value - 108;
        out.push(u8::try_from(value / 256 + 251).unwrap_or(0));
        out.push(u8::try_from(value % 256).unwrap_or(0));
    } else if (-32768..=32767).contains(&value) {
        out.push(28);
        out.extend_from_slice(&i16::try_from(value).unwrap_or(0).to_be_bytes());
    } else {
        out.push(29);
        out.extend_from_slice(&value.to_be_bytes());
    }
}

/// The DICT `data` states, its operands read as integers or kept as stated.
fn dict(data: &[u8]) -> Dict {
    let mut entries: Dict = Vec::new();
    let mut operands: Vec<Operand> = Vec::new();
    let mut at = 0;
    while let Some(&byte) = data.get(at) {
        match byte {
            28 => {
                operands.push(Operand::Integer(i32::from(i16::from_be_bytes([
                    u8_at(data, at + 1).unwrap_or(0),
                    u8_at(data, at + 2).unwrap_or(0),
                ]))));
                at += 3;
            }
            29 => {
                operands.push(Operand::Integer(i32::from_be_bytes([
                    u8_at(data, at + 1).unwrap_or(0),
                    u8_at(data, at + 2).unwrap_or(0),
                    u8_at(data, at + 3).unwrap_or(0),
                    u8_at(data, at + 4).unwrap_or(0),
                ])));
                at += 5;
            }
            30 => {
                // A real: its bytes run to the nibble that ends them, and are kept as stated.
                let start = at;
                at += 1;
                while let Some(&byte) = data.get(at) {
                    at += 1;
                    if byte & 0x0f == 0x0f || byte >> 4 == 0x0f {
                        break;
                    }
                }
                operands.push(Operand::Stated(
                    data.get(start..at).unwrap_or_default().to_vec(),
                ));
            }
            32..=246 => {
                operands.push(Operand::Integer(i32::from(byte) - 139));
                at += 1;
            }
            247..=250 => {
                let low = i32::from(u8_at(data, at + 1).unwrap_or(0));
                operands.push(Operand::Integer((i32::from(byte) - 247) * 256 + low + 108));
                at += 2;
            }
            251..=254 => {
                let low = i32::from(u8_at(data, at + 1).unwrap_or(0));
                operands.push(Operand::Integer(-(i32::from(byte) - 251) * 256 - low - 108));
                at += 2;
            }
            255 => {
                // A 16.16 fixed-point number, kept as stated for the same reason a real is.
                operands.push(Operand::Stated(
                    data.get(at..at + 5).unwrap_or_default().to_vec(),
                ));
                at += 5;
            }
            0..=21 => {
                let operator = if byte == 12 {
                    at += 1;
                    0x0c00 | u16::from(u8_at(data, at).unwrap_or(0))
                } else {
                    u16::from(byte)
                };
                entries.push(Entry {
                    operator,
                    operands: std::mem::take(&mut operands),
                });
                at += 1;
            }
            _ => break,
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::Cff;
    use crate::font::{Face, FaceFile, Glyph};
    use crate::test_support::font::Builder;
    use std::sync::Arc;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// The one face `font` states.
    fn face(font: Vec<u8>) -> Face {
        let mut faces = FaceFile::parse(&Arc::from(font)).expect("the built font parses");
        assert_eq!(faces.len(), 1);
        faces.remove(0)
    }

    #[test]
    fn a_cff_table_parses_and_subsets_to_the_glyphs_it_names() {
        let face = face(
            Builder::new("Cff Subset")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 600, &[])
                .map('A', 1)
                .map('B', 2)
                .build_cff(),
        );
        let cff = face.cff().expect("the face states a CFF table");
        assert!(!cff.is_cid(), "a plain CFF table is not CID-keyed");
        assert_eq!(cff.charstrings.len(), 3);
        assert!(cff.glyph_has_outline(1));
        assert!(
            !cff.glyph_has_outline(2),
            "an empty charstring draws nothing"
        );
        assert_eq!(cff.charstring(1).len(), 20);
        assert_eq!(cff.charset, vec![1, 2]);
        assert!(
            cff.private.is_some(),
            "the private dict is read with its subrs"
        );

        // The subset keeps the glyphs in the order the caller states them, glyph 0 first.
        let order = [0_u16, 2, 1];
        let glyphs: Vec<Glyph> = order.iter().map(|&glyph| Glyph::Face(glyph)).collect();
        let subset = cff
            .subset(&glyphs, face.units_per_em())
            .expect("the subset is written");
        let back = Cff::parse(&subset).expect("the subset parses");
        assert_eq!(back.charstrings.len(), glyphs.len());
        for (glyph, charstring) in order.iter().zip(&back.charstrings) {
            assert_eq!(charstring, cff.charstring(*glyph), "glyph {glyph}");
        }
        assert_eq!(
            back.charset,
            vec![2, 1],
            "the charset follows the subset's order"
        );
        assert!(!back.is_cid());
        // The global and local subrs are carried as the font states them.
        assert_eq!(back.global_subrs, cff.global_subrs);
        assert_eq!(back.private, cff.private);
        assert_eq!(back.header, cff.header);
        assert_eq!(back.names, cff.names);
    }

    #[test]
    fn a_cid_keyed_cff_keeps_its_font_dicts_and_select_in_the_subset() {
        let face = face(
            Builder::new("Cid Font")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 600, &SQUARE_OUTLINE)
                .map('A', 1)
                .map('B', 2)
                .cid()
                .build_cff(),
        );
        let cff = face.cff().expect("the face states a CFF table");
        assert!(cff.is_cid(), "the table states ROS");
        assert_eq!(cff.fds.len(), 1);
        assert_eq!(cff.select, vec![0, 0, 0]);

        // The caller's order is the subset's: the second glyph it names is CID 1.
        let order = [0_u16, 2, 1];
        let glyphs: Vec<Glyph> = order.iter().map(|&glyph| Glyph::Face(glyph)).collect();
        let subset = cff
            .subset(&glyphs, face.units_per_em())
            .expect("the subset is written");
        let back = Cff::parse(&subset).expect("the subset parses");
        assert!(back.is_cid());
        assert_eq!(back.charstrings.len(), 3);
        assert_eq!(
            back.charset,
            vec![1, 2],
            "a CID-keyed program states the subset's own CIDs, which is what a produced file draws"
        );
        assert_eq!(back.select, cff.select);
        assert_eq!(back.fds.len(), 1);
        assert_eq!(
            back.fds[0].private, cff.fds[0].private,
            "the Font DICT's private dict is carried as stated"
        );
        for (glyph, charstring) in order.iter().zip(&back.charstrings) {
            assert_eq!(charstring, cff.charstring(*glyph), "glyph {glyph}");
        }
    }

    #[test]
    fn a_real_cff_face_subsets_and_the_subset_reparses() {
        // A machine without these faces states nothing rather than failing: what the test proves is
        // that a font this crate did not build survives the parser and the subsetter.
        let candidates = [
            "/System/Library/Fonts/Supplemental/STIXGeneral.otf",
            "/System/Library/Fonts/Supplemental/NotoSansJavanese-Regular.otf",
            "/System/Library/Fonts/Kohinoor.ttc",
        ];
        let mut checked = 0;
        for path in candidates {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let Ok(faces) = FaceFile::parse(&Arc::from(bytes)) else {
                continue;
            };
            for face in &faces {
                let Some(cff) = face.cff() else {
                    continue;
                };
                let order: Vec<u16> = (0..cff.charstrings.len().min(8))
                    .map(|at| u16::try_from(at).unwrap_or(0))
                    .collect();
                let glyphs: Vec<Glyph> = order.iter().map(|&glyph| Glyph::Face(glyph)).collect();
                let subset = cff
                    .subset(&glyphs, face.units_per_em())
                    .expect("the subset is written");
                let back = Cff::parse(&subset)
                    .unwrap_or_else(|reason| panic!("{path}: the subset parses: {reason}"));
                assert_eq!(back.charstrings.len(), glyphs.len(), "{path}");
                assert_eq!(back.is_cid(), cff.is_cid(), "{path}");
                for (glyph, charstring) in order.iter().zip(&back.charstrings) {
                    assert_eq!(charstring, cff.charstring(*glyph), "{path}: glyph {glyph}");
                }
                let kept: Vec<u16> = if cff.is_cid() {
                    // A CID-keyed subset numbers its glyphs in the order it keeps them.
                    (1..order.len())
                        .map(|at| u16::try_from(at).unwrap_or(0))
                        .collect()
                } else {
                    cff.charset
                        .get(..order.len().saturating_sub(1))
                        .unwrap_or_default()
                        .to_vec()
                };
                assert_eq!(
                    back.charset, kept,
                    "{path}: the charset names the glyphs the subset keeps"
                );
                assert_eq!(
                    back.private, cff.private,
                    "{path}: the private dict and its subrs are carried as stated"
                );
                checked += 1;
            }
        }
        if !candidates
            .iter()
            .any(|path| std::path::Path::new(path).exists())
        {
            return; // this machine states no CFF face: nothing to prove here
        }
        assert!(
            checked > 0,
            "a CFF face the machine states parses and subsets"
        );
    }

    /// The corners of the box's two contours, in the order the charstring walks them: the outer one
    /// clockwise from its bottom-left corner, the inner one counter-clockwise from its own, each
    /// counted from where the pen was left.
    fn box_walk(outer: [i32; 4], inner: [i32; 4]) -> Vec<(i32, i32)> {
        let [left, bottom, right, top] = outer;
        let [inner_left, inner_bottom, inner_right, inner_top] = inner;
        vec![
            (left, bottom),
            (left, top),
            (right, top),
            (right, bottom),
            (inner_left, inner_bottom),
            (inner_right, inner_bottom),
            (inner_right, inner_top),
            (inner_left, inner_top),
        ]
    }

    #[test]
    fn the_engine_box_is_a_ring_at_the_missing_glyphs_advance() {
        // The charstring draws the box the engine stands in for a missing glyph the face states no
        // outline for: the outer contour clockwise and the inner one counter-clockwise inside it,
        // both counted from where the pen really is, not from the origin.
        let [outer, inner] = crate::font::box_ring(1000, 600).expect("a box fits the face");
        let mut expected = Vec::new();
        let (mut x, mut y) = (0_i32, 0_i32);
        for (index, &(at_x, at_y)) in box_walk(outer, inner).iter().enumerate() {
            super::number(
                &mut expected,
                i16::try_from(at_x - x).expect("a delta fits"),
            );
            super::number(
                &mut expected,
                i16::try_from(at_y - y).expect("a delta fits"),
            );
            // A contour starts with `rmoveto` and draws its other three sides with `rlineto`.
            expected.push(if index % 4 == 0 { 21 } else { 5 });
            (x, y) = (at_x, at_y);
        }
        expected.push(14);
        assert_eq!(
            super::box_charstring(1000, 600),
            expected,
            "the ring the box states, in the face's own units"
        );
        assert!(
            super::box_charstring(1000, 0).is_empty(),
            "no box fits an advance of no width"
        );
    }
}
