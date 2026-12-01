//! The character map: which glyph a face draws a character with, or that it draws none.
//!
//! A `cmap` table is a list of encoding records, each naming a platform, an encoding and a subtable
//! by its own format. This parser reads the Unicode subtables — platform 0 at any encoding, and
//! platform 3 at encoding 1 or 10 — and picks one in a stated order: the full-repertoire group map
//! (format 12) first, then the basic plane's segmented map (format 4), then the two list forms
//! (formats 0 and 6), then the last-resort map. Format 12 is the full repertoire and a face that
//! states both maps states its astral characters only in that one, so preferring the basic plane's
//! map would lose them. A face whose only Unicode subtable is in a format this parser does not read
//! is refused by name rather than mapped to nothing: a face whose map cannot be read draws nothing
//! this engine can place, and saying so is better than answering "no glyph" for every character it
//! states.
//!
//! Format 13 is the last-resort map: every code in a range draws the same glyph, which for such a
//! face is a box. It is recognised and the face is flagged a placeholder, so nothing is ever drawn
//! from it — a box is not a character the document stated.
//!
//! Format 14 is read beside the character map rather than as one: it states no character, only the
//! glyph a variation selector draws a base character with. A selector a face states for a base draws
//! that variant, and a selector it states in the default table draws the base's own glyph; one it
//! does not state at all leaves the base as the map draws it.
//!
//! A segmented map is read through its own glyph-id array, which a subtable may share with another
//! or place past its own stated length, so the whole run from the subtable to the end of `cmap` is
//! kept and indexed by the range offsets rather than a slice of the stated length.

use super::FontError;
use super::tables::{i16_at, u8_at, u16_at, u24_at, u32_at};

/// How a face answers which glyph draws a character, and which glyph a variation selector draws it
/// with.
pub(super) struct Mapping {
    /// The character map itself.
    map: Map,
    /// The variation sequences the face states, which is a second answer for a base character a
    /// selector follows.
    variations: Variations,
}

impl Mapping {
    /// A face that states no character map: it maps nothing.
    pub(super) fn absent() -> Self {
        Self {
            map: Map::Absent,
            variations: Variations::default(),
        }
    }

    /// The character map `cmap` states.
    pub(super) fn parse(cmap: &[u8]) -> Result<Self, FontError> {
        let count =
            u16_at(cmap, 2).ok_or(FontError::Malformed("`cmap` states no subtable count"))?;
        let mut candidates = Vec::new();
        let mut variations = None;
        for index in 0..count {
            let at = 4_usize.saturating_add(8 * usize::from(index));
            let Some(record) = cmap.get(at..at.saturating_add(8)) else {
                break;
            };
            let platform = u16_at(record, 0).unwrap_or(0);
            let encoding = u16_at(record, 2).unwrap_or(0);
            if !(platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10))) {
                continue;
            }
            let Some(subtable) = usize::try_from(u32_at(record, 4).unwrap_or(0))
                .ok()
                .and_then(|offset| cmap.get(offset..))
            else {
                continue;
            };
            let format = u16_at(subtable, 0).unwrap_or(0);
            if format == 14 {
                // A face states one variation table; a second is a table this parser already has.
                if variations.is_none() {
                    variations = Some(Variations::parse(subtable)?);
                }
                continue;
            }
            candidates.push((format, subtable));
        }
        let chosen = [12_u16, 4, 0, 6, 13]
            .into_iter()
            .find_map(|format| {
                candidates
                    .iter()
                    .find(|(stated, _)| *stated == format)
                    .map(|(_, subtable)| (format, *subtable))
            })
            .or_else(|| candidates.first().copied());
        let map = match chosen {
            Some((format, subtable)) => Map::from_subtable(format, subtable)?,
            // A face stating only variation sequences states no character at all.
            None if variations.is_some() => Map::Absent,
            None => return Err(FontError::Malformed("`cmap` states no Unicode subtable")),
        };
        Ok(Self {
            map,
            variations: variations.unwrap_or_default(),
        })
    }

    /// The glyph a code maps to, or 0 when the map has none.
    pub(super) fn lookup(&self, code: u32) -> u16 {
        self.map.lookup(code)
    }

    /// The glyph the face draws `base` with when `selector` follows it, or `None` when the face
    /// states no sequence for the pair.
    pub(super) fn variant(&self, base: u32, selector: u32) -> Option<u16> {
        let stated = self.variations.selector(selector)?;
        if let Some(glyph) = stated.variant(base) {
            return Some(glyph);
        }
        stated
            .leaves(base)
            .then(|| self.map.lookup(base))
            .filter(|glyph| *glyph != 0)
    }

    /// Whether this is the last-resort map, whose glyphs are boxes.
    pub(super) fn is_placeholder(&self) -> bool {
        matches!(self.map, Map::Placeholder)
    }
}

/// How a face answers which glyph draws a character.
enum Map {
    /// Formats 0 and 6: one glyph per consecutive code, starting at `first`.
    Listed { first: u32, glyphs: Vec<u16> },
    /// Format 4: the segmented map of the basic multilingual plane.
    Segmented {
        starts: Vec<u16>,
        ends: Vec<u16>,
        deltas: Vec<i16>,
        offsets: Vec<u16>,
        /// The subtable's bytes from its own start to the end of `cmap`, which `offsets` index for
        /// a glyph-id array.
        data: Vec<u8>,
        /// Where the range-offset array starts in `data`.
        range_offsets_at: usize,
    },
    /// Format 12: the group map that reaches past the basic plane.
    Grouped(Vec<(u32, u32, u32)>),
    /// Format 13: the last-resort map, whose every glyph is a box.
    Placeholder,
    /// No `cmap` at all: the face maps nothing.
    Absent,
}

impl Map {
    /// The mapping a subtable of `format` states.
    fn from_subtable(format: u16, data: &[u8]) -> Result<Self, FontError> {
        match format {
            0 => {
                let glyphs: Vec<u16> = (0..0x100)
                    .filter_map(|code| u8_at(data, 6 + code))
                    .map(u16::from)
                    .collect();
                Ok(Self::Listed { first: 0, glyphs })
            }
            6 => {
                let first =
                    u32::from(u16_at(data, 6).ok_or(FontError::Malformed("`cmap` is truncated"))?);
                let count = usize::from(
                    u16_at(data, 8).ok_or(FontError::Malformed("`cmap` is truncated"))?,
                );
                let glyphs = (0..count)
                    .map(|index| u16_at(data, 10 + 2 * index))
                    .collect::<Option<Vec<u16>>>()
                    .ok_or(FontError::Malformed("`cmap` is truncated"))?;
                Ok(Self::Listed { first, glyphs })
            }
            4 => {
                let span = usize::from(
                    u16_at(data, 6)
                        .ok_or(FontError::Malformed("`cmap` states no segment count"))?,
                );
                let count = span / 2;
                let ends_at = 14;
                let starts_at = ends_at + span + 2;
                let deltas_at = starts_at + span;
                let range_offsets_at = deltas_at + span;
                let mut starts = Vec::with_capacity(count);
                let mut ends = Vec::with_capacity(count);
                let mut deltas = Vec::with_capacity(count);
                let mut offsets = Vec::with_capacity(count);
                for index in 0..count {
                    let at = 2 * index;
                    starts.push(
                        u16_at(data, starts_at + at)
                            .ok_or(FontError::Malformed("`cmap` is truncated"))?,
                    );
                    ends.push(
                        u16_at(data, ends_at + at)
                            .ok_or(FontError::Malformed("`cmap` is truncated"))?,
                    );
                    deltas.push(
                        i16_at(data, deltas_at + at)
                            .ok_or(FontError::Malformed("`cmap` is truncated"))?,
                    );
                    offsets.push(
                        u16_at(data, range_offsets_at + at)
                            .ok_or(FontError::Malformed("`cmap` is truncated"))?,
                    );
                }
                Ok(Self::Segmented {
                    starts,
                    ends,
                    deltas,
                    offsets,
                    data: data.to_vec(),
                    range_offsets_at,
                })
            }
            12 => {
                let count =
                    u32_at(data, 12).ok_or(FontError::Malformed("`cmap` states no group count"))?;
                let count = usize::try_from(count).unwrap_or(usize::MAX);
                if count.saturating_mul(12).saturating_add(16) > data.len() {
                    return Err(FontError::Malformed("`cmap` is truncated"));
                }
                let mut groups = Vec::with_capacity(count);
                for index in 0..count {
                    let at = 16 + 12 * index;
                    groups.push((
                        u32_at(data, at).ok_or(FontError::Malformed("`cmap` is truncated"))?,
                        u32_at(data, at + 4).ok_or(FontError::Malformed("`cmap` is truncated"))?,
                        u32_at(data, at + 8).ok_or(FontError::Malformed("`cmap` is truncated"))?,
                    ));
                }
                // The format requires the groups in ascending order of their first code, and a lookup
                // halves them. A map that states them otherwise is read as if sorted: scanning them
                // per glyph is what a crafted map turns into unbounded work, and a group map is the
                // one form a face may state a hundred thousand of.
                groups.sort_unstable_by_key(|group| group.0);
                Ok(Self::Grouped(groups))
            }
            13 => Ok(Self::Placeholder),
            other => Err(FontError::Form(format_name(other))),
        }
    }

    /// The glyph a code maps to, or 0 when the map has none.
    fn lookup(&self, code: u32) -> u16 {
        match self {
            Self::Listed { first, glyphs } => {
                let index = code.checked_sub(*first).unwrap_or(u32::MAX);
                usize::try_from(index)
                    .ok()
                    .and_then(|index| glyphs.get(index).copied())
                    .unwrap_or(0)
            }
            Self::Segmented {
                starts,
                ends,
                deltas,
                offsets,
                data,
                range_offsets_at,
            } => {
                // The segment starts are sorted, so the one code can fall in is found by halving
                // rather than scanning: the fitter asks for a glyph hundreds of times per value.
                let index = starts.partition_point(|&start| u32::from(start) <= code);
                let Some(index) = index.checked_sub(1) else {
                    return 0;
                };
                let (Some(&end), Some(&delta), Some(&offset)) =
                    (ends.get(index), deltas.get(index), offsets.get(index))
                else {
                    return 0;
                };
                if code > u32::from(end) {
                    return 0;
                }
                let delta = delta.cast_unsigned();
                if offset == 0 {
                    return u16::try_from(code).unwrap_or(0).wrapping_add(delta);
                }
                // The range offset is counted from its own place in the array, so the glyph id is
                // `offset` bytes on from the entry, plus two for each code past the start.
                let start = starts.get(index).copied().unwrap_or(0);
                let within = usize::try_from(code.saturating_sub(u32::from(start))).unwrap_or(0);
                let at = range_offsets_at
                    .saturating_add(2 * index)
                    .saturating_add(usize::from(offset))
                    .saturating_add(2 * within);
                match u16_at(data, at) {
                    Some(0) | None => 0,
                    Some(glyph) => glyph.wrapping_add(delta),
                }
            }
            Self::Grouped(groups) => {
                // The groups are sorted by their first code, so the one code can fall in is found by
                // halving rather than scanning: a face may state a group per character it draws.
                let index = groups.partition_point(|&(start, _, _)| start <= code);
                let Some(index) = index.checked_sub(1) else {
                    return 0;
                };
                let (start, end, glyph) = groups[index];
                if code > end {
                    return 0;
                }
                u16::try_from(glyph.wrapping_add(code - start)).unwrap_or(0)
            }
            Self::Placeholder | Self::Absent => 0,
        }
    }
}

/// The variation sequences a face states: one record per selector it knows.
#[derive(Default)]
struct Variations {
    /// One record per selector, ascending as the format states them.
    selectors: Vec<Stated>,
}

/// What one variation selector states.
struct Stated {
    /// The selector's own code point.
    selector: u32,
    /// The bases it leaves drawn as the map draws them, as inclusive ranges.
    default: Vec<(u32, u32)>,
    /// The bases it draws with another glyph, ascending.
    variants: Vec<(u32, u16)>,
}

impl Stated {
    /// The glyph the selector draws `base` with, or `None` when it states no such sequence.
    fn variant(&self, base: u32) -> Option<u16> {
        self.variants
            .iter()
            .find(|(code, _)| *code == base)
            .map(|(_, glyph)| *glyph)
    }

    /// Whether the selector states `base` as one it leaves as the map draws it.
    fn leaves(&self, base: u32) -> bool {
        self.default
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&base))
    }
}

impl Variations {
    /// The variation sequences the format 14 subtable `data` states.
    fn parse(data: &[u8]) -> Result<Self, FontError> {
        let truncated = FontError::Malformed("`cmap` is truncated");
        let count = usize::try_from(u32_at(data, 6).ok_or(truncated)?).unwrap_or(usize::MAX);
        // Each record is the selector and the two tables' offsets: a count past the subtable's
        // bytes is a header claiming work rather than a table.
        if count.saturating_mul(11).saturating_add(10) > data.len() {
            return Err(truncated);
        }
        let mut selectors = Vec::with_capacity(count);
        for index in 0..count {
            let at = 10 + 11 * index;
            let selector = u24_at(data, at).ok_or(truncated)?;
            let default_at = usize::try_from(u32_at(data, at + 3).ok_or(truncated)?).unwrap_or(0);
            let variants_at = usize::try_from(u32_at(data, at + 7).ok_or(truncated)?).unwrap_or(0);
            selectors.push(Stated {
                selector,
                default: default_ranges(data, default_at)?,
                variants: variant_glyphs(data, variants_at)?,
            });
        }
        Ok(Self { selectors })
    }

    /// The record the selector `selector` states.
    fn selector(&self, selector: u32) -> Option<&Stated> {
        self.selectors
            .iter()
            .find(|stated| stated.selector == selector)
    }
}

/// The ranges the default table at `at` states, or nothing when the face states no such table.
fn default_ranges(data: &[u8], at: usize) -> Result<Vec<(u32, u32)>, FontError> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let truncated = FontError::Malformed("`cmap` is truncated");
    let count = usize::try_from(u32_at(data, at).ok_or(truncated)?).unwrap_or(usize::MAX);
    if count.saturating_mul(4).saturating_add(4) > data.len().saturating_sub(at) {
        return Err(truncated);
    }
    let mut ranges = Vec::with_capacity(count);
    for index in 0..count {
        let record = at + 4 + 4 * index;
        let start = u24_at(data, record).ok_or(truncated)?;
        let extra = u32::from(u8_at(data, record + 3).ok_or(truncated)?);
        ranges.push((start, start.saturating_add(extra)));
    }
    Ok(ranges)
}

/// The base characters and glyphs the non-default table at `at` states, or nothing when the face
/// states no such table.
fn variant_glyphs(data: &[u8], at: usize) -> Result<Vec<(u32, u16)>, FontError> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let truncated = FontError::Malformed("`cmap` is truncated");
    let count = usize::try_from(u32_at(data, at).ok_or(truncated)?).unwrap_or(usize::MAX);
    if count.saturating_mul(5).saturating_add(4) > data.len().saturating_sub(at) {
        return Err(truncated);
    }
    let mut variants = Vec::with_capacity(count);
    for index in 0..count {
        let record = at + 4 + 5 * index;
        variants.push((
            u24_at(data, record).ok_or(truncated)?,
            u16_at(data, record + 3).ok_or(truncated)?,
        ));
    }
    Ok(variants)
}

/// The form a subtable states, for the refusal of one this parser does not read.
fn format_name(format: u16) -> &'static str {
    match format {
        2 => "cmap format 2",
        8 => "cmap format 8",
        10 => "cmap format 10",
        _ => "a cmap format this engine does not read",
    }
}

#[cfg(test)]
mod tests {
    use crate::font::FaceFile;
    use crate::test_support::font::Builder;
    use std::sync::Arc;

    use crate::test_support::font::SQUARE_OUTLINE;

    #[test]
    fn a_face_stating_both_maps_is_read_through_the_full_repertoire_one() {
        // A face that states the basic plane's map and the full repertoire's states its astral
        // characters only in the second, so the second is the map to read: preferring the basic
        // plane's map loses every character above U+FFFF.
        let font = Builder::new("Both Maps")
            .glyph(1, 500, &SQUARE_OUTLINE)
            .map('A', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .wide_map('\u{1F600}', 2)
            .build();
        let mut faces = FaceFile::parse(&Arc::from(font)).expect("the built font parses");
        let face = faces.remove(0);
        assert_eq!(face.glyph('A'), Some(1));
        assert_eq!(face.glyph('\u{1F600}'), Some(2));
    }
}
