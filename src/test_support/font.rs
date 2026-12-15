//! A font built in code: the faces a font test states exactly, on any machine.
//!
//! A test that reads a font off the machine states what that machine happens to hold. These builders
//! state the file instead: [`Builder`] writes one face — its family, its em, its vertical metrics,
//! its glyphs with their advances and outlines, its character map and whether it is bold or slanted
//! — as a TrueType sfnt ([`Builder::build`]) or a CFF-flavoured one ([`Builder::build_cff`]), and
//! [`collection`] wraps built faces in a collection.
//!
//! A glyph's `outline` is a raw `glyf` record, so a caller that wants a visible mark passes a small
//! contour and a caller that wants a glyph the face cannot draw passes nothing. A CFF face has no
//! `glyf`: there the same call states whether the glyph draws — an empty outline is an empty
//! charstring, and any other outline draws the same small square, because a `glyf` record is not a
//! charstring and nothing here pretends to translate one.
//!
//! [`obfuscate_word`] and [`obfuscate_fntdata`] wrap a built font as a Word and a presentation
//! package state it, and [`eot`] wraps one in the container a deck embeds. The key is derived here
//! rather than by the parser's own function, so a round trip tests the reader's derivation; the
//! standard's worked example is what pins the derivation itself.

use std::collections::BTreeMap;

use crate::render::Faces;

/// The Top DICT operator that states the charset's offset.
const OP_CHARSET: u8 = 15;
/// The Top DICT operator that states the charstrings' offset.
const OP_CHARSTRINGS: u8 = 17;
/// The Top DICT operator that states the private dict's size and offset.
const OP_PRIVATE: u8 = 18;
/// The bytes the private dict states about itself: its `Subrs` operand and its operator.
const PRIVATE_SIZE: usize = 2;

/// The charstring a stated outline draws: a four-hundred-unit square from `(100, 100)`.
const SQUARE: [u8; 20] = [
    239, 239, 21, // 100 100 rmoveto
    248, 36, 139, 5, // 400 0 rlineto
    139, 248, 36, 5, // 0 400 rlineto
    252, 36, 139, 5, // -400 0 rlineto
    139, 252, 36, 5,  // 0 -400 rlineto
    14, // endchar
];

/// A `glyf` record a renderer draws ink for: one contour of four on-curve points, five hundred units
/// square, from the origin to `(500, 500)`.
///
/// A `glyf` flag's bit 4 and bit 5 state, for a two-byte coordinate, *whether the coordinate is
/// stated at all*: set means the point repeats the previous one, so a record that sets them states a
/// contour of one point and draws nothing. `0x01` is on-curve with both coordinates stated as signed
/// deltas from the point before — which is how the closing edge returns to the origin. A record that
/// states a contour and no points at all is the other way to draw nothing, and neither is what a
/// fixture asserting ink may use.
pub const SQUARE_OUTLINE: [u8; 34] = [
    0, 1, // one contour
    0, 0, 0, 0, 1, 244, 1, 244, // xMin yMin xMax yMax, five hundred square
    0, 3, // the contour's last point
    0, 0, // no instructions
    0x01, 0x01, 0x01, 0x01, // four on-curve points, both coordinates stated
    0, 0, 0x01, 0xF4, 0, 0, 0xFE, 0x0C, // x deltas: 0, +500, 0, -500
    0, 0, 0, 0, 0x01, 0xF4, 0, 0, // y deltas: 0, 0, +500, 0
];

/// The same contour as a bar a hundred units wide and a thousand tall: a fixture that must tell one
/// glyph from another by how high its ink reaches, rather than by where the pen left it.
pub const TALL_OUTLINE: [u8; 34] = [
    0, 1, // one contour
    0, 0, 0, 0, 0x00, 0x64, 0x03, 0xE8, // xMin yMin xMax yMax
    0, 3, // the contour's last point
    0, 0, // no instructions
    0x01, 0x01, 0x01, 0x01, // four on-curve points, both coordinates stated
    0, 0, 0, 0x64, 0, 0, 0xFF, 0x9C, // x deltas: 0, +100, 0, -100
    0, 0, 0, 0, 0x03, 0xE8, 0, 0, // y deltas: 0, 0, +1000, 0
];

/// A composite glyph's `glyf` record naming `glyphs` as its components, side by side at the origin:
/// a header of negative contours and a zero bounding box, then one record per component.
#[must_use]
pub fn composite(glyphs: &[u16]) -> Vec<u8> {
    let mut record = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0];
    for (index, glyph) in glyphs.iter().enumerate() {
        // `ARG_1_AND_2_ARE_WORDS | ARGS_ARE_XY_VALUES`, and `MORE_COMPONENTS` on all but the last.
        let more = u16::from(index + 1 < glyphs.len()) << 5;
        record.extend_from_slice(&(0x0003_u16 | more).to_be_bytes());
        record.extend_from_slice(&glyph.to_be_bytes());
        record.extend_from_slice(&[0, 0, 0, 0]);
    }
    record
}

#[cfg(test)]
mod tests {
    use super::{SQUARE_OUTLINE, TALL_OUTLINE};

    /// A `glyf` record's four points and its stated bounding box, read the way the format states
    /// them: each coordinate is a two-byte signed delta from the point before it.
    fn points(record: &[u8; 34]) -> (Vec<(i32, i32)>, [i16; 4]) {
        let word = |at: usize| i16::from_be_bytes([record[at], record[at + 1]]);
        let bbox = [word(2), word(4), word(6), word(8)];
        let count = usize::from(u16::from_be_bytes([record[10], record[11]])) + 1;
        let flags_at = 14 + usize::from(u16::from_be_bytes([record[12], record[13]]));
        let flags = &record[flags_at..flags_at + count];
        assert!(
            flags.iter().all(|flag| *flag == 0x01),
            "every point is on curve and states both coordinates"
        );
        let (x_at, y_at) = (flags_at + count, flags_at + count + 2 * count);
        let (mut x, mut y) = (0_i32, 0_i32);
        let mut walked = Vec::with_capacity(count);
        for index in 0..count {
            x += i32::from(word(x_at + 2 * index));
            y += i32::from(word(y_at + 2 * index));
            walked.push((x, y));
        }
        (walked, bbox)
    }

    #[test]
    fn the_fixture_outlines_are_the_boxes_their_comments_state() {
        // The bytes are what every picture-level assertion in the suite stands on: a record whose
        // deltas do not close the box draws a triangle, or nothing at all, and a test that compares
        // ink extents can pass on either.
        for (record, (width, height)) in [(SQUARE_OUTLINE, (500, 500)), (TALL_OUTLINE, (100, 1000))]
        {
            let (walked, bbox) = points(&record);
            assert_eq!(
                walked,
                vec![(0, 0), (width, 0), (width, height), (0, height)],
                "the contour is the box the comment states"
            );
            assert_eq!(
                bbox,
                [
                    0,
                    0,
                    i16::try_from(width).unwrap(),
                    i16::try_from(height).unwrap()
                ],
                "the stated bounding box encloses every point"
            );
        }
    }
}

/// A subroutine that returns at once: what the local subr INDEX states here.
const RETURN: [u8; 2] = [139, 11];

/// Per selector, the bases it leaves as the map draws them and the bases it draws with another glyph.
type Selectors = BTreeMap<u32, (Vec<u32>, Vec<(u32, u16)>)>;

/// One glyph a builder states: its advance, in font units, and its `glyf` record.
#[derive(Clone)]
struct Glyph {
    advance: u16,
    outline: Vec<u8>,
}

/// A font built in code, one face at a time.
pub struct Builder {
    family: String,
    units_per_em: u16,
    metrics: (i16, i16, i16),
    glyphs: BTreeMap<u16, Glyph>,
    maps: Vec<(char, u16)>,
    wide: Vec<(char, u16)>,
    variations: Vec<(char, char, Option<u16>)>,
    bold: bool,
    italic: bool,
    /// The `fsType` the face's `OS/2` states: the embedding permission its vendor grants.
    fs_type: u16,
    placeholder: bool,
    cid: bool,
    gsub: Option<Vec<u8>>,
    gpos: Option<Vec<u8>>,
    gdef: Option<Vec<u8>>,
}

impl Builder {
    /// A builder for a face of `family`, with a thousand units to the em, an ascent of 800, a
    /// descent of -200, no line gap and one glyph: the missing one, which draws nothing.
    #[must_use]
    pub fn new(family: &str) -> Self {
        let mut glyphs = BTreeMap::new();
        glyphs.insert(
            0,
            Glyph {
                advance: 0,
                outline: Vec::new(),
            },
        );
        Self {
            family: family.to_owned(),
            units_per_em: 1000,
            metrics: (800, -200, 0),
            glyphs,
            maps: Vec::new(),
            wide: Vec::new(),
            variations: Vec::new(),
            bold: false,
            italic: false,
            fs_type: 0,
            placeholder: false,
            cid: false,
            gsub: None,
            gpos: None,
            gdef: None,
        }
    }

    /// The font units to the em.
    #[must_use]
    pub fn units_per_em(mut self, upem: u16) -> Self {
        self.units_per_em = upem;
        self
    }

    /// The ascent, descent and line gap, in font units.
    #[must_use]
    pub fn metrics(mut self, ascender: i16, descender: i16, line_gap: i16) -> Self {
        self.metrics = (ascender, descender, line_gap);
        self
    }

    /// A glyph: its advance and its raw `glyf` record, empty for a glyph that draws nothing.
    #[must_use]
    pub fn glyph(mut self, id: u16, advance: u16, outline: &[u8]) -> Self {
        self.glyphs.insert(
            id,
            Glyph {
                advance,
                outline: outline.to_vec(),
            },
        );
        self
    }

    /// A character map entry: the glyph `character` draws with.
    #[must_use]
    pub fn map(mut self, character: char, glyph: u16) -> Self {
        self.maps.push((character, glyph));
        self
    }

    /// A character map entry stated only in the full-repertoire (format 12) map: an astral character,
    /// which the basic plane's map cannot state. A face stating one states both maps.
    #[must_use]
    pub fn wide_map(mut self, character: char, glyph: u16) -> Self {
        self.wide.push((character, glyph));
        self
    }

    /// A variation sequence of the character map's format 14 table: `base` followed by `selector`
    /// draws `glyph` rather than the glyph the map gives the base.
    #[must_use]
    pub fn variation(mut self, base: char, selector: char, glyph: u16) -> Self {
        self.variations.push((base, selector, Some(glyph)));
        self
    }

    /// A variation sequence the format 14 table states in its default list: `base` followed by
    /// `selector` draws the base's own glyph, which is how a face states a selector it draws the
    /// same way.
    #[must_use]
    pub fn default_variation(mut self, base: char, selector: char) -> Self {
        self.variations.push((base, selector, None));
        self
    }

    /// State that the face is bold, in its selection bits and its subfamily name.
    #[must_use]
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// State that the face is slanted, in its selection bits, its subfamily name and its italic
    /// angle.
    #[must_use]
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// State that the face's `OS/2` grants `stated` embedding permission: the `fsType` bits a
    /// vendor states, so a test can prove what the writer does with a restricted face.
    #[must_use]
    pub fn fs_type(mut self, stated: u16) -> Self {
        self.fs_type = stated;
        self
    }

    /// State that the face's character map is the last-resort format 13 one: every printable
    /// character in the ASCII range draws glyph 1's box.
    #[must_use]
    pub fn placeholder(mut self) -> Self {
        self.placeholder = true;
        self
    }

    /// State that the CFF table is CID-keyed, with one Font DICT and an FDSelect that gives every
    /// glyph to it.
    #[must_use]
    pub fn cid(mut self) -> Self {
        self.cid = true;
        self
    }

    /// State the `GSUB` table: the substitutions the face applies, as a test assembled them.
    #[must_use]
    pub fn gsub(mut self, table: &[u8]) -> Self {
        self.gsub = Some(table.to_vec());
        self
    }

    /// State the `GPOS` table: the position adjustments the face applies, as a test assembled them.
    #[must_use]
    pub fn gpos(mut self, table: &[u8]) -> Self {
        self.gpos = Some(table.to_vec());
        self
    }

    /// State the `GDEF` table: which glyphs are bases, ligatures and marks.
    #[must_use]
    pub fn gdef(mut self, table: &[u8]) -> Self {
        self.gdef = Some(table.to_vec());
        self
    }

    /// A TrueType sfnt stating this face.
    #[must_use]
    pub fn build(self) -> Vec<u8> {
        let glyphs = self.ordered();
        let (glyf, loca) = self.glyf(&glyphs);
        let mut tables = self.common(&glyphs);
        tables.push((*b"glyf", glyf));
        tables.push((*b"loca", loca));
        assemble(TRUE_TYPE, tables)
    }

    /// A CFF-flavoured sfnt (`OTTO`) stating this face.
    #[must_use]
    pub fn build_cff(self) -> Vec<u8> {
        let glyphs = self.ordered();
        let cff = self.cff(&glyphs);
        let mut tables = self.common(&glyphs);
        tables.push((*b"CFF ", cff));
        assemble(CFF_FLAVOUR, tables)
    }

    /// Every glyph from 0 to the highest id stated, in id order.
    fn ordered(&self) -> Vec<Glyph> {
        let count = self
            .glyphs
            .keys()
            .next_back()
            .map_or(0, |id| usize::from(*id) + 1);
        (0..count)
            .map(|id| {
                self.glyphs
                    .get(&u16::try_from(id).unwrap_or(0))
                    .cloned()
                    .unwrap_or(Glyph {
                        advance: 0,
                        outline: Vec::new(),
                    })
            })
            .collect()
    }

    /// `glyf` and `loca`, the locations in the long format this builder states.
    fn glyf(&self, glyphs: &[Glyph]) -> (Vec<u8>, Vec<u8>) {
        let mut glyf = Vec::new();
        let mut loca = Vec::with_capacity(glyphs.len() + 1);
        loca.extend_from_slice(&0_u32.to_be_bytes());
        for glyph in glyphs {
            glyf.extend_from_slice(&glyph.outline);
            glyf.resize(glyf.len().next_multiple_of(4), 0);
            loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap_or(0).to_be_bytes());
        }
        (glyf, loca)
    }

    /// The tables every face states: `cmap`, `head`, `hhea`, `hmtx`, `maxp`, `name`, `OS/2` and
    /// `post`, and the layout tables a test stated.
    fn common(&self, glyphs: &[Glyph]) -> Vec<([u8; 4], Vec<u8>)> {
        let mut tables = vec![
            (*b"cmap", self.cmap()),
            (*b"head", self.head()),
            (*b"hhea", self.hhea(glyphs)),
            (*b"hmtx", self.hmtx(glyphs)),
            (*b"maxp", self.maxp(glyphs)),
            (*b"name", self.name()),
            (*b"OS/2", self.os2()),
            (*b"post", self.post()),
        ];
        for (tag, table) in [
            (*b"GSUB", &self.gsub),
            (*b"GPOS", &self.gpos),
            (*b"GDEF", &self.gdef),
        ] {
            if let Some(bytes) = table {
                tables.push((tag, bytes.clone()));
            }
        }
        tables
    }

    /// `head`: the em, the bounding box and the long location format.
    fn head(&self) -> Vec<u8> {
        let mut head = vec![0_u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5_u32.to_be_bytes());
        head[18..20].copy_from_slice(&self.units_per_em.to_be_bytes());
        let em = i16::try_from(self.units_per_em.min(1000)).unwrap_or(1000);
        head[36..38].copy_from_slice(&0_i16.to_be_bytes());
        head[38..40].copy_from_slice(&(em / -5).to_be_bytes());
        head[40..42].copy_from_slice(&em.to_be_bytes());
        head[42..44].copy_from_slice(&em.to_be_bytes());
        head[50..52].copy_from_slice(&1_i16.to_be_bytes());
        head
    }

    /// `hhea`: the vertical metrics and one metric per glyph.
    fn hhea(&self, glyphs: &[Glyph]) -> Vec<u8> {
        let mut hhea = vec![0_u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
        hhea[4..6].copy_from_slice(&self.metrics.0.to_be_bytes());
        hhea[6..8].copy_from_slice(&self.metrics.1.to_be_bytes());
        hhea[8..10].copy_from_slice(&self.metrics.2.to_be_bytes());
        let widest = glyphs.iter().map(|glyph| glyph.advance).max().unwrap_or(0);
        hhea[10..12].copy_from_slice(&widest.to_be_bytes());
        hhea[34..36].copy_from_slice(&u16::try_from(glyphs.len()).unwrap_or(0).to_be_bytes());
        hhea
    }

    /// `hmtx`: one advance and one bearing per glyph.
    fn hmtx(&self, glyphs: &[Glyph]) -> Vec<u8> {
        let mut hmtx = Vec::with_capacity(glyphs.len() * 4);
        for glyph in glyphs {
            hmtx.extend_from_slice(&glyph.advance.to_be_bytes());
            hmtx.extend_from_slice(&0_i16.to_be_bytes());
        }
        hmtx
    }

    /// `maxp`: the glyph count.
    fn maxp(&self, glyphs: &[Glyph]) -> Vec<u8> {
        let mut maxp = vec![0_u8; 32];
        maxp[0..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&u16::try_from(glyphs.len()).unwrap_or(0).to_be_bytes());
        maxp
    }

    /// `OS/2`: the weight, the embedding permission, the selection bits and the vertical metrics.
    fn os2(&self) -> Vec<u8> {
        let mut os2 = vec![0_u8; 96];
        os2[0..2].copy_from_slice(&4_u16.to_be_bytes());
        let weight = if self.bold { 700_u16 } else { 400 };
        os2[4..6].copy_from_slice(&weight.to_be_bytes());
        let mut selection = 0x0040_u16;
        if self.bold {
            selection |= 0x0020;
        }
        if self.italic {
            selection |= 0x0001;
        }
        os2[8..10].copy_from_slice(&self.fs_type.to_be_bytes());
        os2[62..64].copy_from_slice(&selection.to_be_bytes());
        os2[68..70].copy_from_slice(&self.metrics.0.to_be_bytes());
        os2[70..72].copy_from_slice(&self.metrics.1.to_be_bytes());
        os2[72..74].copy_from_slice(&self.metrics.2.to_be_bytes());
        os2[86..88].copy_from_slice(&(self.metrics.0 / 2).to_be_bytes());
        os2[88..90].copy_from_slice(&(self.metrics.0 * 3 / 4).to_be_bytes());
        os2
    }

    /// `post`: version 3, with the posture and the spacing and no glyph names.
    fn post(&self) -> Vec<u8> {
        let mut post = vec![0_u8; 32];
        post[0..4].copy_from_slice(&0x0003_0000_u32.to_be_bytes());
        let angle: i32 = if self.italic { -12 << 16 } else { 0 };
        post[4..8].copy_from_slice(&angle.to_be_bytes());
        post
    }

    /// `name`: the family, subfamily, full name and PostScript name, as Windows Unicode records.
    fn name(&self) -> Vec<u8> {
        let subfamily = match (self.bold, self.italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (false, false) => "Regular",
        };
        let full = format!("{} {subfamily}", self.family);
        let postscript = format!(
            "{}-{}",
            self.family.replace(' ', ""),
            subfamily.replace(' ', "")
        );
        let records = [
            (1_u16, self.family.clone()),
            (2, subfamily.to_owned()),
            (4, full),
            (6, postscript),
        ];
        let mut strings = Vec::new();
        let mut entries = Vec::new();
        for (id, text) in &records {
            let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
            entries.push((*id, bytes.len(), strings.len()));
            strings.extend_from_slice(&bytes);
        }
        let mut name = Vec::new();
        name.extend_from_slice(&0_u16.to_be_bytes());
        name.extend_from_slice(&u16::try_from(entries.len()).unwrap_or(0).to_be_bytes());
        name.extend_from_slice(
            &u16::try_from(6 + 12 * entries.len())
                .unwrap_or(0)
                .to_be_bytes(),
        );
        for (id, length, offset) in &entries {
            name.extend_from_slice(&3_u16.to_be_bytes());
            name.extend_from_slice(&1_u16.to_be_bytes());
            name.extend_from_slice(&0x0409_u16.to_be_bytes());
            name.extend_from_slice(&id.to_be_bytes());
            name.extend_from_slice(&u16::try_from(*length).unwrap_or(0).to_be_bytes());
            name.extend_from_slice(&u16::try_from(*offset).unwrap_or(0).to_be_bytes());
        }
        name.extend_from_slice(&strings);
        name
    }

    /// `cmap`: a format 4 map of the stated characters with a format 12 map of them beside it when a
    /// wide character was stated, or the last-resort format 13 one, and the format 14 table of the
    /// variation sequences a test stated.
    fn cmap(&self) -> Vec<u8> {
        let basic = if self.placeholder {
            self.cmap_13()
        } else {
            self.cmap_4()
        };
        let encoding = if self.placeholder { 10_u16 } else { 1 };
        let wide = (!self.placeholder && !self.wide.is_empty()).then(|| self.cmap_12());
        let variations = (!self.variations.is_empty()).then(|| self.cmap_14());
        let records = 1 + u16::from(wide.is_some()) + u16::from(variations.is_some());
        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0_u16.to_be_bytes());
        cmap.extend_from_slice(&records.to_be_bytes());
        // The first record is the basic plane's map, the second — when the face states one — the
        // full repertoire's, which is where its astral characters are, and the last — when it states
        // one — the variation sequences, which map no character at all.
        let header = 4 + 8 * usize::from(records);
        cmap.extend_from_slice(&3_u16.to_be_bytes());
        cmap.extend_from_slice(&encoding.to_be_bytes());
        cmap.extend_from_slice(&u32::try_from(header).unwrap_or(0).to_be_bytes());
        let mut at = header + basic.len();
        if let Some(wide) = &wide {
            cmap.extend_from_slice(&3_u16.to_be_bytes());
            cmap.extend_from_slice(&10_u16.to_be_bytes());
            cmap.extend_from_slice(&u32::try_from(at).unwrap_or(0).to_be_bytes());
            at += wide.len();
        }
        if variations.is_some() {
            cmap.extend_from_slice(&0_u16.to_be_bytes());
            cmap.extend_from_slice(&5_u16.to_be_bytes());
            cmap.extend_from_slice(&u32::try_from(at).unwrap_or(0).to_be_bytes());
        }
        cmap.extend_from_slice(&basic);
        if let Some(wide) = &wide {
            cmap.extend_from_slice(wide);
        }
        if let Some(variations) = &variations {
            cmap.extend_from_slice(variations);
        }
        cmap
    }

    /// A format 14 subtable: one record per selector, each naming the bases it leaves as the map
    /// draws them and the bases it draws with another glyph.
    fn cmap_14(&self) -> Vec<u8> {
        let mut selectors: Selectors = BTreeMap::new();
        for (base, selector, glyph) in &self.variations {
            let stated = selectors.entry(u32::from(*selector)).or_default();
            match glyph {
                Some(glyph) => stated.1.push((u32::from(*base), *glyph)),
                None => stated.0.push(u32::from(*base)),
            }
        }
        let mut subtable = Vec::new();
        subtable.extend_from_slice(&14_u16.to_be_bytes());
        subtable.extend_from_slice(&0_u32.to_be_bytes());
        subtable.extend_from_slice(&u32::try_from(selectors.len()).unwrap_or(0).to_be_bytes());
        // The records are written first, their two offsets as zeroes, and filled once every table's
        // place after them is known.
        let mut tables: Vec<Vec<u8>> = Vec::new();
        for (selector, (defaults, variants)) in &selectors {
            subtable.extend_from_slice(&selector.to_be_bytes()[1..]);
            subtable.extend_from_slice(&0_u32.to_be_bytes());
            subtable.extend_from_slice(&0_u32.to_be_bytes());
            let mut stated = Vec::new();
            if !defaults.is_empty() {
                stated.extend_from_slice(&u32::try_from(defaults.len()).unwrap_or(0).to_be_bytes());
                for base in defaults {
                    stated.extend_from_slice(&base.to_be_bytes()[1..]);
                    // One code point in the range: the format states a count after the start.
                    stated.push(0);
                }
            }
            tables.push(stated);
            let mut stated = Vec::new();
            if !variants.is_empty() {
                stated.extend_from_slice(&u32::try_from(variants.len()).unwrap_or(0).to_be_bytes());
                for (base, glyph) in variants {
                    stated.extend_from_slice(&base.to_be_bytes()[1..]);
                    stated.extend_from_slice(&glyph.to_be_bytes());
                }
            }
            tables.push(stated);
        }
        let mut at = subtable.len();
        for (index, table) in tables.iter().enumerate() {
            if table.is_empty() {
                continue;
            }
            // Each record is the selector's three bytes and its two four-byte offsets.
            let record = 10 + 11 * (index / 2) + 3 + 4 * (index % 2);
            subtable[record..record + 4]
                .copy_from_slice(&u32::try_from(at).unwrap_or(0).to_be_bytes());
            at += table.len();
        }
        for table in &tables {
            subtable.extend_from_slice(table);
        }
        let length = u32::try_from(subtable.len()).unwrap_or(0);
        subtable[2..6].copy_from_slice(&length.to_be_bytes());
        subtable
    }

    /// A format 12 subtable: one group per stated character, the wide ones included, each drawing its
    /// own glyph.
    fn cmap_12(&self) -> Vec<u8> {
        let mut maps = self.maps.clone();
        maps.extend(self.wide.iter().copied());
        maps.sort_unstable();
        maps.dedup();
        let mut subtable = Vec::new();
        subtable.extend_from_slice(&12_u16.to_be_bytes());
        subtable.extend_from_slice(&0_u16.to_be_bytes());
        subtable.extend_from_slice(
            &u32::try_from(16 + 12 * maps.len())
                .unwrap_or(0)
                .to_be_bytes(),
        );
        subtable.extend_from_slice(&0_u32.to_be_bytes());
        subtable.extend_from_slice(&u32::try_from(maps.len()).unwrap_or(0).to_be_bytes());
        for (character, glyph) in &maps {
            let code = u32::from(*character);
            subtable.extend_from_slice(&code.to_be_bytes());
            subtable.extend_from_slice(&code.to_be_bytes());
            subtable.extend_from_slice(&u32::from(*glyph).to_be_bytes());
        }
        subtable
    }

    /// A format 4 subtable: one segment per stated character, then the segment that ends the map.
    fn cmap_4(&self) -> Vec<u8> {
        let mut maps = self.maps.clone();
        maps.sort_unstable();
        maps.dedup();
        let segments = maps.len() + 1;
        let span = u16::try_from(segments * 2).unwrap_or(0);
        let mut ends = Vec::new();
        let mut starts = Vec::new();
        let mut deltas = Vec::new();
        for (character, glyph) in &maps {
            let code = u16::try_from(u32::from(*character)).unwrap_or(0xFFFF);
            ends.extend_from_slice(&code.to_be_bytes());
            starts.extend_from_slice(&code.to_be_bytes());
            deltas.extend_from_slice(&glyph.wrapping_sub(code).to_be_bytes());
        }
        ends.extend_from_slice(&0xFFFF_u16.to_be_bytes());
        starts.extend_from_slice(&0xFFFF_u16.to_be_bytes());
        deltas.extend_from_slice(&1_u16.to_be_bytes());

        let length = u16::try_from(16 + 4 * segments).unwrap_or(0);
        let mut subtable = Vec::new();
        subtable.extend_from_slice(&4_u16.to_be_bytes());
        subtable.extend_from_slice(&length.to_be_bytes());
        subtable.extend_from_slice(&0_u16.to_be_bytes());
        subtable.extend_from_slice(&span.to_be_bytes());
        // The search parameters the format states: the largest power of two not above the segment
        // count, its log, and the bytes left over after that many segments.
        let power = 1_usize << segments.ilog2();
        subtable.extend_from_slice(&u16::try_from(power * 2).unwrap_or(0).to_be_bytes());
        subtable.extend_from_slice(&u16::try_from(segments.ilog2()).unwrap_or(0).to_be_bytes());
        subtable.extend_from_slice(
            &u16::try_from((segments - power) * 2)
                .unwrap_or(0)
                .to_be_bytes(),
        );
        subtable.extend_from_slice(&ends);
        subtable.extend_from_slice(&0_u16.to_be_bytes());
        subtable.extend_from_slice(&starts);
        subtable.extend_from_slice(&deltas);
        subtable.resize(subtable.len() + 2 * segments, 0);
        subtable
    }

    /// A format 13 subtable: one group of printable ASCII, all drawing glyph 1.
    fn cmap_13(&self) -> Vec<u8> {
        let mut subtable = Vec::new();
        subtable.extend_from_slice(&13_u16.to_be_bytes());
        subtable.extend_from_slice(&0_u16.to_be_bytes());
        subtable.extend_from_slice(&28_u32.to_be_bytes());
        subtable.extend_from_slice(&0_u32.to_be_bytes());
        subtable.extend_from_slice(&1_u32.to_be_bytes());
        subtable.extend_from_slice(&0x20_u32.to_be_bytes());
        subtable.extend_from_slice(&0x7E_u32.to_be_bytes());
        subtable.extend_from_slice(&1_u32.to_be_bytes());
        subtable
    }

    /// A CFF table: the name, the top dict, the charset, the charstrings and the private dict with
    /// its local subrs, plus the Font DICT INDEX and FDSelect a CID-keyed font states.
    fn cff(&self, glyphs: &[Glyph]) -> Vec<u8> {
        let count = glyphs.len();
        let charstrings: Vec<Vec<u8>> = glyphs
            .iter()
            .map(|glyph| {
                if glyph.outline.is_empty() {
                    Vec::new()
                } else {
                    SQUARE.to_vec()
                }
            })
            .collect();
        let charstrings = index(&charstrings);
        let charset = self.cff_charset(count);
        // A private dict that states its local subrs' offset, and the subrs right behind it, so the
        // pair is one run whose internal offset holds. The dict's own size is the two bytes it
        // states, not the run's.
        let subrs = index(&[RETURN.to_vec()]);
        let mut private = vec![u8::try_from(PRIVATE_SIZE + 139).unwrap_or(0), 19];
        private.extend_from_slice(&subrs);

        let header = [1_u8, 0, 4, 4];
        let names = index(&[b"TestFont".to_vec()]);
        let strings = index(&[]);
        let global_subrs = index(&[]);
        let fd_select = self.cff_fd_select(count);

        // Every offset is stated in the format's five-byte integer, so the Top DICT's size does not
        // depend on the offsets it states: it is written once with zeroes to measure it, then again
        // with the offsets the layout gives.
        let private_size = i32::try_from(PRIVATE_SIZE).unwrap_or(0);
        let dict = |charset_at: i32,
                    charstrings_at: i32,
                    private_at: i32,
                    select_at: i32,
                    array_at: i32| {
            let mut dict = Vec::new();
            dict.extend_from_slice(&[139, 139, 139, 139, 5]); // FontBBox 0 0 0 0
            for (value, operator) in [(charset_at, OP_CHARSET), (charstrings_at, OP_CHARSTRINGS)] {
                dict.push(29);
                dict.extend_from_slice(&value.to_be_bytes());
                dict.push(operator);
            }
            dict.push(29);
            dict.extend_from_slice(&private_size.to_be_bytes());
            dict.push(29);
            dict.extend_from_slice(&private_at.to_be_bytes());
            dict.push(OP_PRIVATE);
            if self.cid {
                // ROS: the registry and ordering SIDs, then the supplement.
                for value in [391_i32, 392, 0] {
                    dict.push(29);
                    dict.extend_from_slice(&value.to_be_bytes());
                }
                dict.extend_from_slice(&[12, 30]);
                for (value, second) in [(select_at, 37_u8), (array_at, 36)] {
                    dict.push(29);
                    dict.extend_from_slice(&value.to_be_bytes());
                    dict.extend_from_slice(&[12, second]);
                }
            }
            dict
        };

        let top_size = index(&[dict(0, 0, 0, 0, 0)]).len();
        let mut at = header.len() + names.len() + top_size + strings.len() + global_subrs.len();
        let charset_at = at;
        at += charset.len();
        let charstrings_at = at;
        at += charstrings.len();
        let private_at = at;
        at += private.len();
        let select_at = at;
        let array_at = at + if self.cid { fd_select.len() } else { 0 };
        let top = index(&[dict(
            i32::try_from(charset_at).unwrap_or(0),
            i32::try_from(charstrings_at).unwrap_or(0),
            i32::try_from(private_at).unwrap_or(0),
            i32::try_from(select_at).unwrap_or(0),
            i32::try_from(array_at).unwrap_or(0),
        )]);
        let fd_array = if self.cid {
            let mut fd = Vec::new();
            fd.push(29);
            fd.extend_from_slice(&private_size.to_be_bytes());
            fd.push(29);
            fd.extend_from_slice(&i32::try_from(private_at).unwrap_or(0).to_be_bytes());
            fd.push(OP_PRIVATE);
            index(&[fd])
        } else {
            Vec::new()
        };

        let mut cff = Vec::new();
        cff.extend_from_slice(&header);
        cff.extend_from_slice(&names);
        cff.extend_from_slice(&top);
        cff.extend_from_slice(&strings);
        cff.extend_from_slice(&global_subrs);
        cff.extend_from_slice(&charset);
        cff.extend_from_slice(&charstrings);
        cff.extend_from_slice(&private);
        if self.cid {
            cff.extend_from_slice(&fd_select);
            cff.extend_from_slice(&fd_array);
        }
        cff
    }

    /// The CFF charset: format 0, the SID or CID of every glyph after the missing one.
    fn cff_charset(&self, count: usize) -> Vec<u8> {
        let mut charset = vec![0_u8];
        for glyph in 1..count {
            charset.extend_from_slice(&u16::try_from(glyph).unwrap_or(0).to_be_bytes());
        }
        charset
    }

    /// The CFF FDSelect: format 3, one range giving every glyph to the first Font DICT.
    fn cff_fd_select(&self, count: usize) -> Vec<u8> {
        let mut select = vec![3_u8];
        select.extend_from_slice(&1_u16.to_be_bytes());
        select.extend_from_slice(&1_u16.to_be_bytes());
        select.push(0);
        select.extend_from_slice(&u16::try_from(count).unwrap_or(0).to_be_bytes());
        select
    }
}

/// One INDEX holding `items`.
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    if items.is_empty() {
        return vec![0, 0];
    }
    let length: usize = items.iter().map(Vec::len).sum();
    let size = if length + 1 < 0x100 {
        1
    } else if length + 1 < 0x1_0000 {
        2
    } else {
        3
    };
    let mut out = Vec::new();
    out.extend_from_slice(&u16::try_from(items.len()).unwrap_or(0).to_be_bytes());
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

/// An offset written big-endian in `size` bytes.
fn write_offset(out: &mut Vec<u8>, offset: usize, size: usize) {
    for index in (0..size).rev() {
        out.push(u8::try_from((offset >> (8 * index)) & 0xff).unwrap_or(0));
    }
}

/// A face that draws every character of `characters` with its own glyph, five hundred units wide, and
/// a space it places and never draws.
#[must_use]
pub fn face(family: &str, characters: &str) -> Builder {
    face_with(family, characters, &SQUARE_OUTLINE)
}

/// [`face`], drawing its glyphs as `outline`.
#[must_use]
pub fn face_with(family: &str, characters: &str, outline: &[u8]) -> Builder {
    let mut face = Builder::new(family).glyph(1, 250, &[]).map(' ', 1);
    for (number, character) in characters.chars().enumerate() {
        let id = u16::try_from(number).expect("a glyph id") + 2;
        face = face.glyph(id, 500, outline).map(character, id);
    }
    face
}

/// A document's set holding one [`face`] drawing every character of `text` the same width, so a page
/// of it at ten points is a page of five-point characters whatever script the text is in. A space
/// keeps the face's own invisible one.
#[must_use]
pub fn uniform(text: &str) -> Faces {
    let characters: std::collections::BTreeSet<char> =
        text.chars().filter(|character| *character != ' ').collect();
    let characters: String = characters.into_iter().collect();
    Faces::of(vec![face("Fixture", &characters).build()]).document()
}

/// `faces` as one document draws with: what the set parses and chooses is kept for that document and
/// dropped with it, which is what a renderer arm builds for the document it draws.
#[must_use]
pub fn document(faces: &Faces) -> Faces {
    faces.document()
}

/// A collection wrapping already-built sfnts.
#[must_use]
pub fn collection(faces: Vec<Vec<u8>>) -> Vec<u8> {
    let mut collection = Vec::new();
    collection.extend_from_slice(b"ttcf");
    collection.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    collection.extend_from_slice(&u32::try_from(faces.len()).unwrap_or(0).to_be_bytes());
    let mut at = 12 + 4 * faces.len();
    for face in &faces {
        at = at.next_multiple_of(4);
        collection.extend_from_slice(&u32::try_from(at).unwrap_or(0).to_be_bytes());
        at += face.len();
    }
    // A member's table offsets are counted from the start of the file, as the format states, so a
    // member copied into a collection has every record moved to where its bytes now sit.
    for face in &faces {
        collection.resize(collection.len().next_multiple_of(4), 0);
        let start = collection.len();
        collection.extend_from_slice(face);
        let count = usize::from(u16::from_be_bytes([face[4], face[5]]));
        for index in 0..count {
            let record = start + 12 + 16 * index;
            let stated = u32::from_be_bytes([
                collection[record + 8],
                collection[record + 9],
                collection[record + 10],
                collection[record + 11],
            ]);
            let moved = stated.saturating_add(u32::try_from(start).unwrap_or(0));
            collection[record + 8..record + 12].copy_from_slice(&moved.to_be_bytes());
        }
    }
    collection
}

/// The bytes of `font` as Word stores it: the first 32 XORed with the key `guid` makes.
#[must_use]
pub fn obfuscate_word(font: &[u8], guid: &[u8; 16]) -> Vec<u8> {
    let mut bytes = font.to_vec();
    let key = key(guid);
    for (index, byte) in bytes.iter_mut().take(32).enumerate() {
        *byte ^= key[index % 16];
    }
    bytes
}

/// The bytes of `font` as a presentation stores it: the whole of it XORed with the key `guid` makes,
/// rather than its first 32 bytes.
#[must_use]
pub fn obfuscate_fntdata(font: &[u8], guid: &[u8; 16]) -> Vec<u8> {
    let mut bytes = font.to_vec();
    let key = key(guid);
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte ^= key[index % 16];
    }
    bytes
}

/// The bytes of `program` inside an EOT container, the way a presentation embeds a face: the version
/// 1 header the format states — its fixed fields, then the family, style, version and full names,
/// each a little-endian size and UTF-16 bytes with a padding word after it, and the program after the
/// last. The container is not scrambled: pair it with [`obfuscate_fntdata`] for a deck's member.
#[must_use]
pub fn eot(program: &[u8], family: &str) -> Vec<u8> {
    let mut container = vec![0_u8; EOT_HEADER];
    container[4..8].copy_from_slice(&u32::try_from(program.len()).unwrap_or(0).to_le_bytes());
    container[8..12].copy_from_slice(&EOT_VERSION.to_le_bytes());
    container[28..32].copy_from_slice(&400_u32.to_le_bytes());
    container[34..36].copy_from_slice(&EOT_MAGIC.to_le_bytes());
    let mut names = [family, "Regular", "Version 1.000", family]
        .into_iter()
        .peekable();
    while let Some(name) = names.next() {
        let bytes = utf16_le(name);
        container.extend_from_slice(&u16::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
        container.extend_from_slice(&bytes);
        if names.peek().is_some() {
            container.extend_from_slice(&0_u16.to_le_bytes());
        }
    }
    container.extend_from_slice(program);
    let size = u32::try_from(container.len()).unwrap_or(0);
    container[0..4].copy_from_slice(&size.to_le_bytes());
    container
}

/// The bytes an EOT header's fixed fields take, before its first name.
const EOT_HEADER: usize = 82;
/// The magic number every EOT header states: `LP`, little-endian.
const EOT_MAGIC: u16 = 0x504C;
/// The version whose header the container [`eot`] builds states: the first, which ends at the last
/// name.
const EOT_VERSION: u32 = 0x0001_0000;

/// `text` as the UTF-16LE bytes an EOT header states a name in.
fn utf16_le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The XOR key a GUID makes: its sixteen bytes in reverse order, which is all the derivation
/// ECMA-376 Part 1 §17.8.1 states.
fn key(guid: &[u8; 16]) -> [u8; 16] {
    let mut key = [0_u8; 16];
    for (index, byte) in guid.iter().rev().enumerate() {
        key[index] = *byte;
    }
    key
}

/// The version a TrueType sfnt states.
const TRUE_TYPE: u32 = 0x0001_0000;
/// The version a CFF-flavoured sfnt states.
const CFF_FLAVOUR: u32 = 0x4F54_544F;

/// An sfnt of `version` holding `tables`: the directory, the tables and `head`'s checksum
/// adjustment.
fn assemble(version: u32, mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|table| table.0);
    let count = u16::try_from(tables.len()).unwrap_or(0);
    let mut program = Vec::new();
    program.extend_from_slice(&version.to_be_bytes());
    program.extend_from_slice(&count.to_be_bytes());
    let power = 1_usize << tables.len().ilog2();
    program.extend_from_slice(&u16::try_from(power * 16).unwrap_or(0).to_be_bytes());
    program.extend_from_slice(
        &u16::try_from(tables.len().ilog2())
            .unwrap_or(0)
            .to_be_bytes(),
    );
    program.extend_from_slice(
        &u16::try_from((tables.len() - power) * 16)
            .unwrap_or(0)
            .to_be_bytes(),
    );

    let mut at = 12 + 16 * tables.len();
    let mut offsets = Vec::with_capacity(tables.len());
    for (_, data) in &tables {
        at = at.next_multiple_of(4);
        offsets.push(at);
        at += data.len();
    }
    for ((tag, data), offset) in tables.iter().zip(&offsets) {
        program.extend_from_slice(tag);
        program.extend_from_slice(&checksum(data).to_be_bytes());
        program.extend_from_slice(&u32::try_from(*offset).unwrap_or(0).to_be_bytes());
        program.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
    }
    for ((_, data), offset) in tables.iter().zip(&offsets) {
        program.resize(*offset, 0);
        program.extend_from_slice(data);
    }
    program.resize(at, 0);
    if let Some(index) = tables.iter().position(|(tag, _)| tag == b"head") {
        let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&program));
        let at = offsets[index] + 8;
        if let Some(field) = program.get_mut(at..at + 4) {
            field.copy_from_slice(&adjustment.to_be_bytes());
        }
    }
    program
}

/// A table's checksum: its bytes as big-endian words, summed, the last word zero-padded.
fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0_u32;
    for word in data.chunks(4) {
        let mut bytes = [0_u8; 4];
        bytes[..word.len()].copy_from_slice(word);
        sum = sum.wrapping_add(u32::from_be_bytes(bytes));
    }
    sum
}
