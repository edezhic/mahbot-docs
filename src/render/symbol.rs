//! Symbol-face runs: mapping a legacy symbol code to the character the face draws and the face that
//! holds the slot.
//!
//! A symbol face is named by the document, not the table: the table states what each slot means, and
//! the set states whether a face under the document's name draws the slot's own character or the
//! mapped one. When it does, the run draws that character in that face so the face's own glyph stands
//! on the page; otherwise the mapped character is drawn through the ordinary face-choice order. A
//! code neither the face nor the table knows draws a box and is named once per page.

use std::collections::HashMap;

use crate::font::order::Direction;
use crate::font::set::{Event, Faces, Metrics, Named, Run};

use crate::render::page::Page;

/// The character a placeholder box stands for while shaping; its glyph is forced missing, so no face
/// maps it.
pub(crate) const MISSING_DRAW: char = '\u{FFFD}';

/// Which symbol code a run states: its own characters, one stored code, or a missing/unreadable code.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Code {
    /// Every character is its own code below the basic plane.
    #[default]
    Text,
    /// One stored 16-bit code.
    Known(u16),
    /// A symbol element whose code is missing or unreadable.
    Missing,
}

/// One resolved piece of text: its drawn characters, the line's reported characters, its scale, the
/// named face it draws in when it overrides the run's own, the unknown symbol codes it names, whether
/// its face choice is silent, and whether it is a placeholder box.
#[derive(Clone)]
pub(crate) struct DrawPiece {
    /// The characters the page draws.
    pub(crate) draw: String,
    /// The text the line reports when it differs from the drawn text.
    pub(crate) reported: Option<String>,
    /// The size relative to the run's size.
    pub(crate) scale: f64,
    /// The named face overriding the run's own, when one does.
    pub(crate) named: Option<Named>,
    /// The unknown symbol faces and printed codes the piece names.
    pub(crate) unresolved: Vec<(String, String)>,
    /// Whether the piece's face choice says nothing on the page.
    pub(crate) quiet: bool,
    /// Whether the piece draws a placeholder box rather than a character.
    pub(crate) missing: bool,
    /// The face events choosing the piece's face raised.
    pub(crate) events: Vec<Event>,
}

/// A cell's text resolved for the symbol face its format names.
#[derive(Clone)]
pub(crate) struct CellSymbol {
    /// The resolved pieces, grouped where consecutive characters share an outcome.
    pub(crate) pieces: Vec<DrawPiece>,
}

impl CellSymbol {
    /// The whole drawn text.
    pub(crate) fn draw(&self) -> String {
        draw_pieces(&self.pieces)
    }
}

impl DrawPiece {
    /// Split a grouped piece into one piece per drawn character, for a stacked cell.
    pub(crate) fn split_chars(&self) -> Vec<Self> {
        if !self.unresolved.is_empty() || self.missing {
            return vec![self.clone()];
        }
        let draw: Vec<char> = self.draw.chars().collect();
        if draw.len() <= 1 {
            return vec![self.clone()];
        }
        let reported: Option<Vec<char>> = self.reported.as_ref().map(|text| text.chars().collect());
        if reported
            .as_ref()
            .is_some_and(|reported| reported.len() != draw.len())
        {
            return vec![self.clone()];
        }
        draw.into_iter()
            .enumerate()
            .map(|(index, character)| {
                let draw = character.to_string();
                let reported = reported
                    .as_ref()
                    .map(|reported| reported[index].to_string())
                    .filter(|reported| reported != &draw);
                Self {
                    draw,
                    reported,
                    scale: self.scale,
                    named: self.named.clone(),
                    unresolved: Vec::new(),
                    quiet: self.quiet,
                    missing: self.missing,
                    events: self.events.clone(),
                }
            })
            .collect()
    }

    /// The part of a grouped piece that draws the characters `start..end`.
    pub(crate) fn slice_chars(&self, start: usize, end: usize) -> Self {
        let draw: Vec<char> = self.draw.chars().collect();
        if start == 0 && end == draw.len() {
            return self.clone();
        }
        // A piece carrying an unresolved code or a placeholder box is never grouped, so a partial
        // slice would split a single character; keep the piece whole rather than lose what it
        // carries.
        if !self.unresolved.is_empty() || self.missing {
            return self.clone();
        }
        let drawn: String = draw[start..end].iter().collect();
        let reported = self.reported.as_ref().and_then(|text| {
            let characters: Vec<char> = text.chars().collect();
            if characters.len() != draw.len() {
                // Keep the whole reported text rather than silently dropping it; grouped pieces
                // always state one reported character per drawn character.
                return Some(text.clone());
            }
            let slice: String = characters[start..end].iter().collect();
            (slice != drawn).then_some(slice)
        });
        Self {
            draw: drawn,
            reported,
            scale: self.scale,
            named: self.named.clone(),
            unresolved: self.unresolved.clone(),
            quiet: self.quiet,
            missing: self.missing,
            events: self.events.clone(),
        }
    }
}

/// `fallback` with every slot naming a legacy symbol face cleared, so a symbol face is never passed
/// as an ordinary named family.
fn fallback_named(fallback: &Named) -> Named {
    let mut named = fallback.clone();
    clear_symbol_faces(&mut named);
    named
}

/// What two consecutive outcomes must share to join into one piece.
#[derive(Clone, PartialEq, Eq)]
enum Group {
    /// An ordinary character in the same face and with the same face-choice silence.
    Ordinary { family: Option<String>, quiet: bool },
    /// A symbol code drawn in a named symbol face.
    Held(String),
    /// A symbol code drawn in the cleared fallback face.
    Mapped,
}

/// One character's outcome before consecutive pieces are grouped.
struct Outcome {
    /// The character or characters drawn.
    draw: String,
    /// The text reported.
    reported: String,
    /// The named face overriding the run's own, when one does.
    named: Option<Named>,
    /// The unknown symbol faces and printed codes named.
    unresolved: Vec<(String, String)>,
    /// Whether the face choice is silent on the page.
    quiet: bool,
    /// Whether the outcome draws a placeholder box.
    missing: bool,
    /// What two consecutive outcomes must share to join; `None` never joins.
    group: Option<Group>,
}

impl Outcome {
    /// An ordinary character outside the slot domain: it draws and reports itself and says nothing.
    fn ordinary(character: char, named: Option<Named>, quiet: bool, group: Group) -> Self {
        Self {
            draw: character.to_string(),
            reported: character.to_string(),
            named,
            unresolved: Vec::new(),
            quiet,
            missing: false,
            group: Some(group),
        }
    }

    /// The shared piece this outcome resolves to.
    fn piece(self) -> DrawPiece {
        DrawPiece {
            reported: (self.reported != self.draw).then_some(self.reported),
            draw: self.draw,
            scale: 1.0,
            named: self.named,
            unresolved: self.unresolved,
            quiet: self.quiet,
            missing: self.missing,
            events: Vec::new(),
        }
    }
}

type SlotKey = (u8, char, bool, bool);
type SlotChoice = Option<(String, char)>;

/// A cached symbol-face choice for one run or cell, so a repeated character does not scan and parse
/// the set again.
struct Picks<'a> {
    faces: &'a Faces,
    face: &'a str,
    family: Option<&'a str>,
    display: String,
    holding: HashMap<(char, bool, bool), Option<String>>,
    slots: HashMap<SlotKey, SlotChoice>,
    mapped: HashMap<u16, Option<char>>,
    events: Vec<Event>,
}

impl<'a> Picks<'a> {
    fn new(faces: &'a Faces, face: &'a str, family: Option<&'a str>) -> Self {
        Self {
            faces,
            face,
            family,
            display: crate::symbols::face_display(face),
            holding: HashMap::new(),
            slots: HashMap::new(),
            mapped: HashMap::new(),
            events: Vec::new(),
        }
    }

    fn holding_char(&mut self, character: char, bold: bool, italic: bool) -> Option<String> {
        let key = (character, bold, italic);
        if let Some(held) = self.holding.get(&key) {
            return held.clone();
        }
        let faces = self.faces;
        let held =
            faces.symbol_face_holding_char(self.face, character, bold, italic, &mut self.events);
        self.holding.insert(key, held.clone());
        held
    }

    fn mapped(&mut self, code: u16) -> Option<char> {
        if let Some(mapped) = self.mapped.get(&code) {
            return *mapped;
        }
        let mapped = self
            .family
            .and_then(|family| crate::symbols::symbols().map_family(family, code));
        self.mapped.insert(code, mapped);
        mapped
    }

    fn holding_slot(
        &mut self,
        slot: u8,
        mapped: char,
        bold: bool,
        italic: bool,
    ) -> Option<(String, char)> {
        let key = (slot, mapped, bold, italic);
        if let Some(held) = self.slots.get(&key) {
            return held.clone();
        }
        let faces = self.faces;
        let held =
            faces.symbol_face_holding(self.face, slot, mapped, bold, italic, &mut self.events);
        self.slots.insert(key, held.clone());
        held
    }
}

/// A character outside the slot domain, drawn in the symbol face that holds it when one does, else in
/// `fallback` (already cleared of symbol faces).
fn ordinary_outcome(
    picks: &mut Picks<'_>,
    character: char,
    fallback: &Named,
    bold: bool,
    italic: bool,
) -> Outcome {
    if let Some(family) = picks.holding_char(character, bold, italic) {
        Outcome::ordinary(
            character,
            Some(Named {
                latin: Some(family.clone()),
                ..Named::default()
            }),
            true,
            Group::Ordinary {
                family: Some(family),
                quiet: true,
            },
        )
    } else {
        Outcome::ordinary(
            character,
            Some(fallback.clone()),
            false,
            Group::Ordinary {
                family: fallback.latin.clone(),
                quiet: false,
            },
        )
    }
}

/// A symbol code the table or face cannot interpret: the page draws a box and the line reports the
/// bracketed mark.
fn unknown_outcome(picks: &Picks<'_>, code: Option<u16>) -> Outcome {
    let display = picks.display.clone();
    let printed = crate::symbols::printed_code(code);
    let reported = crate::symbols::mark_display(&display, &printed);
    Outcome {
        draw: MISSING_DRAW.to_string(),
        reported,
        named: None,
        unresolved: vec![(display, printed)],
        quiet: true,
        missing: true,
        group: None,
    }
}

/// One symbol code's outcome, with `fallback` already cleared of symbol faces.
fn symbol_outcome(
    picks: &mut Picks<'_>,
    code: Option<u16>,
    fallback: &Named,
    bold: bool,
    italic: bool,
) -> Outcome {
    let Some(code) = code else {
        let mut outcome = unknown_outcome(picks, None);
        outcome.named = Some(fallback.clone());
        return outcome;
    };
    let Some(slot) = crate::symbols::slot(code) else {
        let Some(character) = char::from_u32(u32::from(code)) else {
            let mut outcome = unknown_outcome(picks, None);
            outcome.named = Some(fallback.clone());
            return outcome;
        };
        return ordinary_outcome(picks, character, fallback, bold, italic);
    };
    if let Some(mapped) = picks.mapped(code) {
        if let Some((family, held)) = picks.holding_slot(slot, mapped, bold, italic) {
            Outcome {
                draw: held.to_string(),
                reported: mapped.to_string(),
                named: Some(Named {
                    latin: Some(family.clone()),
                    ..Named::default()
                }),
                unresolved: Vec::new(),
                quiet: true,
                missing: false,
                group: Some(Group::Held(family)),
            }
        } else {
            Outcome {
                draw: mapped.to_string(),
                reported: mapped.to_string(),
                named: Some(fallback.clone()),
                unresolved: Vec::new(),
                quiet: true,
                missing: false,
                group: Some(Group::Mapped),
            }
        }
    } else {
        let mut outcome = unknown_outcome(picks, Some(code));
        outcome.named = Some(fallback.clone());
        outcome
    }
}

/// One character's outcome in a symbol face.
fn character_outcome(
    picks: &mut Picks<'_>,
    character: char,
    fallback: &Named,
    bold: bool,
    italic: bool,
) -> Outcome {
    match crate::symbols::symbols().character_code(character) {
        Some(code) => symbol_outcome(picks, Some(code), fallback, bold, italic),
        None => ordinary_outcome(picks, character, fallback, bold, italic),
    }
}

/// Group consecutive outcomes that share a group into one piece.
fn group_outcomes(outcomes: impl IntoIterator<Item = Outcome>) -> Vec<DrawPiece> {
    let mut pieces: Vec<DrawPiece> = Vec::new();
    let mut last_group: Option<Group> = None;
    for outcome in outcomes {
        let group = outcome.group.clone();
        if group.is_some()
            && last_group == group
            && let Some(last) = pieces.last_mut()
        {
            let mut reported = last.reported.clone().unwrap_or_else(|| last.draw.clone());
            reported.push_str(&outcome.reported);
            last.draw.push_str(&outcome.draw);
            last.reported = (reported != last.draw).then_some(reported);
            continue;
        }
        last_group = group;
        pieces.push(outcome.piece());
    }
    pieces
}

/// Resolve `text` for the symbol face `symbol_face` against the set's faces, grouping consecutive
/// characters with the same outcome into one piece.
///
/// `code` names the stored code a `w:sym` states, whose text is its character; without it every
/// character is its own code below the basic plane. A symbol code draws the character the named
/// face holds, else the mapped character in the cleared fallback face; an unknown code draws a box
/// and reports its bracketed mark. A character outside the slot domain is an ordinary character.
pub(crate) fn resolve(
    faces: &Faces,
    symbol_face: &str,
    fallback: &Named,
    text: &str,
    code: Code,
    bold: bool,
    italic: bool,
) -> Vec<DrawPiece> {
    let family = crate::symbols::symbols().family(symbol_face);
    resolve_with_family(
        faces,
        symbol_face,
        family,
        fallback,
        text,
        code,
        bold,
        italic,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one run's symbol resolution: its set, face, family, fallback, text, code, weight and slant"
)]
fn resolve_with_family(
    faces: &Faces,
    symbol_face: &str,
    family: Option<&str>,
    fallback: &Named,
    text: &str,
    code: Code,
    bold: bool,
    italic: bool,
) -> Vec<DrawPiece> {
    let fallback = fallback_named(fallback);
    let mut picks = Picks::new(faces, symbol_face, family);
    let outcomes = match code {
        Code::Known(code) => vec![symbol_outcome(
            &mut picks,
            Some(code),
            &fallback,
            bold,
            italic,
        )],
        Code::Missing => vec![symbol_outcome(&mut picks, None, &fallback, bold, italic)],
        Code::Text => text
            .chars()
            .map(|character| character_outcome(&mut picks, character, &fallback, bold, italic))
            .collect(),
    };
    let mut pieces = group_outcomes(outcomes);
    for piece in &mut pieces {
        piece.events.clone_from(&picks.events);
    }
    pieces
}

/// The drawn text of a list of resolved pieces.
pub(crate) fn draw_pieces(pieces: &[DrawPiece]) -> String {
    pieces.iter().map(|piece| piece.draw.as_str()).collect()
}

/// Resolve a cell's text for the symbol face its format names, or `None` when the name is not one
/// of the legacy symbol faces.
pub(crate) fn resolve_cell(
    faces: &Faces,
    face: &str,
    text: &str,
    bold: bool,
    italic: bool,
) -> Option<CellSymbol> {
    let family = crate::symbols::symbols().family(face)?;
    let fallback = Named::default();
    let pieces = resolve_with_family(
        faces,
        face,
        Some(family),
        &fallback,
        text,
        Code::Text,
        bold,
        italic,
    );
    Some(CellSymbol { pieces })
}

/// Clear every legacy symbol face from `named`, so it is never passed as an ordinary named family.
pub(crate) fn clear_symbol_faces(named: &mut Named) {
    for slot in [&mut named.latin, &mut named.east_asian, &mut named.complex] {
        if slot
            .as_deref()
            .is_some_and(|face| crate::symbols::symbols().is_face(face))
        {
            *slot = None;
        }
    }
}

/// The width of one resolved piece in `fallback` when the piece names no face of its own.
#[expect(
    clippy::too_many_arguments,
    reason = "one piece: its page, faces, fallback, weight, slant, direction and size"
)]
fn measure_piece(
    page: &Page,
    faces: &Faces,
    piece: &DrawPiece,
    fallback: &Named,
    bold: bool,
    italic: bool,
    direction: Direction,
    size_pt: f64,
) -> f64 {
    let named = piece.named.as_ref().unwrap_or(fallback);
    let run = Run {
        text: &piece.draw,
        named,
        bold,
        italic,
        direction,
        kerning: false,
        ligatures: false,
        letter_spacing_pt: 0.0,
        missing: piece.missing,
    };
    page.measure(faces, &run, size_pt)
}

/// The tallest metrics among `pieces`, or the fallback face's for ordinary text.
pub(crate) fn tallest_metrics(
    faces: &Faces,
    pieces: &[DrawPiece],
    fallback: &Named,
    fallback_text: &str,
    bold: bool,
    italic: bool,
    size_pt: f64,
) -> Metrics {
    let mut best: Option<Metrics> = None;
    for piece in pieces {
        let named = piece.named.as_ref().unwrap_or(fallback);
        let text = if piece.missing {
            ""
        } else {
            piece.draw.as_str()
        };
        let metrics = faces.metrics(named, text, bold, italic, size_pt);
        if best
            .as_ref()
            .is_none_or(|current| metrics.text_height_pt > current.text_height_pt)
        {
            best = Some(metrics);
        }
    }
    best.unwrap_or_else(|| faces.metrics(fallback, fallback_text, bold, italic, size_pt))
}

/// The measured width of every piece in `fallback` when it names no face of its own.
#[expect(
    clippy::too_many_arguments,
    reason = "one line's pieces: its page, faces, fallback, weight, slant, direction and size"
)]
pub(crate) fn measure_pieces(
    page: &Page,
    faces: &Faces,
    pieces: &[DrawPiece],
    fallback: &Named,
    bold: bool,
    italic: bool,
    direction: Direction,
    size_pt: f64,
) -> Vec<f64> {
    pieces
        .iter()
        .map(|piece| {
            measure_piece(
                page, faces, piece, fallback, bold, italic, direction, size_pt,
            )
        })
        .collect()
}

/// The advance of each prefix of one resolved piece in `fallback` when it names no face of its own.
#[expect(
    clippy::too_many_arguments,
    reason = "one piece: its page, faces, fallback, weight, slant, direction and size"
)]
pub(crate) fn measure_piece_prefixes(
    page: &Page,
    faces: &Faces,
    piece: &DrawPiece,
    fallback: &Named,
    bold: bool,
    italic: bool,
    direction: Direction,
    size_pt: f64,
) -> Vec<f64> {
    let named = piece.named.as_ref().unwrap_or(fallback);
    let run = Run {
        text: &piece.draw,
        named,
        bold,
        italic,
        direction,
        kerning: false,
        ligatures: false,
        letter_spacing_pt: 0.0,
        missing: piece.missing,
    };
    page.measure_prefixes(faces, &run, size_pt)
}

/// The advance of each character across `pieces`, from each piece's own prefix advances.
pub(crate) fn prefix_widths_of(
    pieces: &[DrawPiece],
    mut widths: impl FnMut(&DrawPiece) -> Vec<f64>,
) -> Vec<f64> {
    let mut out = vec![0.0];
    let mut offset = 0.0;
    for piece in pieces {
        let piece_widths = widths(piece);
        let Some(&last) = piece_widths.last() else {
            continue;
        };
        for width in piece_widths.into_iter().skip(1) {
            out.push(offset + width);
        }
        offset += last;
    }
    out
}
