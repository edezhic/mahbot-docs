//! The `MahBot` document engine: read documents, produce and edit them, and the vocabulary both
//! halves share.
//!
//! Four things cross this crate's surface as engine behaviour:
//!
//! - [`reading`]: deciding what a file is (content first, over the whole file), reading it, and
//!   rendering one page of a PDF to a picture. A caller needs all three and none of them makes it
//!   know formats. A workbook's formulas are computed from the package itself, so a cell's line
//!   carries the value the engine computed beside the formula and names the value the file states
//!   where the two differ.
//! - [`render`]: one call turns a document of any family into its pages. Each page carries its own
//!   size in points and, unless the page could not be produced, a picture of it at one stated long
//!   side, together with the lines, pictures and faces the renderer placed — the description the
//!   outside comparison reads. A workbook's page draws the value the engine computed for a formula
//!   cell, not the value the file caches. A document that cannot be read is refused with a class; a
//!   document that reads but holds something the renderer cannot draw still renders, and the gap is
//!   named on the page that could not draw it or in the document's own report, in the reading half's
//!   own shape — a part no page draws being the document's loss, and a line stating what *was* drawn
//!   being a note rather than either report. The renderer is native: it consults no outside program,
//!   and it draws each run in the face the set the caller hands in chooses for it, by the order
//!   `font::set`'s module doc states — so a caller chooses between what a person on this machine
//!   sees and one picture for every machine. The legacy binary formats are read but not rendered;
//!   that exclusion is a stated gap, not an omission.
//! - [`operation`]: one call carries out one of the thirteen operations and answers with the
//!   outcome and the files it wrote. The request is the operation's name, its values as data, and
//!   the caller's destination; the engine appends the extension, derives the names when one call
//!   produces several files, and never overwrites. An OOXML edit is carried out by the writing half
//!   part by part: every part the edit does not name is carried into the produced file with the
//!   content it had, so a chart, a comment, a macro or a media file the caller never mentioned
//!   survives. A PDF page action builds a document out of the pages a merge or a split names, changes
//!   the box or the turn of the pages it names, or draws text, a picture or a filled form into them,
//!   and keeps everything else the file holds; `create` makes a new document, deck or workbook from
//!   one ordered content list — a PDF, as one page per picture or as a text column; a Word document,
//!   whose table-of-contents entries and page-count token show the numbers of the pinned library's
//!   layout pass, ported under `writing/docx/layout`; a deck at one of the sizes the presentation
//!   family offers; or a workbook from one list of sheets, each with its name, rows and merge
//!   ranges. A template fill renders a Word, presentation or workbook sample from a value map.
//!   What the writing half carries out is a statement of (operation, family) pairs — the Word,
//!   workbook and presentation edits, the five PDF page actions, the three PDF drawing actions, all
//!   four families of `create`, and all three OOXML families of `fill_template` — and the dispatch
//!   reads that statement and nothing else. A workbook operation also refreshes every formula's
//!   cached value from one computation of the whole workbook, drops a stale calculation chain with
//!   its content-type override and its relationship, and asks a reader to recalculate whenever the
//!   cache it writes is not that computation's whole answer.
//! - [`vocabulary`]: every reading, rendering and writing bound the engine enforces, every mark it
//!   prints, who enforces and who prints each one, and the enumerations it shares between reading
//!   and producing. The faces the crate carries are assets rather than vocabulary: each is embedded
//!   at build time, read from there rather than restated in code, and drawn with only after the
//!   faces the document and the machine supply have been tried.
//!
//! Beneath both halves sits the formula engine (`formula`): a workbook's formulas are parsed and
//! evaluated by the crate itself, never read as a value the file happens to cache, and the module's
//! own doc is the normative statement of what it computes, what it excludes and the bounds it is
//! held to. The date and time functions read the moment the caller states through
//! [`FormulaInput`], and with none stated they are uncomputed and the file's own value is shown;
//! the random functions read the seed, and with none stated derive one from the document, so one
//! document always answers the same way.
//!
//! Beside it sits the engine's own font layer (`font`): what a font file states, face by
//! face — its containers, its tables, its character maps, its outlines and its names — the CFF
//! parser and subsetter, and the bounds every count in a font is held to. Beside the parser it
//! carries the character data a shaper reads: the script a character belongs to and which of a
//! run's three faces draws it, how it joins and combines, which characters are never drawn, where a
//! paragraph's runs stand in visual order and where a line may break, and the shaper that turns a
//! run of them into positioned glyphs through the face's own layout tables. A font is not the
//! crate's asset: a document or a machine supplies it, so the layer answers a hostile file rather
//! than trusting one, and the one recursion in it — a context lookup calling another — is bounded
//! both in depth and in the work one shaped run may ask for. One thing of it crosses the crate's
//! surface, and it is re-exported there: the set of faces [`render`] draws with, as
//! [`render::Faces`], because a caller chooses the set its picture is drawn from — the machine's own
//! for what a person on that machine sees, the crate's own for one picture on every machine. Nothing
//! else of the layer is public; the accessors a test needs are compiled under `test-support`, which
//! also re-exports the set and the face a document embeds. The writing half draws through the same
//! layer: a produced PDF's runs are shaped and placed by it, in the face the call names, else in
//! the crate's own, else in a face the machine installs — and never in a face whose licence
//! forbids the produced file to carry it, which the answer names instead. A file produced on two
//! machines whose faces differ differs where such a character is drawn, and the answer names the
//! characters no face drew.
//!
//! This documentation calls the behaviour the crate was built to match **the reference**; the
//! workspace's `INVENTORY.md` defines the word. For this crate it is the product's own readers for
//! the reading half and the retired JavaScript document kit's writer for the producing half. Neither
//! is a dependency. The kit has retired, so its behaviour survives as this crate's port of it and as
//! the gate's record; where the two disagree, the crate says so and says why.
//!
//! Three of the writer's own limits are stated rather than implied. A created PDF has no page bound:
//! the retired kit's `create` had none, and the shared cap bounds the pages a *request* may name, not
//! the pages a document may hold, so a content list of any length is produced — the crate's own test
//! asks for ten thousand and one pages, a size the gate's model will not judge. A table row that
//! states a `length` instead of holding cells is refused past a thousand columns, because the kit
//! drew one column per whole step below the length and never returned from a larger one. And a PNG
//! whose image data is short is refused where the kit embedded the partial samples its decoder
//! inflated; that divergence is a user's to reach through the tool layer, which checks a picture's
//! extension and not its bytes, and `writing::pdf` states it beside the rest of that half's notes.
//!
//! What the crate deliberately does not own is the tool interface: the model-facing description,
//! the argument schema, the answer rendered around a result and its phrasing, registration, the
//! sanitising of caller-supplied names, the reserving of unique output names, the cap on how many
//! pictures a conversation attaches, and the spilling of text too long to inline. What it does own
//! is the engine's own refusals, notes and losses — an operation's and a reading's alike — and
//! every one of those sentences is read from [`vocabulary`], so a caller renders them as they stand
//! rather than rewording them.
//!
//! The engine is synchronous and contains its own panics: a malformed document must not take the
//! process down. Containment relies on unwinding panics, so a caller that builds with
//! `panic = "abort"` loses it, and a stack overflow is not a panic it can answer. What a reading
//! does answer is nesting: it walks a PDF's page tree with its own stack (`reading::page_tree`)
//! and the structure reader refuses an object nested past its own bound, so a page tree thousands of
//! levels deep is read and a document whose pages all nest past the bound says its pages could not
//! be read. What it does not answer is the text pass's own recursion: the extractor enters every
//! form a content stream draws with no depth counter, so a page that draws a deep or
//! self-referential form chain still overflows the stack and aborts the process — measured, a page
//! whose content draws a form that draws itself does. Nor is memory bounded here: a file that asks
//! for more than the machine has can still abort the process.
//!
//! Two limits of the reading half are stated rather than implied: a reading's pictures are
//! byte-identical to the reference's except on the shapes the reading module names — a page that
//! draws a downscaled image, one that draws an annotation appearance, one whose own `/Resources`
//! states only part of what it inherits, and one whose text is in a face the file names and does not
//! embed, which this engine draws in the machine's face and the reference draws in its library's
//! substitute — and the public page renderer answers from the structure reader's page list, so it
//! differs wherever the library declines a page. All are stated with their witnesses in `reading`'s
//! "Divergences from the reference", which is their one home; a reading that rasterized one of those
//! shapes is named with its reason rather than recorded again quietly.
//!
//! The first containment installs a panic hook that keeps a contained panic silent; a caller that
//! installs its own hook afterwards replaces it, so that hook must chain to the one it found.
//! Diagnostics are `tracing` records only, and the crate neither installs a subscriber nor requires
//! one. Scheduling, wall-clock limits and how many readings run at once are the caller's business.
//!
//! `test_support` is the one home of the generated corpus documents the crate's own tests and
//! the gate both read; it is not part of the engine's behaviour, and it is compiled only
//! for a test or for a consumer that asks for the `test-support` feature. The operation statement's
//! queries (`operation::answer` for one pair, `operation::accepted_pairs` for every pair the engine
//! accepts) are compiled the same way: the product never asks, because it calls the engine and reads
//! the answer.

#![warn(clippy::pedantic)]
// The moved reader's crate root allowed these three: its documentation is written
// for a person reading the module, not for a doc-lint pass.
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::doc_markdown
)]

mod contained;
mod deck;
mod detect;
mod formula;
mod math;
mod names;
mod number;
mod numfmt;
pub mod operation;
pub mod reading;
pub mod render;
mod support;
mod unshown;
pub mod vocabulary;
mod writing;

/// The moment and the random seed a formula evaluation uses.
///
/// The date and time functions — `TODAY`, `NOW` and their kin — read the moment stated here; with
/// none stated they are uncomputed and the file's own value, if it has one, is what a reading and a
/// page show. The seed makes the random functions reproducible: with none stated the engine derives
/// one from the shape of the document's formulas — its sheets and the cells that state one — so one
/// document always answers the same way. The engine reads no clock of its own for a formula. An
/// unknown key is refused, because a misspelt `seed` would otherwise silently change every random
/// answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaInput {
    /// The instant the date and time functions use, or `None` to leave them uncomputed.
    pub moment: Option<Moment>,
    /// The seed the random functions use, or `None` for one derived from the document.
    pub seed: Option<u64>,
}

/// An instant a formula may use: whole seconds since the Unix epoch and the zone they are read in.
///
/// An unknown key is refused, because a misspelt `zone_offset_minutes` would otherwise silently
/// read the moment in the wrong zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Moment {
    /// Seconds since 1970-01-01T00:00:00Z.
    pub unix_seconds: i64,
    /// The zone's offset from UTC in minutes; `TODAY` and `NOW` answer in this zone's civil time.
    pub zone_offset_minutes: i32,
}

/// The engine's own font layer: the parser, the shaper, the character data and the set of faces a
/// page draws with.
///
/// Nothing of it is public. The one thing a caller draws with crosses the surface through
/// [`render`]'s own [`Faces`](render::Faces); a test that must hold a set of its own, or state the
/// faces a document embeds, reaches them through `test_support`, which is where the accessors a
/// product never asks for are compiled.
mod font;

/// The scaffolding the crate's own tests share.
#[cfg(test)]
mod testing;

/// The generated corpus documents, shared by the crate's tests and the gate.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
