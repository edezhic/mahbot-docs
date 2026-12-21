//! The subset a produced PDF embeds, and the face it is a subset of.
//!
//! The face itself is [`crate::font`]'s: a font file, parsed once, with its tables, its metrics and
//! its character map. What a produced file embeds is not that font but the glyphs it draws, and a
//! face draws with one of two programs, so there are two embedding paths:
//!
//! - a **`glyf` face** embeds an sfnt — the tables the reference keeps: `head`, `hhea`,
//!   `loca`, `maxp`, `glyf` and `hmtx`, the hinting tables (`cvt `, `prep`, `fpgm`) when the face
//!   states them, and no `cmap`, `post`, `name` or `OS/2` — with glyph 0 first and every requested
//!   glyph renumbered consecutively in first-use order, so the CID a glyph is drawn with is its
//!   index in the subset. A composite glyph names its components by glyph id, so the components join
//!   the subset behind the requested glyphs and each record's id is rewritten to the component's
//!   CID; without that rewrite the subset would point at glyphs it does not carry. The file's
//!   `head.checksumAdjustment` is what makes the whole program sum to `0xB1B0AFBA`, so it is written
//!   last, over the file the tables make. A PDF states this program as `/FontFile2` under a
//!   `CIDFontType2` descendant;
//! - a **CFF face** embeds a bare CFF program carrying exactly those glyphs, in that same order,
//!   written by [`crate::font::cff::Cff::subset`]: the charstrings renumbered, the charset and the
//!   FDSelect restated, and the global and local subroutines carried as the font states them. A PDF
//!   states this program as `/FontFile3` with `/Subtype /CIDFontType0C` under a `CIDFontType0`
//!   descendant.
//!
//! Both paths state the same CID mapping — the subset's own indices — so both state the same `/W`
//! array and the same `/ToUnicode` map, and a caller draws with the codes [`Subset::code`] answers
//! whatever outlines the face has. Each subset also carries a six-letter tag derived from the
//! program it wrote: a reader identifies an embedded subset by that tag, and two subsets of one face
//! on one page must not share a name.

use std::collections::HashMap;

use crate::font::FontError;
use crate::font::Glyph;
use crate::font::sfnt;

pub(crate) use crate::font::Face;

impl Face {
    /// The subset carrying every glyph `glyphs` names, in first-use order, with the characters each
    /// one draws where the caller knows them.
    ///
    /// A page that draws a shaped run addresses glyphs rather than characters — the shaper has
    /// already substituted and reordered them — so it asks for the glyphs its segments name and keeps
    /// what each glyph stands for only for the subset's `/ToUnicode` map. What a glyph stands for is
    /// a cluster's characters and not one character: see
    /// [`set::Drawn::glyphs`](crate::font::set::Drawn::glyphs).
    ///
    /// A subset addresses each glyph it carries with a `u16`, so a glyph set that does not fit is
    /// refused rather than asserted: the face is a document's, and a document must not be able to
    /// panic the writer.
    pub(crate) fn subset_glyphs(
        &self,
        glyphs: &[(u16, Option<String>)],
    ) -> Result<Subset, FontError> {
        self.build(glyphs)
    }

    /// The subset of the glyphs `wanted` names: each glyph in first-use order, with each character
    /// a box is drawn for carrying a CID of its own, and each composite's components pulled in
    /// behind the glyphs the caller asked for.
    ///
    /// A character no face holds is drawn as the missing glyph, and two such characters draw the same
    /// outline and advance; each still takes a CID of its own so the `/ToUnicode` map states the
    /// character that box stood for. The first stands on CID 0, the missing glyph's own.
    fn build(&self, wanted: &[(u16, Option<String>)]) -> Result<Subset, FontError> {
        let mut remap = Remapper::new();
        let mut cids = HashMap::new();
        // The CID a character no face holds is boxed under, in the order the boxes were met: the
        // first is CID 0, the missing glyph itself.
        let mut missing: HashMap<char, u16> = HashMap::new();
        // The characters each CID was first requested for, in CID order: a glyph only a composite
        // pulled in has none.
        let mut first_use: Vec<Option<String>> = vec![None];
        for (glyph, characters) in wanted {
            if *glyph == 0 {
                let Some(characters) = characters else {
                    continue;
                };
                let Some(character) = characters.chars().next() else {
                    continue;
                };
                if missing.contains_key(&character) {
                    continue;
                }
                let cid = if missing.is_empty() {
                    0
                } else {
                    remap.another_missing()?
                };
                missing.insert(character, cid);
                let at = usize::from(cid);
                if first_use.len() <= at {
                    first_use.resize(at + 1, None);
                }
                first_use[at] = Some(characters.clone());
                continue;
            }
            let cid = remap.add(*glyph)?;
            cids.insert(*glyph, cid);
            while first_use.len() <= usize::from(cid) {
                first_use.push(None);
            }
            if let Some(characters) = characters {
                first_use[usize::from(cid)].get_or_insert_with(|| characters.clone());
            }
        }

        // A composite names its components by glyph id, so each component joins the subset behind
        // the requested glyphs; the walk continues because a component may be composite itself.
        let mut next = 1;
        while next < remap.order.len() {
            let glyph = remap.order[next];
            if self.is_composite(glyph) {
                for component in self.components(glyph) {
                    remap.add(component.glyph)?;
                }
            }
            next += 1;
        }

        // A subset addresses each glyph it carries with a `u16`, so a glyph set that does not fit is
        // refused rather than asserted: the face is a document's, and a document must not be able to
        // panic the writer.
        let count = u16::try_from(remap.order.len()).map_err(|_| too_many_glyphs())?;
        // The two embedding paths: a `glyf` face's tables assembled into an sfnt, or a CFF face's
        // charstrings written as a bare program. Both carry the glyphs in CID order, so the CIDs
        // below address either one. A face that states no missing glyph of its own embeds the
        // engine's box at every CID a box is drawn under where the caller asked for one: a character
        // no face holds is drawn as a box at the missing glyph's advance, whoever draws it.
        let boxed = !missing.is_empty() && !self.has_outline(0);
        let order: Vec<Glyph> = remap
            .order
            .iter()
            .map(|&glyph| {
                if glyph == 0 && boxed {
                    Glyph::Box(self.advance(0))
                } else {
                    Glyph::Face(glyph)
                }
            })
            .collect();
        let (program, outlines) = match self.cff() {
            Some(cff) => (
                cff.subset(&order, self.units_per_em())
                    .ok_or_else(too_many_glyphs)?,
                Outlines::Cff,
            ),
            None => (
                sfnt::truetype(self, &order, count, &remap.map, true)
                    .ok_or_else(too_many_tables)?,
                Outlines::TrueType,
            ),
        };

        Ok(Subset {
            tag: tag(&program),
            program,
            outlines,
            cids,
            missing,
            widths: remap
                .order
                .iter()
                .map(|&glyph| glyph_space(self.advance(glyph), self.units_per_em()))
                .collect(),
            unicode: first_use
                .iter()
                .enumerate()
                .filter_map(|(cid, characters)| {
                    let cid = u16::try_from(cid).ok()?;
                    Some((cid, characters.clone()?))
                })
                .collect(),
        })
    }
}

/// One subset font and the CID mapping its caller draws with.
pub(crate) struct Subset {
    /// The program a PDF states for the subset: the `/FontFile2` sfnt a `glyf` face's subset is, or
    /// the `/FontFile3` CFF program a CFF face's is, whichever the face's outlines take.
    pub(super) program: Vec<u8>,
    /// Which of the two programs `program` is, and so which of the two dictionaries states it.
    pub(super) outlines: Outlines,
    /// The six-letter tag the subset's name carries, derived from the program.
    pub(super) tag: String,
    /// The CID for a glyph of the face, which is how a shaped run addresses the subset.
    pub(super) cids: HashMap<u16, u16>,
    /// The CID a character no face holds is boxed under: the first stands on CID 0, the missing
    /// glyph's own, and each other character a box is drawn for takes a CID of its own so the
    /// `/ToUnicode` map states it.
    pub(super) missing: HashMap<char, u16>,
    /// Advance widths indexed by CID, in 1000-unit glyph space (the PDF `/W` values).
    pub(super) widths: Vec<u16>,
    /// The characters each CID draws, in CID order, CID 0 included: a box stands for the character
    /// it was drawn for, so the `/ToUnicode` map states it rather than leaving a null in the text.
    pub(super) unicode: Vec<(u16, String)>,
}

/// Which of the two programs a subset carries, and so which of the two dictionaries states it.
pub(super) use crate::font::Outlines;

impl Subset {
    /// The two-byte code `glyph` is drawn with, and 0 — the font's own missing glyph — for one the
    /// subset does not carry.
    pub(crate) fn code(&self, glyph: u16) -> u16 {
        self.cids.get(&glyph).copied().unwrap_or(0)
    }

    /// The two-byte code a glyph is drawn with, when the character it is drawn for is known: the
    /// missing glyph takes the CID its character's box was given, and every other glyph the CID it
    /// was carried under.
    pub(crate) fn code_for(&self, glyph: u16, character: Option<char>) -> u16 {
        if glyph != 0 {
            return self.code(glyph);
        }
        character
            .and_then(|character| self.missing.get(&character).copied())
            .unwrap_or(0)
    }

    /// The name the subset's font is stated under, from the name its caller draws it by: a reader
    /// identifies an embedded subset by the six-letter tag in front of the name, and two subsets of
    /// one face on one page must not share a name.
    pub(crate) fn name(&self, base: &str) -> String {
        format!("{}+{base}", self.tag)
    }
}

/// The six-letter tag a subset's name carries, from the program the subset wrote.
///
/// The program is the face reduced to exactly the glyphs this subset carries, so hashing it is
/// deterministic in exactly the pair a tag has to tell apart: the same face and the same glyphs
/// always answer the same tag, and two subsets of one face on one page — different glyphs, different
/// program — answer different ones.
fn tag(program: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(program)
        .iter()
        .take(6)
        .map(|byte| char::from(b'A' + byte % 26))
        .collect()
}

/// A glyph's advance in the 1000-unit glyph space a PDF states widths in.
fn glyph_space(advance: u16, units_per_em: u16) -> u16 {
    // A face states at least one unit to the em, and one stating none is refused when it is parsed.
    // The division is total all the same — a face is a document's, and a refusal is a sentence where
    // a panic is not — and a face that states no em is read in the glyph space's own, which is what a
    // width is stated against.
    let em = u32::from(if units_per_em == 0 {
        1000
    } else {
        units_per_em
    });
    let scaled = u32::from(advance) * 1000 + em / 2;
    u16::try_from(scaled / em).unwrap_or(u16::MAX)
}

/// What a subset refuses when the glyphs it must carry do not fit: a CID is a `u16`, so a set of
/// more than it can name is one no subset states.
fn too_many_glyphs() -> FontError {
    FontError::Bound {
        what: "glyphs in one subset",
        bound: usize::from(u16::MAX),
    }
}

/// A subset whose table offset or length does not fit the `u32` that states it: unreachable with the
/// tables a subset writes, and refused rather than clamped into a record that addresses the wrong
/// bytes.
fn too_many_tables() -> FontError {
    FontError::Bound {
        what: "bytes in one table of a subset",
        // The `u32` a directory record states a table's length in: a table that does not fit it is
        // refused rather than clamped into a length that addresses the wrong bytes.
        bound: u32::MAX as usize,
    }
}

/// The glyph ids a subset keeps, in CID order.
struct Remapper {
    /// `order[cid]` is the original glyph id the CID stands for.
    order: Vec<u16>,
    /// The CID an original glyph id was given.
    map: HashMap<u16, u16>,
}

impl Remapper {
    /// The remapper of every subset: glyph 0, the missing-glyph, is CID 0.
    fn new() -> Self {
        let mut map = HashMap::new();
        map.insert(0, 0);
        Self {
            order: vec![0],
            map,
        }
    }

    /// The CID for a glyph, giving it the next one when it is new, or what about the subset cannot
    /// be written when every CID a `u16` can name is taken.
    fn add(&mut self, glyph: u16) -> Result<u16, FontError> {
        if let Some(&cid) = self.map.get(&glyph) {
            return Ok(cid);
        }
        let cid = u16::try_from(self.order.len()).map_err(|_| too_many_glyphs())?;
        self.order.push(glyph);
        self.map.insert(glyph, cid);
        Ok(cid)
    }

    /// The next CID for the missing glyph: each other character a box is drawn for stands on a CID
    /// of its own that carries the same glyph.
    fn another_missing(&mut self) -> Result<u16, FontError> {
        let cid = u16::try_from(self.order.len()).map_err(|_| too_many_glyphs())?;
        self.order.push(0);
        Ok(cid)
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, Outlines, Subset};
    use crate::font::set::Faces;
    use crate::font::sfnt::checksum;
    use crate::test_support::font::Builder;
    use crate::writing::pdf::{draw, graph, page};
    use lopdf::Object;
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    use crate::test_support::font::SQUARE_OUTLINE;

    /// The subset `characters` name, as a caller that draws characters asks for it: the glyph each
    /// one maps to, in the order the characters state them.
    fn subset_of(face: &Face, characters: &[char]) -> Subset {
        let wanted: Vec<(u16, Option<String>)> = characters
            .iter()
            .map(|character| (face.mapped(*character), Some(character.to_string())))
            .collect();
        face.subset_glyphs(&wanted)
            .expect("the glyphs the face states fit a subset")
    }

    #[test]
    fn a_missing_character_is_cid_zero_at_its_advance_and_states_its_character() {
        // A character no face draws is the missing glyph, CID 0: its advance is the face's missing
        // glyph's — what the dictionary states as `/DW` — and its `/ToUnicode` entry states the
        // character the box stood for rather than leaving a null in the text. A second character no
        // face holds draws the same outline and advance under a CID of its own, so the map states
        // each character rather than collapsing them into the first.
        let missing = '\u{10FFFD}';
        let other = '\u{10FFFC}';
        let face = Face::bundled();
        let subset = face
            .subset_glyphs(&[
                (0, Some(missing.to_string())),
                (0, Some(other.to_string())),
                (0, Some(missing.to_string())),
            ])
            .expect("the missing glyph fits a subset");
        assert_eq!(subset.code(0), 0, "the missing glyph is CID 0");
        assert_eq!(
            subset.code_for(0, Some(missing)),
            0,
            "the first boxed character stands on the missing glyph's own CID"
        );
        assert_eq!(
            subset.code_for(0, Some(other)),
            1,
            "a second boxed character takes a CID of its own"
        );
        assert_eq!(
            subset.widths[0],
            super::glyph_space(face.advance(0), face.units_per_em()),
            "CID 0 states the face's missing-glyph advance"
        );
        assert_eq!(
            subset.widths[1], subset.widths[0],
            "the second box takes the same advance"
        );
        assert_eq!(
            subset.unicode,
            vec![(0, missing.to_string()), (1, other.to_string())],
            "the map states each character its box stood for"
        );

        // A face that states no outline for its missing glyph embeds the engine's box in its place.
        let blank = Builder::new("Fixture Blank")
            .glyph(0, 600, &[])
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('a', 1)
            .build();
        let parsed = super::Face::parse(blank.into(), 0).expect("the fixture parses");
        let subset = parsed
            .subset_glyphs(&[(0, Some(missing.to_string())), (0, Some(other.to_string()))])
            .expect("the missing glyph fits a subset");
        let program =
            crate::font::Face::parse(subset.program.into(), 0).expect("the subset is a font");
        assert!(
            !program.glyph_data(0).is_empty(),
            "the engine's box stands at CID 0"
        );
        assert!(
            !program.glyph_data(1).is_empty(),
            "and at the CID the second boxed character stands on"
        );
        assert_eq!(program.advance(0), 600, "at the missing glyph's advance");
    }

    /// The sfnt tables a subset carries, read back out of the program it states.
    fn tables(program: &[u8]) -> Vec<(String, Vec<u8>)> {
        let count = usize::from(u16::from_be_bytes([program[4], program[5]]));
        let mut tables = Vec::new();
        for index in 0..count {
            let at = 12 + 16 * index;
            let tag = String::from_utf8_lossy(&program[at..at + 4]).into_owned();
            let offset = u32::from_be_bytes([
                program[at + 8],
                program[at + 9],
                program[at + 10],
                program[at + 11],
            ]);
            let length = u32::from_be_bytes([
                program[at + 12],
                program[at + 13],
                program[at + 14],
                program[at + 15],
            ]);
            let offset = usize::try_from(offset).expect("a table offset");
            let length = usize::try_from(length).expect("a table length");
            tables.push((tag, program[offset..offset + length].to_vec()));
        }
        tables
    }

    /// One table of a program, by tag.
    fn table_of(program: &[u8], tag: &str) -> Vec<u8> {
        tables(program)
            .into_iter()
            .find(|(found, _)| found == tag)
            .unwrap_or_else(|| panic!("the program states `{tag}`"))
            .1
    }

    /// A big-endian `u16` in a table.
    fn word(data: &[u8], at: usize) -> u16 {
        u16::from_be_bytes([data[at], data[at + 1]])
    }

    /// The checksum a table states about itself.

    #[test]
    fn an_empty_table_list_states_zeroes_rather_than_underflowing() {
        let program = crate::font::sfnt::assemble(crate::font::sfnt::TRUETYPE, Vec::new())
            .expect("no tables fit an sfnt");
        assert_eq!(program.len(), 12, "the offset table alone");
        assert_eq!(
            &program[4..12],
            &[0, 0, 0, 0, 0, 0, 0, 0],
            "no table count and no search parameters"
        );
    }

    #[test]
    fn a_subset_carries_the_nine_tables_and_renumbers_its_glyphs() {
        let face = Face::bundled();
        let characters = ['A', 'V', 'A', 'T', 'A', 'R'];
        let subset = subset_of(face, &characters);

        let mut distinct = BTreeSet::new();
        for &character in &characters {
            distinct.insert(face.glyph(character));
        }
        let tags: BTreeSet<String> = tables(&subset.program)
            .into_iter()
            .map(|(tag, _)| tag)
            .collect();
        let expected: BTreeSet<String> = [
            "head", "hhea", "loca", "maxp", "cvt ", "prep", "glyf", "hmtx", "fpgm",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        assert_eq!(tags, expected);
        let maxp = table_of(&subset.program, "maxp");
        assert_eq!(
            usize::from(word(&maxp, 4)),
            distinct.len() + 1,
            "glyph 0 and one CID per distinct glyph"
        );
        assert_eq!(
            subset.cids.len(),
            distinct.len(),
            "one CID per distinct glyph"
        );
        assert_ne!(subset.code(face.mapped('A')), 0);
        assert_eq!(
            subset
                .unicode
                .iter()
                .filter(|(_, characters)| characters == "A")
                .count(),
            1,
            "the repeated 'A' is one CID"
        );
        assert_eq!(subset.code(face.mapped('漢')), 0);
        assert!(subset.program.len() < 20_000);
    }

    #[test]
    fn a_composite_glyph_brings_its_components() {
        let face = Face::bundled();
        let subset = subset_of(face, &['Ё']);
        let maxp = table_of(&subset.program, "maxp");
        let count = usize::from(word(&maxp, 4));
        assert!(count > 2, "the composite and its components are carried");

        let glyf = table_of(&subset.program, "glyf");
        let loca = table_of(&subset.program, "loca");
        let mut composites = 0;
        for cid in 1..count {
            let start = usize::try_from(u32::from_be_bytes([
                loca[4 * cid],
                loca[4 * cid + 1],
                loca[4 * cid + 2],
                loca[4 * cid + 3],
            ]))
            .expect("a glyph offset");
            let end = usize::try_from(u32::from_be_bytes([
                loca[4 * (cid + 1)],
                loca[4 * (cid + 1) + 1],
                loca[4 * (cid + 1) + 2],
                loca[4 * (cid + 1) + 3],
            ]))
            .expect("a glyph offset");
            let data = &glyf[start..end];
            // A composite's first field is its contour count, negative for a glyph made of others.
            if data.len() < 2 || i16::from_be_bytes([data[0], data[1]]) >= 0 {
                continue;
            }
            composites += 1;
            let mut at = 10;
            loop {
                let flags = word(data, at);
                let component = usize::from(word(data, at + 2));
                assert!(
                    component < count,
                    "the component's id is a CID of this subset"
                );
                at += 4;
                at += if flags & 0x0001 == 0 { 2 } else { 4 };
                at += if flags & 0x0008 != 0 {
                    2
                } else if flags & 0x0040 != 0 {
                    4
                } else if flags & 0x0080 != 0 {
                    8
                } else {
                    0
                };
                if flags & 0x0020 == 0 {
                    break;
                }
            }
        }
        assert!(composites > 0, "the requested character is composite");
    }

    #[test]
    fn a_composite_that_names_glyphs_the_face_does_not_state_is_subset_by_the_glyphs_it_does() {
        // A crafted face: a composite glyph naming every id a `u16` can hold, of which the face
        // states three. A component past the face's own glyph count is not a glyph the face states,
        // so it is dropped rather than carried — and the subset that would name 65536 of them is one
        // a `u16` CID cannot address, which is a refusal rather than a panic.
        let mut data = vec![0xff, 0xff, 0, 1, 0, 0, 0, 0, 0, 0];
        // Every id a `u16` can hold but the composite's own: a glyph naming itself is a ring, which
        // the face refuses when it is parsed.
        let named: Vec<u16> = (0..=u16::MAX).filter(|id| *id != 1).collect();
        for (at, id) in named.iter().enumerate() {
            let flags: u16 = if at + 1 == named.len() { 0 } else { 0x0020 };
            data.extend_from_slice(&flags.to_be_bytes());
            data.extend_from_slice(&id.to_be_bytes());
            data.extend_from_slice(&[0, 0]);
        }
        let font = Builder::new("Crowded")
            .glyph(1, 500, &data)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .build();
        let face = Face::parse(std::sync::Arc::from(font), 0).expect("the built face parses");
        let subset = face
            .subset_glyphs(&[(1, Some("a".to_owned()))])
            .expect("the glyphs the face states fit a subset");
        let maxp = table_of(&subset.program, "maxp");
        assert_eq!(usize::from(word(&maxp, 4)), 3, "the three glyphs it states");
        let components: Vec<u16> = face
            .components(1)
            .into_iter()
            .map(|component| component.glyph)
            .collect();
        assert_eq!(
            components,
            [0, 2],
            "only the ids the face states are its components"
        );
    }

    #[test]
    fn a_face_that_states_no_units_to_the_em_still_states_an_advance() {
        // The face is refused when it is parsed, and this division is total regardless: a document's
        // font must not be able to panic the writer, so an em of zero scales nothing.
        assert_eq!(
            super::glyph_space(500, 0),
            500,
            "a face stating no em is read in the glyph space's own"
        );
        assert_eq!(super::glyph_space(500, 1000), 500);
        assert_eq!(super::glyph_space(500, 2048), 244);
    }

    #[test]
    fn the_subset_is_small_and_the_to_unicode_map_is_first_use() {
        let face = Face::bundled();
        let characters = ['Ё', 'A', 'Ё', 'B'];
        let subset = subset_of(face, &characters);

        let mut expected: Vec<(u16, String)> = Vec::new();
        for &character in &characters {
            let cid = subset.code(face.mapped(character));
            if cid != 0 && !expected.iter().any(|(seen, _)| *seen == cid) {
                expected.push((cid, character.to_string()));
            }
        }
        assert_eq!(subset.unicode, expected);

        let mut seen = HashMap::new();
        for (cid, characters) in &subset.unicode {
            assert_ne!(*cid, 0);
            assert_eq!(seen.insert(*cid, characters), None, "one entry per CID");
        }
        assert!(subset.program.len() < 20_000);
        assert_eq!(
            subset.widths.len(),
            usize::from(word(&table_of(&subset.program, "maxp"), 4))
        );
    }

    #[test]
    fn the_program_is_a_checksummed_sfnt_a_parser_accepts() {
        let face = Face::bundled();
        let subset = subset_of(face, &['A', 'Ё', 'é']);
        let program = &subset.program;

        let count = usize::from(u16::from_be_bytes([program[4], program[5]]));
        let mut previous = String::new();
        for index in 0..count {
            let at = 12 + 16 * index;
            let tag = String::from_utf8_lossy(&program[at..at + 4]).into_owned();
            assert!(tag > previous, "the directory is sorted by tag");

            let stated = u32::from_be_bytes([
                program[at + 4],
                program[at + 5],
                program[at + 6],
                program[at + 7],
            ]);
            let offset = u32::from_be_bytes([
                program[at + 8],
                program[at + 9],
                program[at + 10],
                program[at + 11],
            ]);
            let length = u32::from_be_bytes([
                program[at + 12],
                program[at + 13],
                program[at + 14],
                program[at + 15],
            ]);
            assert_eq!(offset % 4, 0, "a table starts on a word");
            let offset = usize::try_from(offset).expect("a table offset");
            let length = usize::try_from(length).expect("a table length");
            let mut data = program[offset..offset + length].to_vec();
            if tag == "head" {
                // The directory states `head`'s checksum with the adjustment still zero.
                data[8..12].fill(0);
            }
            assert_eq!(checksum(&data), stated);
            previous = tag;
        }
        assert_eq!(checksum(program), 0xB1B0_AFBA, "the file's own checksum");

        // Zeroing the adjustment states the sum the field corrects.
        let mut zeroed = program.clone();
        for index in 0..count {
            let at = 12 + 16 * index;
            if &zeroed[at..at + 4] == b"head" {
                let offset = usize::try_from(u32::from_be_bytes([
                    zeroed[at + 8],
                    zeroed[at + 9],
                    zeroed[at + 10],
                    zeroed[at + 11],
                ]))
                .expect("a table offset");
                zeroed[offset + 8..offset + 12].fill(0);
            }
        }
        let head = table_of(program, "head");
        let adjustment = u32::from_be_bytes([head[8], head[9], head[10], head[11]]);
        assert_eq!(
            checksum(&zeroed).wrapping_add(adjustment),
            0xB1B0_AFBA,
            "the adjustment is what the file needs"
        );
    }

    #[test]
    fn a_cff_face_embeds_as_a_cid_font_program() {
        // A CFF face is not an sfnt: its glyphs are charstrings, and a PDF states them as a bare CFF
        // program under `/FontFile3` with a `CIDFontType0` descendant, which reads the glyph a CID
        // names out of the program's own charset.
        // A CID-keyed face, which is the form a real document's CFF face states.
        let faces = Faces::of(vec![
            Builder::new("Cff Embed")
                .glyph(1, 600, &SQUARE_OUTLINE)
                .map('A', 1)
                .glyph(2, 600, &SQUARE_OUTLINE)
                .map('B', 2)
                .cid()
                .build_cff(),
        ]);
        let text = "AB";
        let drawn = draw::shape(&faces, text, 12.0);
        let mut document = page::fresh();
        let fonts = draw::embed_runs(&mut document, &faces, [(&drawn, text)]).fonts;
        let embedded = fonts
            .values()
            .next()
            .expect("the face the call drew in is embedded");

        assert!(
            matches!(embedded.subset.outlines, Outlines::Cff),
            "a CFF face takes the CFF path"
        );
        // The program is a CFF the engine's own parser reads, carrying exactly the glyphs the call
        // used: the missing glyph and the two letters.
        let program =
            crate::font::cff::Cff::parse(&embedded.subset.program).expect("the program parses");
        assert!(
            !program.charstring(2).is_empty() && program.charstring(3).is_empty(),
            "the program carries the missing glyph and the two letters"
        );
        // The dictionary states the two paths' own entries, and a tagged name.
        let font = graph::dictionary(&document, embedded.id).expect("the font object");
        assert_eq!(
            font.get(b"Subtype").and_then(Object::as_name).ok(),
            Some(&b"Type0"[..])
        );
        let name = font
            .get(b"BaseFont")
            .and_then(Object::as_name)
            .expect("a base name");
        let name = String::from_utf8_lossy(name);
        let postscript = faces.face(0).expect("the face").postscript().to_owned();
        assert_eq!(
            name,
            format!("{}+{postscript}", embedded.subset.tag),
            "the name carries the subset's tag in front of the face's own"
        );
        assert_eq!(embedded.subset.tag.len(), 6, "a subset tag is six letters");
        let descendant = font
            .get(b"DescendantFonts")
            .and_then(Object::as_array)
            .ok()
            .and_then(|fonts| fonts.first())
            .and_then(|font| font.as_reference().ok())
            .and_then(|id| graph::dictionary(&document, id))
            .expect("a descendant font");
        assert_eq!(
            descendant.get(b"Subtype").and_then(Object::as_name).ok(),
            Some(&b"CIDFontType0"[..])
        );
        assert!(
            descendant.get(b"CIDToGIDMap").is_err(),
            "a CIDFontType0 maps a CID through the program's own charset"
        );
        let descriptor = descendant
            .get(b"FontDescriptor")
            .and_then(Object::as_reference)
            .ok()
            .and_then(|id| graph::dictionary(&document, id))
            .expect("a font descriptor");
        let file = descriptor
            .get(b"FontFile3")
            .and_then(Object::as_reference)
            .ok()
            .and_then(|id| document.get_object(id).and_then(Object::as_stream).ok())
            .expect("the CFF program");
        assert_eq!(
            file.dict.get(b"Subtype").and_then(Object::as_name).ok(),
            Some(&b"CIDFontType0C"[..])
        );
        assert!(
            descriptor.get(b"FontFile2").is_err(),
            "a CFF face states no TrueType program"
        );
    }

    #[test]
    fn a_faces_licence_decides_whether_its_text_is_drawn() {
        // The four `fsType` refusals: the face's text is not drawn, no program is embedded for it,
        // and the answer names the licence once, with the face's family.
        for (stated, mark) in [
            (0x0002_u16, "write_face_restricted"),
            (0x0004, "write_face_preview"),
            (0x0100, "write_face_no_subset"),
            (0x0200, "write_face_bitmap_only"),
        ] {
            let faces = Faces::of(vec![
                Builder::new("Licensed Face")
                    .fs_type(stated)
                    .glyph(1, 600, &SQUARE_OUTLINE)
                    .map('A', 1)
                    .build(),
            ]);
            let text = "A";
            let drawn = draw::shape(&faces, text, 12.0);
            assert!(
                drawn.undrawn.is_empty(),
                "the face draws the character; only its licence stops it"
            );
            let mut document = page::fresh();
            let draw::EmbeddedFonts { fonts, notes } =
                draw::embed_runs(&mut document, &faces, [(&drawn, text)]);
            assert!(fonts.is_empty(), "the licence forbids embedding the face");
            assert!(
                document
                    .objects
                    .values()
                    .all(|object| !matches!(object, Object::Stream(_))),
                "no program is written for a face whose licence forbids embedding it"
            );
            let mut content = String::new();
            draw::line(
                &mut content,
                &fonts,
                &BTreeMap::new(),
                &faces,
                text,
                &drawn,
                (0.0, 0.0),
                12.0,
                0.0,
            );
            assert!(content.is_empty(), "the face's text is not drawn");
            assert_eq!(
                notes,
                vec![
                    crate::vocabulary::vocabulary()
                        .marks
                        .format(mark, &[("face", "Licensed Face")])
                ],
                "the answer names the licence with the face's family"
            );
        }
    }

    #[test]
    fn a_subset_of_a_reserved_name_face_is_embedded_under_a_neutral_name() {
        // A subset is a modified program, and the licences of Liberation and Carlito reserve their
        // names: an embedded subset is stated under a neutral name and keeps the subset's own tag.
        let faces = Faces::carried();
        let named = crate::font::set::Named {
            latin: Some("Liberation Serif".to_owned()),
            ..crate::font::set::Named::default()
        };
        let run = crate::font::set::Run {
            text: "AB",
            named: &named,
            bold: false,
            italic: false,
            direction: crate::font::order::Direction::Ltr,
            kerning: false,
            ligatures: false,
            letter_spacing_pt: 0.0,
            missing: false,
        };
        let drawn = faces.draw(&run, 12.0);
        let mut document = page::fresh();
        let fonts = draw::embed_runs(&mut document, faces, [(&drawn, "AB")]).fonts;
        let embedded = fonts.values().next().expect("a face is embedded");
        let font = graph::dictionary(&document, embedded.id).expect("the font object");
        let name = font
            .get(b"BaseFont")
            .and_then(Object::as_name)
            .expect("a base name");
        let name = String::from_utf8_lossy(name).into_owned();
        assert!(
            !name.contains("Liberation"),
            "the reserved name is honoured: {name}"
        );
        assert!(
            name.starts_with(&embedded.subset.tag),
            "the subset's tag still leads the name: {name}"
        );
    }
}
