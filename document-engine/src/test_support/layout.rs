//! The layout tables a font test states: `GSUB`, `GPOS` and `GDEF` assembled from a description.
//!
//! A shaper test needs a table that does one thing exactly — a ligature of two glyphs, a kern pair,
//! a mark's anchor — while a face's own table holds thousands of lookups. These builders write the
//! table the test describes: one script, the features it states, and the lookups those features
//! name, with each lookup's subtables assembled from the coverage and the values the test states.
//! Every offset is computed here, so a test states glyphs rather than bytes.
//!
//! Only what the crate's tests need is built: a single, a multiple and a ligature substitution, a
//! chained context of format 3, a reverse chaining substitution, a pair adjustment by class, a
//! cursive attachment, a mark-to-base attachment, and the glyph classes of `GDEF`. A subtable no test
//! states is not written here; a format no builder states is written by the test itself and stated as
//! [`Subtable::Raw`].

// ── the description ────────────────────────────────────────────────────────────────────────────

/// One anchor's coordinates, in font units.
pub type Point = (i16, i16);

/// One lookup a table states.
pub struct Lookup {
    /// The lookup's flag: the glyphs its matching skips.
    pub flag: u16,
    /// The subtables it applies, in the order it states them.
    pub subtables: Vec<Subtable>,
}

/// One subtable a lookup states.
pub enum Subtable {
    /// A single substitution of format 1: every covered glyph moves by `delta`.
    Delta {
        /// The glyphs it applies to.
        glyphs: Vec<u16>,
        /// The delta every covered glyph moves by.
        delta: i16,
    },
    /// A single substitution of format 2: each covered glyph becomes its own substitute.
    Single {
        /// The glyphs it applies to.
        glyphs: Vec<u16>,
        /// What each of them becomes, by coverage index.
        substitutes: Vec<u16>,
    },
    /// A multiple substitution: each covered glyph becomes its sequence.
    Multiple {
        /// The glyphs it applies to.
        glyphs: Vec<u16>,
        /// The sequence each of them becomes, by coverage index.
        sequences: Vec<Vec<u16>>,
    },
    /// A ligature substitution: each covered glyph states the ligatures it begins.
    Ligature {
        /// The glyphs it applies to.
        glyphs: Vec<u16>,
        /// The ligatures each of them begins, as the glyph it forms and the components after it.
        sets: Vec<Vec<(u16, Vec<u16>)>>,
    },
    /// A chained context of format 3: one coverage per input position, the glyphs after it, and the
    /// lookups applied at the matched positions.
    Chain {
        /// The glyphs each input position may hold.
        input: Vec<Vec<u16>>,
        /// The glyphs each position after the input may hold.
        lookahead: Vec<Vec<u16>>,
        /// The lookups applied, as the input position and the lookup's index.
        records: Vec<(u16, u16)>,
    },
    /// A pair adjustment of format 2: two class definitions and the advance each class pair states.
    Pair {
        /// The first glyphs the subtable applies to.
        glyphs: Vec<u16>,
        /// The class of each first glyph.
        first: Vec<(u16, u16)>,
        /// The class of each second glyph.
        second: Vec<(u16, u16)>,
        /// How many classes the second glyph states, which is the length of a row.
        columns: usize,
        /// The advance adjustment of each class pair, row by row.
        advances: Vec<i16>,
    },
    /// A cursive attachment: each covered glyph's entry and exit anchor, which a joining script makes
    /// meet.
    Cursive {
        /// The glyphs the attachment applies to.
        glyphs: Vec<u16>,
        /// The entry and exit anchor of each of them, by coverage index, either of which may be
        /// none.
        anchors: Vec<(Option<Point>, Option<Point>)>,
    },
    /// A subtable whose bytes the test writes itself, of the lookup type `kind`: the formats no
    /// builder here writes — a chaining context by class, a reverse chaining substitution.
    Raw {
        /// The lookup type the subtable is, which is what the lookup that states it is.
        kind: u16,
        /// The subtable's bytes, every offset counted from its own start.
        bytes: Vec<u8>,
    },
    /// A mark-to-base attachment: each mark's class and anchor, and each base's anchor.
    MarkBase {
        /// The marks the subtable places.
        marks: Vec<u16>,
        /// The bases they are placed on.
        bases: Vec<u16>,
        /// The class and anchor of each mark, by coverage index.
        mark_anchors: Vec<(u16, i16, i16)>,
        /// The anchor of each base, by coverage index, and none where it states none.
        base_anchors: Vec<Option<(i16, i16)>>,
    },
}

/// A `GSUB` table stating one script, the features `features` name, and their lookups.
///
/// Each feature is its tag and the indices of the lookups it names.
#[must_use]
pub fn gsub(script: [u8; 4], features: &[(&[u8; 4], &[usize])], lookups: &[Lookup]) -> Vec<u8> {
    table(true, script, features, None, lookups)
}

/// A `GSUB` table that also states the feature its language system requires.
#[must_use]
pub fn gsub_required(
    script: [u8; 4],
    features: &[(&[u8; 4], &[usize])],
    required: usize,
    lookups: &[Lookup],
) -> Vec<u8> {
    table(true, script, features, Some(required), lookups)
}

/// A `GPOS` table stating one script, the features `features` name, and their lookups.
#[must_use]
pub fn gpos(script: [u8; 4], features: &[(&[u8; 4], &[usize])], lookups: &[Lookup]) -> Vec<u8> {
    table(false, script, features, None, lookups)
}

/// A table of one lookup whose subtable the test writes itself.
///
/// A parser test states the formats no builder here writes — a coverage of format 2, a class
/// definition of format 1, an extension wrapper — so the subtable's bytes are the test's.
#[must_use]
pub fn raw(script: [u8; 4], feature: [u8; 4], kind: u16, flag: u16, subtable: &[u8]) -> Vec<u8> {
    let mut lookup = Bytes::default();
    lookup.u16(kind);
    lookup.u16(flag);
    lookup.u16(1);
    let slot = lookup.offset();
    let lookup = assemble(lookup, &[slot], &[subtable.to_vec()]);
    table_from(script, &[(&feature, &[0])], None, vec![lookup])
}

/// A `GDEF` table stating the class of each glyph it names, as `(glyph, class)` in ascending glyph
/// order. The classes are the format's own: 1 base, 2 ligature, 3 mark, 4 component.
#[must_use]
pub fn gdef(classes: &[(u16, u16)]) -> Vec<u8> {
    gdef_full(classes, &[], &[])
}

/// A `GDEF` table that also states the attachment class of each mark and the mark glyph sets.
#[must_use]
pub fn gdef_full(classes: &[(u16, u16)], attachments: &[(u16, u16)], sets: &[&[u16]]) -> Vec<u8> {
    let mut header = Bytes::default();
    header.u16(1);
    header.u16(2);
    let class = header.offset();
    header.u16(0);
    header.u16(0);
    let attach = header.offset();
    let set = header.offset();
    let mut slots = vec![class];
    let mut children = vec![class_def(classes)];
    // An empty definition is not a table: the offset stays zero where the test states none.
    if !attachments.is_empty() {
        slots.push(attach);
        children.push(class_def(attachments));
    }
    if !sets.is_empty() {
        let table = {
            let mut table = Bytes::default();
            table.u16(1);
            table.u16(u16::try_from(sets.len()).unwrap_or(0));
            let mut offsets = Vec::new();
            for _ in sets {
                offsets.push(table.0.len());
                table.u32(0);
            }
            let mut at = table.len();
            for (offset, set) in offsets.iter().zip(sets) {
                let bytes = u32::try_from(at).unwrap_or(0).to_be_bytes();
                table.0[*offset..offset.saturating_add(4)].copy_from_slice(&bytes);
                at = at.saturating_add(coverage(set).len());
            }
            let mut bytes = table.0;
            for set in sets {
                bytes.extend_from_slice(&coverage(set));
            }
            bytes
        };
        slots.push(set);
        children.push(table);
    }
    assemble(header, &slots, &children)
}

// ── the table ──────────────────────────────────────────────────────────────────────────────────

/// The table of `substitution` or `positioning` kind that states `script`, `features` and `lookups`.
fn table(
    substitution: bool,
    script: [u8; 4],
    features: &[(&[u8; 4], &[usize])],
    required: Option<usize>,
    lookups: &[Lookup],
) -> Vec<u8> {
    let lookups: Vec<Vec<u8>> = lookups
        .iter()
        .map(|lookup| lookup_table(substitution, lookup))
        .collect();
    table_from(script, features, required, lookups)
}

/// The table whose lookups are already encoded.
fn table_from(
    script: [u8; 4],
    features: &[(&[u8; 4], &[usize])],
    required: Option<usize>,
    lookups: Vec<Vec<u8>>,
) -> Vec<u8> {
    let langsys = {
        let mut bytes = Bytes::default();
        bytes.u16(0);
        bytes.u16(required.map_or(0xFFFF, |index| u16::try_from(index).unwrap_or(0xFFFF)));
        bytes.u16(u16::try_from(features.len()).unwrap_or(0));
        for index in 0..features.len() {
            bytes.u16(u16::try_from(index).unwrap_or(0));
        }
        bytes.0
    };
    let script_table = {
        let mut bytes = Bytes::default();
        let slot = bytes.offset();
        bytes.u16(0);
        assemble(bytes, &[slot], &[langsys])
    };
    let script_list = {
        let mut bytes = Bytes::default();
        bytes.u16(1);
        bytes.tag(script);
        let slot = bytes.offset();
        assemble(bytes, &[slot], &[script_table])
    };
    let feature_list = {
        let stated: Vec<Vec<u8>> = features
            .iter()
            .map(|(_, indices)| {
                let mut bytes = Bytes::default();
                bytes.u16(0);
                bytes.u16(u16::try_from(indices.len()).unwrap_or(0));
                for index in *indices {
                    bytes.u16(u16::try_from(*index).unwrap_or(0));
                }
                bytes.0
            })
            .collect();
        let mut bytes = Bytes::default();
        bytes.u16(u16::try_from(features.len()).unwrap_or(0));
        let mut slots = Vec::new();
        for (tag, _) in features {
            bytes.tag(**tag);
            slots.push(bytes.offset());
        }
        assemble(bytes, &slots, &stated)
    };
    let lookup_list = {
        let stated = lookups;
        let mut bytes = Bytes::default();
        bytes.u16(u16::try_from(stated.len()).unwrap_or(0));
        let mut slots = Vec::new();
        for _ in &stated {
            slots.push(bytes.offset());
        }
        assemble(bytes, &slots, &stated)
    };
    let mut header = Bytes::default();
    header.u32(0x0001_0000);
    let scripts = header.offset();
    let stated = header.offset();
    let table = header.offset();
    assemble(
        header,
        &[scripts, stated, table],
        &[script_list, feature_list, lookup_list],
    )
}

/// One lookup: its type, its flag and its subtables.
fn lookup_table(substitution: bool, lookup: &Lookup) -> Vec<u8> {
    let stated: Vec<Vec<u8>> = lookup.subtables.iter().map(encode).collect();
    let kind = match (substitution, lookup.subtables.first()) {
        (_, Some(Subtable::Raw { kind, .. })) => *kind,
        (true, Some(Subtable::Multiple { .. })) => 2,
        (true, Some(Subtable::Ligature { .. })) => 4,
        (true, Some(Subtable::Chain { .. })) => 6,
        (false, Some(Subtable::Pair { .. })) => 2,
        (false, Some(Subtable::Cursive { .. })) => 3,
        (false, Some(Subtable::MarkBase { .. })) => 4,
        _ => 1,
    };
    let mut bytes = Bytes::default();
    bytes.u16(kind);
    bytes.u16(lookup.flag);
    bytes.u16(u16::try_from(stated.len()).unwrap_or(0));
    let mut slots = Vec::new();
    for _ in &stated {
        slots.push(bytes.offset());
    }
    assemble(bytes, &slots, &stated)
}

/// One subtable, encoded as its own type states it.
fn encode(subtable: &Subtable) -> Vec<u8> {
    match subtable {
        Subtable::Delta { glyphs, delta } => {
            let mut bytes = Bytes::default();
            bytes.u16(1);
            let slot = bytes.offset();
            bytes.i16(*delta);
            assemble(bytes, &[slot], &[coverage(glyphs)])
        }
        Subtable::Single {
            glyphs,
            substitutes,
        } => {
            let mut bytes = Bytes::default();
            bytes.u16(2);
            let slot = bytes.offset();
            bytes.u16(u16::try_from(substitutes.len()).unwrap_or(0));
            for substitute in substitutes {
                bytes.u16(*substitute);
            }
            assemble(bytes, &[slot], &[coverage(glyphs)])
        }
        Subtable::Multiple { glyphs, sequences } => {
            let stated: Vec<Vec<u8>> = sequences
                .iter()
                .map(|sequence| {
                    let mut bytes = Bytes::default();
                    bytes.u16(u16::try_from(sequence.len()).unwrap_or(0));
                    for glyph in sequence {
                        bytes.u16(*glyph);
                    }
                    bytes.0
                })
                .collect();
            let mut bytes = Bytes::default();
            bytes.u16(1);
            let slot = bytes.offset();
            bytes.u16(u16::try_from(stated.len()).unwrap_or(0));
            let mut slots = vec![slot];
            for _ in &stated {
                slots.push(bytes.offset());
            }
            let mut children = vec![coverage(glyphs)];
            children.extend(stated);
            assemble(bytes, &slots, &children)
        }
        Subtable::Ligature { glyphs, sets } => {
            let stated: Vec<Vec<u8>> = sets.iter().map(|set| ligature_set(set)).collect();
            let mut bytes = Bytes::default();
            bytes.u16(1);
            let slot = bytes.offset();
            bytes.u16(u16::try_from(stated.len()).unwrap_or(0));
            let mut slots = vec![slot];
            for _ in &stated {
                slots.push(bytes.offset());
            }
            let mut children = vec![coverage(glyphs)];
            children.extend(stated);
            assemble(bytes, &slots, &children)
        }
        Subtable::Chain {
            input,
            lookahead,
            records,
        } => {
            let mut bytes = Bytes::default();
            bytes.u16(3);
            let mut slots = Vec::new();
            bytes.u16(0);
            bytes.u16(u16::try_from(input.len()).unwrap_or(0));
            for _ in input {
                slots.push(bytes.offset());
            }
            bytes.u16(u16::try_from(lookahead.len()).unwrap_or(0));
            for _ in lookahead {
                slots.push(bytes.offset());
            }
            bytes.u16(u16::try_from(records.len()).unwrap_or(0));
            for (sequence, lookup) in records {
                bytes.u16(*sequence);
                bytes.u16(*lookup);
            }
            let mut children: Vec<Vec<u8>> = input.iter().map(|glyphs| coverage(glyphs)).collect();
            children.extend(lookahead.iter().map(|glyphs| coverage(glyphs)));
            assemble(bytes, &slots, &children)
        }
        Subtable::Raw { bytes, .. } => bytes.clone(),
        Subtable::Cursive { glyphs, anchors } => {
            let mut bytes = Bytes::default();
            bytes.u16(1);
            let cov = bytes.offset();
            bytes.u16(u16::try_from(anchors.len()).unwrap_or(0));
            let mut slots = Vec::new();
            let mut children = Vec::new();
            for (entry, exit) in anchors {
                for anchor in [entry, exit] {
                    match anchor {
                        Some((x, y)) => {
                            slots.push(bytes.offset());
                            children.push(anchor_bytes(*x, *y));
                        }
                        None => bytes.u16(0),
                    }
                }
            }
            let mut all = vec![cov];
            all.extend(slots);
            let mut all_children = vec![coverage(glyphs)];
            all_children.extend(children);
            assemble(bytes, &all, &all_children)
        }
        Subtable::Pair {
            glyphs,
            first,
            second,
            columns,
            advances,
        } => {
            let rows = first
                .iter()
                .map(|(_, class)| usize::from(*class))
                .max()
                .map_or(1, |class| class.saturating_add(1));
            let mut bytes = Bytes::default();
            bytes.u16(2);
            let cov = bytes.offset();
            bytes.u16(0x0004);
            bytes.u16(0);
            let one = bytes.offset();
            let two = bytes.offset();
            bytes.u16(u16::try_from(rows).unwrap_or(0));
            bytes.u16(u16::try_from(*columns).unwrap_or(0));
            for row in 0..rows {
                for column in 0..*columns {
                    bytes.i16(
                        advances
                            .get(row.saturating_mul(*columns).saturating_add(column))
                            .copied()
                            .unwrap_or(0),
                    );
                }
            }
            assemble(
                bytes,
                &[cov, one, two],
                &[coverage(glyphs), class_def(first), class_def(second)],
            )
        }
        Subtable::MarkBase {
            marks,
            bases,
            mark_anchors,
            base_anchors,
        } => {
            let classes = mark_anchors
                .iter()
                .map(|(class, _, _)| usize::from(*class))
                .max()
                .map_or(1, |class| class.saturating_add(1));
            let mark_array = {
                let anchors: Vec<Vec<u8>> = mark_anchors
                    .iter()
                    .map(|(_, x, y)| anchor_bytes(*x, *y))
                    .collect();
                let mut bytes = Bytes::default();
                bytes.u16(u16::try_from(mark_anchors.len()).unwrap_or(0));
                let mut slots = Vec::new();
                for (class, _, _) in mark_anchors {
                    bytes.u16(*class);
                    slots.push(bytes.offset());
                }
                assemble(bytes, &slots, &anchors)
            };
            let base_array = {
                let mut bytes = Bytes::default();
                bytes.u16(u16::try_from(base_anchors.len()).unwrap_or(0));
                let mut slots = Vec::new();
                let mut children = Vec::new();
                for base in base_anchors {
                    for _ in 0..classes {
                        match base {
                            Some((x, y)) => {
                                slots.push(bytes.offset());
                                children.push(anchor_bytes(*x, *y));
                            }
                            None => bytes.u16(0),
                        }
                    }
                }
                assemble(bytes, &slots, &children)
            };
            let mut bytes = Bytes::default();
            bytes.u16(1);
            let marks_at = bytes.offset();
            let bases_at = bytes.offset();
            bytes.u16(u16::try_from(classes).unwrap_or(0));
            let array = bytes.offset();
            let base = bytes.offset();
            assemble(
                bytes,
                &[marks_at, bases_at, array, base],
                &[coverage(marks), coverage(bases), mark_array, base_array],
            )
        }
    }
}

/// One ligature set: the ligatures one glyph begins.
fn ligature_set(set: &[(u16, Vec<u16>)]) -> Vec<u8> {
    let stated: Vec<Vec<u8>> = set
        .iter()
        .map(|(glyph, components)| {
            let mut bytes = Bytes::default();
            bytes.u16(*glyph);
            bytes.u16(
                u16::try_from(components.len())
                    .unwrap_or(0)
                    .saturating_add(1),
            );
            for component in components {
                bytes.u16(*component);
            }
            bytes.0
        })
        .collect();
    let mut bytes = Bytes::default();
    bytes.u16(u16::try_from(stated.len()).unwrap_or(0));
    let mut slots = Vec::new();
    for _ in &stated {
        slots.push(bytes.offset());
    }
    assemble(bytes, &slots, &stated)
}

/// A coverage table of format 1: the glyphs themselves, ascending.
fn coverage(glyphs: &[u16]) -> Vec<u8> {
    let mut bytes = Bytes::default();
    bytes.u16(1);
    bytes.u16(u16::try_from(glyphs.len()).unwrap_or(0));
    for glyph in glyphs {
        bytes.u16(*glyph);
    }
    bytes.0
}

/// A class definition of format 2: one range per glyph.
fn class_def(classes: &[(u16, u16)]) -> Vec<u8> {
    let mut bytes = Bytes::default();
    bytes.u16(2);
    bytes.u16(u16::try_from(classes.len()).unwrap_or(0));
    for (glyph, class) in classes {
        bytes.u16(*glyph);
        bytes.u16(*glyph);
        bytes.u16(*class);
    }
    bytes.0
}

/// An anchor of format 1: its coordinates and nothing else.
fn anchor_bytes(x: i16, y: i16) -> Vec<u8> {
    let mut bytes = Bytes::default();
    bytes.u16(1);
    bytes.i16(x);
    bytes.i16(y);
    bytes.0
}

// ── bytes ──────────────────────────────────────────────────────────────────────────────────────

/// A structure's bytes, with the offsets its children are patched into.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    /// A two-byte value.
    fn u16(&mut self, value: u16) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    /// A signed two-byte value.
    fn i16(&mut self, value: i16) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    /// A four-byte value.
    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    /// A four-letter tag.
    fn tag(&mut self, tag: [u8; 4]) {
        self.0.extend_from_slice(&tag);
    }

    /// State an offset, and answer where it was written so [`assemble`] can patch it.
    fn offset(&mut self) -> usize {
        let at = self.0.len();
        self.u16(0);
        at
    }

    /// The bytes written so far, which is where the first child starts.
    fn len(&self) -> usize {
        self.0.len()
    }

    /// Write `value` into the offset at `at`.
    fn patch(&mut self, at: usize, value: usize) {
        let bytes = u16::try_from(value).unwrap_or(0).to_be_bytes();
        if let Some(field) = self.0.get_mut(at..at.saturating_add(2)) {
            field.copy_from_slice(&bytes);
        }
    }
}

/// `header` with the offset at each of `slots` pointing at the matching child, the children
/// appended after it in order.
fn assemble(mut header: Bytes, slots: &[usize], children: &[Vec<u8>]) -> Vec<u8> {
    let mut at = header.len();
    let mut offsets = Vec::new();
    for child in children {
        offsets.push(at);
        at = at.saturating_add(child.len());
    }
    for (slot, offset) in slots.iter().zip(offsets) {
        header.patch(*slot, offset);
    }
    let mut out = header.0;
    for child in children {
        out.extend_from_slice(child);
    }
    out
}
