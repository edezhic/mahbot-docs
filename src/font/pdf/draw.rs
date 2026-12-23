//! One PDF page drawn with the face each of its characters needs.
//!
//! A renderer asks a resolver once per font and draws every code of that font with the one program it
//! answered, so a composite font the file does not embed is surveyed first — the index each of its
//! codes falls back to, and the statements the file's map makes for it — and then planned: which face
//! draws each of those statements. The page is drawn once per face the plan keeps, each pass stating
//! the face's own glyph at the index of every statement it owns and nothing at every other index, so a
//! statement this pass does not own leaves its picture alone. Every pass draws the same page, so the
//! passes are one picture: the page drawn with none of its surveyed text is the ground each pass's own
//! ink — the pixels it changed — is laid over, and a statement is drawn exactly in the pass that owns
//! it.
//!
//! A code whose map states several characters is a ligature or a sequence: the face that draws the
//! code is the one whose own layout forms those characters into one glyph, and its glyph is what the
//! page states at the code's index. A code no face forms into one glyph is named character by
//! character, because a glyph the file never stated must not appear on the page — and when a face
//! places every character but its layout would draw them as several, the page's losses say that one
//! position holds one glyph.
//!
//! The survey is also what names the characters nothing drew: a character is named when the glyph
//! drawn for it drew nothing — the face's missing glyph or an empty outline — never because another
//! font of the file could not be drawn, and a composite font's characters are named by the plan when
//! no face in the set draws them, or when a bound leaves them out. What the file's own program drew as
//! its own glyph is what the file meant, so a character it drew correctly is never named. A character
//! is named where no face held it, at the position where it was stated: the same character drawn
//! elsewhere on the page is not the position it was named at.
//!
//! Several codes of one font that reach one index — a `/CIDToGIDMap` aliasing CIDs to one glyph, or a
//! code whose map states a ligature beside one that states its prefix — carry one glyph there, and a
//! viewer shows it at every one of their positions. The statement the index is drawn from is the
//! fullest the chosen face can actually form into one glyph, in an order that does not depend on the
//! order the page draws the codes in; nothing at the index is named undrawn, and where the glyph
//! stands for statements other than the one it was drawn from, the page's notes say so. The same code
//! drawn twice is the same code drawn twice: it is charged the page's bound once, however many times
//! it is drawn.
//!
//! A code whose map states nothing records no statement, but its index is still one the page reaches:
//! a program's composite components start past every index any code falls back to, so a silent code
//! can never draw a piece of another glyph's outline.
//!
//! One shape the picture cannot follow exactly, stated rather than passed over: a CID-keyed CFF face
//! whose font states a `/CIDToGIDMap` stream maps its codes through the inverse of that stream, which
//! is not the index the survey reads — and `/CIDToGIDMap` belongs to `CIDFontType2`, so a CFF font
//! stating one is malformed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Mutex};

use hayro_current::hayro_interpret::font::{FontData, Glyph, GlyphId, GlyphRun, OutlineGlyph};
use hayro_current::hayro_interpret::hayro_cmap::BfString;
use hayro_current::hayro_interpret::util::TransformExt;
use hayro_current::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, WarningSinkFn, interpret_page,
};
use hayro_current::hayro_syntax::page::Page as PdfPage;
use hayro_current::kurbo::{BezPath, Rect};
use image::RgbaImage;

use super::super::Face;
use super::super::set::{Faces, Placing, Reached, Sequence};
use super::super::unicode::Undrawn;
use super::{Answers, Facts, synth, warnings::Warnings};

/// What one page's fonts say about the characters they draw.
#[derive(Default)]
pub(crate) struct Survey {
    /// What each composite font the file does not embed draws, by the name the renderer reports for
    /// it. A font whose codes state no character at all is present with no character.
    pub(crate) fonts: BTreeMap<String, Surveyed>,
}

impl Survey {
    /// The record for `name`, inserted when the page first asks about it.
    ///
    /// The borrowed name is looked up first, so the name is owned only when the page meets the font: a
    /// page of a hundred thousand codes allocates one string per font, not one per code. A font the
    /// page has already met costs two lookups — the existence test and the borrow — and a new one
    /// three, the insert between them, because the one-lookup `get_mut`-then-insert form needs a
    /// borrow the compiler cannot end before the insert.
    fn surveyed(&mut self, name: &str) -> &mut Surveyed {
        if !self.fonts.contains_key(name) {
            self.fonts.insert(name.to_owned(), Surveyed::default());
        }
        self.fonts
            .get_mut(name)
            .expect("the font was just recorded")
    }
}

/// One surveyed font: the distinct statements the file's map makes for the indices its page reaches,
/// and the highest index it reaches.
#[derive(Default)]
pub(crate) struct Surveyed {
    /// The distinct statements the file's map makes for each index a code of the page reaches: one
    /// character for a character, several for a ligature or a sequence. A set, so the record does not
    /// depend on the order the page draws its codes in; the plan orders them, fullest first, and asks
    /// each face for the first it can draw.
    ///
    /// A code the map states nothing for records no statement, so it spends none of the page's
    /// retained characters — and it still states its index in [`Surveyed::reach`], so a program's
    /// composite components start past it.
    pub(crate) statements: BTreeMap<u16, BTreeSet<Vec<char>>>,
    /// The highest index any code of the page reaches, silent ones included. A program's composite
    /// components start past it, so a code the file's map states nothing for can never draw a piece
    /// of another glyph's outline.
    pub(crate) reach: Option<u16>,
    /// The codes of this font the page has read, so a code drawn again costs the page nothing: what a
    /// page costs is the distinct codes it reads, not the number of sightings.
    pub(crate) codes: HashSet<u32>,
    /// How many characters no face holds the page draws a box for at each index: one for each
    /// character a drawn code states that is not a blank, so the page's note counts characters
    /// rather than indices and a blank no face maps is counted for nothing.
    pub(crate) draws: BTreeMap<u16, usize>,
    /// Whether the page's item bound stopped the record. A font the bound cut short draws nothing:
    /// every character it stated is named, including the ones read after the bound was reached, and
    /// the answer says the reader's own limit stopped it.
    pub(crate) truncated: bool,
}

impl Surveyed {
    /// Whether the file's map states no character for any code the page draws.
    fn states_nothing(&self) -> bool {
        self.statements.is_empty()
    }

    /// Whether this font's codes are drawn from its own map rather than by the face the file names:
    /// the record holds a statement the page draws, which the plan either draws or names, so a code
    /// must not fall to the renderer's own face while it does — or the page's bound stopped the
    /// record, which draws nothing of the font and names every character it read.
    ///
    /// A font whose record holds no statement at all, and which the bound did not stop — the map
    /// states none for the codes the page draws — is not answered here: its codes are glyph ids of
    /// the face the file names, and that face draws them. Blanking it would lose text the answer
    /// never named.
    fn surveys(&self) -> bool {
        self.truncated || !self.states_nothing()
    }

    /// The characters the file's map states for this font's codes.
    fn characters(&self) -> impl Iterator<Item = char> + '_ {
        self.statements.values().flatten().flatten().copied()
    }
}

/// What one pass of a page answers: the program each surveyed font is drawn with, and what the
/// answer says about it.
pub(crate) struct Pass {
    /// What the page's survey found: which fonts this pass answers for.
    survey: Arc<Survey>,
    /// The program each surveyed font this pass owns characters of is drawn with, by the name the
    /// renderer reports.
    programs: BTreeMap<String, FontData>,
    /// What the answer says about each surveyed font this pass draws.
    notes: BTreeMap<String, Note>,
    /// The program that draws nothing, for a surveyed font this pass owns no character of: a code it
    /// draws must not fall to the renderer's own face.
    blank: FontData,
}

impl Pass {
    /// Whether this pass answers for `name`, which is [`Surveyed::surveys`]' rule and not a second
    /// statement of it. A font it does not answer is drawn by the face the file names.
    pub(crate) fn surveys(&self, name: &str) -> bool {
        self.survey.fonts.get(name).is_some_and(Surveyed::surveys)
    }

    /// The program `name` is drawn with in this pass: its own, or the one that draws nothing.
    pub(crate) fn program(&self, name: &str) -> FontData {
        self.programs
            .get(name)
            .cloned()
            .unwrap_or_else(|| Arc::clone(&self.blank))
    }

    /// What the answer says about `name`, when this pass draws it.
    pub(crate) fn note(&self, name: &str) -> Option<&Note> {
        self.notes.get(name)
    }

    /// The page with none of its surveyed text: what a pass's own ink is measured against, because a
    /// pixel a pass changed is a pixel that pass drew.
    fn nothing(&self) -> Self {
        Self {
            survey: Arc::clone(&self.survey),
            programs: BTreeMap::new(),
            notes: BTreeMap::new(),
            blank: Arc::clone(&self.blank),
        }
    }
}

/// What the answer says about one surveyed font in one pass.
#[derive(Clone)]
pub(crate) struct Note {
    /// The family the program draws with.
    pub(crate) family: String,
    /// The name the file states for the font, which is what a note about it names.
    pub(crate) named: String,
    /// Whether the face is the one the file names, rather than a substitute.
    pub(crate) resolved: bool,
}

/// Survey one page: the index each code of its composite fonts falls back to, the characters the
/// file's map states for it, and the ones nothing drew.
///
/// The page is interpreted with a device that draws nothing. Its resolver answers the questions a
/// *simple* font asks — the faces a page view draws such a font in — so the glyph a survey judges is
/// the glyph the picture draws, and answers a composite font with a program that states no character
/// map, so what each of its codes falls back to is read from the renderer itself rather than assumed.
/// One page's failure is that page's, and the boundary is the caller's: the render arm plans and draws
/// the page inside one, and the reading's raster is inside one.
pub(crate) fn survey(
    page: &PdfPage<'_>,
    faces: &Arc<Faces>,
    declared: &Arc<Facts>,
    answers: &Arc<Mutex<Answers>>,
    undrawn: &mut Undrawn,
    warning_sink: Option<&WarningSinkFn>,
) -> Survey {
    let mut found = Gather {
        declared,
        undrawn,
        survey: Survey::default(),
        pairs: 0,
    };
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut settings = InterpreterSettings {
        font_resolver: super::survey_resolver(
            Arc::clone(faces),
            Arc::clone(declared),
            Arc::clone(answers),
        ),
        ..InterpreterSettings::default()
    };
    if let Some(sink) = warning_sink {
        settings.warning_sink = Arc::clone(sink);
    }
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        &cache,
        page.xref(),
        settings,
    );
    interpret_page(page, &mut context, &mut found);
    name_maps(&found.survey, declared, answers);
    found.survey
}

/// What the survey says about the maps it read: a font the page's item bound stopped before it read
/// the font's text, and a font whose stated map says nothing about the codes its pages draw.
///
/// The two are not the same defect. A map that states no character the page draws is the file's
/// silence, and a page drawn from it is boxes unless it is named. A font the bound cut short is this
/// reader's own limit: the answer says whose it was rather than blaming the file, and nothing of the
/// font is drawn, so no character it names appears at the position where it was stated.
fn name_maps(found: &Survey, declared: &Facts, answers: &Mutex<Answers>) {
    for (name, font) in &found.fonts {
        let Some(stated) = declared.stated(name) else {
            continue;
        };
        if font.truncated {
            super::record(answers, |answers| {
                answers.beyond_bound.insert(stated.name.clone());
            });
        } else if stated.to_unicode == Some(true) && font.states_nothing() {
            super::record(answers, |answers| {
                answers.map_silent.insert(stated.name.clone());
            });
        }
    }
}

/// The passes one page is drawn in: one per face it draws with, each carrying the program every
/// surveyed font is drawn with in that pass and what the answer says about it.
///
/// `placing` is the render's, not the page's: a face a document draws with is parsed once for the
/// document and its pool ranked once per script and style, however many pages ask, and the bytes it
/// holds are charged once for the document. The page's face choice spends its own
/// `items_max_per_page` on face tests and name scans — the survey that read the codes spent that
/// number once already, and the two are separate spends of the same bound — and keeps at most
/// `faces_per_page_max` faces, and the document at most `faces_retained_bytes_max` bytes of parsed
/// font files: asking a face whether it can draw a character is what drawing it costs, and resolving
/// a font's names is a scan of the set, so both are charged. The programs the passes build are bounded
/// by `program_glyphs_max`, because a program states one glyph per index the renderer falls back to
/// and one more for each component of a composite glyph it carries. A statement no face places is
/// drawn as the missing glyph of the first face that can be read — the box an editor shows, at that
/// glyph's own advance, or the engine's own box where the face states no missing glyph with an
/// outline — and its characters are named undrawn, so the picture and the answer agree. A blank no
/// face maps draws nothing, never a box.
/// A character a bound leaves out — past the test bound, past its face's own glyph bound, in a font
/// the survey's bound cut short, at an index the page's glyph bound does not reach, or in a face
/// whose file cannot be read — is named as undrawn too, and every pass draws nothing for it. A font the
/// survey's bound stopped, a font the page's font bound leaves out and a program that does not fit the
/// page's glyph bound are named as this reader's limit, with the characters they left out counted.
pub(crate) fn plan(
    faces: &Faces,
    placing: &mut Placing<'_>,
    declared: &Facts,
    survey: Arc<Survey>,
    undrawn: &mut Undrawn,
) -> Planned {
    let (chosen, mut losses) = names(placing, declared, &survey, undrawn);
    let (passes, notes, boxed) = build(faces, declared, survey, &chosen, undrawn, &mut losses);
    Planned {
        passes,
        notes,
        losses,
        boxed,
    }
}

/// What one planned page answers: the passes it is drawn in, what it stated beside the picture, and
/// what it could not draw because one index holds one glyph or a bound of this reader's left it out.
pub(crate) struct Planned {
    /// One pass per face the page draws with.
    pub(crate) passes: Vec<Arc<Pass>>,
    /// What the page states beside its picture: one glyph standing for several statements, and the
    /// count of places a report line's bound left out. The page's notes, never its losses.
    pub(crate) notes: Vec<String>,
    /// What the page could not draw: a position holding more text than one glyph holds, a face past
    /// the page's face bound, a program past its glyph budget or one no program can state, and the
    /// counts of each list a report line's bound left out. The page's own losses.
    pub(crate) losses: BTreeSet<String>,
    /// The boxes the page drew for characters no face places: counted once per glyph the page drew
    /// at an index that holds the missing glyph, so the count is of characters and not of indices.
    pub(crate) boxed: usize,
}

/// What one kept face of the page draws: the face itself, and the glyph it draws at each index of
/// each font.
pub(crate) struct Held {
    /// The face, parsed once for the page.
    face: Arc<Face>,
    /// By the name the renderer reports for the font, the glyph this face draws at each index.
    fonts: BTreeMap<String, BTreeMap<u16, u16>>,
    /// By the name the renderer reports for the font, the indices whose statements number more than
    /// one: places one glyph serves. The page notes them once its programs are built, because a face
    /// or a program a bound leaves out draws none of them.
    shared: BTreeMap<String, Vec<u16>>,
}

/// The characters each kept face draws, by the face: what one pass of the page is made of.
pub(crate) type Chosen = BTreeMap<usize, Held>;

/// Which face draws each statement of each surveyed font, at the index the renderer falls back to
/// for it, and the faces the page keeps — naming every character no face draws and every one a bound
/// leaves out, and giving a statement no face places the missing glyph of the first face that can be
/// read so the page draws the box an editor shows.
///
/// The rules are the module's: which statement an index several codes reach is drawn from, what is
/// named where no face held a character, and the one shape an index cannot hold. This function
/// applies them to one page's survey and answers the faces it keeps and the page's losses. The notes
/// that say what a drawn glyph stands for are [`build`]'s, because only a face whose program is built
/// draws them.
///
/// A page the picture budget gives no picture is named by this alone, because a character nothing can
/// draw is a fact about the document rather than about the page's picture. Its programs are not built:
/// the bound that leaves a character out of a program is about a picture this page will not have.
pub(crate) fn names(
    placing: &mut Placing<'_>,
    declared: &Facts,
    survey: &Survey,
    undrawn: &mut Undrawn,
) -> (Chosen, BTreeSet<String>) {
    let marks = &crate::vocabulary::vocabulary().marks;
    let render = &crate::vocabulary::vocabulary().render;
    let bound = render.faces_per_page_max;
    // The page's face choice spends its own item bound — the survey that read the codes spent the same
    // number once already — on face tests and on the scans a font's names cost.
    let mut work = render.items_max_per_page;
    let mut chosen: Chosen = BTreeMap::new();
    let mut losses = BTreeSet::new();
    // The one-index positions this page cannot draw, each with the font it belongs to: the first
    // `report_names_max` are stated and the rest counted with their fonts named beside the count, so
    // the reader can tell which text is missing. A position is stated once however many of a font's
    // indices state the same characters.
    let mut one_index: Vec<(String, String)> = Vec::new();
    let mut one_index_seen = BTreeSet::new();
    for (name, font) in &survey.fonts {
        // A font the page's bound cut short draws nothing: the characters the record kept are named
        // with the ones it never saw, and the answer says the reader's limit stopped it.
        if font.truncated {
            undrawn.extend(font.characters());
            continue;
        }
        let stated = declared.stated(name);
        let (bold, italic) = stated.map_or((false, false), |stated| (stated.bold, stated.italic));
        // The font's name as the answer states it, folded once: a newline or a control character
        // inside one must not forge a line of the report.
        let flat = crate::support::sentence_value(name.clone());
        // The faces the document's names for this font resolve to, resolved once for the font: every
        // character of it walks the same list, and the scan of the set that resolves them is charged
        // to the page's bound like a face test.
        let named: Vec<usize> = stated.filter(|_| work > 0).map_or_else(Vec::new, |stated| {
            let names: Vec<&str> = [Some(stated.name.as_str()), stated.family.as_deref()]
                .into_iter()
                .flatten()
                .collect();
            let (candidates, asked) = placing.named(&names, bold, italic);
            work = work.saturating_sub(asked);
            candidates
        });
        // The statements of each index the font's codes reach: drawn where a face can form one, and
        // named where none can.
        for (&at, statements) in &font.statements {
            // Two cases name the characters rather than placing them: the page's bound is spent, and
            // the renderer falls back to the missing glyph at index zero, whatever the program states.
            if work == 0 || at == 0 {
                undrawn.extend(statements.iter().flatten().copied());
                continue;
            }
            let (drawn, several) = choose(placing, statements, &named, bold, italic, &mut work);
            // A statement that needs more than one glyph is the page's loss rather than the file's
            // silence: one position holds one glyph.
            if let Some(several) = several {
                let line = marks.format(
                    "render_face_one_index",
                    &[("named", &flat), ("characters", &statement_text(several))],
                );
                if one_index_seen.insert(line.clone()) {
                    one_index.push((line, flat.clone()));
                }
            }
            // Nothing a face places is drawn as the face's missing glyph — a box — and the characters
            // the index states are named; an index nothing drew for is named the same way.
            let Some(Reached { face, held, glyph }) = drawn else {
                undrawn.extend(statements.iter().flatten().copied());
                continue;
            };
            if glyph == 0 {
                undrawn.extend(statements.iter().flatten().copied());
            }
            let held = chosen.entry(face).or_insert_with(|| Held {
                face: held,
                fonts: BTreeMap::new(),
                shared: BTreeMap::new(),
            });
            held.fonts
                .entry(name.clone())
                .or_default()
                .insert(at, glyph);
            // The glyph is shown at every position the index is reached from: where the index states
            // more than the statement it was drawn from, [`build`] notes the place once the face's
            // program is built, because a face or a program a bound leaves out draws none of them.
            if statements.len() > 1 {
                held.shared.entry(name.clone()).or_default().push(at);
            }
        }
    }
    losses.extend(counted(
        one_index,
        render.report_names_max,
        "render_face_one_index_more",
        "fonts",
    ));
    // The faces the page keeps, by how many characters each draws and then by the set's own order, so
    // the same faces draw the same picture whatever order the page states its fonts in. A face past
    // the bound is named by the characters it would have drawn.
    let mut ranked: Vec<(usize, usize)> = chosen
        .iter()
        .map(|(&face, held)| {
            let drawn = held.fonts.values().map(BTreeMap::len).sum();
            (face, drawn)
        })
        .collect();
    ranked.sort_by(|(left, drawn), (right, other)| other.cmp(drawn).then(left.cmp(right)));
    ranked.truncate(bound);
    let kept: BTreeSet<usize> = ranked.into_iter().map(|(face, _)| face).collect();
    let dropped = chosen.len().saturating_sub(kept.len());
    chosen.retain(|face, held| {
        if kept.contains(face) {
            return true;
        }
        for (name, owned) in &held.fonts {
            for &at in owned.keys() {
                name_characters(survey, name, at, undrawn);
            }
        }
        false
    });
    // A face past the bound is not drawn, and its characters are named: the page says this reader's
    // own limit left it out rather than leaving the text silently missing.
    if dropped > 0 {
        losses.insert(marks.format(
            "render_faces_truncated",
            &[("count", &dropped.to_string()), ("max", &bound.to_string())],
        ));
    }
    (chosen, losses)
}

/// What one index's statements are drawn from: the face and glyph the page draws, and the first
/// statement a face places but does not form into one glyph, which one position cannot hold.
///
/// The fullest statement first, then by its characters, so the same file draws the same picture
/// whatever order its page states the codes in; the walk stops when the page's face-choice bound is
/// spent.
fn choose<'s>(
    placing: &mut Placing<'_>,
    statements: &'s BTreeSet<Vec<char>>,
    named: &[usize],
    bold: bool,
    italic: bool,
    work: &mut usize,
) -> (Option<Reached>, Option<&'s Vec<char>>) {
    let mut ordered: Vec<&Vec<char>> = statements.iter().collect();
    ordered.sort_by(|one, other| other.len().cmp(&one.len()).then_with(|| one.cmp(other)));
    let mut several = None;
    let mut missing = None;
    for statement in ordered {
        let (placed, needs_several, asked) = if statement.len() == 1 {
            let (placed, asked) = placing.place(statement[0], named, bold, italic);
            (placed, false, asked)
        } else {
            match placing.place_sequence(statement, named, bold, italic) {
                (Sequence::One(reached), asked) => (Some(reached), false, asked),
                (Sequence::Several, asked) => (None, true, asked),
                (Sequence::None, asked) => (None, false, asked),
            }
        };
        *work = work.saturating_sub(asked);
        if let Some(reached) = placed {
            // A missing glyph is the box a face draws for a statement none places: preferred only
            // where no other statement at this index draws something of its own. A blank no face
            // maps draws nothing — never a box — so it is no placement at all.
            if reached.glyph != 0 {
                return (Some(reached), several);
            }
            if missing.is_none()
                && statement
                    .iter()
                    .any(|character| !crate::font::blank(reached.glyph, *character))
            {
                missing = Some(reached);
            }
        } else if needs_several && several.is_none() {
            several = Some(statement);
        }
        if *work == 0 {
            break;
        }
    }
    (missing, several)
}

/// One statement as the answer states it: its characters, one line, never a forged report line.
fn statement_text(statement: &[char]) -> String {
    crate::support::sentence_value(statement.iter().collect())
}

/// The statements that share one glyph, as one line: each stated, up to `report_names_max`, with the
/// rest counted by the mark the answer already uses for a list it does not print whole.
fn shared_text(statements: &BTreeSet<Vec<char>>) -> String {
    listed(
        statements
            .iter()
            .map(|statement| statement_text(statement))
            .collect(),
    )
}

/// The names a list states, up to `report_names_max`, with the rest counted the same way. Every name
/// is flattened by its caller, so a newline in a document's font name cannot forge a line here.
fn name_list(names: &BTreeSet<String>) -> String {
    listed(names.iter().cloned().collect())
}

/// A list of names the answer prints, bounded by `report_names_max`, with the rest counted by
/// `render_names_more`.
fn listed(items: Vec<String>) -> String {
    let max = crate::vocabulary::vocabulary().render.report_names_max;
    let (kept, rest) = crate::support::capped(items, max);
    let mut text = kept.join(", ");
    if !rest.is_empty() {
        let count = rest.len().to_string();
        text.push_str(
            &crate::vocabulary::vocabulary()
                .marks
                .format("render_names_more", &[("count", &count)]),
        );
    }
    text
}

/// The first `max` of `(line, name)` pairs, and one line counting the rest with the names it left out:
/// a crafted document cannot grow a report without bound, and the reader learns which fonts or faces
/// the report omitted. A list whose lines carry no name of their own is bounded by
/// [`crate::support::capped`] instead, which counts without naming.
pub(crate) fn counted(
    items: Vec<(String, String)>,
    max: usize,
    mark: &str,
    key: &str,
) -> Vec<String> {
    let (kept, omitted) = crate::support::capped(items, max);
    let mut lines: Vec<String> = kept.into_iter().map(|(line, _)| line).collect();
    if !omitted.is_empty() {
        let count = omitted.len();
        let names: BTreeSet<String> = omitted.into_iter().map(|(_, name)| name).collect();
        lines.push(crate::vocabulary::vocabulary().marks.format(
            mark,
            &[
                ("count", &count.to_string()),
                ("s", crate::support::plural(count)),
                (key, &name_list(&names)),
            ],
        ));
    }
    lines
}

/// Name the characters the file's map states for `name`'s index `at`: what the answer says about a
/// character the page does not draw.
fn name_characters(survey: &Survey, name: &str, at: u16, undrawn: &mut Undrawn) {
    if let Some(statements) = survey
        .fonts
        .get(name)
        .and_then(|font| font.statements.get(&at))
    {
        undrawn.extend(statements.iter().flatten().copied());
    }
}

/// Why a face's outlines cannot be stated in a program at all: the fields a program states them in are
/// too small for them.
const UNSTATABLE: &str = "its outlines do not fit the fields a program states them in";

/// The passes a planned page is drawn in, and what the page notes about the glyphs it draws: one per
/// kept face, each carrying the program every surveyed font is drawn with in that pass.
///
/// A program states one glyph per index the page's codes fall back to, and one more for each component
/// of a composite glyph it carries, so the page's own glyph bound is spent on what the program really
/// states: a font whose program does not fit the remainder is named as this reader's limit rather than
/// drawn from a program that was cut short, and a face whose outlines cannot be stated in a program at
/// all is named with the font it leaves out. Both are named per program, because one font's text can be
/// split across faces and the program that fits draws the rest.
fn build(
    faces: &Faces,
    declared: &Facts,
    survey: Arc<Survey>,
    chosen: &Chosen,
    undrawn: &mut Undrawn,
    losses: &mut BTreeSet<String>,
) -> (Vec<Arc<Pass>>, Vec<String>, usize) {
    let marks = &crate::vocabulary::vocabulary().marks;
    let render = &crate::vocabulary::vocabulary().render;
    let blank = super::blank();
    let mut glyphs = render.program_glyphs_max;
    let mut passes: Vec<Arc<Pass>> = Vec::new();
    let mut boxed = 0_usize;
    // The places one glyph serves, and the programs this reader could not state: each list is bounded
    // by `report_names_max` and the rest counted, so a crafted page cannot grow the answer without
    // bound. A line is stated once, and a place or program it already states is not counted again.
    let mut shared: Vec<(String, String)> = Vec::new();
    let mut shared_seen = BTreeSet::new();
    let mut unstated: Vec<(String, String)> = Vec::new();
    let mut unstated_seen = BTreeSet::new();
    for (&face, held) in chosen {
        let mut programs = BTreeMap::new();
        let mut held_notes = BTreeMap::new();
        let face_name = crate::support::sentence_value(faces.name(face).to_owned());
        for (name, owned) in &held.fonts {
            let flat = crate::support::sentence_value(name.clone());
            let reach = survey
                .fonts
                .get(name)
                .and_then(|font| font.reach)
                .map_or(0, |reach| usize::from(reach) + 1);
            let (program, used) = match synth::program(&held.face, owned, reach, glyphs) {
                Ok(program) => program,
                Err(reason) => {
                    // A program the reader cannot state draws nothing for the characters this pass
                    // owns, so they are named: the picture and the answer agree.
                    for &at in owned.keys() {
                        name_characters(&survey, name, at, undrawn);
                    }
                    let line = match reason {
                        synth::Program::BeyondBound => marks.format(
                            "render_face_program_beyond_bound",
                            &[
                                ("named", &flat),
                                ("face", &face_name),
                                ("max", &glyphs.to_string()),
                            ],
                        ),
                        synth::Program::Unstatable => marks.format(
                            "render_face_program_unstatable",
                            &[
                                ("named", &flat),
                                ("face", &face_name),
                                ("reason", UNSTATABLE),
                            ],
                        ),
                    };
                    if unstated_seen.insert(line.clone()) {
                        unstated.push((line, flat.clone()));
                    }
                    continue;
                }
            };
            glyphs -= used;
            // A glyph of zero is the missing glyph — the face's own box, or the engine's box the
            // program states in its place: the page draws one box for every character the program
            // holds it for at every position the index is reached from.
            let draws = survey.fonts.get(name).map(|font| &font.draws);
            for (at, _) in owned.iter().filter(|(_, glyph)| **glyph == 0) {
                boxed += draws.and_then(|draws| draws.get(at)).copied().unwrap_or(0);
            }
            programs.insert(name.clone(), super::container(Arc::from(program)));
            let stated = declared.stated(name);
            let named = stated.map_or_else(|| name.clone(), |stated| stated.name.clone());
            held_notes.insert(
                name.clone(),
                Note {
                    family: face_name.clone(),
                    resolved: faces.drew_named(face, &named),
                    named,
                },
            );
            // The glyph the index is drawn from stands for the other statements at every position
            // the index is reached from: the page says so, once per place a report line names. A face
            // or a program a bound leaves out never reaches this point, so the note never claims a
            // glyph the picture does not show.
            if let Some(places) = held.shared.get(name) {
                for &at in places {
                    let statements = &survey.fonts[name].statements[&at];
                    let line = marks.format(
                        "render_face_one_glyph",
                        &[("named", &flat), ("statements", &shared_text(statements))],
                    );
                    if shared_seen.insert(line.clone()) {
                        shared.push((line, flat.clone()));
                    }
                }
            }
        }
        passes.push(Arc::new(Pass {
            survey: Arc::clone(&survey),
            programs,
            notes: held_notes,
            blank: Arc::clone(&blank),
        }));
    }
    let max = render.report_names_max;
    let notes = counted(shared, max, "render_face_one_glyph_more", "fonts");
    losses.extend(counted(unstated, max, "render_programs_more", "fonts"));
    // A page whose surveyed text no pass could draw is still drawn in a pass, so that no character the
    // survey read falls to the renderer's own face: the program that draws nothing answers every font
    // the survey answered for.
    if passes.is_empty() && survey.fonts.values().any(Surveyed::surveys) {
        passes.push(Arc::new(Pass {
            survey,
            programs: BTreeMap::new(),
            notes: BTreeMap::new(),
            blank,
        }));
    }
    (passes, notes, boxed)
}

/// One page drawn in `passes`, or the page as it is when nothing is surveyed.
///
/// Every pass draws the whole page, so a page drawn in more than one is drawn once with none of its
/// surveyed text as well: a pixel a pass changed is a pixel that pass drew, and each pass's own ink is
/// laid over that ground. A glyph a pass draws therefore shows in the colour it was drawn, and a
/// background a pass that drew nothing laid down does not erase it. One pass is the common case: a
/// page whose composite fonts are drawn in one face costs one picture, as any other page does.
#[expect(
    clippy::too_many_arguments,
    reason = "one page's picture: the page, its passes, the scale, the faces, the declared facts and answers, and the warnings to merge"
)]
pub(crate) fn picture(
    page: &PdfPage<'_>,
    passes: &[Arc<Pass>],
    long_side: f32,
    max_scale: f32,
    faces: &Arc<Faces>,
    declared: &Arc<Facts>,
    answers: &Arc<Mutex<Answers>>,
    warnings: &mut Warnings,
) -> Option<RgbaImage> {
    let mut draw = |pass: Option<Arc<Pass>>| -> Option<RgbaImage> {
        let fonts = super::resolver(
            Arc::clone(faces),
            Arc::clone(declared),
            Arc::clone(answers),
            pass,
        );
        warnings.interpretation(|sink| {
            crate::reading::render_page_image_with(page, long_side, max_scale, &fonts, Some(sink))
        })
    };
    match passes {
        [] => draw(None),
        [only] => draw(Some(Arc::clone(only))),
        [first, ..] => {
            let base = draw(Some(Arc::new(first.nothing())))?;
            let mut picture = base.clone();
            for pass in passes {
                // A pass that produced no picture is the page's failure, not a pass to leave out: a
                // page is never returned missing one face's ink with nothing said.
                let image = draw(Some(Arc::clone(pass)))?;
                // The pixels this pass changed are the ones it drew, so its ink is laid over the page
                // and the ink of the passes before it: a glyph shows in the colour it was drawn, and
                // the background this pass laid down where it drew nothing is not ink.
                for ((kept, drawn), ground) in picture
                    .as_mut()
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(image.as_raw().as_chunks::<4>().0)
                    .zip(base.as_raw().as_chunks::<4>().0)
                {
                    if drawn != ground {
                        kept.copy_from_slice(drawn);
                    }
                }
            }
            Some(picture)
        }
    }
}

/// One page drawn with the face each of its characters needs.
///
/// This is the whole of the page view's face choice for one page: the survey, the plan and the
/// picture the passes make, with the findings the plan raised about it — what a glyph it drew stands
/// for, what a bound of this reader's left out, and the missing-glyph boxes it drew. The questions
/// the page's fonts ask are answered into `answers`; the characters nothing drew are folded into the
/// caller's [`Undrawn`].
pub(crate) fn page_picture(
    page: &PdfPage<'_>,
    long_side: f32,
    max_scale: f32,
    faces: &Arc<Faces>,
    declared: &Arc<Facts>,
    answers: &Arc<Mutex<Answers>>,
    undrawn: &mut Undrawn,
) -> Option<(RgbaImage, Vec<String>)> {
    // A file that embeds every composite font it states has nothing to survey: every page draws with
    // the programs the file carries.
    let planned = declared.surveys().then(|| {
        let survey = Arc::new(survey(page, faces, declared, answers, undrawn, None));
        let mut placing = Placing::new(faces);
        plan(faces, &mut placing, declared, survey, undrawn)
    });
    let mut warnings = Warnings::default();
    let picture = picture(
        page,
        planned.as_ref().map_or(&[], |planned| &planned.passes),
        long_side,
        max_scale,
        faces,
        declared,
        answers,
        &mut warnings,
    )?;
    let mut findings = Vec::new();
    if let Some(planned) = planned {
        findings.extend(planned.notes);
        findings.extend(planned.losses);
        // The page states the boxes it drew, as the renderer's page does: one for each character no
        // face drew.
        findings.extend(crate::vocabulary::boxes_note(planned.boxed));
    }
    Some((picture, findings))
}

/// A device that draws nothing and records what each font's codes stand for.
struct Gather<'a> {
    /// What the file states about its own fonts.
    declared: &'a Facts,
    /// The characters nothing drew, folded into the caller's own.
    undrawn: &'a mut Undrawn,
    /// What the page's composite fonts draw, by the name the renderer reports.
    survey: Survey,
    /// How many items of the page's bound the record has spent: one for each composite font it
    /// surveys, one for each distinct code it reads and one for each character a statement retains
    /// past its first. A font the bound stops is still recorded — as one it stopped — so the survey
    /// grows with the file's fonts, but never with its codes.
    pairs: usize,
}

impl Gather<'_> {
    /// Charge the page's bound for `name`, the first time the page draws a code of it.
    ///
    /// The survey's own bound is one number, spent by a composite font as it is by a code the record
    /// reads, so a page naming a great many fonts and a page drawing a great many codes cost the same.
    /// A font past it is not surveyed: it draws nothing, every character it states is named, and the
    /// answer says the reader's own limit left it out.
    fn surveying(&mut self, name: &str) {
        if self.survey.fonts.contains_key(name) {
            return;
        }
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        if self.pairs >= bound {
            // The font is recorded as one the bound stopped, so no pass draws a character of it and
            // the answer names the reader's limit rather than the file's silence.
            self.survey.fonts.insert(
                name.to_owned(),
                Surveyed {
                    truncated: true,
                    ..Surveyed::default()
                },
            );
            return;
        }
        self.pairs += 1;
    }

    /// Record that one code of `name` — the file's own `code` — falls back to `at` and states
    /// `characters`, charging the page's item bound.
    ///
    /// The bound is charged before the work: one item for each *distinct* code the record reads and
    /// one for each character a statement retains past its first. A code drawn a thousand times is one
    /// code: it states what it stated the first time, and the page draws it at every position without
    /// spending the bound again. Two of the font's codes reaching one index are two codes, and each is
    /// charged, because each is a statement the page must read. A code past the bound is named and the
    /// font is marked truncated, so no pass may draw the characters the record did keep — a character
    /// the answer names must not appear at the position where it was stated — and every character read
    /// after that is named too, rather than dropped in silence.
    ///
    /// The same code drawn twice states the same characters, so nothing is retained twice. Two of the
    /// font's codes stating different statements and reaching one index — a font with a
    /// `/CIDToGIDMap` of its own, or a code whose map states a ligature — are both kept, and the plan
    /// draws the index from the fullest statement the chosen face can form into one glyph. A code the
    /// map states nothing for retains no statement, but its index is still recorded: a program's
    /// composite components start past every index the page's codes reach, so a silent code can never
    /// draw a piece of another glyph's outline.
    fn record(
        &mut self,
        name: &str,
        at: u16,
        code: u32,
        characters: impl IntoIterator<Item = char>,
    ) {
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        let Self {
            survey,
            undrawn,
            pairs,
            ..
        } = self;
        // A page asks about one font once per glyph, so the record is looked up by name and only a
        // font the page has not met is owned.
        let font = survey.surveyed(name);
        let statement: Vec<char> = characters.into_iter().collect();
        // The bound has already stopped this font's record: nothing more of it is drawn, and every
        // character it states is named rather than dropped.
        if font.truncated {
            undrawn.extend(statement);
            return;
        }
        // The characters the page draws a box for at this position are counted at every occurrence
        // of a code that falls back to it, one for each character of the code's statement that is
        // not a blank: the page's note counts drawn boxes, not distinct codes, and a blank no face
        // maps is counted for nothing.
        let boxed = statement
            .iter()
            .filter(|character| !crate::font::blank(0, **character))
            .count();
        if boxed > 0 {
            *font.draws.entry(at).or_default() += boxed;
        }
        // The index is a fact about the code, silent or not: a program's components start past every
        // index the page's codes reach.
        font.reach = Some(font.reach.map_or(at, |reach| reach.max(at)));
        // The same code drawn again is the same code: it costs the page nothing, and it states what
        // it stated the first time.
        if !font.codes.insert(code) {
            return;
        }
        if *pairs >= bound {
            font.truncated = true;
            undrawn.extend(statement);
            return;
        }
        *pairs += 1;
        // The file's map states no character for the code: nothing is retained, and the index is
        // still the one a program's components start past.
        if statement.is_empty() {
            return;
        }
        if font
            .statements
            .get(&at)
            .is_some_and(|statements| statements.contains(&statement))
        {
            return;
        }
        // A statement retains a character for each past its first, and one the bound cannot hold
        // stops the font: a statement drawn in part would stand for characters the file did not state.
        let retain = statement.len() - 1;
        if pairs.saturating_add(retain) > bound {
            font.truncated = true;
            undrawn.extend(statement);
            return;
        }
        *pairs += retain;
        font.statements.entry(at).or_default().insert(statement);
    }
}

/// The characters the file's own map says a code stands for: one, or the string a ligature's code
/// names.
enum Mapped {
    None,
    One(char),
    Text(String),
}

impl Mapped {
    /// The characters, in order, read without collecting them: a page of a hundred thousand codes
    /// asks this once per code.
    fn characters(&self) -> impl Iterator<Item = char> + '_ {
        let (first, text) = match self {
            Self::None => (None, ""),
            Self::One(character) => (Some(*character), ""),
            Self::Text(text) => (None, text.as_str()),
        };
        first.into_iter().chain(text.chars())
    }
}

fn mapped(outline: &OutlineGlyph) -> Mapped {
    match outline.as_unicode() {
        Some(BfString::Char(character)) => Mapped::One(character),
        Some(BfString::String(text)) => Mapped::Text(text),
        None => Mapped::None,
    }
}

/// Whether the glyph the renderer drew for a code drew nothing: the face's own missing glyph, or a
/// glyph whose outline is empty — a code the program has no glyph for is one of those, because a
/// composite font's code names a glyph id and an id past the program's own draws nothing.
fn drew_nothing(outline: &OutlineGlyph) -> bool {
    outline.glyph_id() == GlyphId::NOTDEF || outline.outline().is_empty()
}

impl Device<'_> for Gather<'_> {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, _: DrawProps<'_>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        let name = run.glyphs().iter().find_map(|glyph| match &**glyph {
            Glyph::Outline(outline) => outline.font_data().and_then(|data| data.postscript_name),
            Glyph::Type3(_) => None,
        });
        // The file's own program drew it: what it drew is what the file meant. A character it drew as
        // its own missing glyph is one it could not draw, and that is the only thing named of it.
        if let Some(name) = &name
            && self.declared.owns(name)
        {
            for glyph in run.glyphs() {
                let Glyph::Outline(outline) = &**glyph else {
                    continue;
                };
                if !drew_nothing(outline) {
                    continue;
                }
                for character in mapped(outline).characters() {
                    self.undrawn.insert(character);
                }
            }
            return;
        }
        // A composite font the file does not embed: what each of its codes stands for, and where the
        // renderer falls back to for it, is kept for the plan, which is where the face that draws it
        // is known. The page's own item bound caps how many fonts and how many codes are surveyed, and
        // a character it leaves out is named: a file stating a million codes costs the page its bound,
        // not the process its memory. Each code is recorded as it is read, so the bound is charged
        // before the run's own allocation rather than after it.
        if let Some(name) = name
            && self
                .declared
                .stated(&name)
                .is_some_and(|stated| stated.composite)
        {
            // A font the page's bound leaves out is surveyed as one it stopped: nothing of it is drawn
            // and every character it states is named, rather than drawn as the file names it with
            // nothing said about the limit.
            self.surveying(&name);
            for glyph in run.glyphs() {
                let Glyph::Outline(outline) = &**glyph else {
                    continue;
                };
                let characters = mapped(outline);
                // The renderer's fallback states a glyph id of a `u16`, and a program cannot state
                // more. An id that does not fit is one no pass can draw at, so the characters are
                // named rather than drawn where the file did not put them.
                let Some(at) = u16::try_from(outline.glyph_id().to_u32()).ok() else {
                    self.undrawn.extend(characters.characters());
                    continue;
                };
                self.record(&name, at, outline.char_code(), characters.characters());
            }
            return;
        }
        // Any other program: the glyph it drew says whether it drew anything, and a character it drew
        // as its missing glyph is one it could not draw.
        for glyph in run.glyphs() {
            let Glyph::Outline(outline) = &**glyph else {
                continue;
            };
            if !drew_nothing(outline) {
                continue;
            }
            for character in mapped(outline).characters() {
                self.undrawn.insert(character);
            }
        }
    }

    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::{Chosen, Facts, Gather, Held, Planned, Survey, Surveyed, build, name_maps, plan};
    use crate::font::pdf::Answers;
    use crate::font::set::{Faces, Placing};
    use crate::font::unicode::Undrawn;
    use crate::test_support::font::{Builder, SQUARE_OUTLINE};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, Mutex};

    /// A page drawn in its own render: one page is one render for these tests, so the faces it parses
    /// are its own.
    fn plan_page(faces: &Faces, declared: &Facts, found: Survey, undrawn: &mut Undrawn) -> Planned {
        let mut placing = Placing::new(faces);
        plan(
            faces,
            &mut placing,
            declared,
            std::sync::Arc::new(found),
            undrawn,
        )
    }

    /// The statements a survey holds, as the record builds them.
    fn statements(entries: &[(u16, &[&str])]) -> BTreeMap<u16, BTreeSet<Vec<char>>> {
        entries
            .iter()
            .map(|(at, statements)| {
                (
                    *at,
                    statements
                        .iter()
                        .map(|statement| statement.chars().collect())
                        .collect(),
                )
            })
            .collect()
    }

    /// A page whose composite fonts draw `characters` characters each, one per code from the first
    /// index on.
    fn survey(fonts: usize, characters: usize) -> Survey {
        let mut found = Survey::default();
        for font in 0..fonts {
            let statements: BTreeMap<u16, BTreeSet<Vec<char>>> = (0..characters)
                .map(|at| {
                    let code = 0x4E00 + u32::try_from(font * characters + at).expect("a code");
                    // The surrogate block states no character, and a page may draw every scalar
                    // value: the codes past it start where the block ends.
                    let code = if code >= 0xD800 { code + 0x800 } else { code };
                    let at = u16::try_from(at + 1).expect("an index");
                    let character = char::from_u32(code).expect("a Han character");
                    (at, BTreeSet::from([vec![character]]))
                })
                .collect();
            found.fonts.insert(
                format!("Fixture {font}"),
                Surveyed {
                    draws: statements.keys().map(|at| (*at, 1)).collect(),
                    statements,
                    reach: u16::try_from(characters).ok(),
                    ..Surveyed::default()
                },
            );
        }
        found
    }

    #[test]
    fn a_code_drawn_twice_is_charged_once_and_keeps_its_statement() {
        // A page costs the distinct codes it reads and the characters it retains, not the number of
        // sightings: the same code drawn again states what it stated the first time and spends
        // nothing. Two different codes reaching one index are two codes, and both statements are
        // kept, because the index shows one glyph at both positions.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        gather.record("Fixture", 1, 1, ['\u{4E2D}']);
        gather.record("Fixture", 1, 1, ['\u{4E2D}']);
        gather.record("Fixture", 2, 2, ['\u{4E2D}']);
        gather.record("Fixture", 2, 3, ['\u{6587}']);
        let font = &gather.survey.fonts["Fixture"];
        assert_eq!(
            font.statements[&1],
            BTreeSet::from([vec!['\u{4E2D}']]),
            "the code drawn twice states one character once"
        );
        assert_eq!(
            font.statements[&2],
            BTreeSet::from([vec!['\u{4E2D}'], vec!['\u{6587}']]),
            "two codes reaching one index state both their characters"
        );
        assert_eq!(
            gather.pairs, 3,
            "the page pays for the three distinct codes it reads, not the four sightings"
        );
        assert!(!font.truncated, "a repeated code never reaches the bound");
        assert!(undrawn.take().0.is_empty(), "nothing is named");
    }

    #[test]
    fn a_code_drawn_past_the_item_bound_still_draws() {
        // One code drawn more times than the page may read is one code: the bound counts what the
        // page reads, not how often it reads it, so the font is not stopped and its character is
        // drawn at every position.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        for _ in 0..=bound * 2 {
            gather.record("Fixture", 1, 7, ['\u{4E2D}']);
        }
        let font = &gather.survey.fonts["Fixture"];
        assert_eq!(gather.pairs, 1, "one distinct code is one item");
        assert!(!font.truncated, "and the bound never stopped the font");
        assert_eq!(font.statements[&1], BTreeSet::from([vec!['\u{4E2D}']]));
        assert!(undrawn.take().0.is_empty(), "nothing is named");
    }

    #[test]
    fn a_font_the_page_bound_stopped_is_named_as_this_readers_limit() {
        // A font whose record the page's item bound cut short is not a font whose map states nothing:
        // this reader stopped, and the answer says whose limit it was. A font the bound did not stop,
        // and which states no character for the codes the page draws, is the file's own silence.
        let declared = crate::font::pdf::tests::composites(2);
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture 0".to_owned(),
            Surveyed {
                truncated: true,
                ..Surveyed::default()
            },
        );
        found
            .fonts
            .insert("Fixture 1".to_owned(), Surveyed::default());
        assert!(
            found.fonts["Fixture 0"].surveys(),
            "a font the bound stopped is answered with the program that draws nothing"
        );
        let answers = Arc::new(Mutex::new(Answers::default()));
        name_maps(&found, &declared, &answers);
        let marks = &crate::vocabulary::vocabulary().marks;
        let bound = crate::vocabulary::vocabulary()
            .render
            .items_max_per_page
            .to_string();
        let lines = answers.lock().expect("the answers").lines(&declared);
        assert!(
            lines.contains(&marks.format(
                "render_face_text_beyond_bound",
                &[("named", "Fixture 0"), ("max", &bound)]
            )),
            "the reader's own limit is what the answer prints: {lines:?}"
        );
        assert!(
            lines.contains(&marks.format("render_face_map_silent", &[("named", "Fixture 1")])),
            "and the file's silence is a different sentence: {lines:?}"
        );
        assert_eq!(lines.len(), 2, "one sentence per font: {lines:?}");
    }

    #[test]
    fn a_font_the_bound_stopped_names_every_character_it_states() {
        // A font the bound stopped draws nothing, and the characters read after the bound was reached
        // are named with the ones it kept: nothing is dropped in silence. The answer counts them.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        // One character per code, so the bound is reached after `bound` codes: each costs one item.
        for at in 0..=bound {
            let code = 0x4E00 + u32::try_from(at).expect("an offset");
            let code = if code >= 0xD800 { code + 0x800 } else { code };
            let font = format!("Fixture {}", at / 0x1_0000);
            let index = u16::try_from(at % 0x1_0000).expect("an index");
            gather.record(
                &font,
                index,
                u32::try_from(at).expect("a code"),
                vec![char::from_u32(code).expect("a Han character")],
            );
        }
        assert_eq!(gather.pairs, bound, "the page costs its bound");
        assert!(
            gather.survey.fonts.values().any(|font| font.truncated),
            "and the record says it stopped there"
        );
        // The code past the bound is named, and so is every code read after it.
        let (listed, beyond) = gather.undrawn.take();
        assert_eq!(listed.len() + beyond, 1, "the code past the bound is named");
        gather.record("Fixture 1", 1, 999_999, ['\u{6587}']);
        let (listed, beyond) = gather.undrawn.take();
        assert_eq!(
            listed.len() + beyond,
            1,
            "a later code's character is named rather than dropped: {listed:?}"
        );
    }

    #[test]
    fn a_font_the_survey_cut_short_draws_nothing() {
        // A font whose map states more characters than the page may read is named character by
        // character, and no pass draws any of them: the face that could draw them must not, because a
        // character the answer names must not appear at the position where it was stated.
        let characters: BTreeSet<char> = ['\u{4E2D}', '\u{6587}'].into_iter().collect();
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Short".to_owned(),
            Surveyed {
                statements: statements(&[(1, &["\u{4E2D}"]), (2, &["\u{6587}"])]),
                reach: Some(2),
                truncated: true,
                ..Surveyed::default()
            },
        );
        let mut builder = Builder::new("Fixture Every")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE);
        for character in &characters {
            builder = builder.wide_map(*character, 2);
        }
        let faces = Faces::of(vec![builder.build()]);
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert_eq!(planned.passes.len(), 1, "the page is still drawn in a pass");
        assert!(
            planned.passes[0].note("Fixture Short").is_none(),
            "no face draws it, though the set holds one that could"
        );
        let (listed, beyond) = undrawn.take();
        assert_eq!(listed.len() + beyond, 2, "both characters are named");
    }

    #[test]
    fn a_statement_no_face_places_is_drawn_as_the_missing_glyph_of_a_readable_face() {
        // No face in the set draws the Han character: the page falls back to the first face it can
        // read and draws its missing glyph at the index, so the picture shows the box an editor
        // shows and the page counts it, while the character itself is named.
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Missing".to_owned(),
            Surveyed {
                statements: statements(&[(1, &["\u{4E2D}"])]),
                reach: Some(1),
                // The page drew the code once at that index.
                draws: BTreeMap::from([(1, 1)]),
                ..Surveyed::default()
            },
        );
        let faces = Faces::of(vec![
            Builder::new("Fixture Latin")
                .glyph(0, 600, &SQUARE_OUTLINE)
                .glyph(1, 250, &[])
                .map(' ', 1)
                .build(),
        ]);
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert_eq!(planned.boxed, 1, "the missing glyph is one box");
        let note = planned.passes[0]
            .note("Fixture Missing")
            .expect("a pass draws the font");
        assert_eq!(
            note.family, "Fixture Latin",
            "the face that can be read drew it"
        );
        let (listed, _) = undrawn.take();
        assert_eq!(listed, ["\u{4E2D}".to_string()], "the character is named");
    }

    #[test]
    fn a_font_the_survey_cut_short_that_states_no_character_is_answered_with_nothing() {
        // The bound stopped the record before it met a character, so the record holds none: the font
        // is answered with the program that draws nothing rather than by the face the file names,
        // because the reader — not the file — is what stopped, and the answer says so. Nothing is
        // drawn and no character is named, because the file stated none.
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Silent".to_owned(),
            Surveyed {
                truncated: true,
                ..Surveyed::default()
            },
        );
        let faces = Faces::of(vec![
            Builder::new("Fixture Silent")
                .glyph(1, 500, &SQUARE_OUTLINE)
                .build(),
        ]);
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert_eq!(planned.passes.len(), 1, "the page is drawn in a pass");
        assert!(
            planned.passes[0].surveys("Fixture Silent"),
            "the font is answered with the program that draws nothing"
        );
        assert!(
            planned.passes[0].note("Fixture Silent").is_none(),
            "and no pass draws a character of it"
        );
        let (listed, beyond) = undrawn.take();
        assert_eq!(listed.len() + beyond, 0, "the file stated no character");
    }

    /// A face drawing `f` and `i`, with a `liga` forming them into glyph 5.
    fn ligature_face() -> Vec<u8> {
        let gsub = crate::test_support::layout::gsub(
            *b"latn",
            &[(b"liga", &[0])],
            &[crate::test_support::layout::Lookup {
                flag: 0,
                subtables: vec![crate::test_support::layout::Subtable::Ligature {
                    glyphs: vec![2],
                    sets: vec![vec![(5, vec![3])]],
                }],
            }],
        );
        Builder::new("Fixture Ligature")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('f', 2)
            .glyph(3, 500, &SQUARE_OUTLINE)
            .map('i', 3)
            .glyph(5, 800, &crate::test_support::font::TALL_OUTLINE)
            .gsub(&gsub)
            .build()
    }

    #[test]
    fn an_index_several_statements_reach_draws_the_fullest_the_face_forms() {
        // A code stating `f` beside one stating `fi` reaches one glyph. The shape is the fullest
        // statement the chosen face can actually draw — the ligature a person looking at the file
        // would see — not whichever statement the page happened to draw first. Nothing at the index
        // is named, and the answer says the one glyph stands for both statements.
        let faces = Faces::of(vec![ligature_face()]);
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Ligature".to_owned(),
            Surveyed {
                statements: statements(&[(7, &["f", "fi"])]),
                reach: Some(7),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let mut placing = Placing::new(&faces);
        let (chosen, mut losses) =
            super::names(&mut placing, &Facts::default(), &found, &mut undrawn);
        let held = chosen.values().next().expect("the page keeps one face");
        assert_eq!(
            held.fonts["Fixture Ligature"][&7], 5,
            "the index draws the ligature, the fullest statement the face forms"
        );
        assert!(
            undrawn.take().0.is_empty(),
            "and nothing is named: the glyph is shown at both positions"
        );
        // The note is the built page's, not the plan's: only a program that is built draws the glyph.
        let (_, notes, _) = super::build(
            &faces,
            &Facts::default(),
            Arc::new(found),
            &chosen,
            &mut undrawn,
            &mut losses,
        );
        assert!(
            notes.iter().any(|note| note.contains("f, fi")),
            "the answer says one glyph stands for both statements: {notes:?}"
        );
        assert!(losses.is_empty(), "and it is not a loss: {losses:?}");
    }

    #[test]
    fn an_index_several_statements_reach_draws_the_same_whatever_order_they_come_in() {
        // The record keeps the statements as a set, and the plan orders them by what they state, so
        // the order the page draws its codes in cannot change the picture.
        let faces = Faces::of(vec![ligature_face()]);
        let mut drawn = Vec::new();
        for order in [["f", "fi"], ["fi", "f"]] {
            let declared = Facts::default();
            let mut undrawn = Undrawn::default();
            let mut gather = Gather {
                declared: &declared,
                undrawn: &mut undrawn,
                survey: Survey::default(),
                pairs: 0,
            };
            for (code, statement) in order.into_iter().enumerate() {
                gather.record(
                    "Fixture",
                    7,
                    u32::try_from(code + 1).expect("a code"),
                    statement.chars(),
                );
            }
            let mut placing = Placing::new(&faces);
            let (chosen, _) = super::names(&mut placing, &declared, &gather.survey, &mut undrawn);
            drawn.push(chosen.values().next().expect("one face").fonts["Fixture"][&7]);
        }
        assert_eq!(drawn[0], drawn[1], "the same picture either way");
        assert_eq!(drawn[0], 5, "and it is the ligature");
    }

    #[test]
    fn an_index_several_statements_reach_draws_the_one_the_face_can() {
        // The fullest statement is not the one drawn when no face forms it: a face that draws `f` and
        // not `fi` draws the letter at the index, and the position is not left blank where the page
        // could have had ink.
        let faces = Faces::of(vec![
            Builder::new("Fixture Letter")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('f', 2)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('i', 3)
                .build(),
        ]);
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Letter".to_owned(),
            Surveyed {
                statements: statements(&[(7, &["f", "fi"])]),
                reach: Some(7),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let mut placing = Placing::new(&faces);
        let (chosen, mut losses) =
            super::names(&mut placing, &Facts::default(), &found, &mut undrawn);
        let held = chosen.values().next().expect("the page keeps one face");
        assert_eq!(
            held.fonts["Fixture Letter"][&7], 2,
            "the letter is drawn where the ligature cannot be"
        );
        assert!(
            undrawn.take().0.is_empty(),
            "nothing at the index is named: the page shows the letter"
        );
        let (_, notes, _) = super::build(
            &faces,
            &Facts::default(),
            Arc::new(found),
            &chosen,
            &mut undrawn,
            &mut losses,
        );
        assert!(
            notes.iter().any(|note| note.contains("f, fi")),
            "the answer says one glyph stands for both statements: {notes:?}"
        );
    }

    #[test]
    fn a_statement_one_index_cannot_hold_is_named_as_the_pages_loss() {
        // A statement the face's layout would draw as two glyphs cannot be held at one index: the
        // characters are named, and the page's losses say why — one position holds one glyph — rather
        // than blaming a face that never had one.
        let faces = Faces::of(vec![
            Builder::new("Fixture Two")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('f', 2)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .map('i', 3)
                .build(),
        ]);
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture Two".to_owned(),
            Surveyed {
                statements: statements(&[(7, &["fi"])]),
                reach: Some(7),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let mut placing = Placing::new(&faces);
        let (_, losses) = super::names(&mut placing, &Facts::default(), &found, &mut undrawn);
        let (listed, beyond) = undrawn.take();
        assert_eq!(listed.len() + beyond, 2, "both characters are named");
        assert!(
            losses.iter().any(|loss| loss.contains("one glyph")),
            "and the page says one position cannot hold them: {losses:?}"
        );
    }

    #[test]
    fn a_page_names_so_many_positions_one_glyph_cannot_hold_and_counts_the_rest() {
        // A report line names so many positions, and a file may state more: the answer states the
        // first `report_names_max` positions one glyph cannot hold and counts the rest in one line, so
        // a hostile map cannot grow the page's losses without bound.
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let mut builder = Builder::new("Face Two").glyph(1, 250, &[]).map(' ', 1);
        for (offset, character) in "abcdefghijklmnopqr".chars().enumerate() {
            let glyph = u16::try_from(offset + 2).expect("a glyph");
            builder = builder
                .glyph(glyph, 500, &SQUARE_OUTLINE)
                .map(character, glyph);
        }
        let faces = Faces::of(vec![builder.build()]);
        // Each position states two distinct characters, so each position's loss is its own line.
        let pairs: Vec<String> = (0..=max)
            .map(|pair| {
                let first = char::from(b'a' + u8::try_from(pair * 2).expect("a letter"));
                let second = char::from(b'a' + u8::try_from(pair * 2 + 1).expect("a letter"));
                format!("{first}{second}")
            })
            .collect();
        let mut statements: BTreeMap<u16, BTreeSet<Vec<char>>> = BTreeMap::new();
        for (at, pair) in pairs.iter().enumerate() {
            statements.insert(
                u16::try_from(at + 1).expect("an index"),
                BTreeSet::from([pair.chars().collect()]),
            );
        }
        let mut found = Survey::default();
        found.fonts.insert(
            "Font Two".to_owned(),
            Surveyed {
                statements,
                reach: u16::try_from(max + 1).ok(),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert_eq!(
            planned.losses.len(),
            max + 1,
            "the positions a line names, and the line counting the rest: {:?}",
            planned.losses
        );
        let more = planned
            .losses
            .iter()
            .find(|loss| loss.contains("1 more position"))
            .expect("the counting line");
        assert!(
            more.contains("Font Two"),
            "the font the count left out is named: {:?}",
            planned.losses
        );
        assert!(
            !more.contains("Face Two"),
            "the counting line names the font its items name, not the face: {more:?}"
        );
    }

    #[test]
    fn a_page_names_so_many_shared_glyphs_and_counts_the_rest() {
        // A report line names so many places, and a file may state more: the answer states the first
        // `report_names_max` places and counts the rest in one line, so a hostile map cannot grow the
        // notes without bound.
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        // Each place states two distinct characters and the face draws every one of them, so no two
        // places state the same pair and each is a line of its own.
        let mut builder = Builder::new("Face Many").glyph(1, 250, &[]).map(' ', 1);
        for index in 0..=max {
            for base in *b"aA" {
                let character = char::from(base + u8::try_from(index).expect("an index"));
                let glyph = u16::try_from(index * 2 + 2).expect("a glyph");
                builder = builder
                    .glyph(glyph, 500, &SQUARE_OUTLINE)
                    .map(character, glyph);
            }
        }
        let faces = Faces::of(vec![builder.build()]);
        let entries: BTreeMap<u16, BTreeSet<Vec<char>>> = (0..=max)
            .map(|index| {
                let offset = u8::try_from(index).expect("an index");
                let statements = BTreeSet::from([
                    vec![char::from(b'a' + offset)],
                    vec![char::from(b'A' + offset)],
                ]);
                (u16::try_from(index + 1).expect("an index"), statements)
            })
            .collect();
        let mut found = Survey::default();
        found.fonts.insert(
            "Font Many".to_owned(),
            Surveyed {
                statements: entries,
                reach: u16::try_from(max + 1).ok(),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert_eq!(
            planned.notes.len(),
            max + 1,
            "the places a line names, and the line counting the rest: {:?}",
            planned.notes
        );
        let more = planned.notes.last().expect("the counting line");
        assert!(
            more.contains("1 more") && more.contains("Font Many"),
            "the rest is counted, and the font it belongs to is named: {:?}",
            planned.notes
        );
        assert!(
            !more.contains("Face Many"),
            "the counting line names the fonts its items name, not their face: {more:?}"
        );
        assert!(
            undrawn.take().0.is_empty(),
            "nothing at a drawn place is named"
        );
    }

    #[test]
    fn a_program_the_page_cannot_state_is_named_with_its_font() {
        // A face whose outlines cannot be stated in a program at all draws none of the text the plan
        // owns for it: the page names the font and the face, and the characters are named rather than
        // left missing. The shared-glyph note is not raised for a place the picture never shows.
        let faces = Faces::of(vec![
            Builder::new("Fixture High")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('\u{4E2D}', 2)
                .build(),
        ]);
        let mut found = Survey::default();
        found.fonts.insert(
            "Fixture High".to_owned(),
            Surveyed {
                statements: statements(&[(u16::MAX, &["\u{4E2D}"])]),
                reach: Some(u16::MAX),
                ..Surveyed::default()
            },
        );
        let mut chosen = Chosen::new();
        chosen.insert(
            0,
            Held {
                face: faces.face(0).expect("the fixture parses"),
                fonts: BTreeMap::from([(
                    "Fixture High".to_owned(),
                    BTreeMap::from([(u16::MAX, 2)]),
                )]),
                shared: BTreeMap::from([("Fixture High".to_owned(), vec![u16::MAX])]),
            },
        );
        let mut undrawn = Undrawn::default();
        let mut losses = BTreeSet::new();
        let (_, notes, _) = build(
            &faces,
            &Facts::default(),
            Arc::new(found),
            &chosen,
            &mut undrawn,
            &mut losses,
        );
        assert!(
            notes.is_empty(),
            "a place the picture never shows is not claimed: {notes:?}"
        );
        assert!(
            losses
                .iter()
                .any(|loss| loss.contains("cannot be stated") && loss.contains("Fixture High")),
            "the program, its font and its face are named: {losses:?}"
        );
        let (listed, beyond) = undrawn.take();
        assert_eq!(listed.len() + beyond, 1, "the character is named");
    }

    #[test]
    fn a_page_names_so_many_programs_it_cannot_state_and_counts_the_rest() {
        // A page may draw with more faces than a report line names, and every one of them may fail to
        // state a program: the first `report_names_max` are named and the rest is counted, so a crafted
        // page cannot grow the losses without bound.
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        // Each face's family differs from the font it draws, so the counting line naming the font
        // cannot be satisfied by it naming the face instead.
        let builders: Vec<Vec<u8>> = (0..=max)
            .map(|index| {
                Builder::new(&format!("Face {index}"))
                    .glyph(1, 250, &[])
                    .map(' ', 1)
                    .glyph(2, 500, &SQUARE_OUTLINE)
                    .map('\u{4E2D}', 2)
                    .build()
            })
            .collect();
        let faces = Faces::of(builders);
        let mut found = Survey::default();
        let mut chosen = Chosen::new();
        for index in 0..=max {
            let name = format!("Font {index}");
            found.fonts.insert(
                name.clone(),
                Surveyed {
                    statements: statements(&[(u16::MAX, &["\u{4E2D}"])]),
                    reach: Some(u16::MAX),
                    ..Surveyed::default()
                },
            );
            chosen.insert(
                index,
                Held {
                    face: faces.face(index).expect("the fixture parses"),
                    fonts: BTreeMap::from([(name, BTreeMap::from([(u16::MAX, 2)]))]),
                    shared: BTreeMap::new(),
                },
            );
        }
        let mut undrawn = Undrawn::default();
        let mut losses = BTreeSet::new();
        build(
            &faces,
            &Facts::default(),
            Arc::new(found),
            &chosen,
            &mut undrawn,
            &mut losses,
        );
        assert_eq!(
            losses.len(),
            max + 1,
            "the programs a line names, and the line counting the rest: {losses:?}"
        );
        let more = losses
            .iter()
            .find(|loss| loss.contains("1 more program"))
            .expect("the counting line");
        assert!(
            more.contains(&format!("Font {max}")),
            "the font the count left out is named, as the per-program lines name it: {losses:?}"
        );
        assert!(
            !more.contains("Face "),
            "the counting line names the fonts its items name, not their faces: {more:?}"
        );
    }

    #[test]
    fn a_face_the_page_drops_does_not_claim_its_shared_glyph() {
        // A page keeps at most `faces_per_page_max` faces; one it drops draws nothing, so the places
        // its glyph would have served are named rather than claimed. The shared face draws one glyph
        // and every other face draws one, so the ranking drops the last face by its index.
        let bound = crate::vocabulary::vocabulary().render.faces_per_page_max;
        let builders: Vec<Vec<u8>> = (0..=bound)
            .map(|index| {
                let mut builder = Builder::new(&format!("Fixture {index}"))
                    .glyph(1, 250, &[])
                    .map(' ', 1)
                    .glyph(2, 500, &SQUARE_OUTLINE);
                if index < bound {
                    let character = char::from(b'a' + u8::try_from(index).expect("a letter"));
                    builder = builder.map(character, 2);
                } else {
                    builder = builder.map('X', 2).map('Y', 2);
                }
                builder.build()
            })
            .collect();
        let faces = Faces::of(builders);
        let mut found = Survey::default();
        for index in 0..bound {
            let character = char::from(b'a' + u8::try_from(index).expect("a letter"));
            found.fonts.insert(
                format!("Fixture {index}"),
                Surveyed {
                    statements: BTreeMap::from([(1, BTreeSet::from([vec![character]]))]),
                    reach: Some(1),
                    ..Surveyed::default()
                },
            );
        }
        found.fonts.insert(
            format!("Fixture {bound}"),
            Surveyed {
                statements: statements(&[(2, &["X", "Y"])]),
                reach: Some(2),
                ..Surveyed::default()
            },
        );
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert!(
            planned.losses.iter().any(|loss| loss.contains("not drawn")),
            "the page says its face bound left one out: {:?}",
            planned.losses
        );
        assert!(
            !planned.notes.iter().any(|note| note.contains("one glyph")),
            "the dropped face claims nothing: {:?}",
            planned.notes
        );
        let (listed, beyond) = undrawn.take();
        assert_eq!(
            listed.len() + beyond,
            2,
            "the characters the dropped face would have drawn are named"
        );
    }

    #[test]
    fn a_silent_code_records_no_statement_but_states_its_reach() {
        // A code the file's map states nothing for retains nothing, so it spends none of the page's
        // retained characters — but its index is still one a code reaches, and a program's composite
        // components start past it: a silent code at a high index can never draw a piece of another
        // glyph's outline.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        gather.record("Fixture", 60_000, 1, Vec::<char>::new());
        gather.record("Fixture", 5, 2, vec!['\u{4E2D}']);
        let font = &gather.survey.fonts["Fixture"];
        assert_eq!(
            font.statements.keys().copied().collect::<Vec<_>>(),
            vec![5],
            "the silent code records no statement"
        );
        assert_eq!(
            font.reach,
            Some(60_000),
            "but its index is one the program's components start past"
        );
        assert_eq!(gather.pairs, 2, "and it costs one item of the page's bound");
        assert!(undrawn.take().0.is_empty(), "nothing is named");
    }

    #[test]
    fn a_code_stating_a_long_sequence_that_does_not_fit_stops_the_font() {
        // A map entry may state a sequence of any length, and a page pays for retaining it. A sequence
        // longer than the page's bound is not retained in part — a prefix would stand for characters
        // the file did not state — so the font is stopped and every character is named.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        let stated = bound + 10;
        let sequence: Vec<char> = (0..stated)
            .map(|at| {
                let code = 0x4E00 + u32::try_from(at).expect("an offset");
                let code = if code >= 0xD800 { code + 0x800 } else { code };
                char::from_u32(code).expect("a Han character")
            })
            .collect();
        gather.record("Fixture Long", 3, 1, sequence.iter().copied());
        let font = &gather.survey.fonts["Fixture Long"];
        assert!(font.truncated, "the record says the bound stopped it");
        assert!(
            font.statements.is_empty(),
            "no prefix of the statement is retained"
        );
        let (listed, beyond) = undrawn.take();
        let nameable = sequence
            .iter()
            .filter(|character| crate::font::unicode::nameable(**character))
            .count();
        assert_eq!(
            listed.len() + beyond,
            nameable,
            "every character the answer can name is named"
        );
    }

    #[test]
    fn a_page_of_many_composite_fonts_spends_one_bound() {
        // A page's survey charges its item bound for the composite fonts it reads as it does for the
        // codes: a file naming more fonts than the bound affords has the first surveyed and the rest
        // named as this reader's limit, drawing nothing of them.
        let declared = Facts::default();
        let mut undrawn = Undrawn::default();
        let mut gather = Gather {
            declared: &declared,
            undrawn: &mut undrawn,
            survey: Survey::default(),
            pairs: 0,
        };
        let bound = crate::vocabulary::vocabulary().render.items_max_per_page;
        let mut surveyed = 0;
        for index in 0..=bound {
            let name = format!("Fixture {index}");
            gather.surveying(&name);
            if gather
                .survey
                .fonts
                .get(&name)
                .is_none_or(|font| !font.truncated)
            {
                gather.record(&name, 1, 1, ['A']);
                surveyed += 1;
            }
        }
        assert_eq!(
            surveyed,
            bound / 2,
            "one item for the font and one for its code, from the same bound"
        );
        assert_eq!(gather.pairs, bound, "and the page stops at the bound");
        assert_eq!(
            gather.survey.fonts.len(),
            bound + 1,
            "every font is recorded: the ones the bound stopped are named, not passed over"
        );
        assert!(
            gather
                .survey
                .fonts
                .values()
                .any(|font| font.truncated && font.statements.is_empty()),
            "a font past the bound draws nothing and is named as the reader's limit"
        );
    }

    #[test]
    fn a_page_of_characters_nothing_draws_is_bounded_work() {
        // Every character is asked of the faces the order reaches until one places it, so a page
        // whose characters cost one test each is the most the bound allows: past it the rest are
        // named, so the picture and the answer agree and a page of codes cannot cost unbounded work.
        let render = &crate::vocabulary::vocabulary().render;
        let bound = render.items_max_per_page;
        // Three fonts, so no font's own glyph bound is reached before the page's work bound is.
        let fonts = 3;
        let each = bound.div_ceil(fonts) + 1;
        let found = survey(fonts, each);
        let total = fonts * each;
        // One face, drawing every character: one test per character. The characters are stated in
        // the full-repertoire map, which states as many as a page can draw; the basic plane's map
        // holds a thousand at most.
        let mut builder = Builder::new("Fixture Every").glyph(1, 250, &[]).map(' ', 1);
        builder = builder.glyph(2, 500, &SQUARE_OUTLINE);
        for font in found.fonts.values() {
            for character in font.characters() {
                builder = builder.wide_map(character, 2);
            }
        }
        let faces = Faces::of(vec![builder.build()]);
        let mut undrawn = Undrawn::default();
        let planned = plan_page(&faces, &Facts::default(), found, &mut undrawn);
        assert!(!planned.passes.is_empty(), "the page is drawn in a pass");
        // What the plan does not name is what it draws: the bound's own count, and no more.
        let (listed, beyond) = undrawn.take();
        assert_eq!(
            listed.len() + beyond,
            total - bound,
            "the page costs at most its item bound, and every character past it is named"
        );
    }

    #[test]
    fn a_page_of_many_composite_fonts_is_bounded_work() {
        // Resolving a font's names is a scan of the set, and the page charges it like a face test: a
        // page naming more composite fonts than the bound affords draws what it can and names the
        // rest. Without that charge a page of a hundred fonts against a set of a thousand faces costs
        // two hundred thousand comparisons no bound counts.
        let builder = || {
            Builder::new("Fixture Many")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .map('A', 2)
                .build()
        };
        let faces = Faces::of((0..1000).map(|_| builder()).collect());
        let mut found = Survey::default();
        for index in 0..100 {
            found.fonts.insert(
                format!("Fixture {index}"),
                Surveyed {
                    statements: statements(&[(1, &["A"])]),
                    reach: Some(1),
                    ..Surveyed::default()
                },
            );
        }
        let mut undrawn = Undrawn::default();
        let planned = plan_page(
            &faces,
            &super::super::tests::composites(100),
            found,
            &mut undrawn,
        );
        assert_eq!(
            planned.passes.len(),
            1,
            "the one face that places the letter draws"
        );
        let drawn = planned.passes[0].programs.len();
        assert!(
            drawn > 0 && drawn < 100,
            "the bound left some fonts undrawn: {drawn}"
        );
        let (listed, beyond) = undrawn.take();
        assert_eq!(
            listed,
            ["A".to_string()],
            "the character a bound left out is named"
        );
        assert_eq!(beyond, 0, "one character, named once");
    }
}
