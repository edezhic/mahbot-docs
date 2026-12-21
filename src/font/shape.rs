//! The shaper: the glyphs a run of characters is drawn as, positioned as a page draws them.
//!
//! # What it answers
//!
//! [`units`] splits a run into the units a face is chosen for, [`shape`] turns one unit into glyphs
//! with their advances and offsets, and [`states_tags`] says whether a face states any layout for a
//! script at all.
//!
//! A stretch of one face may still hold two scripts — a Latin word inside a Han sentence — so
//! [`by_script`] splits it where the script changes and each piece is shaped by its own script's
//! features.
//!
//! A unit is what must be drawn by one face: a grapheme cluster, extended over a whole joining run
//! and over a whole Indic syllable. Splitting either across two faces breaks the script, because
//! both are shaped by lookups that reach across the characters of the unit — an Arabic letter's form
//! is decided by its neighbours, and an Indic syllable's consonants are joined into one glyph — so
//! the unit is the one place where per-character substitution does not hold. Everywhere else a
//! letter is drawn the same whatever stands beside it, and the face may change at any cluster
//! boundary.
//!
//! # What the document asks of
//!
//! [`Options`] is what the document states about the optional parts of a face's layout: its kerning
//! and its ligatures. The required parts always apply — the composition and decomposition of a
//! character, its language forms, the required ligatures, and the mark and cursive placement that
//! puts a mark where it belongs — because a page that drops those draws a mark in the wrong place
//! rather than a plainer page.
//!
//! # The limits this engine states plainly
//!
//! The reordering is the one the shapes a document most often holds need: a leading Ra and its
//! halant become a reph drawn after the syllable's base, and a pre-base vowel sign is drawn before
//! the consonant it follows in memory. A syllable whose face states a conjunct this engine cannot
//! form is drawn with the glyphs it has, in the order that reordering gives — nothing is dropped and
//! nothing is invented.
//!
//! An alternate substitution is not applied: choosing among a glyph's alternates needs a choice the
//! document does not state.
//!
//! A face's own tables are bounded in the work they may ask for. A context lookup names records, and
//! each record applies another lookup which may be a context lookup itself, so the depth bound alone
//! still lets a crafted table ask for millions of applications — a hang rather than a panic, which
//! the containment boundary cannot catch. Every application a record asks for is therefore charged
//! to a budget ([`vocabulary`]'s `shape_work_max`), and a run that passes it is shaped as far as the
//! budget reached: nothing is refused, and the answer says the shaping was cut short.
//!
//! A character a variation selector follows is drawn with the glyph the face's variation table states
//! for the pair; a selector the face does not state for its base leaves the base's own glyph.
//!
//! A face whose layout table cannot be read is shaped as a face with no layout: the glyphs the
//! character map states, in order, at the advances `hmtx` states. The refusal is
//! [`super::layout::Layout::parse`]'s, and a caller that wants to name the face unreadable asks it.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;

use super::Face;
use super::layout::{
    Chain, ChainRule, ClassDef, Context, Coverage, Gdef, GlyphClass, Layout, Lookup, LookupFlag,
    Record, Subtable, Table, Value, anchor_of,
};
use super::order::Direction;
use super::unicode::{self, Syllabic};
use crate::vocabulary::vocabulary;

// ── units ───────────────────────────────────────────────────────────────────────────────────────

/// One unit a face is chosen for: a run of characters that must be drawn by one face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    /// The characters of the unit, as a range of the slice they came from.
    pub range: Range<usize>,
    /// The script the unit is drawn in, by the name Unicode gives it.
    pub script: &'static str,
}

/// The units of one run's characters, in logical order.
///
/// A unit starts as a grapheme cluster and grows while the script says the next cluster cannot be
/// drawn by another face: through a joining run, where each letter's form is decided by the letter
/// beside it, and through a syllable, where a consonant and the sign that joins it to the next are
/// drawn as one shape.
///
/// A unit that states no script of its own — a bracket, a digit — is drawn in the script around it:
/// the last strong script before it in the run, or the run's first strong script, or Latin when the
/// run states none. The script is what the choice of a face is ranked for, so a `Common` unit left
/// as `Common` would be ranked for no script at all and the platform's hidden faces would take it.
#[must_use]
pub(crate) fn units(characters: &[char]) -> Vec<Unit> {
    let mut merged: Vec<Range<usize>> = Vec::new();
    for cluster in unicode::clusters(characters) {
        let joins = merged
            .last()
            .is_some_and(|last| continues(last, &cluster, characters));
        if joins {
            if let Some(last) = merged.last_mut() {
                last.end = cluster.end;
            }
        } else {
            merged.push(cluster);
        }
    }
    let first = merged
        .iter()
        .find_map(|range| stated(characters, range.clone()));
    let mut taken: Option<&'static str> = None;
    merged
        .into_iter()
        .map(|range| {
            let script = match stated(characters, range.clone()) {
                Some(script) => {
                    taken = Some(script);
                    script
                }
                None => taken.or(first).unwrap_or("Latin"),
            };
            Unit { range, script }
        })
        .collect()
}

/// The script the characters of `range` state themselves: the first one that is not `Common`,
/// `Inherited` or `Unknown`.
fn stated(characters: &[char], range: Range<usize>) -> Option<&'static str> {
    characters
        .get(range)?
        .iter()
        .map(|character| unicode::script(*character))
        .find(|script| !matches!(*script, "Common" | "Inherited" | "Unknown"))
}

/// Whether the cluster `right` continues the unit that ends with `left`.
fn continues(left: &Range<usize>, right: &Range<usize>, characters: &[char]) -> bool {
    let before = characters
        .get(left.clone())
        .unwrap_or_default()
        .iter()
        .rev()
        .find(|character| unicode::joining(**character) != unicode::Joining::Transparent);
    let after = characters
        .get(right.clone())
        .unwrap_or_default()
        .iter()
        .find(|character| unicode::joining(**character) != unicode::Joining::Transparent);
    // A joining run: both characters take a form, so the run is one unit.
    if let (Some(before), Some(after)) = (before, after)
        && joins(*before)
        && joins(*after)
    {
        return true;
    }
    // A syllable: the cluster before ends in the sign that kills its vowel, and this one starts
    // with the consonant it is joined to.
    let last = characters
        .get(left.clone())
        .and_then(<[char]>::last)
        .copied();
    let first = characters
        .get(right.clone())
        .and_then(<[char]>::first)
        .copied();
    matches!(last.map(unicode::syllabic), Some(Syllabic::Virama))
        && matches!(first.map(unicode::syllabic), Some(Syllabic::Consonant))
}

/// Whether `character` takes a form of its own when it joins its neighbours.
fn joins(character: char) -> bool {
    matches!(
        unicode::joining(character),
        unicode::Joining::Dual
            | unicode::Joining::Right
            | unicode::Joining::Left
            | unicode::Joining::JoinCausing
    )
}

/// The script the characters of `range` are drawn in: the first one that states a script of its own,
/// because a digit or a punctuation mark belongs to the script around it.
fn script_of(characters: &[char], range: Range<usize>) -> &'static str {
    let slice = characters.get(range).unwrap_or_default();
    slice
        .iter()
        .map(|character| unicode::script(*character))
        .find(|script| !matches!(*script, "Common" | "Inherited" | "Unknown"))
        .or_else(|| slice.first().map(|character| unicode::script(*character)))
        .unwrap_or("Unknown")
}

/// The pieces of `range` that are drawn in one script each, with the script of each, in order.
///
/// A stretch of one face may hold two scripts — a Latin word inside a Han sentence — and each is
/// drawn by its own script's features, so the stretch is split where the script changes and nowhere
/// else: a ligature or a syllable inside one script still spans the clusters of its own.
///
/// A character that states no script of its own — a space, a digit, a mark — belongs to the script
/// around it: the one before it, or, standing first, the first script the range states.
#[must_use]
pub(crate) fn by_script(
    characters: &[char],
    range: Range<usize>,
) -> Vec<(Range<usize>, &'static str)> {
    let slice = characters.get(range.clone()).unwrap_or_default();
    let fallback = script_of(characters, range.clone());
    let mut taken: Option<&'static str> = None;
    let mut pieces: Vec<(Range<usize>, &'static str)> = Vec::new();
    for (index, character) in slice.iter().enumerate() {
        let stated = unicode::script(*character);
        let script = if matches!(stated, "Common" | "Inherited" | "Unknown") {
            taken.unwrap_or(fallback)
        } else {
            taken = Some(stated);
            stated
        };
        let at = range.start.saturating_add(index);
        match pieces.last_mut() {
            Some((piece, run)) if *run == script => piece.end = at.saturating_add(1),
            _ => pieces.push((at..at.saturating_add(1), script)),
        }
    }
    pieces
}

// ── what the document asks of the layout ───────────────────────────────────────────────────────

/// What the document asks of the optional parts of the face's layout.
#[derive(Clone, Copy)]
pub(crate) struct Options {
    /// The document states its kerning on.
    pub kerning: bool,
    /// The document states its ligatures on.
    pub ligatures: bool,
    /// Every character is a placeholder box: draw the face's missing glyph whatever the map states.
    pub missing: bool,
    /// The direction the run is drawn in, which decides which glyph of a cursive pair carries the
    /// attachment.
    pub direction: Direction,
}

/// One shaped glyph.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    /// The glyph the face draws.
    pub id: u16,
    /// The index of the character this glyph stands for, in the run the caller shaped.
    pub cluster: usize,
    /// The first character of the unit this glyph draws, in the run the caller shaped: one grapheme
    /// cluster, one joining run or one Indic syllable — the characters a `/ToUnicode` map states for
    /// it.
    pub unit: usize,
    /// The advance, in points.
    pub advance: f64,
    /// The offset from the pen, in points.
    pub dx: f64,
    /// The offset from the pen, in points, positive upwards.
    pub dy: f64,
}

/// The glyphs one segment is drawn as, and whether the face's layout asked for more work than one
/// shaped run may ask for.
#[derive(Clone, Debug)]
pub(crate) struct Shaped {
    /// The glyphs, in logical order.
    pub glyphs: Vec<Glyph>,
    /// Whether the layout was cut short at the work bound, so the glyphs are the ones it had made.
    pub cut_short: bool,
}

/// The work one shaped run may ask of a face's layout: one unit per lookup a context record applies,
/// bounded by [`vocabulary`]'s `shape_work_max`, which the module doc states the reason for. A run
/// shares one budget across the scripts it holds, so a crafted table cannot multiply its cost by the
/// number of pieces the text happens to split into.
pub(crate) struct Work {
    /// How many lookup applications have been asked for.
    spent: Cell<usize>,
    /// Whether one was refused, which is what says the shaping was cut short.
    refused: Cell<bool>,
}

impl Work {
    /// A budget that has spent nothing.
    pub(crate) const fn new() -> Self {
        Self {
            spent: Cell::new(0),
            refused: Cell::new(false),
        }
    }

    /// Whether one more lookup may be applied, spending the unit it costs.
    fn spend(&self) -> bool {
        let bound = vocabulary().render.shape_work_max;
        let spent = self.spent.get();
        if spent >= bound {
            self.refused.set(true);
            return false;
        }
        self.spent.set(spent.saturating_add(1));
        true
    }

    /// Whether the budget ran out.
    fn cut_short(&self) -> bool {
        self.refused.get()
    }
}

/// Whether a face that states `tags` has a record for `script`: its own tag, or the `DFLT` record a
/// table states for a script it does not name.
///
/// This is the one statement of it: the head a set of faces is ranked by reads the script list of
/// both layout tables once and asks this, before the face itself is parsed.
#[must_use]
pub(crate) fn states_tags(tags: &BTreeSet<[u8; 4]>, script: &str) -> bool {
    script_tag(script).is_some_and(|tag| tags.contains(&tag) || tags.contains(b"DFLT"))
}

/// Whether drawing `script` well needs the face's layout tables: a joining script's letters take a
/// form of their own from the letters beside them, and an Indic syllable is reordered before it is
/// drawn. A face that states no layout for such a script draws it as the text stands.
#[must_use]
pub(crate) fn needs_layout(script: &str) -> bool {
    is_joining(script) || is_indic(script)
}

/// Shape one segment: the characters of `range`, all drawn by `face` in one script, at `size_pt`.
///
/// `script` is the script the characters of `range` are drawn in — [`by_script`] answers it for a
/// stretch of one face — and it is the caller's because a stretch may hold two scripts: a Latin word
/// inside a Han sentence takes the Latin features and the Han characters their own, and each piece
/// is shaped as the script it states rather than as the first one the stretch states.
///
/// A character a variation selector follows is drawn with the glyph the face states for the pair,
/// and the selector itself takes no glyph of its own: it stays in the base character's cluster, and
/// the glyph the segment answers still names the base character's index.
#[must_use]
pub(crate) fn shape(
    face: &Face,
    characters: &[char],
    range: Range<usize>,
    script: &'static str,
    size_pt: f64,
    options: Options,
    work: &Work,
) -> Shaped {
    let empty = Shaped {
        glyphs: Vec::new(),
        cut_short: false,
    };
    let Some(slice) = characters.get(range.clone()) else {
        return empty;
    };
    let mut slots: Vec<Slot> = slice
        .iter()
        .enumerate()
        .map(|(index, character)| Slot {
            id: glyph_of(face, slice, index, options.missing),
            cluster: range.start.saturating_add(index),
            unit: range.start.saturating_add(index),
            character: *character,
            form: Form::None,
            components: None,
            base_advance: 0,
            advance: 0,
            dx: 0,
            dy: 0,
        })
        .collect();
    let forms = if is_joining(script) {
        forms(slice)
    } else {
        vec![Form::None; slots.len()]
    };
    for (slot, form) in slots.iter_mut().zip(forms) {
        slot.form = form;
    }
    if is_indic(script) {
        // One syllable at a time: a piece may hold several, and a syllable's own reordering moves its
        // signs within itself — never to the front of the piece, which would draw the second
        // syllable's vowel sign before the first syllable's consonant.
        let mut taken: Vec<Option<Slot>> =
            std::mem::take(&mut slots).into_iter().map(Some).collect();
        let mut reordered = Vec::with_capacity(taken.len());
        for unit in units(slice) {
            let (start, end) = (unit.range.start, unit.range.end);
            let Some(claimed) = taken.get_mut(start..end) else {
                continue;
            };
            let mut syllable: Vec<Slot> = claimed.iter_mut().filter_map(Option::take).collect();
            for slot in &mut syllable {
                slot.unit = range.start.saturating_add(start);
            }
            reorder(&slice[start..end], &mut syllable);
            reordered.extend(syllable);
        }
        // A slot no unit claimed keeps its place after the units: every character of the slice is one
        // unit's, so this states nothing rather than losing a glyph.
        reordered.extend(taken.into_iter().flatten());
        slots = reordered;
    }
    let gdef = face.gdef().and_then(|bytes| Gdef::parse(bytes).ok());
    let features = features(script, &slots, options);
    let names: Vec<&[u8; 4]> = features.iter().collect();
    if let Some(layout) = layout(face, Table::Substitution, script) {
        let lookups = Lookups {
            named: layout.lookups(&names),
            layout: &layout,
            work,
        };
        apply_substitutions(&lookups, &mut slots, gdef.as_ref(), 0);
    }
    for slot in &mut slots {
        slot.base_advance = i32::from(face.advance(slot.id));
    }
    if let Some(layout) = layout(face, Table::Positioning, script) {
        let lookups = Lookups {
            named: layout.lookups(&names),
            layout: &layout,
            work,
        };
        apply_positioning(&lookups, &mut slots, gdef.as_ref(), options.direction, 0);
    }
    let scale = size_pt / f64::from(face.units_per_em());
    let glyphs = slots
        .iter()
        .filter(|slot| !unicode::is_variation_selector(slot.character))
        .map(|slot| {
            let advance = if advances_nothing(gdef.as_ref(), slot) {
                0
            } else {
                slot.base_advance.saturating_add(slot.advance)
            };
            Glyph {
                id: slot.id,
                cluster: slot.cluster,
                unit: slot.unit,
                advance: f64::from(advance) * scale,
                dx: f64::from(slot.dx) * scale,
                dy: f64::from(slot.dy) * scale,
            }
        })
        .collect();
    Shaped {
        glyphs,
        cut_short: work.cut_short(),
    }
}

/// The glyph the character at `index` of `slice` is drawn with: the variant a variation selector
/// after it states, or the glyph the character map gives the character — and the missing glyph,
/// zero, for a character the face cannot draw. A character the face cannot draw is drawn as its
/// missing glyph, at that glyph's advance: the box an editor shows, with the text after it where
/// the editor puts it.
fn glyph_of(face: &Face, slice: &[char], index: usize, missing: bool) -> u16 {
    let character = slice[index];
    if missing || unicode::is_variation_selector(character) || face.is_placeholder() {
        return 0;
    }
    let variant = slice
        .get(index.saturating_add(1))
        .filter(|selector| unicode::is_variation_selector(**selector))
        .and_then(|selector| face.variant(character, *selector))
        .filter(|glyph| face.has_outline(*glyph));
    if let Some(glyph) = variant.or_else(|| face.glyph(character)) {
        return glyph;
    }
    // A blank the face maps is a character with an advance and no outline: it is drawn as the glyph
    // the map states.
    if character.is_whitespace() {
        face.mapped(character)
    } else {
        0
    }
}

/// The table `face` states for `script`, parsed, or `None` when it states none or it cannot be read.
fn layout(face: &Face, table: Table, script: &str) -> Option<Layout> {
    let tag = script_tag(script)?;
    face.layout(table)?.script(tag, None)
}

// ── the scripts a face's layout is asked for ───────────────────────────────────────────────────

/// The features a face's layout is asked for, for `script` and the forms the segment is drawn in.
///
/// The required features apply to every script: `ccmp` composes and decomposes a character, `locl`
/// draws its language form, `rlig` and `rvrn` draw the ligature and the variation the face requires,
/// `mark` and `mkmk` put a mark on what it belongs to, and `curs` joins a cursive baseline. They are
/// not a typographic choice: a page that drops `mark` draws every accent at the pen rather than on
/// its letter.
///
/// The rest is the document's: `liga`, `clig` and `calt` follow its ligature setting, `kern` its
/// kerning setting, and a joining or Indic script's forms and conjuncts are the features its
/// letters are drawn by.
fn features(script: &str, slots: &[Slot], options: Options) -> Vec<[u8; 4]> {
    let mut features = vec![
        *b"ccmp", *b"locl", *b"rlig", *b"rvrn", *b"mark", *b"mkmk", *b"curs",
    ];
    if options.ligatures {
        features.extend([*b"liga", *b"clig", *b"calt"]);
    }
    if options.kerning {
        features.push(*b"kern");
    }
    if is_joining(script) {
        for form in slots.iter().map(|slot| slot.form) {
            features.extend_from_slice(form_features(form));
        }
    }
    if is_indic(script) {
        features.extend([
            *b"rphf", *b"blwf", *b"pstf", *b"half", *b"cjct", *b"vatu", *b"nukt", *b"akhn",
            *b"pres", *b"abvs", *b"blws", *b"psts", *b"haln",
        ]);
    }
    features.sort_unstable();
    features.dedup();
    features
}

/// The form a joining script draws a letter in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// The character does not join, or the script is not one that joins.
    None,
    /// Standing alone.
    Isolated,
    /// Joined to the letter after it only.
    Initial,
    /// Joined to the letters on both sides.
    Medial,
    /// Joined to the letter before it only.
    Final,
}

/// The features that draw a letter standing alone.
const ISOLATED: [[u8; 4]; 1] = [*b"isol"];
/// The feature that draws a letter joined to the one after it.
const INITIAL: [[u8; 4]; 1] = [*b"init"];
/// The features that draw a letter joined on both sides: `med2` is the second medial form a face may
/// state, and which letters take it is the face's own coverage.
const MEDIAL: [[u8; 4]; 2] = [*b"medi", *b"med2"];
/// The features that draw a letter joined to the one before it: `fin2` and `fin3` are the further
/// final forms a face may state.
const FINAL: [[u8; 4]; 3] = [*b"fina", *b"fin2", *b"fin3"];

/// The features that draw a letter in `form`.
fn form_features(form: Form) -> &'static [[u8; 4]] {
    match form {
        Form::None => &[],
        Form::Isolated => &ISOLATED,
        Form::Initial => &INITIAL,
        Form::Medial => &MEDIAL,
        Form::Final => &FINAL,
    }
}

/// The form `feature` draws, or `None` when it is not a joining form's feature.
fn form_of(feature: [u8; 4]) -> Option<Form> {
    match &feature {
        b"isol" => Some(Form::Isolated),
        b"init" => Some(Form::Initial),
        b"medi" | b"med2" => Some(Form::Medial),
        b"fina" | b"fin2" | b"fin3" => Some(Form::Final),
        _ => None,
    }
}

/// The form each character of `characters` is drawn in.
///
/// A letter joins the character before it when both state a join towards each other, and the one
/// after it the same way, so a letter joined on both sides is medial, joined to the next only is
/// initial, joined to the previous only is final, and joined to neither stands alone. A transparent
/// character — a mark — takes the form of the letter it stands on.
fn forms(characters: &[char]) -> Vec<Form> {
    let mut forms: Vec<Form> = characters
        .iter()
        .map(|character| match unicode::joining(*character) {
            unicode::Joining::Dual | unicode::Joining::JoinCausing => Form::Isolated,
            _ => Form::None,
        })
        .collect();
    for (index, character) in characters.iter().enumerate() {
        if unicode::joining(*character) == unicode::Joining::Transparent {
            continue;
        }
        let previous = characters
            .get(..index)
            .unwrap_or_default()
            .iter()
            .rev()
            .find(|other| unicode::joining(**other) != unicode::Joining::Transparent);
        let next = characters
            .get(index.saturating_add(1)..)
            .unwrap_or_default()
            .iter()
            .find(|other| unicode::joining(**other) != unicode::Joining::Transparent);
        let before = joins_forward(previous.copied());
        let after = joins_backward(next.copied());
        let mine = unicode::joining(*character);
        let joins_before = before
            && matches!(
                mine,
                unicode::Joining::Right | unicode::Joining::Dual | unicode::Joining::JoinCausing
            );
        let joins_after = after
            && matches!(
                mine,
                unicode::Joining::Left | unicode::Joining::Dual | unicode::Joining::JoinCausing
            );
        forms[index] = match (joins_before, joins_after) {
            (true, true) => Form::Medial,
            (true, false) => Form::Final,
            (false, true) => Form::Initial,
            (false, false) => Form::Isolated,
        };
    }
    // A transparent character takes the form of the letter it stands on.
    let mut taken = Form::None;
    for form in &mut forms {
        if *form == Form::None {
            *form = taken;
        } else {
            taken = *form;
        }
    }
    let mut taken = Form::None;
    for form in forms.iter_mut().rev() {
        if *form == Form::None {
            *form = taken;
        } else {
            taken = *form;
        }
    }
    forms
}

/// Whether `character` joins the character after it.
fn joins_forward(character: Option<char>) -> bool {
    character.is_some_and(|character| {
        matches!(
            unicode::joining(character),
            unicode::Joining::Left | unicode::Joining::Dual | unicode::Joining::JoinCausing
        )
    })
}

/// Whether `character` joins the character before it.
fn joins_backward(character: Option<char>) -> bool {
    character.is_some_and(|character| {
        matches!(
            unicode::joining(character),
            unicode::Joining::Right | unicode::Joining::Dual | unicode::Joining::JoinCausing
        )
    })
}

// ── the scripts ────────────────────────────────────────────────────────────────────────────────

/// Whether a script joins its letters, so that each one is drawn in a form of its own.
fn is_joining(script: &str) -> bool {
    matches!(
        script,
        "Arabic" | "Syriac" | "Mongolian" | "Nko" | "Mandaic" | "Adlam"
    )
}

/// Whether a script writes its syllables as a consonant with the signs that join and colour it.
fn is_indic(script: &str) -> bool {
    matches!(
        script,
        "Devanagari"
            | "Bengali"
            | "Gurmukhi"
            | "Gujarati"
            | "Oriya"
            | "Tamil"
            | "Telugu"
            | "Kannada"
            | "Malayalam"
            | "Sinhala"
    )
}

/// The tag a face states its layout for `script` under.
///
/// The names are Unicode's, which is what [`unicode::script`] answers, and the tags are OpenType's
/// own four letters for the same script. A script outside this list states no layout this engine
/// reads, and a face with no record for the tag is asked for `DFLT` instead.
fn script_tag(script: &str) -> Option<[u8; 4]> {
    Some(match script {
        "Latin" => *b"latn",
        "Greek" => *b"grek",
        "Cyrillic" => *b"cyrl",
        "Armenian" => *b"armn",
        "Georgian" => *b"geor",
        "Hebrew" => *b"hebr",
        "Arabic" => *b"arab",
        "Syriac" => *b"syrc",
        "Thaana" => *b"thaa",
        "Nko" => *b"nko ",
        "Mandaic" => *b"mand",
        "Adlam" => *b"adlm",
        "Mongolian" => *b"mong",
        "Devanagari" => *b"deva",
        "Bengali" => *b"beng",
        "Gurmukhi" => *b"guru",
        "Gujarati" => *b"gujr",
        "Oriya" => *b"orya",
        "Tamil" => *b"taml",
        "Telugu" => *b"telu",
        "Kannada" => *b"knda",
        "Malayalam" => *b"mlym",
        "Sinhala" => *b"sinh",
        "Thai" => *b"thai",
        "Lao" => *b"lao ",
        "Tibetan" => *b"tibt",
        "Myanmar" => *b"mymr",
        "Khmer" => *b"khmr",
        "Ethiopic" => *b"ethi",
        "Han" => *b"hani",
        "Hiragana" | "Katakana" => *b"kana",
        "Hangul" => *b"hang",
        _ => return None,
    })
}

// ── the Indic reordering ───────────────────────────────────────────────────────────────────────

/// Reorder one syllable the way the script states, before any lookup runs.
///
/// A leading Ra and its halant become a reph, which is drawn after the syllable's base consonant; a
/// pre-base vowel sign is drawn before the consonant it follows in memory. This is the reordering
/// the shapes a document most often holds need: the scripts' other reorderings — a stem the face
/// draws below its consonant, a syllable with two consonants before its base — are drawn in the
/// order the text states them, which is what a face whose lookups state no such form expects.
fn reorder(characters: &[char], slots: &mut Vec<Slot>) {
    let Some(base) = base_index(characters) else {
        return;
    };
    let reph = reph_range(characters);
    let matra = characters
        .iter()
        .position(|character| is_pre_base_matra(*character));
    if reph.is_none() && matra.is_none() {
        return;
    }
    let mut order: Vec<usize> = (0..slots.len()).collect();
    if let Some(reph) = reph {
        let moved: Vec<usize> = order.drain(reph).collect();
        let after = order
            .iter()
            .position(|index| *index == base)
            .map_or(order.len(), |position| position.saturating_add(1));
        for (offset, index) in moved.into_iter().enumerate() {
            order.insert(after.saturating_add(offset), index);
        }
    }
    if let Some(matra) = matra
        && let Some(position) = order.iter().position(|index| *index == matra)
    {
        let moved = order.remove(position);
        order.insert(0, moved);
    }
    let mut taken: Vec<Option<Slot>> = slots.drain(..).map(Some).collect();
    let mut reordered = Vec::with_capacity(order.len());
    for index in order {
        if let Some(slot) = taken.get_mut(index).and_then(Option::take) {
            reordered.push(slot);
        }
    }
    *slots = reordered;
}

/// The index of the syllable's base consonant: the first consonant after a leading reph.
fn base_index(characters: &[char]) -> Option<usize> {
    let reph = reph_range(characters);
    let start = reph.map_or(0, |reph| reph.end);
    (start..characters.len()).find(|index| {
        characters.get(*index).map(|c| unicode::syllabic(*c)) == Some(Syllabic::Consonant)
    })
}

/// The range a leading Ra and its halant take, when the syllable starts with one.
fn reph_range(characters: &[char]) -> Option<Range<usize>> {
    let ra = characters.first().copied()?;
    let halant = characters.get(1).copied()?;
    (is_ra(ra) && unicode::syllabic(halant) == Syllabic::Virama).then_some(0..2)
}

/// Whether `character` is the Ra of the script it belongs to, which is the letter a reph is made
/// from.
///
/// The syllabic category states that a character is a consonant, not which one; the scripts' Ra is
/// named here, one per script, because a leading Ra and its halant is the only pair the reph is
/// formed from and mistaking another consonant for it would move a conjunct that must stay.
fn is_ra(character: char) -> bool {
    matches!(
        character,
        '\u{0930}' // Devanagari
            | '\u{09B0}' | '\u{09F0}' // Bengali
            | '\u{0A30}' // Gurmukhi
            | '\u{0AB0}' // Gujarati
            | '\u{0B30}' // Oriya
            | '\u{0BB0}' // Tamil
            | '\u{0C30}' // Telugu
            | '\u{0CB0}' // Kannada
            | '\u{0D30}' // Malayalam
            | '\u{0DBB}' // Sinhala
    )
}

/// Whether `character` is a vowel sign the script draws before the consonant it follows in memory.
///
/// These are Unicode's `Indic_Positional_Category` `Left` signs for the scripts whose syllables this
/// engine reorders. ICU's compiled data carries the syllabic category but not the positional one, so
/// the signs are named here rather than read.
fn is_pre_base_matra(character: char) -> bool {
    matches!(
        character,
        '\u{093F}' | '\u{094E}' // Devanagari i, prishthamatra e
            | '\u{09BF}' | '\u{09C7}' | '\u{09C8}' // Bengali i, e, ai
            | '\u{0A3F}' // Gurmukhi i
            | '\u{0ABF}' // Gujarati i
            | '\u{0B3F}' | '\u{0B47}' | '\u{0B48}' // Oriya i, e, ai
            | '\u{0BC6}'..='\u{0BC8}' // Tamil e, ee, ai
            | '\u{0CBF}' | '\u{0CC6}'..='\u{0CC8}' // Kannada i, e, ee, ai
            | '\u{0D46}'..='\u{0D48}' // Malayalam e, ee, ai
            | '\u{0DD9}'..='\u{0DDD}' // Sinhala e, ee, ai, o, oo
    )
}

// ── the glyphs as the shaper works on them ────────────────────────────────────────────────────

/// One glyph as the shaper works on it: what it is, where it came from, and what the positioning
/// lookups have added to it.
struct Slot {
    /// The glyph the face draws.
    id: u16,
    /// The index of the first character the glyph stands for.
    cluster: usize,
    /// The first character of the unit this slot draws.
    unit: usize,
    /// The first character the glyph stands for, which is what tells a mark from a base when the
    /// face states no glyph classes.
    character: char,
    /// The joining form the character is drawn in.
    form: Form,
    /// The characters a ligature was formed from, when one was: one entry per component.
    components: Option<Vec<usize>>,
    /// The advance `hmtx` states, in font units, which the positioning lookups adjust.
    base_advance: i32,
    /// What the positioning lookups added to the advance, in font units.
    advance: i32,
    /// What the positioning lookups added across, in font units.
    dx: i32,
    /// What the positioning lookups added up, in font units.
    dy: i32,
}

/// Whether `slot` is a mark: a glyph the face's glyph definition table states is one, or, when the
/// face states no class for it, a character Unicode states is a mark.
fn is_mark(gdef: Option<&Gdef>, slot: &Slot) -> bool {
    match gdef.map(|gdef| gdef.class(slot.id)) {
        Some(GlyphClass::Mark) => true,
        Some(GlyphClass::None) | None => unicode::is_mark(slot.character),
        _ => false,
    }
}

/// Whether `slot` takes no advance of its own: a glyph the face's glyph definition table states is a
/// mark, or, where the face states no class for it, a mark Unicode states is drawn over the character
/// before it.
///
/// `Mn` and `Me` are the fallback and not every mark: a spacing mark — a Devanagari matra — is a mark
/// a script draws beside its base, and it advances like the base does. A face that states the glyph's
/// class itself is believed either way.
fn advances_nothing(gdef: Option<&Gdef>, slot: &Slot) -> bool {
    match gdef.map(|gdef| gdef.class(slot.id)) {
        Some(GlyphClass::Mark) => true,
        Some(GlyphClass::None) | None => unicode::is_nonspacing_mark(slot.character),
        _ => false,
    }
}

/// Whether a lookup's flag skips `slot` when it matches.
fn skipped(flag: &LookupFlag, gdef: Option<&Gdef>, slot: &Slot) -> bool {
    if is_mark(gdef, slot) {
        // A mark glyph set overrides the flag's own mark rules, which is what the format states.
        if let Some(set) = flag.mark_filtering_set {
            return !gdef.is_some_and(|gdef| gdef.in_set(slot.id, set));
        }
        if flag.ignore_marks {
            return true;
        }
        if flag.mark_attachment_type != 0 {
            return gdef.is_none_or(|gdef| gdef.attachment(slot.id) != flag.mark_attachment_type);
        }
        return false;
    }
    match gdef.map(|gdef| gdef.class(slot.id)) {
        Some(GlyphClass::Base) => flag.ignore_base,
        Some(GlyphClass::Ligature) => flag.ignore_ligatures,
        _ => false,
    }
}

/// The first position at or after `from` that the flag does not skip.
fn next_unskipped(
    slots: &[Slot],
    from: usize,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<usize> {
    (from..slots.len()).find(|index| !skipped(flag, gdef, &slots[*index]))
}

/// The last position before `from` that the flag does not skip.
fn previous_unskipped(
    slots: &[Slot],
    from: usize,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<usize> {
    (0..from)
        .rev()
        .find(|index| !skipped(flag, gdef, &slots[*index]))
}

/// The pen position of every slot, in font units, before the positioning lookups run.
fn pens(slots: &[Slot]) -> Vec<i64> {
    let mut pen = 0_i64;
    slots
        .iter()
        .map(|slot| {
            let at = pen;
            pen += i64::from(slot.base_advance.saturating_add(slot.advance));
            at
        })
        .collect()
}

// ── the lookups a table states ────────────────────────────────────────────────────────────────

/// One layout table's lookups: the ones its features named, and the whole list they are drawn from.
///
/// A context lookup names the lookups it applies by their index in the table's lookup list, which is
/// not the same list as the lookups its features named: a nested lookup may be named by no feature
/// at all, and it is still the one the record means.
struct Lookups<'a> {
    /// The lookups the features named, in the order the font states them.
    named: Vec<Lookup>,
    /// The table they came from, which a record's index is resolved against.
    layout: &'a Layout,
    /// What the unit has spent of the work it may ask for, which every lookup a record applies is
    /// charged to.
    work: &'a Work,
}

impl Lookups<'_> {
    /// The lookup a context record names.
    fn get(&self, index: u16) -> Option<Lookup> {
        self.layout.lookup(index)
    }
}

// ── GSUB ───────────────────────────────────────────────────────────────────────────────────────

/// Apply every substitution lookup, in order, over the whole segment.
fn apply_substitutions(
    lookups: &Lookups<'_>,
    slots: &mut Vec<Slot>,
    gdef: Option<&Gdef>,
    depth: usize,
) {
    for lookup in &lookups.named {
        if lookup.kind == 8 {
            // A reverse chaining lookup runs from the end of the segment to its start, so that a
            // substitution it makes is not seen by the position before it.
            let mut at = slots.len();
            while at > 0 {
                at -= 1;
                substitutions_at(lookups, lookup, slots, at, gdef, depth);
            }
            continue;
        }
        let mut at = 0;
        while at < slots.len() {
            let next = substitutions_at(lookups, lookup, slots, at, gdef, depth);
            at = next.max(at.saturating_add(1));
        }
    }
}

/// Apply one lookup's subtables at `at`, answering the position after what it produced.
fn substitutions_at(
    lookups: &Lookups<'_>,
    lookup: &Lookup,
    slots: &mut Vec<Slot>,
    at: usize,
    gdef: Option<&Gdef>,
    depth: usize,
) -> usize {
    // The unit's work is spent: the text is drawn with the glyphs it has rather than shaped on.
    if lookups.work.cut_short() {
        return at.saturating_add(1);
    }
    let Some(slot) = slots.get(at) else {
        return at.saturating_add(1);
    };
    if skipped(&lookup.flag, gdef, slot) {
        return at.saturating_add(1);
    }
    if let Some(form) = form_of(lookup.feature)
        && slot.form != form
    {
        return at.saturating_add(1);
    }
    for subtable in lookup.subtables.iter() {
        let next = match subtable {
            Subtable::Single(single) => single.substitute(slots[at].id).map(|glyph| {
                slots[at].id = glyph;
                at.saturating_add(1)
            }),
            Subtable::Multiple(multiple) => multiple.sequence(slots[at].id).map(|sequence| {
                expand(slots, at, sequence).unwrap_or_else(|| at.saturating_add(1))
            }),
            // An alternate needs a choice the document does not state, and the positioning
            // subtables are not a substitution at all.
            Subtable::Alternate
            | Subtable::SingleAdjust(_)
            | Subtable::Pair(_)
            | Subtable::Cursive(_)
            | Subtable::MarkBase(_)
            | Subtable::MarkLigature(_)
            | Subtable::MarkMark(_) => None,
            Subtable::Ligature(ligatures) => {
                ligatures.ligatures(slots[at].id).and_then(|rules| {
                    let matched = rules.iter().find_map(|rule| {
                        let positions =
                            match_glyphs(slots, at, &rule.components, &lookup.flag, gdef)?;
                        Some((rule, positions))
                    })?;
                    let (rule, positions) = matched;
                    // The first matched position is the glyph the coverage table named, which is
                    // the one the ligature replaces; the rest are the components it takes in.
                    let following = positions.get(1..).unwrap_or_default();
                    let mut clusters = vec![slots[at].cluster];
                    clusters.extend(following.iter().map(|position| slots[*position].cluster));
                    slots[at].id = rule.glyph;
                    slots[at].components = Some(clusters);
                    for position in following.iter().rev() {
                        slots.remove(*position);
                    }
                    Some(at.saturating_add(1))
                })
            }
            // A context and a chaining context are applied once at the position they match, and the
            // cursor moves past the whole input they matched rather than one glyph on: every glyph
            // that took part in the match has had its lookups applied.
            Subtable::Context(context) => context_match(context, slots, at, &lookup.flag, gdef)
                .map(|(positions, records)| {
                    apply_substitution_records(lookups, records, slots, &positions, gdef, depth);
                    after(&positions, at)
                }),
            Subtable::Chain(chain) => {
                chain_match(chain, slots, at, &lookup.flag, gdef).map(|(positions, records)| {
                    apply_substitution_records(lookups, records, slots, &positions, gdef, depth);
                    after(&positions, at)
                })
            }
            // A reverse chaining substitution applies only where the glyphs before and after it are
            // the ones the type's own coverages state, the backtrack read from the nearest glyph
            // outwards and the lookahead from the next one in.
            Subtable::Reverse(reverse) => reverse
                .substitute(slots[at].id)
                .filter(|_| reverse_matches(reverse, slots, at, &lookup.flag, gdef))
                .map(|glyph| {
                    slots[at].id = glyph;
                    at.saturating_add(1)
                }),
        };
        if let Some(next) = next {
            return next;
        }
    }
    at.saturating_add(1)
}

/// The position after the input a context matched, which is where the next match may begin.
///
/// The spec skips every glyph that took part in a match — and so does a reader that applies the same
/// table: a glyph whose lookups have been applied is not matched again by the lookup that applied
/// them. The answer is never behind `at`, so a match that consumed nothing still moves on.
fn after(positions: &[usize], at: usize) -> usize {
    positions
        .last()
        .map_or(at, |last| last.saturating_add(1))
        .max(at.saturating_add(1))
}

/// Whether a reverse chaining substitution's context matches at `at`: the glyphs after it against the
/// lookahead's coverages, and the glyphs before it against the backtrack's, which the type states
/// nearest first.
fn reverse_matches(
    reverse: &super::layout::Reverse,
    slots: &[Slot],
    at: usize,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> bool {
    let mut cursor = at;
    for coverage in &reverse.lookahead {
        let Some(position) = next_unskipped(slots, cursor.saturating_add(1), flag, gdef) else {
            return false;
        };
        if !coverage.covers(slots[position].id) {
            return false;
        }
        cursor = position;
    }
    let mut cursor = at;
    for coverage in &reverse.backtrack {
        let Some(position) = previous_unskipped(slots, cursor, flag, gdef) else {
            return false;
        };
        if !coverage.covers(slots[position].id) {
            return false;
        }
        cursor = position;
    }
    true
}

/// Replace the glyph at `at` with `sequence`, answering the position after it, or `None` when the
/// segment would grow past the bound the vocabulary states for one unit.
fn expand(slots: &mut Vec<Slot>, at: usize, sequence: &[u16]) -> Option<usize> {
    let bound = vocabulary().render.shape_glyphs_max;
    let after = slots.len().saturating_sub(1).saturating_add(sequence.len());
    if after > bound {
        return None;
    }
    let source = slots.get(at)?;
    let cluster = source.cluster;
    let unit = source.unit;
    let character = source.character;
    let form = source.form;
    let glyphs: Vec<Slot> = sequence
        .iter()
        .map(|id| Slot {
            id: *id,
            cluster,
            unit,
            character,
            form,
            components: None,
            base_advance: 0,
            advance: 0,
            dx: 0,
            dy: 0,
        })
        .collect();
    let count = glyphs.len();
    slots.splice(at..at.saturating_add(1), glyphs);
    Some(at.saturating_add(count))
}

/// Apply the lookups a context names, at the positions it matched.
fn apply_substitution_records(
    lookups: &Lookups<'_>,
    records: &[Record],
    slots: &mut Vec<Slot>,
    positions: &[usize],
    gdef: Option<&Gdef>,
    depth: usize,
) {
    if depth >= vocabulary().render.shape_context_depth_max {
        return;
    }
    let mut shift = 0_i64;
    for record in records {
        // One lookup application, charged before it is made: a table that names its own lookup at
        // every record stops here rather than asking for its records to the depth's power.
        if !lookups.work.spend() {
            return;
        }
        let Some(position) = positions.get(usize::from(record.sequence)) else {
            continue;
        };
        let at = position.saturating_add_signed(isize::try_from(shift).unwrap_or(0));
        let Some(lookup) = lookups.get(record.lookup) else {
            continue;
        };
        if at >= slots.len() {
            continue;
        }
        let before = slots.len();
        substitutions_at(lookups, &lookup, slots, at, gdef, depth.saturating_add(1));
        shift = shift.saturating_add(
            i64::try_from(slots.len()).unwrap_or(0) - i64::try_from(before).unwrap_or(0),
        );
    }
}

// ── matching ──────────────────────────────────────────────────────────────────────────────────

/// The positions the input `input` matches at, starting at `at`, or `None` when it does not.
fn match_glyphs(
    slots: &[Slot],
    at: usize,
    input: &[u16],
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<Vec<usize>> {
    match_values(slots, at, input, flag, gdef, |slot, value| slot.id == value)
}

/// The positions the classes `input` matches at, starting at `at`, or `None` when they do not.
fn match_classes(
    slots: &[Slot],
    at: usize,
    input: &[u16],
    classes: &super::layout::ClassDef,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<Vec<usize>> {
    match_values(slots, at, input, flag, gdef, |slot, value| {
        classes.class(slot.id) == value
    })
}

/// The positions `input` matches at, starting at `at`, by whatever `compare` says of a glyph and a
/// value.
fn match_values(
    slots: &[Slot],
    at: usize,
    input: &[u16],
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
    compare: impl Fn(&Slot, u16) -> bool,
) -> Option<Vec<usize>> {
    let mut positions = vec![at];
    let mut cursor = at;
    for value in input {
        let position = next_unskipped(slots, cursor.saturating_add(1), flag, gdef)?;
        if !compare(&slots[position], *value) {
            return None;
        }
        positions.push(position);
        cursor = position;
    }
    Some(positions)
}

/// The positions a context subtable matches at `at`, and the lookups it applies.
fn context_match<'a>(
    context: &'a Context,
    slots: &[Slot],
    at: usize,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<(Vec<usize>, &'a [Record])> {
    match context {
        Context::Glyphs { coverage, sets } => {
            let index = coverage.index(slots[at].id)?;
            sets.get(index)?.iter().find_map(|rule| {
                let positions = match_glyphs(slots, at, &rule.input, flag, gdef)?;
                Some((positions, rule.records.as_slice()))
            })
        }
        Context::Classes {
            coverage,
            classes,
            sets,
        } => {
            coverage.index(slots[at].id)?;
            let class = classes.class(slots[at].id);
            sets.get(usize::from(class))?.iter().find_map(|rule| {
                let positions = match_classes(slots, at, &rule.input, classes, flag, gdef)?;
                Some((positions, rule.records.as_slice()))
            })
        }
        Context::Coverages { coverages, records } => {
            let positions = match_coverages(slots, at, coverages, flag, gdef)?;
            Some((positions, records.as_slice()))
        }
    }
}

/// The positions `coverages` match at, one coverage per position, starting at `at`.
fn match_coverages(
    slots: &[Slot],
    at: usize,
    coverages: &[Coverage],
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<Vec<usize>> {
    let mut positions = Vec::new();
    let mut cursor = Some(at);
    for coverage in coverages {
        let position = cursor?;
        if !coverage.covers(slots[position].id) {
            return None;
        }
        positions.push(position);
        cursor = next_unskipped(slots, position.saturating_add(1), flag, gdef);
    }
    Some(positions)
}

/// The positions a chaining context subtable matches at `at`, and the lookups it applies.
fn chain_match<'a>(
    chain: &'a Chain,
    slots: &[Slot],
    at: usize,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
) -> Option<(Vec<usize>, &'a [Record])> {
    match chain {
        Chain::Glyphs { coverage, sets } => {
            let index = coverage.index(slots[at].id)?;
            sets.get(index)?.iter().find_map(|rule| {
                let positions = match_chain(slots, at, rule, flag, gdef, &Compare::Glyphs)?;
                Some((positions, rule.records.as_slice()))
            })
        }
        Chain::Classes {
            coverage,
            backtrack,
            input,
            lookahead,
            sets,
        } => {
            coverage.index(slots[at].id)?;
            let class = input.class(slots[at].id);
            let compare = Compare::Classes {
                backtrack,
                input,
                lookahead,
            };
            sets.get(usize::from(class))?.iter().find_map(|rule| {
                let positions = match_chain(slots, at, rule, flag, gdef, &compare)?;
                Some((positions, rule.records.as_slice()))
            })
        }
        Chain::Coverages {
            backtrack,
            input,
            lookahead,
            records,
        } => {
            let positions = match_coverages(slots, at, input, flag, gdef)?;
            let mut cursor = at;
            for coverage in backtrack {
                let position = previous_unskipped(slots, cursor, flag, gdef)?;
                if !coverage.covers(slots[position].id) {
                    return None;
                }
                cursor = position;
            }
            let mut cursor = *positions.last()?;
            for coverage in lookahead {
                let position = next_unskipped(slots, cursor.saturating_add(1), flag, gdef)?;
                if !coverage.covers(slots[position].id) {
                    return None;
                }
                cursor = position;
            }
            Some((positions, records.as_slice()))
        }
    }
}

/// One sequence of a chaining rule: the glyphs before the input, the input, and the glyphs after it.
#[derive(Clone, Copy)]
enum Sequence {
    Backtrack,
    Input,
    Lookahead,
}

/// How a chaining rule's three sequences are compared with the slots they are matched against.
///
/// The format's class form states a class definition per sequence, and each is the one its own
/// sequence is read by: the glyph before the input is matched against the backtrack's classes and the
/// glyph after it against the lookahead's, which are not the input's classes.
enum Compare<'a> {
    /// Format 1: the glyphs themselves.
    Glyphs,
    /// Format 2: one class definition per sequence.
    Classes {
        backtrack: &'a ClassDef,
        input: &'a ClassDef,
        lookahead: &'a ClassDef,
    },
}

impl Compare<'_> {
    /// The class definition `sequence` is compared by, or `None` for the glyph form.
    fn classes(&self, sequence: Sequence) -> Option<&ClassDef> {
        match self {
            Self::Glyphs => None,
            Self::Classes {
                backtrack,
                input,
                lookahead,
            } => Some(match sequence {
                Sequence::Backtrack => backtrack,
                Sequence::Input => input,
                Sequence::Lookahead => lookahead,
            }),
        }
    }

    /// Whether `slot` matches `value` in `sequence`.
    fn matches(&self, sequence: Sequence, slot: &Slot, value: u16) -> bool {
        match self.classes(sequence) {
            None => slot.id == value,
            // An id the face states no glyph for is in no class: `0xFFFF` is the value a class
            // definition reads as "no class", and a glyph of that id matches nothing.
            Some(classes) => slot.id != u16::MAX && classes.class(slot.id) == value,
        }
    }
}

/// The positions a chaining rule matches at, starting at `at`.
fn match_chain(
    slots: &[Slot],
    at: usize,
    rule: &ChainRule,
    flag: &LookupFlag,
    gdef: Option<&Gdef>,
    compare: &Compare<'_>,
) -> Option<Vec<usize>> {
    let positions = match_values(slots, at, &rule.input, flag, gdef, |slot, value| {
        compare.matches(Sequence::Input, slot, value)
    })?;
    let mut cursor = *positions.last()?;
    for value in &rule.lookahead {
        let position = next_unskipped(slots, cursor.saturating_add(1), flag, gdef)?;
        if !compare.matches(Sequence::Lookahead, &slots[position], *value) {
            return None;
        }
        cursor = position;
    }
    // The backtrack is stated nearest first, in the order the text states it.
    let mut cursor = at;
    for value in &rule.backtrack {
        let position = previous_unskipped(slots, cursor, flag, gdef)?;
        if !compare.matches(Sequence::Backtrack, &slots[position], *value) {
            return None;
        }
        cursor = position;
    }
    Some(positions)
}

// ── GPOS ──────────────────────────────────────────────────────────────────────────────────────

/// Apply every positioning lookup, in order, over the glyphs the substitutions produced.
fn apply_positioning(
    lookups: &Lookups<'_>,
    slots: &mut Vec<Slot>,
    gdef: Option<&Gdef>,
    direction: Direction,
    depth: usize,
) {
    for lookup in &lookups.named {
        let mut at = 0;
        while at < slots.len() {
            let next = positioning_at(lookups, lookup, slots, at, gdef, direction, depth);
            at = next.max(at.saturating_add(1));
        }
    }
}

/// Apply one positioning lookup's subtables at `at`, answering the position the pen moves to next.
fn positioning_at(
    lookups: &Lookups<'_>,
    lookup: &Lookup,
    slots: &mut Vec<Slot>,
    at: usize,
    gdef: Option<&Gdef>,
    direction: Direction,
    depth: usize,
) -> usize {
    // The unit's work is spent: nothing more is placed.
    if lookups.work.cut_short() {
        return at.saturating_add(1);
    }
    let Some(slot) = slots.get(at) else {
        return at.saturating_add(1);
    };
    if skipped(&lookup.flag, gdef, slot) {
        return at.saturating_add(1);
    }
    if let Some(form) = form_of(lookup.feature)
        && slot.form != form
    {
        return at.saturating_add(1);
    }
    for subtable in lookup.subtables.iter() {
        let next = match subtable {
            Subtable::SingleAdjust(single) => single.value(slots[at].id).map(|value| {
                adjust(&mut slots[at], value);
                at.saturating_add(1)
            }),
            Subtable::Pair(pair) => next_unskipped(slots, at.saturating_add(1), &lookup.flag, gdef)
                .and_then(|next| {
                    let (one, two) = pair.value(slots[at].id, slots[next].id)?;
                    adjust(&mut slots[at], one);
                    adjust(&mut slots[next], two);
                    Some(next)
                }),
            Subtable::Cursive(cursive) => {
                next_unskipped(slots, at.saturating_add(1), &lookup.flag, gdef).and_then(|next| {
                    let (exit, entry) =
                        cursive_pair(cursive, slots, at, next, &lookup.flag, direction)?;
                    attach_cursive(slots, at, next, exit, entry);
                    Some(next)
                })
            }
            Subtable::MarkBase(mark) => {
                mark_to_base(mark, slots, at, gdef).then_some(at.saturating_add(1))
            }
            Subtable::MarkLigature(mark) => {
                mark_to_ligature(mark, slots, at, gdef).then_some(at.saturating_add(1))
            }
            Subtable::MarkMark(mark) => {
                mark_to_mark(mark, slots, at, gdef).then_some(at.saturating_add(1))
            }
            // A context is applied once at the position it matches, and the cursor moves past the
            // whole input it matched rather than one glyph on, as the substitution table's does.
            Subtable::Context(context) => context_match(context, slots, at, &lookup.flag, gdef)
                .map(|(positions, records)| {
                    apply_positioning_records(
                        lookups, records, slots, &positions, gdef, direction, depth,
                    );
                    after(&positions, at)
                }),
            Subtable::Chain(chain) => {
                chain_match(chain, slots, at, &lookup.flag, gdef).map(|(positions, records)| {
                    apply_positioning_records(
                        lookups, records, slots, &positions, gdef, direction, depth,
                    );
                    after(&positions, at)
                })
            }
            _ => None,
        };
        if let Some(next) = next {
            return next;
        }
    }
    at.saturating_add(1)
}

/// Apply the lookups a context names, at the positions it matched.
fn apply_positioning_records(
    lookups: &Lookups<'_>,
    records: &[Record],
    slots: &mut Vec<Slot>,
    positions: &[usize],
    gdef: Option<&Gdef>,
    direction: Direction,
    depth: usize,
) {
    if depth >= vocabulary().render.shape_context_depth_max {
        return;
    }
    for record in records {
        // One lookup application, charged as the substitution table's records are.
        if !lookups.work.spend() {
            return;
        }
        let Some(position) = positions.get(usize::from(record.sequence)) else {
            continue;
        };
        let Some(lookup) = lookups.get(record.lookup) else {
            continue;
        };
        if *position >= slots.len() {
            continue;
        }
        positioning_at(
            lookups,
            &lookup,
            slots,
            *position,
            gdef,
            direction,
            depth.saturating_add(1),
        );
    }
}

/// Add one value record to a glyph.
fn adjust(slot: &mut Slot, value: Value) {
    slot.dx = slot.dx.saturating_add(i32::from(value.x_placement));
    slot.dy = slot.dy.saturating_add(i32::from(value.y_placement));
    slot.advance = slot.advance.saturating_add(i32::from(value.x_advance));
}

/// The exit anchor of the first glyph of a cursive pair and the entry anchor of the second.
fn cursive_pair(
    cursive: &super::layout::Cursive,
    slots: &[Slot],
    at: usize,
    next: usize,
    flag: &LookupFlag,
    direction: Direction,
) -> Option<(super::layout::Anchor, super::layout::Anchor)> {
    let (entry, exit) = cursive.anchors(slots[at].id)?;
    let (next_entry, next_exit) = cursive.anchors(slots[next].id)?;
    // The flag states which way a right-to-left run attaches: the second glyph's exit meets the
    // first one's entry, rather than the first one's exit meeting the second one's entry.
    let backwards = flag.right_to_left || direction == Direction::Rtl;
    if backwards {
        return Some((next_exit?, entry?));
    }
    Some((exit?, next_entry?))
}

/// Make the two anchors of a cursive pair meet, moving the pen and the second glyph.
fn attach_cursive(
    slots: &mut [Slot],
    at: usize,
    next: usize,
    exit: super::layout::Anchor,
    entry: super::layout::Anchor,
) {
    // The pen leaves the first glyph at its exit anchor, and the second glyph's entry anchor is put
    // there: across, the second glyph's offset takes its own anchor back; up, it is lifted to the
    // height the exit anchor states.
    let Some(first) = slots.get_mut(at) else {
        return;
    };
    let dy = first.dy;
    first.advance = i32::from(exit.x).saturating_sub(first.base_advance);
    let Some(second) = slots.get_mut(next) else {
        return;
    };
    second.dx = -i32::from(entry.x);
    second.dy = dy
        .saturating_add(i32::from(exit.y))
        .saturating_sub(i32::from(entry.y));
}

/// Place a mark on the base before it.
fn mark_to_base(
    mark: &super::layout::MarkBase,
    slots: &mut [Slot],
    at: usize,
    gdef: Option<&Gdef>,
) -> bool {
    let placed = (|| {
        let index = mark.marks.index(slots.get(at)?.id)?;
        let (class, mark_anchor) = mark.mark_array.get(index)?;
        let base = preceding_base(slots, at, gdef)?;
        let base_index = mark.bases.index(slots.get(base)?.id)?;
        let base_anchor = anchor_of(&mark.base_array, base_index, usize::from(class))?;
        place(slots, at, base, mark_anchor, base_anchor)
    })();
    placed.is_some()
}

/// Place a mark on the component of the ligature before it that it belongs to.
fn mark_to_ligature(
    mark: &super::layout::MarkLigature,
    slots: &mut [Slot],
    at: usize,
    gdef: Option<&Gdef>,
) -> bool {
    let placed = (|| {
        let index = mark.marks.index(slots.get(at)?.id)?;
        let (class, mark_anchor) = mark.mark_array.get(index)?;
        let base = preceding_base(slots, at, gdef)?;
        let ligature = mark.ligatures.index(slots.get(base)?.id)?;
        let component = component_of(slots.get(base)?, slots.get(at)?.cluster);
        let anchor = anchor_of(
            mark.ligature_array.get(ligature)?,
            component,
            usize::from(class),
        )?;
        place(slots, at, base, mark_anchor, anchor)
    })();
    placed.is_some()
}

/// Place a mark on the mark before it.
fn mark_to_mark(
    mark: &super::layout::MarkMark,
    slots: &mut [Slot],
    at: usize,
    gdef: Option<&Gdef>,
) -> bool {
    let placed = (|| {
        let index = mark.marks.index(slots.get(at)?.id)?;
        let (class, mark_anchor) = mark.mark_array.get(index)?;
        let base = preceding_mark(slots, at, gdef)?;
        let base_index = mark.bases.index(slots.get(base)?.id)?;
        let base_anchor = anchor_of(&mark.base_array, base_index, usize::from(class))?;
        place(slots, at, base, mark_anchor, base_anchor)
    })();
    placed.is_some()
}

/// The glyph before `at` that is not a mark, which is what a mark attaches to.
fn preceding_base(slots: &[Slot], at: usize, gdef: Option<&Gdef>) -> Option<usize> {
    (0..at).rev().find(|index| !is_mark(gdef, &slots[*index]))
}

/// The mark before `at`, which is what a mark-to-mark attachment attaches to.
fn preceding_mark(slots: &[Slot], at: usize, gdef: Option<&Gdef>) -> Option<usize> {
    let base = preceding_base(slots, at, gdef)?;
    (base.saturating_add(1)..at).next_back()
}

/// The component of a ligature a mark at `cluster` belongs to: the last component whose character
/// the mark follows.
fn component_of(ligature: &Slot, cluster: usize) -> usize {
    let Some(components) = &ligature.components else {
        return 0;
    };
    components
        .iter()
        .rposition(|component| *component <= cluster)
        .unwrap_or(components.len().saturating_sub(1))
}

/// Put the mark at `at` so that its anchor meets the anchor of the glyph at `base`.
fn place(
    slots: &mut [Slot],
    at: usize,
    base: usize,
    mark_anchor: super::layout::Anchor,
    base_anchor: super::layout::Anchor,
) -> Option<()> {
    let pens = pens(slots);
    let base_pen = *pens.get(base)?;
    let mark_pen = *pens.get(at)?;
    let origin_x = i64::from(slots.get(base)?.dx);
    let origin_y = i64::from(slots.get(base)?.dy);
    let dx = base_pen
        .saturating_add(origin_x)
        .saturating_add(i64::from(base_anchor.x))
        .saturating_sub(mark_pen)
        .saturating_sub(i64::from(mark_anchor.x));
    let dy = origin_y
        .saturating_add(i64::from(base_anchor.y))
        .saturating_sub(i64::from(mark_anchor.y));
    let mark = slots.get_mut(at)?;
    mark.dx = i32::try_from(dx).unwrap_or(if dx < 0 { i32::MIN } else { i32::MAX });
    mark.dy = i32::try_from(dy).unwrap_or(if dy < 0 { i32::MIN } else { i32::MAX });
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::FaceFile;
    use crate::test_support::font::Builder;
    use crate::test_support::layout as build;
    use crate::vocabulary::{FONT, vocabulary};
    use std::sync::Arc;

    use crate::test_support::font::SQUARE_OUTLINE;

    /// The face a built font states.
    fn face(font: Vec<u8>) -> Face {
        let mut faces = FaceFile::parse(&Arc::from(font)).expect("the built font parses");
        assert_eq!(faces.len(), 1, "a plain sfnt states one face");
        faces.remove(0)
    }

    /// The options of a document that states its kerning and its ligatures on.
    fn stated() -> Options {
        Options {
            kerning: true,
            ligatures: true,
            missing: false,
            direction: Direction::Ltr,
        }
    }

    /// The glyphs one text is drawn as, by id.
    fn ids(glyphs: &[Glyph]) -> Vec<u16> {
        glyphs.iter().map(|glyph| glyph.id).collect()
    }

    // ── a subtable the test writes itself ──────────────────────────────────────────────────────

    /// A place in a subtable's header where an offset goes, reserved as a zero.
    fn slot(header: &mut Vec<u8>) -> usize {
        let at = header.len();
        header.extend([0, 0]);
        at
    }

    /// `value` written into the two bytes at `at`.
    fn put(header: &mut [u8], at: usize, value: usize) {
        let value = u16::try_from(value).expect("an offset inside a test's own table");
        header[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }

    /// A subtable from its header and the children its reserved offsets name, each offset counted
    /// from the subtable's own start.
    fn subtable(mut header: Vec<u8>, slots: &[usize], children: &[Vec<u8>]) -> Vec<u8> {
        let mut at = header.len();
        for (slot, child) in slots.iter().zip(children) {
            put(&mut header, *slot, at);
            at = at.saturating_add(child.len());
        }
        for child in children {
            header.extend_from_slice(child);
        }
        header
    }

    /// A coverage of format 1: the glyphs themselves.
    fn coverage(glyphs: &[u16]) -> Vec<u8> {
        let mut bytes = vec![0, 1, 0];
        bytes.push(u8::try_from(glyphs.len()).expect("a test states a few glyphs"));
        for glyph in glyphs {
            bytes.extend_from_slice(&glyph.to_be_bytes());
        }
        bytes
    }

    /// A class definition of format 2: one range per glyph.
    fn class_def(classes: &[(u16, u16)]) -> Vec<u8> {
        let mut bytes = vec![0, 2];
        bytes.extend_from_slice(
            &u16::try_from(classes.len())
                .expect("a test states a few glyphs")
                .to_be_bytes(),
        );
        for (glyph, class) in classes {
            bytes.extend_from_slice(&glyph.to_be_bytes());
            bytes.extend_from_slice(&glyph.to_be_bytes());
            bytes.extend_from_slice(&class.to_be_bytes());
        }
        bytes
    }

    /// A chaining context of format 2 — the class form — with one rule stated for input class 1: the
    /// classes `backtrack` before the input, the classes `lookahead` after it, and the lookups
    /// `records` applies.
    ///
    /// The three class definitions are stated separately because the format states them separately,
    /// and a reader that compared every sequence with the input's classes would still parse it.
    fn chaining_by_class(
        backtrack: &[(u16, u16)],
        input: &[(u16, u16)],
        lookahead: &[(u16, u16)],
        glyphs: &[u16],
        rule: (&[u16], &[u16]),
        records: &[(u16, u16)],
    ) -> Vec<u8> {
        let (backtrack_classes, lookahead_classes) = rule;
        let mut stated = Vec::new();
        stated.extend_from_slice(
            &u16::try_from(backtrack_classes.len())
                .expect("a test states a few classes")
                .to_be_bytes(),
        );
        for class in backtrack_classes {
            stated.extend_from_slice(&class.to_be_bytes());
        }
        // One input glyph, the covered one, which states no further class.
        stated.extend_from_slice(&1_u16.to_be_bytes());
        stated.extend_from_slice(
            &u16::try_from(lookahead_classes.len())
                .expect("a test states a few classes")
                .to_be_bytes(),
        );
        for class in lookahead_classes {
            stated.extend_from_slice(&class.to_be_bytes());
        }
        stated.extend_from_slice(
            &u16::try_from(records.len())
                .expect("a test states a few records")
                .to_be_bytes(),
        );
        for (sequence, lookup) in records {
            stated.extend_from_slice(&sequence.to_be_bytes());
            stated.extend_from_slice(&lookup.to_be_bytes());
        }
        let mut set = vec![0, 1];
        let rule_at = slot(&mut set);
        set.extend_from_slice(&stated);
        let rule_at_offset = set.len().saturating_sub(stated.len());
        put(&mut set, rule_at, rule_at_offset);

        let mut header = vec![0, 2];
        let coverage_at = slot(&mut header);
        let backtrack_at = slot(&mut header);
        let input_at = slot(&mut header);
        let lookahead_at = slot(&mut header);
        // One rule set per input class: class 0 states none, and class 1 states the rule.
        header.extend_from_slice(&2_u16.to_be_bytes());
        header.extend_from_slice(&0_u16.to_be_bytes());
        let set_at = slot(&mut header);
        subtable(
            header,
            &[coverage_at, backtrack_at, input_at, lookahead_at, set_at],
            &[
                coverage(glyphs),
                class_def(backtrack),
                class_def(input),
                class_def(lookahead),
                set,
            ],
        )
    }

    /// A reverse chaining substitution of format 1: `glyph` becomes `substitute` where `backtrack`
    /// stands before it and `lookahead` after it.
    fn reverse_subtable(
        glyph: u16,
        substitute: u16,
        backtrack: &[u16],
        lookahead: &[u16],
    ) -> Vec<u8> {
        let mut header = vec![0, 1];
        let coverage_at = slot(&mut header);
        header.extend_from_slice(
            &u16::try_from(backtrack.len())
                .expect("a test states a few glyphs")
                .to_be_bytes(),
        );
        let mut slots = Vec::new();
        for _ in backtrack {
            slots.push(slot(&mut header));
        }
        header.extend_from_slice(
            &u16::try_from(lookahead.len())
                .expect("a test states a few glyphs")
                .to_be_bytes(),
        );
        for _ in lookahead {
            slots.push(slot(&mut header));
        }
        header.extend_from_slice(&1_u16.to_be_bytes());
        header.extend_from_slice(&substitute.to_be_bytes());
        let mut all = vec![coverage_at];
        all.extend(slots);
        let mut children = vec![coverage(&[glyph])];
        children.extend(backtrack.iter().map(|glyph| coverage(&[*glyph])));
        children.extend(lookahead.iter().map(|glyph| coverage(&[*glyph])));
        subtable(header, &all, &children)
    }

    // ── what a unit is ──────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_unit_is_a_cluster_until_the_script_says_it_cannot_be_split() {
        // A Latin word is one unit per grapheme cluster: a face may change between them.
        let latin: Vec<char> = "abc".chars().collect();
        assert_eq!(units(&latin).len(), 3);
        assert!(units(&latin).iter().all(|unit| unit.script == "Latin"));

        // A joining run is one unit, because each letter's form is decided by the one beside it.
        let arabic: Vec<char> = "\u{0628}\u{0628}\u{0628}".chars().collect();
        let found = units(&arabic);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].range, 0..3);
        assert_eq!(found[0].script, "Arabic");

        // A mark belongs to the cluster before it, and never stands as a unit of its own.
        let marked: Vec<char> = "e\u{0301}x".chars().collect();
        assert_eq!(units(&marked).len(), 2);

        // A syllable is one unit: the consonant, the sign that joins it and the consonant after it.
        let syllable: Vec<char> = "\u{0915}\u{094D}\u{0937}".chars().collect();
        let found = units(&syllable);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].script, "Devanagari");
    }

    // ── substitutions ──────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_ligature_is_formed_only_when_the_document_states_its_ligatures() {
        let gsub = build::gsub(
            *b"latn",
            &[(b"liga", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Ligature {
                    glyphs: vec![1],
                    sets: vec![vec![(3, vec![2])]],
                }],
            }],
        );
        let face = face(
            Builder::new("Ligatures")
                .glyph(1, 300, &SQUARE_OUTLINE)
                .glyph(2, 200, &SQUARE_OUTLINE)
                .glyph(3, 450, &SQUARE_OUTLINE)
                .map('f', 1)
                .map('i', 2)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "fi".chars().collect();

        let ligated = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&ligated), vec![3]);
        // The ligature advances as the ligature glyph does, not as its components did.
        assert_eq!(ligated[0].advance, 450.0);
        assert_eq!(
            ligated[0].cluster, 0,
            "the ligature stands for both characters"
        );

        let plain = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            Options {
                ligatures: false,
                ..stated()
            },
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&plain), vec![1, 2]);
        assert_eq!(plain[0].advance, 300.0);
    }

    #[test]
    fn a_pair_adjustment_moves_the_second_glyph_only_when_the_document_states_its_kerning() {
        let gpos = build::gpos(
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
        let face = face(
            Builder::new("Kerning")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 400, &SQUARE_OUTLINE)
                .map('A', 1)
                .map('V', 2)
                .gpos(&gpos)
                .build(),
        );
        let pair: Vec<char> = "AV".chars().collect();

        let kerned = shape(&face, &pair, 0..2, "Latin", 1000.0, stated(), &Work::new()).glyphs;
        assert_eq!(
            kerned[0].advance, 420.0,
            "the pair narrows the first advance"
        );
        assert_eq!(
            kerned[1].advance, 400.0,
            "the second glyph's own advance stands"
        );

        let plain = shape(
            &face,
            &pair,
            0..2,
            "Latin",
            1000.0,
            Options {
                kerning: false,
                ..stated()
            },
            &Work::new(),
        )
        .glyphs;
        assert_eq!(plain[0].advance, 500.0);

        // A pair the class table does not state is unmoved: `AA` has no second class of its own.
        let outside: Vec<char> = "AA".chars().collect();
        let unmoved = shape(
            &face,
            &outside,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(unmoved[0].advance, 500.0);
    }

    #[test]
    fn a_mark_is_placed_on_the_anchor_of_its_base_and_advances_nothing() {
        let font = |anchors: Vec<Option<(i16, i16)>>| {
            let gpos = build::gpos(
                *b"latn",
                &[(b"mark", &[0])],
                &[build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::MarkBase {
                        marks: vec![2],
                        bases: vec![1],
                        mark_anchors: vec![(0, 10, 600)],
                        base_anchors: anchors,
                    }],
                }],
            );
            face(
                Builder::new("Marks")
                    .glyph(1, 500, &SQUARE_OUTLINE)
                    .glyph(2, 200, &SQUARE_OUTLINE)
                    .map('a', 1)
                    .map('\u{0301}', 2)
                    .gpos(&gpos)
                    .build(),
            )
        };
        let characters: Vec<char> = "a\u{0301}".chars().collect();

        let placed = shape(
            &font(vec![Some((300, 500))]),
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(placed.len(), 2);
        // The mark's pen is at the base's advance; the two anchors are made to meet.
        assert_eq!(placed[1].dx, 300.0 - 500.0 - 10.0);
        assert_eq!(placed[1].dy, 500.0 - 600.0);
        assert_eq!(placed[1].advance, 0.0, "a mark advances nothing");

        // A base that states no anchor for the mark's class leaves the mark where the pen put it.
        let loose = shape(
            &font(vec![None]),
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(loose[1].dx, 0.0);
        assert_eq!(loose[1].dy, 0.0);
        assert_eq!(loose[1].advance, 0.0);
    }

    #[test]
    fn a_context_lookup_applies_its_nested_lookup_at_the_matched_position_only() {
        // The first lookup is the feature's; the second is named by no feature and reached only by
        // the first one's record, which is what a face's own table does.
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Chain {
                        input: vec![vec![1]],
                        lookahead: vec![vec![2]],
                        records: vec![(0, 1)],
                    }],
                },
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Single {
                        glyphs: vec![1],
                        substitutes: vec![3],
                    }],
                },
            ],
        );
        let face = face(
            Builder::new("Context")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "aba".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..3,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        // Only the first `a` is followed by a `b`, so only it is substituted.
        assert_eq!(ids(&glyphs), vec![3, 2, 1]);
    }

    #[test]
    fn a_chaining_rule_reads_each_sequence_by_its_own_class_definition() {
        // `a` is glyph 1, `b` 2, `c` 3 and `d` 4. The rule applies to the input class 1 with the
        // backtrack class 1 and the lookahead class 1. `b` is class 1 in every definition; `c` is
        // class 1 in the input's and class 2 in the backtrack's, which is the glyph that tells a
        // reader comparing the backtrack with the input's classes from one comparing it with its own.
        let subtable = chaining_by_class(
            &[(2, 1), (3, 2)],
            &[(1, 1), (3, 1)],
            &[(4, 1)],
            &[1],
            (&[1], &[1]),
            &[(0, 1)],
        );
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Raw {
                        kind: 6,
                        bytes: subtable,
                    }],
                },
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Single {
                        glyphs: vec![1],
                        substitutes: vec![5],
                    }],
                },
            ],
        );
        let face = face(
            Builder::new("Classes")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .glyph(5, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .map('c', 3)
                .map('d', 4)
                .gsub(&gsub)
                .build(),
        );

        // `b` is class 1 to the backtrack's own definition, so the rule applies.
        let characters: Vec<char> = "bad".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![2, 5, 4]
        );
        // `c` is class 2 to it, so the rule does not — although the input's definition calls it
        // class 1, which is what a reader that shared one definition would have matched.
        let characters: Vec<char> = "cad".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![3, 1, 4]
        );
    }

    #[test]
    fn a_context_applies_once_over_the_input_it_matched() {
        // A rule whose input is two glyphs, whose record substitutes the first of them: the cursor
        // moves past the whole input, so the second glyph is not matched again by the same lookup.
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Chain {
                        input: vec![vec![1], vec![1]],
                        lookahead: vec![],
                        records: vec![(0, 1)],
                    }],
                },
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Single {
                        glyphs: vec![1],
                        substitutes: vec![3],
                    }],
                },
            ],
        );
        let face = face(
            Builder::new("Once")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "aaa".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![3, 1, 1],
            "the first match's second glyph is not matched again"
        );
    }

    #[test]
    fn a_reverse_chaining_substitution_reads_the_glyphs_around_it() {
        // `a` is glyph 1, which becomes 5 only where a `b` stands before it and a `c` after it.
        let subtable = reverse_subtable(1, 5, &[2], &[3]);
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Raw {
                    kind: 8,
                    bytes: subtable,
                }],
            }],
        );
        let face = face(
            Builder::new("Reverse")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .glyph(5, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .map('c', 3)
                .map('d', 4)
                .gsub(&gsub)
                .build(),
        );

        let characters: Vec<char> = "bac".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![2, 5, 3]
        );
        // The glyphs before and after it are the ones the type's own coverages state.
        let characters: Vec<char> = "dac".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![4, 1, 3]
        );
        let characters: Vec<char> = "bad".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..3,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![2, 1, 4]
        );
        // A glyph with no room for its context is not substituted either.
        let characters: Vec<char> = "a".chars().collect();
        assert_eq!(
            ids(&shape(
                &face,
                &characters,
                0..1,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs),
            vec![1]
        );
    }

    #[test]
    fn a_spacing_mark_advances_and_a_nonspacing_one_does_not() {
        // A Devanagari matra is a spacing mark: a face that states no class for it advances it like
        // the base it stands beside, and a face whose glyph definition states it is a mark does not.
        let font = |gdef: Option<Vec<u8>>| {
            let mut builder = Builder::new("Matra")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('\u{0915}', 1)
                .glyph(2, 250, &SQUARE_OUTLINE)
                .map('\u{093F}', 2);
            if let Some(gdef) = gdef {
                builder = builder.gdef(&gdef);
            }
            face(builder.build())
        };
        let characters: Vec<char> = "\u{0915}\u{093F}".chars().collect();

        // The matra is a pre-base sign, so the syllable is drawn with it first: the glyph is found by
        // its id rather than by its place.
        let advance = |glyphs: &[Glyph]| {
            glyphs
                .iter()
                .find(|glyph| glyph.id == 2)
                .expect("the matra is drawn")
                .advance
        };
        let loose = shape(
            &font(None),
            &characters,
            0..2,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(advance(&loose), 250.0, "a spacing mark advances");

        let marked = shape(
            &font(Some(build::gdef(&[(1, 1), (2, 3)]))),
            &characters,
            0..2,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            advance(&marked),
            0.0,
            "a glyph the face calls a mark does not"
        );

        // A nonspacing mark takes no advance of its own even where the face states no class.
        let nonspacing: Vec<char> = "a\u{0301}".chars().collect();
        let face = face(
            Builder::new("Nonspacing")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .glyph(2, 250, &SQUARE_OUTLINE)
                .map('\u{0301}', 2)
                .build(),
        );
        let drawn = shape(
            &face,
            &nonspacing,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(drawn[1].advance, 0.0);
    }

    #[test]
    fn a_stretch_is_split_where_its_script_changes() {
        // A Latin word and a Han one in one stretch of one face: the Han piece is shaped by the Han
        // script's own features, so a record stated for `hani` applies to it and not to the Latin.
        let gsub = build::gsub(
            *b"hani",
            &[(b"ccmp", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Single {
                    glyphs: vec![2],
                    substitutes: vec![3],
                }],
            }],
        );
        let face = face(
            Builder::new("Mixed")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('\u{6F22}', 2)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "a\u{6F22}".chars().collect();
        assert_eq!(
            by_script(&characters, 0..2),
            vec![(0..1, "Latin"), (1..2, "Han")],
            "the stretch is split at the change of script"
        );
        let glyphs = shape(
            &face,
            &characters,
            0..1,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&glyphs), vec![1]);
        let glyphs = shape(
            &face,
            &characters,
            1..2,
            "Han",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![3],
            "the Han piece is drawn by the Han record"
        );

        // A character that states no script of its own belongs to the script around it, so a space
        // never splits the stretch it stands in.
        let characters: Vec<char> = "a \u{6F22}".chars().collect();
        assert_eq!(
            by_script(&characters, 0..3),
            vec![(0..2, "Latin"), (2..3, "Han")]
        );
    }

    #[test]
    fn a_substitution_past_the_glyph_bound_is_refused_rather_than_expanded() {
        let bound = vocabulary().render.shape_glyphs_max;
        let sequence: Vec<u16> = std::iter::repeat_n(2_u16, bound.saturating_add(1)).collect();
        let gsub = build::gsub(
            *b"latn",
            &[(b"ccmp", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Multiple {
                    glyphs: vec![1],
                    sequences: vec![sequence],
                }],
            }],
        );
        let face = face(
            Builder::new("Expansion")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "a".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..1,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![1],
            "the glyph the expansion replaced stays"
        );
    }

    #[test]
    fn a_lookup_does_not_run_off_the_end_of_the_segment() {
        // A ligature of three glyphs over a two-glyph segment: the components do not match, so
        // nothing is formed and nothing is read past the segment.
        let gsub = build::gsub(
            *b"latn",
            &[(b"liga", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Ligature {
                    glyphs: vec![1],
                    sets: vec![vec![(4, vec![2, 3])]],
                }],
            }],
        );
        let face = face(
            Builder::new("Short")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "ab".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&glyphs), vec![1, 2]);

        // A segment that is empty, and one whose range lies past the text, are drawn as nothing.
        assert!(
            shape(
                &face,
                &characters,
                2..2,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs
            .is_empty()
        );
        assert!(
            shape(
                &face,
                &characters,
                5..9,
                "Latin",
                1000.0,
                stated(),
                &Work::new()
            )
            .glyphs
            .is_empty()
        );
    }

    #[test]
    fn a_face_with_no_layout_is_drawn_as_it_stands() {
        let face = face(
            Builder::new("Plain")
                .glyph(1, 600, &SQUARE_OUTLINE)
                .glyph(2, 300, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .build(),
        );
        assert!(
            face.table(*b"GSUB").is_none() && face.table(*b"GPOS").is_none(),
            "the face states no layout table"
        );
        let characters: Vec<char> = "ab".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            500.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&glyphs), vec![1, 2]);
        assert_eq!(glyphs[0].advance, 300.0);
        assert_eq!(glyphs[1].advance, 150.0);
        assert_eq!(glyphs[1].cluster, 1);
        assert!(
            glyphs
                .iter()
                .all(|glyph| glyph.dx == 0.0 && glyph.dy == 0.0)
        );
    }

    #[test]
    fn a_variation_selector_draws_the_glyph_the_face_states_for_it() {
        // `一` is glyph 2; the face's format 14 table states that U+E0100 after it draws glyph 3, that
        // U+FE00 leaves it as it stands, and nothing about U+FE0F.
        let face = face(
            Builder::new("Variations")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('\u{4E00}', 2)
                .variation('\u{4E00}', '\u{E0100}', 3)
                .default_variation('\u{4E00}', '\u{FE00}')
                .build(),
        );
        let shaped = |text: &str| {
            let characters: Vec<char> = text.chars().collect();
            let range = 0..characters.len();
            shape(
                &face,
                &characters,
                range,
                "Han",
                1000.0,
                stated(),
                &Work::new(),
            )
            .glyphs
        };

        // The selector draws the variant, and draws nothing of its own: one glyph, in the base's
        // cluster.
        let glyphs = shaped("\u{4E00}\u{E0100}");
        assert_eq!(ids(&glyphs), vec![3]);
        assert_eq!(glyphs[0].cluster, 0, "the glyph names the base character");
        // A selector the face states in its default list leaves the base's own glyph.
        assert_eq!(ids(&shaped("\u{4E00}\u{FE00}")), vec![2]);
        // A selector it states nothing about for this base draws the base too.
        assert_eq!(ids(&shaped("\u{4E00}\u{FE0F}")), vec![2]);
    }

    #[test]
    fn the_work_budget_allows_the_applications_the_vocabulary_states_and_no_more() {
        let work = Work::new();
        let mut allowed = 0_usize;
        while work.spend() {
            allowed = allowed.saturating_add(1);
        }
        assert_eq!(allowed, vocabulary().render.shape_work_max);
        assert!(work.cut_short());
    }

    #[test]
    fn a_context_lookup_that_reaches_itself_is_cut_short_at_the_work_bound() {
        // One rule stating twenty records, every one of them naming the lookup that states the rule:
        // at each of the eight levels a context may nest that is twenty to the eighth applications,
        // which no page can wait for. The budget stops the walk where it stands.
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Chain {
                    input: vec![vec![1]],
                    lookahead: vec![],
                    records: vec![(0, 0); 20],
                }],
            }],
        );
        let face = face(
            Builder::new("Ring")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "a".chars().collect();
        let started = std::time::Instant::now();
        let shaped = shape(
            &face,
            &characters,
            0..1,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        );
        assert!(
            shaped.cut_short,
            "the layout asked for more work than the bound"
        );
        assert_eq!(
            ids(&shaped.glyphs),
            vec![1],
            "the glyphs it had made are drawn as they stand"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the bound stops the walk rather than running to its depth"
        );
    }

    #[test]
    fn a_context_with_several_records_applies_every_one_of_them() {
        // Three records, each naming a lookup that substitutes the glyph at its own input position: a
        // table that does what a font's own table does is applied in full.
        let single = |glyphs: u16, substitutes: u16| build::Lookup {
            flag: 0,
            subtables: vec![build::Subtable::Single {
                glyphs: vec![glyphs],
                substitutes: vec![substitutes],
            }],
        };
        let gsub = build::gsub(
            *b"latn",
            &[(b"calt", &[0])],
            &[
                build::Lookup {
                    flag: 0,
                    subtables: vec![build::Subtable::Chain {
                        input: vec![vec![1], vec![2], vec![3]],
                        lookahead: vec![],
                        records: vec![(0, 1), (1, 2), (2, 3)],
                    }],
                },
                single(1, 4),
                single(2, 5),
                single(3, 6),
            ],
        );
        let face = face(
            Builder::new("Records")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .map('b', 2)
                .map('c', 3)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "abc".chars().collect();
        let shaped = shape(
            &face,
            &characters,
            0..3,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        );
        assert!(!shaped.cut_short, "three applications are nothing");
        assert_eq!(ids(&shaped.glyphs), vec![4, 5, 6]);
    }

    #[test]
    fn a_unit_that_states_no_script_of_its_own_takes_the_script_around_it() {
        // A bracket and a digit are `Common` to Unicode. A unit left as `Common` would be ranked for
        // no script at all, which is how the platform's hidden faces take a page's punctuation.
        let characters: Vec<char> = "abc (def)".chars().collect();
        let drawn = units(&characters);
        let bracket = drawn
            .iter()
            .find(|unit| characters[unit.range.clone()].first() == Some(&'('))
            .expect("the bracket is a unit of its own");
        assert_eq!(bracket.script, "Latin", "the last strong script before it");
        let close = drawn
            .iter()
            .find(|unit| characters[unit.range.clone()].first() == Some(&')'))
            .expect("the closing bracket is a unit of its own");
        assert_eq!(close.script, "Latin");

        // A run that states no script at all is drawn in the Latin one, and one that states a script
        // after its punctuation gives the punctuation that script.
        let characters: Vec<char> = "42".chars().collect();
        assert!(units(&characters).iter().all(|unit| unit.script == "Latin"));
        let characters: Vec<char> = "42\u{6F22}".chars().collect();
        assert_eq!(
            units(&characters)
                .first()
                .map(|unit| unit.script)
                .expect("a unit"),
            "Han",
            "the run's first strong script"
        );
    }

    // ── the joining forms ─────────────────────────────────────────────────────────────────────

    #[test]
    fn an_arabic_word_takes_initial_medial_and_final_forms_and_is_one_unit() {
        // Beh in its four forms: isolated 2, initial 3, medial 4, final 5.
        let single = |glyph: u16| build::Lookup {
            flag: 0,
            subtables: vec![build::Subtable::Single {
                glyphs: vec![1],
                substitutes: vec![glyph],
            }],
        };
        let gsub = build::gsub(
            *b"arab",
            &[
                (b"isol", &[0]),
                (b"init", &[1]),
                (b"medi", &[2]),
                (b"fina", &[3]),
            ],
            &[single(2), single(3), single(4), single(5)],
        );
        let face = face(
            Builder::new("Joining")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .glyph(5, 500, &SQUARE_OUTLINE)
                .map('\u{0628}', 1)
                .gsub(&gsub)
                .build(),
        );
        let characters: Vec<char> = "\u{0628}\u{0628}\u{0628}".chars().collect();
        let found = units(&characters);
        assert_eq!(found.len(), 1, "a joining run takes one face");

        let glyphs = shape(
            &face,
            &characters,
            0..3,
            "Arabic",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![3, 4, 5],
            "the first letter is initial, the second medial, the last final"
        );

        // One letter on its own stands alone.
        let alone = shape(
            &face,
            &characters,
            0..1,
            "Arabic",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&alone), vec![2]);
    }

    // ── the Indic reordering ──────────────────────────────────────────────────────────────────

    #[test]
    fn an_indic_syllable_forms_its_conjunct_and_draws_its_matra_before_its_base() {
        // ka 1, halant 2, ssa 3, i-matra 4, and the conjunct glyph 5.
        let gsub = build::gsub(
            *b"deva",
            &[(b"cjct", &[0])],
            &[build::Lookup {
                flag: 0,
                subtables: vec![build::Subtable::Ligature {
                    glyphs: vec![1],
                    sets: vec![vec![(5, vec![2, 3])]],
                }],
            }],
        );
        let face = face(
            Builder::new("Syllable")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &SQUARE_OUTLINE)
                .glyph(5, 900, &SQUARE_OUTLINE)
                .map('\u{0915}', 1)
                .map('\u{094D}', 2)
                .map('\u{0937}', 3)
                .map('\u{093F}', 4)
                .gsub(&gsub)
                .build(),
        );
        // क ् ष ि
        let characters: Vec<char> = "\u{0915}\u{094D}\u{0937}\u{093F}".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..4,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![4, 5],
            "the matra is drawn before its base"
        );
        assert_eq!(
            glyphs[0].cluster, 3,
            "the matra stands for the character it was"
        );
        assert_eq!(
            glyphs[1].cluster, 0,
            "the conjunct stands for the consonant it began at"
        );
    }

    #[test]
    fn a_leading_ra_and_its_halant_move_after_the_syllable_base() {
        let face = face(
            Builder::new("Reph")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('\u{0930}', 1)
                .map('\u{094D}', 2)
                .map('\u{0915}', 3)
                .build(),
        );
        // र ् क
        let characters: Vec<char> = "\u{0930}\u{094D}\u{0915}".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..3,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![3, 1, 2],
            "the base is drawn first, the reph after it"
        );

        // A leading Ra with no syllable after it stays where the text states it.
        let alone = shape(
            &face,
            &characters,
            0..2,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ids(&alone), vec![1, 2]);
    }

    #[test]
    fn a_second_syllables_matra_is_drawn_before_its_own_base_and_not_before_the_runs() {
        // क ह ि: the vowel sign belongs to the second syllable, so it is drawn before that syllable's
        // consonant and not at the front of the run. A reordering applied to the whole piece moves it
        // before क, which is a syllable of its own.
        let face = face(
            Builder::new("Two syllables")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('\u{0915}', 1)
                .map('\u{0939}', 2)
                .map('\u{093F}', 3)
                .build(),
        );
        let characters: Vec<char> = "\u{0915}\u{0939}\u{093F}".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..3,
            "Devanagari",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(
            ids(&glyphs),
            vec![1, 3, 2],
            "ka, then the second syllable with its sign first"
        );
        assert_eq!(glyphs[1].unit, 1, "the sign belongs to the second syllable");
        assert_eq!(glyphs[2].unit, 1);
        assert_eq!(glyphs[0].unit, 0);
    }

    // ── the face the crate carries ────────────────────────────────────────────────────────────

    /// The face the crate carries, which states real `GSUB` and `GPOS` tables.
    fn carried() -> Face {
        let mut faces = FaceFile::parse(&Arc::from(FONT)).expect("the carried face parses");
        faces.remove(0)
    }

    #[test]
    fn the_carried_face_ligates_fi_and_narrows_a_kern_pair() {
        let face = carried();
        assert!(
            states_tags(
                &crate::font::layout::script_tags(face.table(*b"GSUB"), face.table(*b"GPOS")),
                "Latin"
            ),
            "the carried face states layout for Latin"
        );
        let characters: Vec<char> = "fi".chars().collect();
        let ligated = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(ligated.len(), 1, "fi is one glyph");
        assert_eq!(ligated[0].cluster, 0);
        // The ligature's advance is the ligature glyph's own.
        assert_eq!(
            ligated[0].advance,
            f64::from(face.advance(ligated[0].id)),
            "the ligature advances as the glyph it became"
        );
        let plain = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            Options {
                ligatures: false,
                ..stated()
            },
            &Work::new(),
        )
        .glyphs;
        assert_eq!(plain.len(), 2);

        let pair: Vec<char> = "AV".chars().collect();
        let kerned = shape(&face, &pair, 0..2, "Latin", 1000.0, stated(), &Work::new()).glyphs;
        let unkerned = shape(
            &face,
            &pair,
            0..2,
            "Latin",
            1000.0,
            Options {
                kerning: false,
                ..stated()
            },
            &Work::new(),
        )
        .glyphs;
        assert!(
            kerned[0].advance < unkerned[0].advance,
            "the carried face kerns the pair"
        );
    }

    #[test]
    fn the_carried_face_puts_a_combining_acute_on_the_anchor_of_its_base() {
        let face = carried();
        let characters: Vec<char> = "a\u{0301}".chars().collect();
        let glyphs = shape(
            &face,
            &characters,
            0..2,
            "Latin",
            1000.0,
            stated(),
            &Work::new(),
        )
        .glyphs;
        assert_eq!(glyphs.len(), 2);
        let base = glyphs[0];
        let mark = glyphs[1];
        assert_eq!(mark.advance, 0.0, "a combining mark advances nothing");
        assert_ne!((mark.dx, mark.dy), (0.0, 0.0), "the mark moved off the pen");
        // The mark is drawn over the base it follows, not past it.
        assert!(mark.dx < 0.0 && mark.dx > -base.advance);
    }
}
