//! The `MahBot` document engine: read documents, produce and edit them, and the vocabulary both
//! halves share.
//!
//! Four things cross this crate's surface as engine behaviour:
//!
//! - [`reading`]: deciding what a file is (content first, over the whole file), reading it, and
//!   rendering one page of a PDF to a picture. A workbook's formulas are computed from the package
//!   itself, so a cell's line carries the value the engine computed beside the formula and names
//!   the value the file states where the two differ.
//! - [`render`]: one call turns a document of any family into its pages, each carrying its own size
//!   in points and, unless it could not be produced, a picture at one stated long side together
//!   with the lines, pictures and faces placed. The renderer is native: it consults no outside
//!   program and draws each run in the face the caller's set chooses, by `font::set`'s order. The
//!   legacy binary formats are read but not rendered; that exclusion is a stated gap, not an omission.
//! - [`operation`]: one call carries out one operation and answers with the outcome and the files
//!   it wrote. The request is the operation's name, its values as data, and the caller's
//!   destination; the engine appends the extension, derives the names when one call produces
//!   several files, and never overwrites.
//! - [`vocabulary`]: every bound the engine enforces, every mark it prints, who enforces and who
//!   prints each one, and the enumerations it shares between reading and producing. The faces the
//!   crate carries are assets: each is embedded at build time.
//!
//! Beneath both halves sits the formula engine (`formula`): a workbook's formulas are parsed and
//! evaluated by the crate itself, never read as a value the file happens to cache. Beside it sits
//! the font layer (`font`): what a font file states face by face, the character data a shaper reads
//! and the shaper itself; only the set of faces [`render`] draws with crosses the surface, as
//! [`render::Faces`].
//!
//! What the crate deliberately does not own is the tool interface: the model-facing description,
//! the argument schema, the answer rendered around a result and its phrasing, registration, the
//! sanitising of caller-supplied names, the reserving of unique output names, the cap on attached
//! pictures and the spilling of long text. It owns the engine's own refusals, notes and losses,
//! every one read from [`vocabulary`], so a caller renders them as they stand.
//!
//! The engine is synchronous and contains its own panics: a malformed document must not take the
//! process down. Containment relies on unwinding panics, so a caller that builds with
//! `panic = "abort"` loses it, and a stack overflow is not a panic it can answer. Two holes are
//! stated rather than implied: the `pdf-extract` text pass enters every form a content stream draws
//! with no depth counter, so a page that draws a deep or self-referential form chain still
//! overflows the stack and aborts the process, and memory is not bounded, so a file that asks for
//! more than the machine has can still abort the process. The first containment installs a panic
//! hook that keeps a contained panic silent; a caller that installs its own hook afterwards
//! replaces it, so that hook must chain to the one it found. Diagnostics are `tracing` records
//! only. Scheduling, wall-clock limits and how many readings run at once are the caller's business.
//!
//! `test_support` is the one home of the generated corpus documents the crate's own tests read; it
//! is not engine behaviour, and it is compiled only for a test or for a consumer that asks for the
//! `test-support` feature. The operation statement's queries (`operation::answer`,
//! `operation::accepted_pairs`) are compiled the same way.

#![warn(clippy::pedantic)]
// The documentation is written for a person reading the module, not for a doc-lint pass.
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
mod numbering;
mod numfmt;
pub mod operation;
mod package;
mod picture;
mod pivot;
pub mod reading;
pub mod render;
mod support;
mod symbols;
mod unshown;
pub mod vocabulary;
mod writing;
mod xlsx_rule;

/// The moment and the random seed a formula evaluation uses, and the moment a printed date or time
/// field reads.
///
/// The date and time functions — `TODAY`, `NOW` and their kin — read the moment stated here; with
/// none stated they are uncomputed and the file's own value, if it has one, is what a reading and a
/// page show. A printed header or footer's date and time fields read the same moment; with none
/// stated they print nothing and the page names them. The seed makes the random functions
/// reproducible: with none stated the engine derives one from the shape of the document's formulas —
/// its sheets and the cells that state one — so one document always answers the same way. The engine
/// reads no clock of its own for a formula or a printed field. An unknown key is refused, because a
/// misspelt `seed` would otherwise silently change every random answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaInput {
    /// The instant the date and time functions and printed date and time fields use, or `None` to
    /// leave them uncomputed and unprinted.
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

mod font;

/// The scaffolding the crate's own tests share.
#[cfg(test)]
mod testing;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
