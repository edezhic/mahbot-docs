//! The OpenType layout tables — `GSUB`, `GPOS` and `GDEF` — read as the lookups a feature names.
//!
//! # What this module answers
//!
//! [`Layout::parse`] reads one `GSUB` or `GPOS` table: its header, its script and feature lists, and
//! every lookup a feature can name, with each lookup's subtables parsed into the shapes the shaper
//! applies. [`Layout::script`] chooses the language system a run of text is drawn under — the
//! script's default one, or the one a language tag names — and [`Layout::lookups`] answers the
//! lookups of the features a caller names, in the order the table's own lookup list states them.
//!
//! [`Gdef`] reads the glyph definition table: which glyphs are bases, ligatures and marks, which
//! attachment class a mark belongs to, and which mark glyph set holds it. It is what a lookup flag
//! reads when it says to ignore marks, and what tells the shaper that a glyph is a mark at all.
//!
//! # Offsets are cursors, not copies
//!
//! Every structure is addressed by an offset from the start of the structure that states it, so
//! reading a table is arithmetic on offsets: the table's bytes are never copied. What is built here
//! is the description of each lookup — its coverage, its classes, its rules — which is what the
//! shaper asks for by position.
//!
//! A table is parsed whole, once per [`Layout::parse`]: a subtable that does not lie inside its own
//! table is a refusal there rather than a surprise while shaping. The parse is the whole table
//! rather than the lookups one feature names, and it is kept beside the face it came from
//! ([`super::Face::layout`]): a paragraph measures every word of itself with one face, and a parse
//! of the whole table per word is the cost of shaping rather than of drawing.
//!
//! # Bounds
//!
//! A font is not the crate's asset: a document supplies it. Every read goes through
//! [`super::tables`], which answers `None` past the end of the bytes it is given, and an offset or a
//! count that does not lie inside the table is a [`FontError`] rather than a wrong answer. Nothing
//! here recurses: a structure that names another is read by a loop over offsets.
//!
//! # What is not read
//!
//! Version 1.1 of a header adds the feature variations' offset, which this parser ignores: a
//! variation substitutes a feature's lookups for one set of a variable font's coordinates, and a
//! page is drawn at the font's default coordinates, which are the lookups read here. A format-2
//! anchor's contour point is not resolved — the shaper uses the anchor's own coordinates, which is
//! what a device-independent placement is — and a device table adjusts a value for a hinted size,
//! which nothing here hints for. An alternate substitution (type 3) is parsed and not applied: an
//! alternate needs a choice among its glyphs that the document does not state.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::FontError;
use super::tables::{i16_at, tag_at, u16_at, u32_at};

// ── what a table cannot be read as ──────────────────────────────────────────────────────────────

/// A structure that ends before the fields it states.
const TRUNCATED: FontError = FontError::Malformed("a layout table is truncated");
/// An offset that does not lie inside the table that states it.
const PAST_END: FontError =
    FontError::Malformed("a layout table states an offset past its own end");
/// A format number this parser does not read.
const FORMAT: FontError =
    FontError::Malformed("a layout table states a format this engine does not read");

// ── the table's bytes ───────────────────────────────────────────────────────────────────────────

/// A table's bytes inside the file they came from: the file is shared with every other table of the
/// face, and the table is the range of it the table occupies.
///
/// This is what lets a parsed table outlive the call that parsed it without copying it: the file is
/// owned by the face, and the parsed table holds a reference to the same bytes.
#[derive(Clone)]
pub(crate) struct Bytes {
    /// The file the table is in, shared with the face that parsed it.
    file: Arc<[u8]>,
    /// The bytes of the file the table occupies.
    range: std::ops::Range<usize>,
}

impl Bytes {
    /// The bytes of `file` that `range` names.
    #[must_use]
    pub(crate) fn new(file: Arc<[u8]>, range: std::ops::Range<usize>) -> Self {
        Self { file, range }
    }
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.file.get(self.range.clone()).unwrap_or_default()
    }
}

// ── the two tables ──────────────────────────────────────────────────────────────────────────────

/// Which of the two layout tables a [`Layout`] is read from.
///
/// The bytes do not say: a `GSUB` and a `GPOS` header are the same shape, and a lookup's type number
/// means different things in each — type 4 is a ligature substitution in one and a mark-to-base
/// attachment in the other. The caller knows which table it handed over, so it states it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Table {
    /// `GSUB`: glyph substitution.
    Substitution,
    /// `GPOS`: glyph positioning.
    Positioning,
}

// ── the table ───────────────────────────────────────────────────────────────────────────────────

/// One `GSUB` or `GPOS` table, parsed.
///
/// A table is read once and asked many times — a paragraph measures each of its words with the face
/// it is drawn in — so a clone of one is a reference count rather than a copy of its lookups.
#[derive(Clone)]
pub(crate) struct Layout {
    /// The table's own bytes, which every offset is counted from.
    bytes: Bytes,
    /// The `ScriptList`, whose language systems are read by [`Layout::script`].
    scripts: usize,
    /// The `FeatureList`: each feature's tag and the lookups it names, in the font's own order.
    features: Arc<Features>,
    /// Every lookup the `LookupList` states, by its index in that list.
    lookups: Arc<[Lookup]>,
    /// The feature the chosen language system requires, applied before every other.
    required: Option<usize>,
    /// The features the chosen language system states, ascending.
    stated: Vec<usize>,
}

impl Layout {
    /// The table `bytes` states, or what about it cannot be read.
    ///
    /// `table` says which of the two it is, because a lookup's type number means different things in
    /// each. Every offset the table states is resolved here, so a table that states a lookup or a
    /// subtable past its own end is refused now rather than drawn wrong later.
    pub(crate) fn parse(bytes: Bytes, table: Table) -> Result<Self, FontError> {
        let version = u32_at(&bytes, 0).ok_or(TRUNCATED)?;
        if !matches!(version, 0x0001_0000 | 0x0001_0001) {
            return Err(FontError::Form(
                "a layout table of a version this engine does not read",
            ));
        }
        let scripts = at(&bytes, 0, u16_at(&bytes, 4).ok_or(TRUNCATED)?)?;
        let features = at(&bytes, 0, u16_at(&bytes, 6).ok_or(TRUNCATED)?)?;
        let lookups = at(&bytes, 0, u16_at(&bytes, 8).ok_or(TRUNCATED)?)?;
        Ok(Self {
            features: Arc::new(feature_list(&bytes, features)?),
            lookups: lookup_list(&bytes, table, lookups)?.into(),
            bytes,
            scripts,
            required: None,
            stated: Vec::new(),
        })
    }

    /// The table as it applies to `script`, under `language` when a caller states one.
    ///
    /// `None` when the table states no script record for `script` and no `DFLT` record either — the
    /// record the format reserves for a script the face has no record of, which is what a face that
    /// shapes every script one way states. A language the face does not state falls back to the
    /// script's default language system, which is the fallback the format defines.
    ///
    /// The renderer states no language, so the default language system is what a page is shaped
    /// under; a caller that knows the document's language passes it here.
    #[must_use]
    pub(crate) fn script(&self, script: [u8; 4], language: Option<[u8; 4]>) -> Option<Self> {
        let record = self
            .script_record(script)
            .or_else(|| self.script_record(*b"DFLT"))?;
        let default = u16_at(&self.bytes, record).unwrap_or(0);
        let named = language.and_then(|tag| {
            let count = usize::from(u16_at(&self.bytes, record.saturating_add(2)).unwrap_or(0));
            (0..count).find_map(|index| {
                let at = record.saturating_add(4).saturating_add(6 * index);
                (tag_at(&self.bytes, at) == Some(tag))
                    .then(|| u16_at(&self.bytes, at.saturating_add(4)))
                    .flatten()
            })
        });
        let langsys = named.unwrap_or(default);
        if langsys == 0 {
            return None;
        }
        let langsys = at(&self.bytes, record, langsys).ok()?;
        let required = match u16_at(&self.bytes, langsys.saturating_add(2)).unwrap_or(0xFFFF) {
            0xFFFF => None,
            index => Some(usize::from(index)),
        };
        let count = usize::from(u16_at(&self.bytes, langsys.saturating_add(4)).unwrap_or(0));
        let mut stated: Vec<usize> = (0..count)
            .filter_map(|index| u16_at(&self.bytes, langsys.saturating_add(6 + 2 * index)))
            .map(usize::from)
            .collect();
        stated.sort_unstable();
        stated.dedup();
        Some(Self {
            required,
            stated,
            ..self.clone()
        })
    }

    /// The lookups of every feature `features` names, in the order the font's lookup list states
    /// them, deduplicated.
    ///
    /// The order is the table's, not the features': a table applies its lookups by index, and a
    /// lookup two features name is applied once — a second application would substitute over the
    /// first one's output. The language system's required feature applies whatever the caller names,
    /// and its lookups take their place in the index order like every other feature's: the format
    /// states no precedence between them, so none is invented here.
    ///
    /// Each answered lookup names the feature that named it first in the font's own feature order,
    /// which is what lets the shaper restrict a joining form's lookups to the glyphs of that form.
    #[must_use]
    pub(crate) fn lookups(&self, features: &[&[u8; 4]]) -> Vec<Lookup> {
        let mut ordered: Vec<usize> = self.required.into_iter().collect();
        ordered.extend(
            self.stated
                .iter()
                .copied()
                .filter(|index| Some(*index) != self.required),
        );
        let mut chosen: Vec<([u8; 4], usize)> = Vec::new();
        for index in ordered {
            let Some((tag, lookups)) = self.features.get(index) else {
                continue;
            };
            if Some(index) != self.required && !features.contains(&tag) {
                continue;
            }
            for lookup in lookups {
                if !chosen.iter().any(|(_, taken)| taken == lookup) {
                    chosen.push((*tag, *lookup));
                }
            }
        }
        chosen.sort_by_key(|(_, index)| *index);
        chosen
            .into_iter()
            .filter_map(|(feature, index)| {
                self.lookups.get(index).map(|lookup| Lookup {
                    feature,
                    ..lookup.clone()
                })
            })
            .collect()
    }

    /// The lookup at `index` in the table's lookup list.
    ///
    /// A context lookup's records name lookups by their index in that list rather than in the
    /// feature that reached the context, so the shaper resolves them here rather than among the
    /// lookups its features named.
    #[must_use]
    pub(crate) fn lookup(&self, index: u16) -> Option<Lookup> {
        self.lookups.get(usize::from(index)).cloned()
    }

    /// The `Script` table `script` names, if the table states one.
    fn script_record(&self, script: [u8; 4]) -> Option<usize> {
        let count = usize::from(u16_at(&self.bytes, self.scripts)?);
        (0..count).find_map(|index| {
            let record = self.scripts.saturating_add(2).saturating_add(6 * index);
            if tag_at(&self.bytes, record)? != script {
                return None;
            }
            at(
                &self.bytes,
                self.scripts,
                u16_at(&self.bytes, record.saturating_add(4))?,
            )
            .ok()
        })
    }
}

// ── the lists every layout table starts with ────────────────────────────────────────────────────

/// The script tags `GSUB` and `GPOS` state, or nothing when a table is not a version this engine
/// reads. A caller that answers coverage for a face once reads this instead of asking [`states`] per
/// script, so the script list is read once rather than once for each question.
#[must_use]
pub(crate) fn script_tags(gsub: Option<&[u8]>, gpos: Option<&[u8]>) -> BTreeSet<[u8; 4]> {
    let mut tags = BTreeSet::new();
    for table in [gsub, gpos].into_iter().flatten() {
        collect_script_tags(table, &mut tags);
    }
    tags
}

/// The script tags one layout table states, added to `tags`.
fn collect_script_tags(bytes: &[u8], tags: &mut BTreeSet<[u8; 4]>) {
    if !matches!(u32_at(bytes, 0), Some(0x0001_0000 | 0x0001_0001)) {
        return;
    }
    let Some(scripts) = u16_at(bytes, 4).and_then(|offset| at(bytes, 0, offset).ok()) else {
        return;
    };
    let count = u16_at(bytes, scripts).map_or(0, usize::from);
    for index in 0..count {
        let record = scripts.saturating_add(2).saturating_add(6 * index);
        if let Some(tag) = tag_at(bytes, record) {
            tags.insert(tag);
        }
    }
}

/// A feature's tag and the lookups it names, in the order the font states them.
type Features = Vec<([u8; 4], Vec<usize>)>;

/// The feature list at `base`: each feature's tag and the lookups it names.
fn feature_list(bytes: &[u8], base: usize) -> Result<Features, FontError> {
    let count = usize::from(u16_at(bytes, base).ok_or(TRUNCATED)?);
    let mut features = Vec::new();
    for index in 0..count {
        let record = base.saturating_add(2).saturating_add(6 * index);
        let tag = tag_at(bytes, record).ok_or(TRUNCATED)?;
        let feature = at(
            bytes,
            base,
            u16_at(bytes, record.saturating_add(4)).ok_or(TRUNCATED)?,
        )?;
        let stated = usize::from(u16_at(bytes, feature.saturating_add(2)).ok_or(TRUNCATED)?);
        let mut lookups = Vec::new();
        for index in 0..stated {
            let record = feature.saturating_add(4).saturating_add(2 * index);
            lookups.push(usize::from(u16_at(bytes, record).ok_or(TRUNCATED)?));
        }
        features.push((tag, lookups));
    }
    Ok(features)
}

/// The lookup list at `base`: every lookup it states, parsed.
fn lookup_list(bytes: &[u8], table: Table, base: usize) -> Result<Vec<Lookup>, FontError> {
    let count = usize::from(u16_at(bytes, base).ok_or(TRUNCATED)?);
    let mut lookups = Vec::new();
    for index in 0..count {
        let record = base.saturating_add(2).saturating_add(2 * index);
        let lookup = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        lookups.push(lookup_at(bytes, table, lookup)?);
    }
    Ok(lookups)
}

// ── one lookup ──────────────────────────────────────────────────────────────────────────────────

/// One lookup: its type, its flag and its subtables.
#[derive(Clone)]
pub(crate) struct Lookup {
    /// The feature that named this lookup first, which is what a joining form is restricted by.
    pub(crate) feature: [u8; 4],
    /// The lookup's type, with an extension lookup's own type resolved.
    pub(crate) kind: u16,
    /// The lookup's flag: what it skips and where it attaches.
    pub(crate) flag: LookupFlag,
    /// The subtables the lookup applies, in the order it states them.
    pub(crate) subtables: Arc<[Subtable]>,
}

/// A lookup's flag: the glyphs its matching skips, and the mark it attaches.
// Four separate switches are what the format states: a font states them as four bits, and a flag
// that held them any other way would have to be unpacked at every match.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the format states four independent bits, and a lookup reads them one at a time"
)]
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct LookupFlag {
    /// The lookup attaches the second glyph of a cursive pair to the first rather than the reverse,
    /// which is what a right-to-left run states.
    pub(crate) right_to_left: bool,
    /// Base glyphs are skipped when the lookup matches.
    pub(crate) ignore_base: bool,
    /// Ligature glyphs are skipped when the lookup matches.
    pub(crate) ignore_ligatures: bool,
    /// Marks are skipped when the lookup matches, unless a mark glyph set or an attachment type is
    /// stated instead.
    pub(crate) ignore_marks: bool,
    /// Only marks of this attachment class are matched; zero matches every class.
    pub(crate) mark_attachment_type: u16,
    /// Only marks in this mark glyph set are matched.
    pub(crate) mark_filtering_set: Option<u16>,
}

impl LookupFlag {
    /// The flag `bits` states, with `mark_set` as the mark glyph set the lookup names.
    fn parse(bits: u16, mark_set: Option<u16>) -> Self {
        Self {
            right_to_left: bits & 0x0001 != 0,
            ignore_base: bits & 0x0002 != 0,
            ignore_ligatures: bits & 0x0004 != 0,
            ignore_marks: bits & 0x0008 != 0,
            mark_attachment_type: bits >> 8,
            mark_filtering_set: mark_set,
        }
    }
}

/// The lookup at `base`.
fn lookup_at(bytes: &[u8], table: Table, base: usize) -> Result<Lookup, FontError> {
    let kind = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let bits = u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?;
    let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
    let mut subtables = Vec::new();
    let mut resolved = kind;
    for index in 0..count {
        let record = base.saturating_add(6).saturating_add(2 * index);
        let subtable = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        let (kind, subtable) = extension(bytes, table, kind, subtable)?;
        resolved = kind;
        subtables.push(subtable_at(bytes, table, kind, subtable)?);
    }
    let mark_set = if bits & 0x0010 != 0 {
        let record = base.saturating_add(6).saturating_add(2 * count);
        Some(u16_at(bytes, record).ok_or(TRUNCATED)?)
    } else {
        None
    };
    Ok(Lookup {
        feature: [0; 4],
        kind: resolved,
        flag: LookupFlag::parse(bits, mark_set),
        subtables: Arc::from(subtables),
    })
}

/// The type and offset a subtable of `kind` really states, with an extension lookup resolved.
///
/// `GSUB` states extensions as type 7 and `GPOS` as type 9, and each of the lookup's subtables is a
/// wrapper that names the type it really is and where that subtable sits. The wrapper is not a
/// subtable of its own: the shaper sees the type and the offset it names.
fn extension(
    bytes: &[u8],
    table: Table,
    kind: u16,
    base: usize,
) -> Result<(u16, usize), FontError> {
    let wrapper = match table {
        Table::Substitution => 7,
        Table::Positioning => 9,
    };
    if kind != wrapper {
        return Ok((kind, base));
    }
    if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
        return Err(FORMAT);
    }
    let kind = u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?;
    if kind == wrapper {
        return Err(FontError::Malformed(
            "an extension lookup extends an extension",
        ));
    }
    let offset = u32_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?;
    Ok((kind, at32(bytes, base, offset)?))
}

/// The subtable of `kind` at `base`.
fn subtable_at(bytes: &[u8], table: Table, kind: u16, base: usize) -> Result<Subtable, FontError> {
    match (table, kind) {
        (Table::Substitution, 1) => Ok(Subtable::Single(single_substitution(bytes, base)?)),
        (Table::Substitution, 2) => Ok(Subtable::Multiple(multiple(bytes, base)?)),
        (Table::Substitution, 3) => {
            alternate(bytes, base)?;
            Ok(Subtable::Alternate)
        }
        (Table::Substitution, 4) => Ok(Subtable::Ligature(ligatures(bytes, base)?)),
        (Table::Substitution, 5) | (Table::Positioning, 7) => {
            Ok(Subtable::Context(context(bytes, base)?))
        }
        (Table::Substitution, 6) | (Table::Positioning, 8) => {
            Ok(Subtable::Chain(chain(bytes, base)?))
        }
        (Table::Substitution, 8) => Ok(Subtable::Reverse(reverse(bytes, base)?)),
        (Table::Positioning, 1) => Ok(Subtable::SingleAdjust(single_adjustment(bytes, base)?)),
        (Table::Positioning, 2) => Ok(Subtable::Pair(pairs(bytes, base)?)),
        (Table::Positioning, 3) => Ok(Subtable::Cursive(cursive(bytes, base)?)),
        (Table::Positioning, 4) => Ok(Subtable::MarkBase(mark_to_base(bytes, base)?)),
        (Table::Positioning, 5) => Ok(Subtable::MarkLigature(mark_to_ligature(bytes, base)?)),
        (Table::Positioning, 6) => Ok(Subtable::MarkMark(mark_to_mark(bytes, base)?)),
        _ => Err(FontError::Malformed(
            "a layout lookup states a type this engine does not read",
        )),
    }
}

/// One subtable of a lookup.
pub(crate) enum Subtable {
    /// `GSUB` 1: one glyph becomes another.
    Single(Single),
    /// `GSUB` 2: one glyph becomes a sequence.
    Multiple(Multiple),
    /// `GSUB` 3: one glyph has alternatives, of which the document states none. Parsed, not applied.
    Alternate,
    /// `GSUB` 4: a sequence of glyphs becomes one.
    Ligature(Ligatures),
    /// `GSUB` 5 and `GPOS` 7: the glyphs at a position choose a lookup to apply.
    Context(Context),
    /// `GSUB` 6 and `GPOS` 8: the same, with the glyphs before and after the position matched.
    Chain(Chain),
    /// `GSUB` 8: a glyph becomes another when its context matches, matched from the end.
    Reverse(Reverse),
    /// `GPOS` 1: one glyph's placement or advance is adjusted.
    SingleAdjust(SingleAdjust),
    /// `GPOS` 2: the second glyph of a pair is placed against the first — the kerning.
    Pair(Pair),
    /// `GPOS` 3: two glyphs' anchors are made to meet — a joining baseline.
    Cursive(Cursive),
    /// `GPOS` 4: a mark is placed on the base glyph before it.
    MarkBase(MarkBase),
    /// `GPOS` 5: a mark is placed on a component of the ligature before it.
    MarkLigature(MarkLigature),
    /// `GPOS` 6: a mark is placed on the mark before it.
    MarkMark(MarkMark),
}

// ── coverage, classes and anchors ───────────────────────────────────────────────────────────────

/// Which glyphs a subtable applies to.
pub(crate) enum Coverage {
    /// Format 1: the glyphs themselves, ascending.
    Glyphs(Vec<u16>),
    /// Format 2: ranges of glyphs, each with the index of its first.
    Ranges(Vec<(u16, u16, u16)>),
}

impl Coverage {
    /// The coverage table at `base`.
    fn parse(bytes: &[u8], base: usize) -> Result<Self, FontError> {
        match u16_at(bytes, base).ok_or(TRUNCATED)? {
            1 => {
                let count = usize::from(u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?);
                let mut glyphs = Vec::new();
                for index in 0..count {
                    let record = base.saturating_add(4).saturating_add(2 * index);
                    glyphs.push(u16_at(bytes, record).ok_or(TRUNCATED)?);
                }
                Ok(Self::Glyphs(glyphs))
            }
            2 => {
                let count = usize::from(u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?);
                let mut ranges = Vec::new();
                for index in 0..count {
                    let record = base.saturating_add(4).saturating_add(6 * index);
                    ranges.push((
                        u16_at(bytes, record).ok_or(TRUNCATED)?,
                        u16_at(bytes, record.saturating_add(2)).ok_or(TRUNCATED)?,
                        u16_at(bytes, record.saturating_add(4)).ok_or(TRUNCATED)?,
                    ));
                }
                Ok(Self::Ranges(ranges))
            }
            _ => Err(FORMAT),
        }
    }

    /// The index of `glyph` in the coverage, or `None` when the table does not cover it.
    #[must_use]
    pub(crate) fn index(&self, glyph: u16) -> Option<usize> {
        match self {
            Self::Glyphs(glyphs) => glyphs.binary_search(&glyph).ok(),
            Self::Ranges(ranges) => {
                let after = ranges.partition_point(|(start, _, _)| *start <= glyph);
                let (start, end, first) = *ranges.get(after.checked_sub(1)?)?;
                (glyph >= start && glyph <= end)
                    .then(|| usize::from(first) + usize::from(glyph.saturating_sub(start)))
            }
        }
    }

    /// Whether the table covers `glyph`.
    #[must_use]
    pub(crate) fn covers(&self, glyph: u16) -> bool {
        self.index(glyph).is_some()
    }
}

/// The class each glyph belongs to, as a class definition table states it.
pub(crate) struct ClassDef {
    /// Ranges of glyphs, each with its class: a format-1 table is one range per glyph.
    ranges: Vec<(u16, u16, u16)>,
}

impl ClassDef {
    /// The class definition table at `base`.
    fn parse(bytes: &[u8], base: usize) -> Result<Self, FontError> {
        match u16_at(bytes, base).ok_or(TRUNCATED)? {
            1 => {
                let start = u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?;
                let count = u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?;
                let mut ranges = Vec::new();
                for index in 0..count {
                    let record = base
                        .saturating_add(6)
                        .saturating_add(2 * usize::from(index));
                    let class = u16_at(bytes, record).ok_or(TRUNCATED)?;
                    let glyph = start.saturating_add(index);
                    ranges.push((glyph, glyph, class));
                }
                Ok(Self { ranges })
            }
            2 => {
                let count = usize::from(u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?);
                let mut ranges = Vec::new();
                for index in 0..count {
                    let record = base.saturating_add(4).saturating_add(6 * index);
                    ranges.push((
                        u16_at(bytes, record).ok_or(TRUNCATED)?,
                        u16_at(bytes, record.saturating_add(2)).ok_or(TRUNCATED)?,
                        u16_at(bytes, record.saturating_add(4)).ok_or(TRUNCATED)?,
                    ));
                }
                Ok(Self { ranges })
            }
            _ => Err(FORMAT),
        }
    }

    /// The class of `glyph`, and zero for a glyph the table does not state — the class every
    /// subtable reads as "no class".
    #[must_use]
    pub(crate) fn class(&self, glyph: u16) -> u16 {
        let after = self.ranges.partition_point(|(start, _, _)| *start <= glyph);
        let Some((start, end, class)) = self.ranges.get(after.wrapping_sub(1)) else {
            return 0;
        };
        if glyph >= *start && glyph <= *end {
            *class
        } else {
            0
        }
    }
}

/// One anchor a mark, a base or a cursive pair states: where on the glyph's own outline the
/// attachment happens, in font units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Anchor {
    /// Across, from the glyph's origin.
    pub(crate) x: i16,
    /// Up, from the baseline.
    pub(crate) y: i16,
}

/// The anchor at `base`.
///
/// Formats 1, 2 and 3 all state the coordinates at the same offsets; format 2 also names a contour
/// point and format 3 a device table, and neither is read: the coordinates are what a placement at
/// any size is drawn from.
fn anchor_at(bytes: &[u8], base: usize) -> Result<Anchor, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    if !(1..=3).contains(&format) {
        return Err(FORMAT);
    }
    Ok(Anchor {
        x: i16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?,
        y: i16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?,
    })
}

/// The anchor `offset` names from `base`, or `None` when the offset is zero.
fn optional_anchor(bytes: &[u8], base: usize, offset: u16) -> Result<Option<Anchor>, FontError> {
    if offset == 0 {
        return Ok(None);
    }
    anchor_at(bytes, at(bytes, base, offset)?).map(Some)
}

// ── a cursor over a rule's fields ───────────────────────────────────────────────────────────────

/// A position in a structure whose fields follow one another, each stating how many of the next it
/// has.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    /// The next two bytes.
    fn u16(&mut self) -> Result<u16, FontError> {
        let value = u16_at(self.bytes, self.at).ok_or(TRUNCATED)?;
        self.at = self.at.saturating_add(2);
        Ok(value)
    }

    /// The next `count` two-byte values.
    fn list(&mut self, count: usize) -> Result<Vec<u16>, FontError> {
        let mut values = Vec::new();
        for _ in 0..count {
            values.push(self.u16()?);
        }
        Ok(values)
    }

    /// The next count, then that many two-byte values.
    fn counted(&mut self) -> Result<Vec<u16>, FontError> {
        let count = usize::from(self.u16()?);
        self.list(count)
    }

    /// The next count, then that many coverage tables, each named from `origin`.
    fn coverages(&mut self, origin: usize) -> Result<Vec<Coverage>, FontError> {
        let count = usize::from(self.u16()?);
        let mut coverages = Vec::new();
        for _ in 0..count {
            let offset = self.u16()?;
            coverages.push(Coverage::parse(
                self.bytes,
                at(self.bytes, origin, offset)?,
            )?);
        }
        Ok(coverages)
    }

    /// The next count, then that many lookup records.
    fn records(&mut self) -> Result<Vec<Record>, FontError> {
        let count = usize::from(self.u16()?);
        let mut records = Vec::new();
        for _ in 0..count {
            records.push(Record {
                sequence: self.u16()?,
                lookup: self.u16()?,
            });
        }
        Ok(records)
    }
}

// ── GSUB subtables ──────────────────────────────────────────────────────────────────────────────

/// A single substitution: one glyph becomes another.
pub(crate) struct Single {
    coverage: Coverage,
    /// What each covered glyph becomes.
    substitutes: Substitutes,
}

/// How a single substitution states what each glyph becomes.
enum Substitutes {
    /// Format 1: one delta, added to every covered glyph.
    Delta(i16),
    /// Format 2: the glyph for each covered glyph, by coverage index.
    Glyphs(Vec<u16>),
}

impl Single {
    /// The glyph `glyph` becomes.
    #[must_use]
    pub(crate) fn substitute(&self, glyph: u16) -> Option<u16> {
        let index = self.coverage.index(glyph)?;
        match &self.substitutes {
            Substitutes::Delta(delta) => Some(glyph.wrapping_add(delta.cast_unsigned())),
            Substitutes::Glyphs(glyphs) => glyphs.get(index).copied(),
        }
    }
}

/// The single substitution subtable at `base`.
fn single_substitution(bytes: &[u8], base: usize) -> Result<Single, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let substitutes = match format {
        1 => Substitutes::Delta(i16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?),
        2 => {
            let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
            let mut cursor = Cursor {
                bytes,
                at: base.saturating_add(6),
            };
            Substitutes::Glyphs(cursor.list(count)?)
        }
        _ => return Err(FORMAT),
    };
    Ok(Single {
        coverage,
        substitutes,
    })
}

/// A multiple substitution: one glyph becomes a sequence.
pub(crate) struct Multiple {
    coverage: Coverage,
    /// The sequence each covered glyph becomes, by coverage index.
    sequences: Vec<Vec<u16>>,
}

impl Multiple {
    /// The sequence `glyph` becomes.
    #[must_use]
    pub(crate) fn sequence(&self, glyph: u16) -> Option<&[u16]> {
        let index = self.coverage.index(glyph)?;
        self.sequences.get(index).map(Vec::as_slice)
    }
}

/// The multiple substitution subtable at `base`.
fn multiple(bytes: &[u8], base: usize) -> Result<Multiple, FontError> {
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
    let mut sequences = Vec::new();
    for index in 0..count {
        let record = base.saturating_add(6).saturating_add(2 * index);
        let sequence = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        let mut cursor = Cursor {
            bytes,
            at: sequence,
        };
        sequences.push(cursor.counted()?);
    }
    Ok(Multiple {
        coverage,
        sequences,
    })
}

/// The alternate substitution subtable at `base`, read in full so that a table stating it is
/// validated and applied by nothing: an alternate needs a choice the document does not state.
fn alternate(bytes: &[u8], base: usize) -> Result<(), FontError> {
    let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
    for index in 0..count {
        let record = base.saturating_add(6).saturating_add(2 * index);
        let set = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        let mut cursor = Cursor { bytes, at: set };
        cursor.counted()?;
    }
    Ok(())
}

/// A ligature substitution: a sequence of glyphs becomes one.
pub(crate) struct Ligatures {
    coverage: Coverage,
    /// The ligatures each covered glyph may begin, in the order the table states them.
    sets: Vec<Vec<Ligature>>,
}

/// One ligature: the glyph it forms and the components that follow the first.
pub(crate) struct Ligature {
    /// The glyph the components form.
    pub(crate) glyph: u16,
    /// The components after the first, which the coverage table names.
    pub(crate) components: Vec<u16>,
}

impl Ligatures {
    /// The ligatures `glyph` may begin.
    #[must_use]
    pub(crate) fn ligatures(&self, glyph: u16) -> Option<&[Ligature]> {
        let index = self.coverage.index(glyph)?;
        self.sets.get(index).map(Vec::as_slice)
    }
}

/// The ligature substitution subtable at `base`.
fn ligatures(bytes: &[u8], base: usize) -> Result<Ligatures, FontError> {
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
    let mut sets = Vec::new();
    for index in 0..count {
        let record = base.saturating_add(6).saturating_add(2 * index);
        let set = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        let stated = usize::from(u16_at(bytes, set).ok_or(TRUNCATED)?);
        let mut ligatures = Vec::new();
        for index in 0..stated {
            let record = set.saturating_add(2).saturating_add(2 * index);
            let ligature = at(bytes, set, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
            let glyph = u16_at(bytes, ligature).ok_or(TRUNCATED)?;
            let components = u16_at(bytes, ligature.saturating_add(2)).ok_or(TRUNCATED)?;
            if components == 0 {
                return Err(FontError::Malformed("a ligature states no components"));
            }
            let mut cursor = Cursor {
                bytes,
                at: ligature.saturating_add(4),
            };
            ligatures.push(Ligature {
                glyph,
                components: cursor.list(usize::from(components.saturating_sub(1)))?,
            });
        }
        sets.push(ligatures);
    }
    Ok(Ligatures { coverage, sets })
}

// ── context and chaining context, in both tables ────────────────────────────────────────────────

/// One lookup a context names, applied at the input position it states.
#[derive(Clone, Copy)]
pub(crate) struct Record {
    /// The position of the matched input the lookup applies at, counting from the first.
    pub(crate) sequence: u16,
    /// The lookup's index in the table's lookup list.
    pub(crate) lookup: u16,
}

/// One rule of a context lookup: the input it matches and the lookups it applies.
pub(crate) struct Rule {
    /// The glyphs — or, in a class form, the classes — after the first.
    pub(crate) input: Vec<u16>,
    /// The lookups applied when the rule matches.
    pub(crate) records: Vec<Record>,
}

/// One rule of a chaining context lookup: the input, and the glyphs around it.
pub(crate) struct ChainRule {
    /// The glyphs before the input, in the order the text states them.
    pub(crate) backtrack: Vec<u16>,
    /// The glyphs after the first.
    pub(crate) input: Vec<u16>,
    /// The glyphs after the input.
    pub(crate) lookahead: Vec<u16>,
    /// The lookups applied when the rule matches.
    pub(crate) records: Vec<Record>,
}

/// A context lookup: the glyphs at a position choose a lookup to apply.
pub(crate) enum Context {
    /// Format 1: the input glyphs themselves, one rule set per covered glyph.
    Glyphs {
        /// The glyphs the subtable applies to.
        coverage: Coverage,
        /// One rule set per covered glyph.
        sets: Vec<Vec<Rule>>,
    },
    /// Format 2: the input glyphs' classes.
    Classes {
        /// The glyphs the subtable applies to.
        coverage: Coverage,
        /// The class of each input glyph.
        classes: ClassDef,
        /// One rule set per class, in class order.
        sets: Vec<Vec<Rule>>,
    },
    /// Format 3: one coverage per input position.
    Coverages {
        /// The glyphs each input position may hold.
        coverages: Vec<Coverage>,
        /// The lookups applied when the input matches.
        records: Vec<Record>,
    },
}

/// A chaining context lookup: the glyphs before and after a position choose a lookup to apply.
pub(crate) enum Chain {
    /// Format 1: the glyphs themselves.
    Glyphs {
        /// The glyphs the subtable applies to.
        coverage: Coverage,
        /// One rule set per covered glyph.
        sets: Vec<Vec<ChainRule>>,
    },
    /// Format 2: the glyphs' classes.
    Classes {
        /// The glyphs the subtable applies to.
        coverage: Coverage,
        /// The class of each glyph before the input.
        backtrack: ClassDef,
        /// The class of each input glyph.
        input: ClassDef,
        /// The class of each glyph after the input.
        lookahead: ClassDef,
        /// One rule set per input class, in class order.
        sets: Vec<Vec<ChainRule>>,
    },
    /// Format 3: one coverage per position, before, at and after.
    Coverages {
        /// The glyphs before the input, in the order the text states them.
        backtrack: Vec<Coverage>,
        /// The glyphs each input position may hold.
        input: Vec<Coverage>,
        /// The glyphs after the input.
        lookahead: Vec<Coverage>,
        /// The lookups applied when the input matches.
        records: Vec<Record>,
    },
}

/// The context subtable at `base`.
fn context(bytes: &[u8], base: usize) -> Result<Context, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let coverage = |bytes: &[u8], base: usize| {
        Coverage::parse(
            bytes,
            at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
        )
    };
    match format {
        1 => {
            let coverage = coverage(bytes, base)?;
            let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
            let mut sets = Vec::new();
            for index in 0..count {
                let record = base.saturating_add(6).saturating_add(2 * index);
                sets.push(rule_set(
                    bytes,
                    base,
                    u16_at(bytes, record).ok_or(TRUNCATED)?,
                )?);
            }
            Ok(Context::Glyphs { coverage, sets })
        }
        2 => {
            let coverage = coverage(bytes, base)?;
            let classes = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 4).ok_or(TRUNCATED)?)?,
            )?;
            let count = usize::from(u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?);
            let mut sets = Vec::new();
            for index in 0..count {
                let record = base.saturating_add(8).saturating_add(2 * index);
                sets.push(rule_set(
                    bytes,
                    base,
                    u16_at(bytes, record).ok_or(TRUNCATED)?,
                )?);
            }
            Ok(Context::Classes {
                coverage,
                classes,
                sets,
            })
        }
        3 => {
            let glyphs = usize::from(u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?);
            let mut cursor = Cursor {
                bytes,
                at: base.saturating_add(6),
            };
            let mut coverages = Vec::new();
            for _ in 0..glyphs {
                let offset = cursor.u16()?;
                coverages.push(Coverage::parse(bytes, at(bytes, base, offset)?)?);
            }
            Ok(Context::Coverages {
                coverages,
                records: cursor.records()?,
            })
        }
        _ => Err(FORMAT),
    }
}

/// The rule set `offset` names from `base`.
fn rule_set(bytes: &[u8], base: usize, offset: u16) -> Result<Vec<Rule>, FontError> {
    if offset == 0 {
        return Ok(Vec::new());
    }
    let set = at(bytes, base, offset)?;
    let count = usize::from(u16_at(bytes, set).ok_or(TRUNCATED)?);
    let mut rules = Vec::new();
    for index in 0..count {
        let record = set.saturating_add(2).saturating_add(2 * index);
        let rule = at(bytes, set, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        rules.push(rule_at(bytes, rule)?);
    }
    Ok(rules)
}

/// One context rule at `base`.
fn rule_at(bytes: &[u8], base: usize) -> Result<Rule, FontError> {
    let mut cursor = Cursor { bytes, at: base };
    let glyphs = usize::from(cursor.u16()?);
    if glyphs == 0 {
        return Err(FontError::Malformed("a context rule states no input"));
    }
    let input = cursor.list(glyphs.saturating_sub(1))?;
    Ok(Rule {
        input,
        records: cursor.records()?,
    })
}

/// The chaining context subtable at `base`.
fn chain(bytes: &[u8], base: usize) -> Result<Chain, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let coverage = |bytes: &[u8], base: usize| {
        Coverage::parse(
            bytes,
            at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
        )
    };
    match format {
        1 => {
            let coverage = coverage(bytes, base)?;
            let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
            let mut sets = Vec::new();
            for index in 0..count {
                let record = base.saturating_add(6).saturating_add(2 * index);
                let offset = u16_at(bytes, record).ok_or(TRUNCATED)?;
                sets.push(chain_rule_set(bytes, base, offset)?);
            }
            Ok(Chain::Glyphs { coverage, sets })
        }
        2 => {
            let coverage = coverage(bytes, base)?;
            let backtrack = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 4).ok_or(TRUNCATED)?)?,
            )?;
            let input = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 6).ok_or(TRUNCATED)?)?,
            )?;
            let lookahead = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 8).ok_or(TRUNCATED)?)?,
            )?;
            let count = usize::from(u16_at(bytes, base.saturating_add(10)).ok_or(TRUNCATED)?);
            let mut sets = Vec::new();
            for index in 0..count {
                let record = base.saturating_add(12).saturating_add(2 * index);
                let offset = u16_at(bytes, record).ok_or(TRUNCATED)?;
                sets.push(chain_rule_set(bytes, base, offset)?);
            }
            Ok(Chain::Classes {
                coverage,
                backtrack,
                input,
                lookahead,
                sets,
            })
        }
        3 => {
            let mut cursor = Cursor {
                bytes,
                at: base.saturating_add(2),
            };
            let backtrack = cursor.coverages(base)?;
            let input = cursor.coverages(base)?;
            let lookahead = cursor.coverages(base)?;
            Ok(Chain::Coverages {
                backtrack,
                input,
                lookahead,
                records: cursor.records()?,
            })
        }
        _ => Err(FORMAT),
    }
}

/// The chaining context rule set `offset` names from `base`.
fn chain_rule_set(bytes: &[u8], base: usize, offset: u16) -> Result<Vec<ChainRule>, FontError> {
    if offset == 0 {
        return Ok(Vec::new());
    }
    let set = at(bytes, base, offset)?;
    let count = usize::from(u16_at(bytes, set).ok_or(TRUNCATED)?);
    let mut rules = Vec::new();
    for index in 0..count {
        let record = set.saturating_add(2).saturating_add(2 * index);
        let rule = at(bytes, set, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        rules.push(chain_rule_at(bytes, rule)?);
    }
    Ok(rules)
}

/// One chaining context rule at `base`.
fn chain_rule_at(bytes: &[u8], base: usize) -> Result<ChainRule, FontError> {
    let mut cursor = Cursor { bytes, at: base };
    let backtrack = cursor.counted()?;
    let glyphs = usize::from(cursor.u16()?);
    if glyphs == 0 {
        return Err(FontError::Malformed("a chaining rule states no input"));
    }
    let input = cursor.list(glyphs.saturating_sub(1))?;
    let lookahead = cursor.counted()?;
    Ok(ChainRule {
        backtrack,
        input,
        lookahead,
        records: cursor.records()?,
    })
}

/// A reverse chaining single substitution: a glyph becomes another when the glyphs around it match.
pub(crate) struct Reverse {
    /// The glyphs the substitution applies to.
    pub(crate) coverage: Coverage,
    /// The glyphs before the position, in the order the text states them.
    pub(crate) backtrack: Vec<Coverage>,
    /// The glyphs after the position.
    pub(crate) lookahead: Vec<Coverage>,
    /// The glyph each covered glyph becomes, by coverage index.
    pub(crate) substitutes: Vec<u16>,
}

impl Reverse {
    /// The glyph `glyph` becomes.
    #[must_use]
    pub(crate) fn substitute(&self, glyph: u16) -> Option<u16> {
        let index = self.coverage.index(glyph)?;
        self.substitutes.get(index).copied()
    }
}

/// The reverse chaining subtable at `base`.
fn reverse(bytes: &[u8], base: usize) -> Result<Reverse, FontError> {
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let mut cursor = Cursor {
        bytes,
        at: base.saturating_add(4),
    };
    let backtrack = cursor.coverages(base)?;
    let lookahead = cursor.coverages(base)?;
    let substitutes = cursor.counted()?;
    Ok(Reverse {
        coverage,
        backtrack,
        lookahead,
        substitutes,
    })
}

// ── GPOS subtables ──────────────────────────────────────────────────────────────────────────────

/// One value record: what a positioning subtable states about one glyph's placement and advance.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Value {
    /// Across, from where the pen put the glyph.
    pub(crate) x_placement: i16,
    /// Up, from where the pen put the glyph.
    pub(crate) y_placement: i16,
    /// Added to the advance across.
    pub(crate) x_advance: i16,
    /// Added to the advance up.
    pub(crate) y_advance: i16,
}

/// The bits a value format states, in the order a value record writes them: the four values, then
/// the four device offsets.
const VALUE_BITS: [u16; 8] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0080,
];

/// The value record `format` states at `base`, and where the record after it starts.
fn value_at(bytes: &[u8], base: usize, format: u16) -> Result<(Value, usize), FontError> {
    let mut value = Value::default();
    let mut cursor = Cursor { bytes, at: base };
    if format & 0x0001 != 0 {
        value.x_placement = i16_at(bytes, cursor.at).ok_or(TRUNCATED)?;
        cursor.at = cursor.at.saturating_add(2);
    }
    if format & 0x0002 != 0 {
        value.y_placement = i16_at(bytes, cursor.at).ok_or(TRUNCATED)?;
        cursor.at = cursor.at.saturating_add(2);
    }
    if format & 0x0004 != 0 {
        value.x_advance = i16_at(bytes, cursor.at).ok_or(TRUNCATED)?;
        cursor.at = cursor.at.saturating_add(2);
    }
    if format & 0x0008 != 0 {
        value.y_advance = i16_at(bytes, cursor.at).ok_or(TRUNCATED)?;
        cursor.at = cursor.at.saturating_add(2);
    }
    // The four device and variation offsets are stated and not read: a device table adjusts a value
    // for a hinted size, and nothing here hints.
    let devices = VALUE_BITS[4..]
        .iter()
        .filter(|bit| format & *bit != 0)
        .count();
    Ok((value, cursor.at.saturating_add(2 * devices)))
}

/// The bytes one value record of `format` takes.
fn value_size(format: u16) -> usize {
    2 * VALUE_BITS.iter().filter(|bit| format & *bit != 0).count()
}

/// A single adjustment: one glyph's placement or advance is adjusted.
pub(crate) struct SingleAdjust {
    coverage: Coverage,
    /// One value per covered glyph; a format-1 table states one value for all of them.
    values: Vec<Value>,
}

impl SingleAdjust {
    /// The adjustment `glyph` takes.
    #[must_use]
    pub(crate) fn value(&self, glyph: u16) -> Option<Value> {
        let index = self.coverage.index(glyph)?;
        if self.values.len() == 1 {
            return self.values.first().copied();
        }
        self.values.get(index).copied()
    }
}

/// The single adjustment subtable at `base`.
fn single_adjustment(bytes: &[u8], base: usize) -> Result<SingleAdjust, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let value_format = u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?;
    let size = value_size(value_format);
    let mut values = Vec::new();
    match format {
        1 => values.push(value_at(bytes, base.saturating_add(6), value_format)?.0),
        2 => {
            let count = usize::from(u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?);
            let mut at = base.saturating_add(8);
            for _ in 0..count {
                values.push(value_at(bytes, at, value_format)?.0);
                at = at.saturating_add(size);
            }
        }
        _ => return Err(FORMAT),
    }
    Ok(SingleAdjust { coverage, values })
}

/// A pair adjustment: the second glyph of a pair is placed against the first — the kerning.
pub(crate) enum Pair {
    /// Format 1: each first glyph states the pairs it takes part in.
    Sets {
        coverage: Coverage,
        /// The pairs of each covered glyph, ascending by second glyph.
        sets: Vec<Vec<(u16, Value, Value)>>,
    },
    /// Format 2: two class definitions, and one value pair per class pair.
    Classes {
        coverage: Coverage,
        /// The class of the first glyph of a pair.
        first: ClassDef,
        /// The class of the second.
        second: ClassDef,
        /// How many classes the second glyph has, which is the length of a row.
        columns: usize,
        /// The value pair of each class pair, row by row.
        values: Vec<(Value, Value)>,
    },
}

impl Pair {
    /// The adjustment the pair `(first, second)` takes.
    #[must_use]
    pub(crate) fn value(&self, first: u16, second: u16) -> Option<(Value, Value)> {
        match self {
            Self::Sets { coverage, sets } => {
                let index = coverage.index(first)?;
                let set = sets.get(index)?;
                let at = set
                    .binary_search_by_key(&second, |(glyph, _, _)| *glyph)
                    .ok()?;
                set.get(at).map(|(_, one, two)| (*one, *two))
            }
            Self::Classes {
                coverage,
                first: first_class,
                second: second_class,
                columns,
                values,
            } => {
                coverage.index(first)?;
                let row = usize::from(first_class.class(first));
                let column = usize::from(second_class.class(second));
                values
                    .get(row.saturating_mul(*columns).saturating_add(column))
                    .copied()
            }
        }
    }
}

/// The pair adjustment subtable at `base`.
fn pairs(bytes: &[u8], base: usize) -> Result<Pair, FontError> {
    let format = u16_at(bytes, base).ok_or(TRUNCATED)?;
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let first_format = u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?;
    let second_format = u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?;
    let size = value_size(first_format).saturating_add(value_size(second_format));
    match format {
        1 => {
            let count = usize::from(u16_at(bytes, base.saturating_add(8)).ok_or(TRUNCATED)?);
            let mut sets = Vec::new();
            for index in 0..count {
                let record = base.saturating_add(10).saturating_add(2 * index);
                let set = at(bytes, base, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
                let stated = usize::from(u16_at(bytes, set).ok_or(TRUNCATED)?);
                let mut pairs = Vec::new();
                let mut at = set.saturating_add(2);
                for _ in 0..stated {
                    let second = u16_at(bytes, at).ok_or(TRUNCATED)?;
                    let (one, next) = value_at(bytes, at.saturating_add(2), first_format)?;
                    let (two, _) = value_at(bytes, next, second_format)?;
                    pairs.push((second, one, two));
                    at = at.saturating_add(2).saturating_add(size);
                }
                sets.push(pairs);
            }
            Ok(Pair::Sets { coverage, sets })
        }
        2 => {
            let first = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 8).ok_or(TRUNCATED)?)?,
            )?;
            let second = ClassDef::parse(
                bytes,
                at(bytes, base, u16_at(bytes, base + 10).ok_or(TRUNCATED)?)?,
            )?;
            let rows = usize::from(u16_at(bytes, base.saturating_add(12)).ok_or(TRUNCATED)?);
            let columns = usize::from(u16_at(bytes, base.saturating_add(14)).ok_or(TRUNCATED)?);
            let mut values = Vec::new();
            let mut at = base.saturating_add(16);
            for _ in 0..rows.saturating_mul(columns) {
                let (one, next) = value_at(bytes, at, first_format)?;
                let (two, next) = value_at(bytes, next, second_format)?;
                values.push((one, two));
                at = next;
            }
            Ok(Pair::Classes {
                coverage,
                first,
                second,
                columns,
                values,
            })
        }
        _ => Err(FORMAT),
    }
}

/// A cursive attachment: two glyphs' anchors are made to meet, which is how a joining script draws
/// one baseline through a word.
pub(crate) struct Cursive {
    /// The glyphs the attachment applies to.
    pub(crate) coverage: Coverage,
    /// The entry and exit anchor of each covered glyph, either of which a glyph may state none of.
    pub(crate) anchors: Vec<(Option<Anchor>, Option<Anchor>)>,
}

impl Cursive {
    /// The entry and exit anchor of `glyph`.
    #[must_use]
    pub(crate) fn anchors(&self, glyph: u16) -> Option<(Option<Anchor>, Option<Anchor>)> {
        let index = self.coverage.index(glyph)?;
        self.anchors.get(index).copied()
    }
}

/// The cursive attachment subtable at `base`.
fn cursive(bytes: &[u8], base: usize) -> Result<Cursive, FontError> {
    if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
        return Err(FORMAT);
    }
    let coverage = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let count = usize::from(u16_at(bytes, base.saturating_add(4)).ok_or(TRUNCATED)?);
    let mut anchors = Vec::new();
    for index in 0..count {
        let record = base.saturating_add(6).saturating_add(4 * index);
        let entry = u16_at(bytes, record).ok_or(TRUNCATED)?;
        let exit = u16_at(bytes, record.saturating_add(2)).ok_or(TRUNCATED)?;
        anchors.push((
            optional_anchor(bytes, base, entry)?,
            optional_anchor(bytes, base, exit)?,
        ));
    }
    Ok(Cursive { coverage, anchors })
}

/// The marks a mark attachment subtable places, with the class and the anchor each one states.
pub(crate) struct MarkArray {
    /// One entry per covered mark glyph: the class it attaches by and where its own anchor is.
    pub(crate) marks: Vec<(u16, Anchor)>,
}

impl MarkArray {
    /// The mark array at `base`.
    fn parse(bytes: &[u8], base: usize) -> Result<Self, FontError> {
        let count = usize::from(u16_at(bytes, base).ok_or(TRUNCATED)?);
        let mut marks = Vec::new();
        for index in 0..count {
            let record = base.saturating_add(2).saturating_add(4 * index);
            let class = u16_at(bytes, record).ok_or(TRUNCATED)?;
            let offset = u16_at(bytes, record.saturating_add(2)).ok_or(TRUNCATED)?;
            marks.push((class, anchor_at(bytes, at(bytes, base, offset)?)?));
        }
        Ok(Self { marks })
    }

    /// The class and anchor of the mark at `index` in the mark coverage.
    #[must_use]
    pub(crate) fn get(&self, index: usize) -> Option<(u16, Anchor)> {
        self.marks.get(index).copied()
    }
}

/// The anchors one array of attachment points states: one row per covered glyph, one column per mark
/// class, and no anchor where a row states none.
pub(crate) type Anchors = Vec<Vec<Option<Anchor>>>;

/// The `count` rows of `classes` anchors that start at `base`, after the row count.
fn anchor_rows(
    bytes: &[u8],
    base: usize,
    count: usize,
    classes: usize,
) -> Result<Anchors, FontError> {
    let mut rows = Vec::new();
    for row in 0..count {
        let record = base
            .saturating_add(2)
            .saturating_add(2 * classes.saturating_mul(row));
        let mut anchors = Vec::new();
        for column in 0..classes {
            let offset = u16_at(bytes, record.saturating_add(2 * column)).ok_or(TRUNCATED)?;
            anchors.push(optional_anchor(bytes, base, offset)?);
        }
        rows.push(anchors);
    }
    Ok(rows)
}

/// The anchor `index` of `row` in `rows`, and `None` where the table states none.
#[must_use]
pub(crate) fn anchor_of(rows: &Anchors, row: usize, index: usize) -> Option<Anchor> {
    *rows.get(row)?.get(index)?
}

/// A mark-to-base attachment: a mark is placed on the base glyph before it.
pub(crate) struct MarkBase {
    /// The marks the subtable places.
    pub(crate) marks: Coverage,
    /// The bases they are placed on.
    pub(crate) bases: Coverage,
    /// Each mark's class and anchor, by coverage index.
    pub(crate) mark_array: MarkArray,
    /// Each base's anchor per mark class, by coverage index.
    pub(crate) base_array: Anchors,
}

/// The mark-to-base subtable at `base`.
fn mark_to_base(bytes: &[u8], base: usize) -> Result<MarkBase, FontError> {
    if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
        return Err(FORMAT);
    }
    let marks = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let bases = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 4).ok_or(TRUNCATED)?)?,
    )?;
    let classes = usize::from(u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?);
    let mark_array = MarkArray::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 8).ok_or(TRUNCATED)?)?,
    )?;
    let array = at(bytes, base, u16_at(bytes, base + 10).ok_or(TRUNCATED)?)?;
    let count = usize::from(u16_at(bytes, array).ok_or(TRUNCATED)?);
    Ok(MarkBase {
        marks,
        bases,
        mark_array,
        base_array: anchor_rows(bytes, array, count, classes)?,
    })
}

/// A mark-to-ligature attachment: a mark is placed on one component of the ligature before it.
pub(crate) struct MarkLigature {
    /// The marks the subtable places.
    pub(crate) marks: Coverage,
    /// The ligatures they are placed on.
    pub(crate) ligatures: Coverage,
    /// Each mark's class and anchor, by coverage index.
    pub(crate) mark_array: MarkArray,
    /// Each ligature's anchors: one row per component, one column per mark class.
    pub(crate) ligature_array: Vec<Anchors>,
}

/// The mark-to-ligature subtable at `base`.
fn mark_to_ligature(bytes: &[u8], base: usize) -> Result<MarkLigature, FontError> {
    if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
        return Err(FORMAT);
    }
    let marks = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let ligatures = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 4).ok_or(TRUNCATED)?)?,
    )?;
    let classes = usize::from(u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?);
    let mark_array = MarkArray::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 8).ok_or(TRUNCATED)?)?,
    )?;
    let array = at(bytes, base, u16_at(bytes, base + 10).ok_or(TRUNCATED)?)?;
    let count = usize::from(u16_at(bytes, array).ok_or(TRUNCATED)?);
    let mut ligature_array = Vec::new();
    for index in 0..count {
        let record = array.saturating_add(2).saturating_add(2 * index);
        let attach = at(bytes, array, u16_at(bytes, record).ok_or(TRUNCATED)?)?;
        let components = usize::from(u16_at(bytes, attach).ok_or(TRUNCATED)?);
        ligature_array.push(anchor_rows(bytes, attach, components, classes)?);
    }
    Ok(MarkLigature {
        marks,
        ligatures,
        mark_array,
        ligature_array,
    })
}

/// A mark-to-mark attachment: a mark is placed on the mark before it.
pub(crate) struct MarkMark {
    /// The marks the subtable places.
    pub(crate) marks: Coverage,
    /// The marks they are placed on.
    pub(crate) bases: Coverage,
    /// Each mark's class and anchor, by coverage index.
    pub(crate) mark_array: MarkArray,
    /// Each base mark's anchor per mark class, by coverage index.
    pub(crate) base_array: Anchors,
}

/// The mark-to-mark subtable at `base`.
fn mark_to_mark(bytes: &[u8], base: usize) -> Result<MarkMark, FontError> {
    if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
        return Err(FORMAT);
    }
    let marks = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 2).ok_or(TRUNCATED)?)?,
    )?;
    let bases = Coverage::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 4).ok_or(TRUNCATED)?)?,
    )?;
    let classes = usize::from(u16_at(bytes, base.saturating_add(6)).ok_or(TRUNCATED)?);
    let mark_array = MarkArray::parse(
        bytes,
        at(bytes, base, u16_at(bytes, base + 8).ok_or(TRUNCATED)?)?,
    )?;
    let array = at(bytes, base, u16_at(bytes, base + 10).ok_or(TRUNCATED)?)?;
    let count = usize::from(u16_at(bytes, array).ok_or(TRUNCATED)?);
    Ok(MarkMark {
        marks,
        bases,
        mark_array,
        base_array: anchor_rows(bytes, array, count, classes)?,
    })
}

// ── the glyph definition table ──────────────────────────────────────────────────────────────────

/// What a glyph is in a lookup's terms, as `GDEF` states it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GlyphClass {
    /// A glyph the table states no class for.
    None,
    /// A base glyph: the glyph a mark attaches to.
    Base,
    /// A ligature glyph: a glyph a substitution formed from several.
    Ligature,
    /// A mark: a glyph that attaches to another rather than standing on its own.
    Mark,
    /// A component of a composite glyph.
    Component,
}

/// The `GDEF` table: the class of every glyph, the attachment class of every mark and the mark glyph
/// sets.
pub(crate) struct Gdef {
    /// The class of every glyph the table names, and none when it states no class definition.
    classes: Option<ClassDef>,
    /// The attachment class of every mark the table names.
    attachments: Option<ClassDef>,
    /// The mark glyph sets, in the order the table states them.
    sets: Vec<Coverage>,
}

impl Gdef {
    /// The `GDEF` table `bytes` states, or what about it cannot be read.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, FontError> {
        let major = u16_at(bytes, 0).ok_or(TRUNCATED)?;
        let minor = u16_at(bytes, 2).ok_or(TRUNCATED)?;
        if major != 1 {
            return Err(FontError::Form(
                "a glyph definition table of a version this engine does not read",
            ));
        }
        let classes = definition(bytes, u16_at(bytes, 4).ok_or(TRUNCATED)?)?;
        let attachments = definition(bytes, u16_at(bytes, 10).ok_or(TRUNCATED)?)?;
        let mut sets = Vec::new();
        // The mark glyph sets were added in version 1.2, and the field is not there before it.
        if minor >= 2 {
            let offset = u16_at(bytes, 12).ok_or(TRUNCATED)?;
            if offset != 0 {
                let base = at(bytes, 0, offset)?;
                if u16_at(bytes, base).ok_or(TRUNCATED)? != 1 {
                    return Err(FORMAT);
                }
                let count = usize::from(u16_at(bytes, base.saturating_add(2)).ok_or(TRUNCATED)?);
                for index in 0..count {
                    let record = base.saturating_add(4).saturating_add(4 * index);
                    let offset = u32_at(bytes, record).ok_or(TRUNCATED)?;
                    sets.push(Coverage::parse(bytes, at32(bytes, base, offset)?)?);
                }
            }
        }
        Ok(Self {
            classes,
            attachments,
            sets,
        })
    }

    /// The class of `glyph`.
    #[must_use]
    pub(crate) fn class(&self, glyph: u16) -> GlyphClass {
        let Some(definition) = &self.classes else {
            return GlyphClass::None;
        };
        match definition.class(glyph) {
            1 => GlyphClass::Base,
            2 => GlyphClass::Ligature,
            3 => GlyphClass::Mark,
            4 => GlyphClass::Component,
            _ => GlyphClass::None,
        }
    }

    /// The attachment class of `glyph`, and zero when the table states none.
    #[must_use]
    pub(crate) fn attachment(&self, glyph: u16) -> u16 {
        self.attachments
            .as_ref()
            .map_or(0, |definition| definition.class(glyph))
    }

    /// Whether `glyph` is in the mark glyph set `set`.
    #[must_use]
    pub(crate) fn in_set(&self, glyph: u16, set: u16) -> bool {
        self.sets
            .get(usize::from(set))
            .is_some_and(|coverage| coverage.covers(glyph))
    }
}

/// The class definition `offset` names, or `None` when the table states none.
fn definition(bytes: &[u8], offset: u16) -> Result<Option<ClassDef>, FontError> {
    if offset == 0 {
        return Ok(None);
    }
    ClassDef::parse(bytes, at(bytes, 0, offset)?).map(Some)
}

// ── offsets ─────────────────────────────────────────────────────────────────────────────────────

/// The absolute offset `offset` names from the structure at `base`, refused when it lies past the
/// table's end.
fn at(bytes: &[u8], base: usize, offset: u16) -> Result<usize, FontError> {
    let at = base.saturating_add(usize::from(offset));
    if at <= bytes.len() {
        Ok(at)
    } else {
        Err(PAST_END)
    }
}

/// The absolute offset `offset` names from `base`, for the four-byte offsets a mark glyph set and an
/// extension lookup state.
fn at32(bytes: &[u8], base: usize, offset: u32) -> Result<usize, FontError> {
    let at = base.saturating_add(usize::try_from(offset).unwrap_or(usize::MAX));
    if at <= bytes.len() {
        Ok(at)
    } else {
        Err(PAST_END)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::layout as build;

    /// Two-byte values, in the order a hand-written table states them.
    fn u16s(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    /// The bytes of a table a test states in hand, as a face holds them.
    fn owned(table: &[u8]) -> Bytes {
        Bytes::new(std::sync::Arc::from(table), 0..table.len())
    }

    /// The one lookup a table states, parsed.
    fn lookup(table: &[u8], kind: Table, feature: [u8; 4]) -> Lookup {
        let layout = Layout::parse(owned(table), kind).expect("the built table parses");
        let layout = layout
            .script(*b"latn", None)
            .expect("the table states a Latin script");
        let mut lookups = layout.lookups(&[&feature]);
        assert_eq!(lookups.len(), 1, "the feature names one lookup");
        lookups.remove(0)
    }

    // ── coverage, classes and anchors ──────────────────────────────────────────────────────────

    #[test]
    fn a_coverage_of_either_format_answers_the_index_of_a_glyph() {
        // A single substitution of format 2 whose coverage is a range: glyphs 5 to 7, indexed from
        // zero, so glyph 6 is the second of them.
        let mut subtable = u16s(&[2, 10, 2, 9, 10]);
        subtable.extend(u16s(&[2, 1, 5, 7, 0]));
        let table = build::raw(*b"latn", *b"liga", 1, 0, &subtable);
        let parsed = lookup(&table, Table::Substitution, *b"liga");
        let Subtable::Single(single) = &parsed.subtables[0] else {
            panic!("the subtable is a single substitution");
        };
        assert_eq!(single.substitute(5), Some(9));
        assert_eq!(single.substitute(6), Some(10));
        assert_eq!(single.substitute(8), None, "the range ends at 7");

        // The format-1 form is what the builders state, and answers the same question.
        let table = build::gsub(
            *b"latn",
            &[(b"liga", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Single {
                    glyphs: vec![4, 6],
                    substitutes: vec![8, 9],
                }],
            }],
        );
        let parsed = lookup(&table, Table::Substitution, *b"liga");
        let Subtable::Single(single) = &parsed.subtables[0] else {
            panic!("the subtable is a single substitution");
        };
        assert_eq!(single.substitute(4), Some(8));
        assert_eq!(single.substitute(6), Some(9));
        assert_eq!(single.substitute(5), None);
    }

    #[test]
    fn a_class_definition_of_either_format_answers_the_class_of_a_glyph() {
        // A pair adjustment of format 2 whose class definitions are format 1: glyphs 10, 11 and 12
        // are classes 1, 2 and 3, and glyphs 20 and 21 are both class 1.
        let mut subtable = u16s(&[2, 32, 0x0004, 0, 38, 50, 4, 2]);
        let mut values = [0_i16; 8];
        values[3] = -50;
        subtable.extend(values.iter().flat_map(|value| value.to_be_bytes()));
        subtable.extend(u16s(&[1, 1, 10])); // coverage: glyph 10
        subtable.extend(u16s(&[1, 10, 3, 1, 2, 3])); // class definition 1
        subtable.extend(u16s(&[1, 20, 2, 1, 1])); // class definition 2
        let table = build::raw(*b"latn", *b"kern", 2, 0, &subtable);
        let parsed = lookup(&table, Table::Positioning, *b"kern");
        let Subtable::Pair(pair) = &parsed.subtables[0] else {
            panic!("the subtable is a pair adjustment");
        };
        let (first, _) = pair.value(10, 20).expect("the pair is stated");
        assert_eq!(first.x_advance, -50);
        assert_eq!(pair.value(10, 21).map(|(one, _)| one.x_advance), Some(-50));
        assert!(pair.value(11, 20).is_none(), "glyph 11 is not covered");

        // A class definition of format 2 states the same answers through the builders.
        let table = build::gpos(
            *b"latn",
            &[(b"kern", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Pair {
                    glyphs: vec![1],
                    first: vec![(1, 1)],
                    second: vec![(2, 1)],
                    columns: 2,
                    advances: vec![0, 0, 0, -80],
                }],
            }],
        );
        let parsed = lookup(&table, Table::Positioning, *b"kern");
        let Subtable::Pair(pair) = &parsed.subtables[0] else {
            panic!("the subtable is a pair adjustment");
        };
        assert_eq!(pair.value(1, 2).map(|(one, _)| one.x_advance), Some(-80));
    }

    #[test]
    fn an_anchor_of_any_format_states_its_coordinates() {
        // A mark-to-base attachment whose mark anchor is format 2 and whose base anchor is format 3:
        // both state their coordinates first, and the contour point and the device tables after.
        let mut subtable = u16s(&[1, 12, 18, 1, 24, 38]);
        subtable.extend(u16s(&[1, 1, 2])); // mark coverage: glyph 2
        subtable.extend(u16s(&[1, 1, 1])); // base coverage: glyph 1
        subtable.extend(u16s(&[1, 0, 6])); // mark array: one mark, class 0, anchor at 6
        subtable.extend(u16s(&[2, 10, 20, 3])); // anchor format 2: (10, 20), contour point 3
        subtable.extend(u16s(&[1, 4])); // base array: one base, anchor at 4
        subtable.extend(u16s(&[3, 30, 40, 0, 0])); // anchor format 3: (30, 40), no devices
        let table = build::raw(*b"latn", *b"mark", 4, 0, &subtable);
        let parsed = lookup(&table, Table::Positioning, *b"mark");
        let Subtable::MarkBase(mark) = &parsed.subtables[0] else {
            panic!("the subtable is a mark attachment");
        };
        let (class, mark_anchor) = mark.mark_array.get(0).expect("the mark is stated");
        assert_eq!(class, 0);
        assert_eq!((mark_anchor.x, mark_anchor.y), (10, 20));
        let base = anchor_of(&mark.base_array, 0, 0).expect("the base anchor is stated");
        assert_eq!((base.x, base.y), (30, 40));
    }

    // ── lookups ────────────────────────────────────────────────────────────────────────────────

    #[test]
    fn an_extension_lookup_is_the_lookup_it_wraps() {
        // A `GSUB` lookup of type 7 whose one subtable is a single substitution of type 1.
        let mut subtable = Vec::new();
        subtable.extend(u16s(&[1, 1]));
        subtable.extend(8_u32.to_be_bytes());
        subtable.extend(u16s(&[1, 6, 1])); // single substitution: glyph 3 becomes 4
        subtable.extend(u16s(&[1, 1, 3]));
        let table = build::raw(*b"latn", *b"liga", 7, 0, &subtable);
        let parsed = lookup(&table, Table::Substitution, *b"liga");
        assert_eq!(parsed.kind, 1, "the wrapper's own type is resolved");
        let Subtable::Single(single) = &parsed.subtables[0] else {
            panic!("the subtable is a single substitution");
        };
        assert_eq!(single.substitute(3), Some(4));

        // An extension that wraps an extension is a ring, refused.
        let mut subtable = Vec::new();
        subtable.extend(u16s(&[1, 7]));
        subtable.extend(8_u32.to_be_bytes());
        let table = build::raw(*b"latn", *b"liga", 7, 0, &subtable);
        assert!(
            Layout::parse(owned(&table), Table::Substitution).is_err(),
            "an extension cannot extend an extension"
        );
    }

    #[test]
    fn the_lookups_of_a_feature_are_answered_in_the_tables_lookup_order() {
        let single = |glyph: u16| build::Lookup {
            flag: 0,
            subtables: vec![build::Subtable::Single {
                glyphs: vec![1],
                substitutes: vec![glyph],
            }],
        };
        // Two features, each naming one lookup, and the second required by the language system.
        let table = build::gsub_required(
            *b"latn",
            &[(b"liga", &[0]), (b"rlig", &[1])],
            1,
            &[single(2), single(3)],
        );
        let layout =
            Layout::parse(owned(&table), Table::Substitution).expect("the built table parses");
        let layout = layout
            .script(*b"latn", None)
            .expect("the table states Latin");
        let lookups = layout.lookups(&[b"liga", b"rlig"]);
        assert_eq!(lookups.len(), 2);
        // The table applies its lookups by index, whatever feature named them, and the required
        // feature takes its place in that order rather than being forced first.
        assert_eq!(
            lookups[0].feature, *b"liga",
            "lookup 0 comes first in the table's order"
        );
        assert_eq!(lookups[1].feature, *b"rlig");

        // A feature the caller does not name is not applied, unless the language system requires it.
        let lookups = layout.lookups(&[b"liga"]);
        assert_eq!(
            lookups.len(),
            2,
            "the required feature applies whatever the caller names"
        );
    }

    #[test]
    fn a_script_the_table_states_no_record_for_falls_back_to_the_default_one() {
        let table = build::gsub(
            *b"DFLT",
            &[(b"liga", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Single {
                    glyphs: vec![1],
                    substitutes: vec![2],
                }],
            }],
        );
        let layout =
            Layout::parse(owned(&table), Table::Substitution).expect("the built table parses");
        let latn = layout
            .script(*b"latn", None)
            .expect("the default record answers");
        assert_eq!(latn.lookups(&[b"liga"]).len(), 1);
        let tags = script_tags(Some(&table), None);
        assert!(super::super::shape::states_tags(&tags, "Latin"));
        // `DFLT` is the record a face states for every script it has no record of, so a face that
        // states only that one shapes every script.
        assert!(super::super::shape::states_tags(&tags, "Arabic"));
    }

    // ── the glyph definition table ─────────────────────────────────────────────────────────────

    #[test]
    fn the_glyph_definition_states_which_glyphs_are_marks_and_which_set_holds_them() {
        let table = build::gdef_full(&[(1, 1), (2, 3), (3, 2)], &[(2, 1)], &[&[2, 4]]);
        let gdef = Gdef::parse(&table).expect("the built table parses");
        assert_eq!(gdef.class(1), GlyphClass::Base);
        assert_eq!(gdef.class(2), GlyphClass::Mark);
        assert_eq!(gdef.class(3), GlyphClass::Ligature);
        assert_eq!(gdef.class(4), GlyphClass::None);
        assert_eq!(gdef.attachment(2), 1);
        assert_eq!(gdef.attachment(1), 0, "a base states no attachment class");
        assert!(gdef.in_set(2, 0), "glyph 2 is in the first mark glyph set");
        assert!(!gdef.in_set(3, 0), "the set holds the marks it states");
        assert!(!gdef.in_set(2, 1), "the table states one set");
    }

    // ── refusals ──────────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_table_cut_or_corrupted_at_any_point_is_read_or_refused_rather_than_panicking() {
        // A face's table is a document's input, so every length it can be cut to and every byte it
        // can be corrupted at has to answer rather than take the process down.
        let mut faces =
            super::super::FaceFile::parse(&std::sync::Arc::from(crate::vocabulary::FONT))
                .expect("the carried face parses");
        let face = faces.remove(0);
        let gsub = face
            .table(*b"GSUB")
            .expect("the carried face states GSUB")
            .to_vec();
        for length in 0..gsub.len() {
            let _ = Layout::parse(owned(&gsub[..length]), Table::Substitution);
        }
        let gpos = face
            .table(*b"GPOS")
            .expect("the carried face states GPOS")
            .to_vec();
        for length in (0..gpos.len()).step_by(97) {
            let _ = Layout::parse(owned(&gpos[..length]), Table::Positioning);
        }
        let mut corrupted = gsub.clone();
        for index in (0..corrupted.len()).step_by(13) {
            corrupted[index] = corrupted[index].wrapping_add(0x5A);
            let _ = Layout::parse(owned(&corrupted), Table::Substitution);
            corrupted[index] = gsub[index];
        }
        let gdef = face.gdef().expect("the carried face states GDEF").to_vec();
        for length in 0..gdef.len() {
            let _ = Gdef::parse(&gdef[..length]);
        }
    }

    #[test]
    fn a_table_truncated_mid_subtable_is_refused() {
        let table = build::gsub(
            *b"latn",
            &[(b"liga", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Ligature {
                    glyphs: vec![1],
                    sets: vec![vec![(4, vec![2])]],
                }],
            }],
        );
        assert!(Layout::parse(owned(&table), Table::Substitution).is_ok());
        // Cut inside the ligature set: the offsets still lie inside the bytes, and the records they
        // name do not.
        for length in [table.len() - 1, table.len() - 4, table.len() / 2] {
            let cut = &table[..length];
            assert!(
                Layout::parse(owned(cut), Table::Substitution).is_err(),
                "a table cut to {length} bytes is refused"
            );
        }
        // An offset past the end of the table is a refusal rather than a read.
        assert!(
            Layout::parse(
                owned(&u16s(&[0x0001, 0x0000, 0xFFFF, 0, 0])),
                Table::Substitution
            )
            .is_err()
        );
        assert!(Layout::parse(owned(&[]), Table::Substitution).is_err());
        assert!(
            Layout::parse(
                owned(&u16s(&[0x0002, 0x0000, 0, 0, 0])),
                Table::Substitution
            )
            .is_err()
        );
    }
}
