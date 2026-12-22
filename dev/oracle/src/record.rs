//! The record on disk: its shape, its one home, and how it is read, written and checked.
//!
//! ```text
//! record/
//!   identity.json                     the reference, the invocation, the pinned locale and paper,
//!                                     the font set and the digest of every face a page drew in
//!   fonts.conf                        the font configuration the reference was given, byte for byte
//!   README.md                         what the record is, what it is not, and how to read it
//!   documents/<family>/<name>/
//!     document.json                   the canonical description of the document's pages, and for a
//!                                     workbook the reference's per-cell values
//!     produced.pdf                    the document the reference produced, kept as produced
//! ```
//!
//! A document the reference cannot lay out — a deck stating no slide size, which LibreOffice cannot
//! export — has `document.json` only: its `produced.digest` is empty, its pages are empty, and the
//! comparison reports its pages not compared with the corpus's reason.
//!
//! `document.json` is what equality is judged on and what a deliberate re-record diffs;
//! `produced.pdf` is kept because the pages must be rasterisable later. It is bound to its entry by
//! the digest the entry states, and by re-describing its pages: the digest covers the object graph
//! with the reference's own encoding of a face and its metadata left out, so it cannot see
//! corruption inside what it excludes, and `describes` is the leg that sees the pages themselves.
//! Together they mean a replaced artefact, or one whose pages are not the entry's, can never be
//! trusted later. What neither sees is a byte appended outside the PDF's object graph, which changes
//! no page.
//!
//! # Errors
//!
//! Every function that reads or writes the record answers `Err` with a sentence naming the file it
//! could not read, write or parse, or the file whose content is not what the record states. A record
//! that does not exist is not an error of this module: the caller decides whether an absent record is
//! a refusal (verify) or the normal case (record).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::oracle::equivalence::{faces_text, page_differences, used_faces};

/// The shape version of the record, so a change to it is deliberate rather than silent.
pub const SCHEMA: u32 = 14;

/// Everything the record states once for the whole corpus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    /// The shape version.
    pub schema: u32,
    /// The tool that recorded it, with its version. A run by another version refuses rather than
    /// leaving this stating a version that no longer wrote anything.
    pub recorded_by: String,
    /// The reading of a produced PDF's text and positions, as the record names it. A run by another
    /// reading refuses rather than judging the pages with one the record does not state.
    pub page_text_extractor: String,
    /// The canonical comparison model and the comparison harness, as the record names them. A run
    /// by another comparison refuses rather than judging the pages with one the record does not
    /// state.
    pub comparison: String,
    /// How far apart two baselines the reading groups into one line may be, in points. The record's
    /// lines were grouped with it, so a different value makes the record mean something else.
    pub line_band_pt: f64,
    /// How wide a gap between two runs the reading joins with a space, in points. The record's lines
    /// were joined with it, so a different value makes the record mean something else.
    pub line_gap_pt: f64,
    /// The smallest box the reading records as a picture, in points. The record's pictures were
    /// filtered with it, so a different value makes the record mean something else.
    pub min_picture_pt: f64,
    /// The outside reference: the program, the version and build it answered with, and where it is
    /// installed.
    pub reference: ReferenceIdentity,
    /// How it was invoked.
    pub invocation: Invocation,
    /// The locale it was pinned to, which decides number and date spellings and a workbook's
    /// default paper.
    pub locale: String,
    /// The paper a document that states no page setup is printed on.
    pub paper: Paper,
    /// How far a page's size may move between two surveys of the same document and still be the same
    /// page. It is the recorder's own number, which is why it is not the comparison's page-size
    /// tolerance: that one lives in `calibration.json` and judges the engine against the record.
    pub re_record_tolerance_pt: f64,
    /// The font set the reference was given.
    pub fonts: FontIdentity,
    /// The face set the engine drew with, and the faces its pages drew text in. A picture is only
    /// comparable under the set it was drawn with: another set draws another picture for a
    /// character the crate's own face cannot.
    pub engine_fonts: EngineFontIdentity,
}

/// The outside reference's own identity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceIdentity {
    /// The program's name.
    pub program: String,
    /// Its version, as it reports it.
    pub version: String,
    /// Its build, as it reports it. A run against another build refuses rather than producing a
    /// record that means nothing.
    pub build: String,
    /// Where it is installed.
    pub installation: String,
    /// The launcher the run drove.
    pub launcher: String,
}

/// The invocation the record was produced under.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invocation {
    /// The arguments every conversion was given, in order.
    pub arguments: Vec<String>,
    /// The export filter each family was converted with.
    pub filters: BTreeMap<String, String>,
    /// What the profile told the reference about a workbook it opens: `always`, `never` or `prompt`.
    /// The record's per-cell values are the ones this mode computes, so a run whose profile states
    /// another mode refuses rather than judging the engine against values nothing recomputed.
    pub recalculation: String,
}

/// The paper a document that states no page setup is printed on. The locale pins it, so what pinned
/// it is stated once, by [`Identity::locale`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paper {
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// The corpus document whose pages show it, since a created workbook states none.
    pub observed_from: String,
}

/// The font set the reference was given, and the faces it laid pages out in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FontIdentity {
    /// Its digest.
    pub config_digest: String,
    /// The directories it names, in order. `fonts.conf` is generated from them, and reading a record
    /// refuses when it names other directories than the configuration does.
    pub directories: Vec<String>,
    /// The probe that shows the reference could see the machine's own font set: the face it named
    /// and the families its page actually drew the probe text in. The run refuses when the probe's
    /// face is not among them, so a written record always states that it could.
    pub visibility: Visibility,
    /// Every face any recorded page drew a glyph in, with the digest of the file it came from. A
    /// face that is not the one recorded refuses the run: installing a newer substitute beside the
    /// bundled one would silently move every line break.
    pub faces: Vec<FaceIdentity>,
}

/// The face set the engine drew with, and the faces its pages drew text in.
///
/// The engine's writer draws with the machine's faces for a character its own face cannot, so a
/// picture is only comparable under the set it was drawn with. The digest is the set's identity;
/// the faces a page drew text in pin the files that decided its glyphs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineFontIdentity {
    /// The digest of the whole set, from `Faces::digest`: every face's family, PostScript name,
    /// weight, slant and the digest of the file it is in, sorted. Two sets holding the same files
    /// answer the same digest, and a set holding one more face, another face, or another version of
    /// one answers another — so a run under another set is reported as not compared rather than
    /// judged on a picture it did not draw.
    pub digest: String,
    /// Every face an engine page drew text in, by the family the set spells it with, and the digest
    /// of the file it was read from, sorted by name.
    pub faces: Vec<DrawnFace>,
}

/// One face an engine page drew text in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnFace {
    /// The family the set spells for the face.
    pub face: String,
    /// The digest of the file the face was read from.
    pub digest: String,
}

/// The probe that shows the reference could see the machine's own font set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Visibility {
    /// The face the probe document named.
    pub probe_face: String,
    /// The families the probe's page was actually laid out in, sorted. The probe's own face must be
    /// among them.
    pub used_families: Vec<String>,
}

/// One face the record's pages drew a glyph in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceIdentity {
    /// The name the produced PDF spells for it: its PostScript name, or the family name when the PDF
    /// names the family.
    pub face: String,
    /// Its family name, read from the face itself.
    pub family: String,
    /// The file it was read from.
    pub file: String,
    /// That file's digest.
    pub digest: String,
}

/// One corpus document's record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentRecord {
    /// The digest of this entry's own JSON type skeleton, so a field added or removed is refused
    /// rather than silently defaulted or ignored.
    #[serde(default)]
    pub shape: String,
    /// The record's name for it.
    pub id: String,
    /// Its family.
    pub format: String,
    /// Whether the document is the writer's product or a builder's own bytes. A direct document is
    /// synthesised by a corpus builder rather than produced by an operation, so its provenance is
    /// never mistaken for the writer's.
    #[serde(default)]
    pub direct: bool,
    /// The operations that produced it, with the two placeholders the corpus declares. Empty for a
    /// direct document, which no operation produced.
    pub chain: Vec<StepRecord>,
    /// The engine's own output this was produced from.
    pub source: Source,
    /// What the reference produced.
    pub produced: Produced,
    /// Its pages.
    pub pages: Pages,
    /// The reference's own per-cell values, for a workbook. Absent for every other family, which
    /// states no cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<CellTable>,
    /// The faces it names and the faces its pages drew a glyph in.
    pub faces: FaceReport,
    /// The faces the engine's own pages drew text in.
    #[serde(default)]
    pub engine_faces: Vec<DrawnFace>,
    /// The numbers the document prints from the engine's layout pass rather than from the
    /// reference.
    pub engine_computed: Vec<String>,
    /// What the reference's export does not show.
    pub not_shown: Vec<String>,
}

/// The values the outside reference computed for a workbook's cells, sheet by sheet.
///
/// A formula's value is not a page: the export draws what the formula computed, so a page comparison
/// sees a formatted display and cannot say whether the cell's own answer is right. This table is the
/// reference's answer for every cell it states, read from a second export of the same document, and
/// the comparison judges the engine's own computation against it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellTable {
    /// The recalculation setting the values were read under. It repeats the identity's own setting,
    /// so an entry cannot be read as values computed under another mode.
    pub recalculation: String,
    /// The workbook's sheets, in the order the workbook states them.
    pub sheets: Vec<SheetCells>,
}

/// One sheet's cells, as the reference's export states them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetCells {
    /// The sheet's name as the workbook states it.
    pub name: String,
    /// Every cell the sheet states, in address order. A cell the sheet does not state is not here:
    /// an absent cell and an empty one are different statements.
    pub cells: Vec<CellRecord>,
}

/// One cell the reference's export states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellRecord {
    /// The cell's address, as a workbook spells it: `B5`.
    pub cell: String,
    /// The value the reference computed or stated for it.
    pub value: CellValue,
}

/// One cell's value, as the reference's export states it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CellValue {
    /// A number, as the export writes it.
    Number(f64),
    /// Text, shared or inline.
    Text(String),
    /// A boolean.
    Bool(bool),
    /// An error's literal, as the export writes it.
    Error(String),
    /// A cell the export states with no value.
    Empty,
    /// A cell whose formula reads the clock or a random source. The reference answers another value
    /// on every run, so the record states this marker rather than a value and the comparison skips
    /// the cell; a two-run check therefore compares markers, not values.
    Volatile,
}

/// One step of a document's chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    /// The operation's name.
    pub operation: String,
    /// Its values, with `"$previous"` and `"$asset:<name>"` as the corpus writes them.
    pub values: serde_json::Value,
}

/// The engine's own output, as the record binds itself to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// The canonical digest of the document the engine wrote.
    pub digest: String,
    /// What was left out of it, because the writer stamps it into the file.
    pub metadata_excluded: Vec<String>,
}

/// What the reference produced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Produced {
    /// The export filter it was produced with.
    pub filter: String,
    /// What the kept file's digest leaves out, because the reference stamps it into the file.
    pub metadata_excluded: Vec<String>,
    /// The digest of the kept file's object graph, which a second run must reproduce.
    pub digest: String,
}

/// One document's pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pages {
    /// The pages that carry no ink, with the reason each is empty.
    pub blank: Vec<BlankPageRecord>,
    /// Every page, in order.
    pub pages: Vec<PageRecord>,
}

/// One page that carries no ink.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlankPageRecord {
    /// Its number, counted from one.
    pub page: u32,
    /// Why it is empty, as the corpus declares it.
    pub reason: String,
}

/// One page's declared chart frame, in points from the page's top-left corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameRecord {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

/// One page of a produced document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageRecord {
    /// Its number, counted from one.
    pub page: u32,
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// What the corpus declares the page to be, when it declares anything: `"chart"` for a chart
    /// page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The frame the document gives the page's chart, when the corpus declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_frame: Option<FrameRecord>,
    /// The faces it actually drew a glyph in, by PostScript name, sorted. A face the page's
    /// resources hold but no text operator reaches is not listed: a page that draws nothing lists
    /// none, however many faces it could have drawn in.
    pub faces: Vec<String>,
    /// Its text, line by line, each with where it sits and how big it is, sorted from the top of the
    /// page down and from the left across.
    pub lines: Vec<LineRecord>,
    /// Every picture drawn on it, sorted from the top of the page down and from the left across.
    pub pictures: Vec<PictureRecord>,
    /// Every filled area painted on it, in paint order.
    pub fills: Vec<FillRecord>,
    /// Every stroked path painted on it, in paint order.
    pub paths: Vec<PathRecord>,
}

/// One line of text a page shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineRecord {
    /// The line's text, with the reference's own spacing and kerning dropped and a space put back
    /// between two runs that are visibly apart.
    pub text: String,
    /// Each part of the line with the face that drew it, in reading order; concatenating the parts'
    /// text gives [`LineRecord::text`].
    pub runs: Vec<RunRecord>,
    /// The distance from the page's left edge to the start of the line, in points.
    pub x_pt: f64,
    /// The distance from the page's top edge to the line's baseline, in points.
    pub y_pt: f64,
    /// The line's size, in points.
    pub size_pt: f64,
    /// The fill colour of the line's widest run, as eight-bit RGB.
    pub colour: [u8; 3],
    /// Its width, from the first run's start to the last run's end, in points.
    pub width_pt: f64,
    /// Its paint order among the page's painted operations.
    pub order: u32,
}

/// One part of a line, and the face that drew it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    /// The text the part shows, including any space put back after it before the next part.
    pub text: String,
    /// The face that drew the part, by PostScript name.
    pub face: String,
}

/// One picture a page draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureRecord {
    /// The distance from the page's left edge to its left side, in points.
    pub x_pt: f64,
    /// The distance from the page's top edge to its top side, in points.
    pub y_pt: f64,
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// Its turn about its own centre, in degrees, in the canonical placement the comparison uses:
    /// a horizontal mirror is folded into a turn of 180 and a vertical mirror.
    #[serde(default)]
    pub rotation_deg: f64,
    /// Whether the picture is mirrored horizontally after its turn.
    #[serde(default)]
    pub flip_h: bool,
    /// Whether the picture is mirrored vertically after its turn.
    #[serde(default)]
    pub flip_v: bool,
    /// Its paint order among the page's painted operations.
    pub order: u32,
}

/// One filled area a page paints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FillRecord {
    /// The distance from the page's left edge to its left side, in points.
    pub x_pt: f64,
    /// The distance from the page's top edge to its top side, in points.
    pub y_pt: f64,
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// Its fill colour, as eight-bit RGB.
    pub colour: [u8; 3],
    /// Its alpha, as eight bits.
    pub alpha: u8,
    /// Its geometry, in absolute page coordinates with the origin at the top left.
    #[serde(default)]
    pub segments: Vec<PathSegmentRecord>,
    /// Its paint order among the page's painted operations.
    pub order: u32,
}

/// One stroked path a page paints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathRecord {
    /// Its geometry, in absolute page coordinates with the origin at the top left.
    pub segments: Vec<PathSegmentRecord>,
    /// Its stroke width, in points.
    pub width_pt: f64,
    /// Its stroke colour, as eight-bit RGB.
    pub colour: [u8; 3],
    /// Its alpha, as eight bits.
    pub alpha: u8,
    /// Its paint order among the page's painted operations.
    pub order: u32,
}

/// One segment of a stroked path, in absolute page coordinates with the origin at the top left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathSegmentRecord {
    /// Move the current point.
    Move {
        /// Its x coordinate, in points.
        x_pt: f64,
        /// Its y coordinate, in points.
        y_pt: f64,
    },
    /// Draw a straight line to the point.
    Line {
        /// Its x coordinate, in points.
        x_pt: f64,
        /// Its y coordinate, in points.
        y_pt: f64,
    },
    /// Draw a cubic curve to the end point through the two control points.
    Curve {
        /// The first control point's x coordinate, in points.
        x1_pt: f64,
        /// The first control point's y coordinate, in points.
        y1_pt: f64,
        /// The second control point's x coordinate, in points.
        x2_pt: f64,
        /// The second control point's y coordinate, in points.
        y2_pt: f64,
        /// The end point's x coordinate, in points.
        x_pt: f64,
        /// The end point's y coordinate, in points.
        y_pt: f64,
    },
}

/// The faces a document names, and the faces its pages drew a glyph in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceReport {
    /// The faces the document itself names, with where it names them. Empty when it names none,
    /// which is the case for every document the Word writer creates: its document defaults are
    /// empty and its font table has no entries, so the reference applies its own default.
    pub named: Vec<NamedFace>,
    /// The family the pages of a document that names no face at all were actually drawn in: the
    /// reference's own default when it has that face, its declared metric-compatible substitute when
    /// it does not — which `metric_compatible` names the pair for — and whatever it fell back to
    /// when even that is missing, which `not_metric_compatible` names. The record states the
    /// observation rather than the name, so the agreement with a default face is never read as
    /// fidelity.
    pub default: Option<String>,
    /// Every face its pages drew a glyph in, by PostScript name, sorted.
    pub used: Vec<String>,
    /// The faces that are a declared metric-compatible substitute for a face the document names, or
    /// for the reference's default when the document names none — the only case in which a
    /// substitute's line breaks are the named family's own.
    pub metric_compatible: Vec<MetricFace>,
    /// The faces that are neither a face the document names nor a declared metric-compatible
    /// substitute for one. Each states why it is here: the reference fell back to it, or it is a face
    /// the reference draws its own glyphs in — its bullets, which carry no text the document names.
    /// A document that names no face asks for the reference's default, so a substitute for that
    /// default is listed as metric-compatible; a face the reference fell back to instead is listed
    /// here, and [`FaceReport::default`] states it too.
    pub not_metric_compatible: Vec<OtherFace>,
    /// The families the document names that the record declares no metric-compatible substitute
    /// for. A run of their text is measured in whatever face the reference chose, so no line break
    /// it produces is a claim about the family the document asked for;
    /// [`UnsubstitutedFace::measured_in`] names the faces it can have been measured in.
    pub without_metric_substitute: Vec<UnsubstitutedFace>,
}

/// One face a document names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedFace {
    /// Its family name.
    pub face: String,
    /// Where the document states it.
    pub source: String,
    /// The declared metric-compatible substitute for it, or `None` when no free face has its
    /// advances. A family with none — Calibri Light is the one the corpus reaches — has its text
    /// measured on a page in whatever face the reference chose, and that face is not metric
    /// compatible with it whatever it is.
    pub metric_substitute: Option<String>,
}

/// A face that is a metric-compatible substitute for a face the document names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricFace {
    /// Its family name.
    pub face: String,
    /// The family it substitutes.
    pub substitutes: String,
}

/// A face the document does not name, which is not a declared metric-compatible substitute for one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OtherFace {
    /// Its family name.
    pub face: String,
    /// Why it is here: whether the reference fell back to it, or draws its own glyphs in it.
    pub reason: String,
}

/// A family the document names that the record declares no metric-compatible substitute for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnsubstitutedFace {
    /// The family name the document states.
    pub face: String,
    /// The faces its text can have been measured in: every face the document's pages drew a glyph
    /// in, minus the reference's own symbol faces. A produced page names the face that drew a run,
    /// not the family that asked for it, so the record states the candidates rather than guessing
    /// the assignment; one of them may serve another named family too — Carlito is Calibri's
    /// substitute and also what Calibri Light falls back to.
    pub measured_in: Vec<String>,
}

impl DocumentRecord {
    /// This record with its shape stamped from its own structure.
    #[must_use]
    pub fn with_shape(&self) -> Self {
        let mut stamped = self.clone();
        stamped.shape = shape_digest(
            &serde_json::to_value(self).expect("a document record serialises as JSON"),
        );
        stamped
    }

    /// The path of the document's record directory, relative to the record's root.
    #[must_use]
    pub fn directory(&self) -> PathBuf {
        PathBuf::from("documents").join(&self.id)
    }

    /// The path of the produced PDF kept beside the document's entry, under `root`.
    #[must_use]
    pub fn produced_path(&self, root: &Path) -> PathBuf {
        root.join(self.directory()).join("produced.pdf")
    }
}

/// A record read from disk.
#[derive(Clone, Debug)]
pub struct Record {
    /// The identity it was produced under.
    pub identity: Identity,
    /// Its documents, by id.
    pub documents: BTreeMap<String, DocumentRecord>,
    /// The documents the record could not use, by directory id, with the reason each was refused.
    pub refused: BTreeMap<String, String>,
}

impl Record {
    /// Read the record's identity and font configuration, without reading its documents.
    ///
    /// This is what a run compares the ambient state against before it spends a survey, and before
    /// it re-describes a kept page: a changed extractor or locale is named as such, not reported as
    /// a hand-edited entry.
    ///
    /// # Errors
    ///
    /// There is no record, or its shape is not this tool's, or the font configuration is not the one
    /// the identity digests, or the directories the identity states are not the ones the
    /// configuration names.
    pub(crate) fn identity(root: &Path) -> Result<(Identity, String), String> {
        let identity_path = root.join("identity.json");
        if !identity_path.is_file() {
            return Err(format!(
                "there is no record at {}: run the oracle's `record` mode to produce one",
                root.display()
            ));
        }
        let identity: Identity = read_json(&identity_path)?;
        if identity.schema != SCHEMA {
            return Err(format!(
                "the record's shape is {}, not {SCHEMA}: run the oracle's `record` mode to produce one",
                identity.schema
            ));
        }
        let fonts_path = root.join("fonts.conf");
        let fonts = read_text(&fonts_path)?;
        if crate::oracle::canonical::digest(fonts.as_bytes()) != identity.fonts.config_digest {
            return Err(format!(
                "the font configuration at {} is not the one the record's identity states: run the oracle's `record` mode to produce one",
                fonts_path.display()
            ));
        }
        // The configuration is generated from the directories the identity states, so comparing it
        // with them binds the two: a hand-edited directory list would otherwise state a font set the
        // record's own configuration does not name.
        let directories: Vec<PathBuf> = identity
            .fonts
            .directories
            .iter()
            .map(PathBuf::from)
            .collect();
        if crate::oracle::fonts::config(&directories) != fonts {
            return Err(format!(
                "the directories identity.json states are not the ones {} names: run the oracle's `record` mode to produce one",
                fonts_path.display()
            ));
        }
        Ok((identity, fonts))
    }

    /// Read the record under `root`.
    ///
    /// Reading checks the record's own integrity: the font configuration must be the one the
    /// identity digests, an entry must sit in the directory its id names, every kept document must
    /// be the one its entry describes — the same object graph, and the same pages, blank pages and
    /// drawn faces — and every face a page drew in must be one the identity states. An entry that
    /// fails its check is collected in [`Record::refused`] rather than failing the read.
    ///
    /// # Errors
    ///
    /// The record does not exist, or its identity or font configuration cannot be read or parsed,
    /// is not the one the record states, or is missing.
    pub fn load(root: &Path) -> Result<Self, String> {
        let (identity, _) = Self::identity(root)?;
        Self::read(root, identity)
    }

    /// [`Record::load`] re-checking the kept document only for the entries `recheck` names: an
    /// entry the caller already validated is read without re-describing its kept PDF.
    ///
    /// # Errors
    ///
    /// As [`Record::load`].
    pub(crate) fn load_rechecking(root: &Path, recheck: &BTreeSet<String>) -> Result<Self, String> {
        let (identity, _) = Self::identity(root)?;
        Self::read_rechecking(root, identity, recheck)
    }

    /// [`Record::read`] re-checking the kept document only for the entries `recheck` names.
    pub(crate) fn read_rechecking(
        root: &Path,
        identity: Identity,
        recheck: &BTreeSet<String>,
    ) -> Result<Self, String> {
        Self::read_with(root, identity, Some(recheck))
    }

    /// The record's documents, given the identity already read. A run that compares the ambient
    /// state first reads the identity once and then reads this.
    ///
    /// An entry that cannot be used — its shape, id, kept document or faces are not what the record
    /// states — is collected in [`Record::refused`] and does not stop the rest being read.
    ///
    /// # Errors
    ///
    /// The documents directory cannot be read.
    pub(crate) fn read(root: &Path, identity: Identity) -> Result<Self, String> {
        Self::read_with(root, identity, None)
    }

    /// [`Record::read`] re-checking the kept document only for the entries `recheck` names, when
    /// `Some`: the caller already validated every other kept document.
    fn read_with(
        root: &Path,
        identity: Identity,
        recheck: Option<&BTreeSet<String>>,
    ) -> Result<Self, String> {
        let directory = root.join("documents");
        let mut documents = BTreeMap::new();
        let mut refused = BTreeMap::new();
        for path in document_directories(&directory)? {
            let stated = path
                .strip_prefix(&directory)
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let document = match read_document(&path) {
                Ok(document) => document,
                Err(reason) => {
                    refused.insert(stated, reason);
                    continue;
                }
            };
            if document.id != stated {
                refused.insert(
                    stated.clone(),
                    format!(
                        "the entry at {} states the id {}, and its directory states {stated}",
                        path.display(),
                        document.id
                    ),
                );
                continue;
            }
            if recheck.is_none_or(|only| only.contains(&document.id))
                && !document.produced.digest.is_empty()
                && let Err(reason) = kept_document(&document, &path.join("produced.pdf"))
            {
                refused.insert(stated, reason);
                continue;
            }
            if let Some(face) = document.faces.used.iter().find(|face| {
                !identity
                    .fonts
                    .faces
                    .iter()
                    .any(|stated| stated.face == **face)
            }) {
                refused.insert(
                    stated,
                    format!(
                        "the entry {} draws in {face}, which identity.json does not state",
                        document.id
                    ),
                );
                continue;
            }
            documents.insert(document.id.clone(), document);
        }
        Ok(Self {
            identity,
            documents,
            refused,
        })
    }

    /// The reason a document was refused when the record was read, if it was.
    #[must_use]
    pub fn refused(&self, id: &str) -> Option<&str> {
        self.refused.get(id).map(String::as_str)
    }

    /// The ids the record holds — as entries or as refused directories — that the corpus no longer
    /// declares: stale entries, which fail the run rather than being silently kept or dropped.
    #[must_use]
    pub fn stale(&self, declared: &[&str]) -> Vec<String> {
        self.documents
            .keys()
            .chain(self.refused.keys())
            .filter(|id| !declared.contains(&id.as_str()))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Write the record under `root`, replacing what is there, and answer with the ids it removed.
    ///
    /// An entry whose description is unchanged keeps the `produced.pdf` already on disk, once that
    /// file has been re-checked against the entry — its digest and its pages — so a corrupted kept
    /// document is rewritten rather than trusted. A re-record that changed no description therefore
    /// leaves the tree as it found it instead of rewriting every kept PDF whose canonical form did
    /// not move.
    ///
    /// The entries the corpus no longer declares are removed first, then every description is
    /// written and its kept PDF unless that file is already the one the description binds, and the
    /// identity is written last, so a *new* record never exists without the identity that says it is
    /// complete. The ordering does not make a re-record atomic: a write that fails
    /// returns its error here, and a re-record that dies part-way leaves the previous identity beside
    /// a mix of old and new entries, which reads as a whole record. What catches a write that
    /// reported success and did not round-trip is the caller's read-back — [`Record::load`] compared
    /// with what was written, which the recorder does. A re-record that died mid-write is caught by
    /// the next verification only when the writer changed: with an unchanged writer the entries it
    /// left behind are the ones the reference reproduces, so nothing there is stale.
    ///
    /// # Errors
    ///
    /// A directory or a file cannot be written, or an entry no longer in the corpus cannot be
    /// removed.
    pub fn write(
        root: &Path,
        identity: &Identity,
        fonts: &str,
        documents: &[(DocumentRecord, Vec<u8>)],
    ) -> Result<Vec<String>, String> {
        write_documents(root, identity, fonts, documents, true)
    }

    /// Write only `documents` under `root`, leaving every other document directory alone.
    ///
    /// # Errors
    ///
    /// A directory or a file cannot be written.
    pub fn write_partial(
        root: &Path,
        identity: &Identity,
        fonts: &str,
        documents: &[(DocumentRecord, Vec<u8>)],
    ) -> Result<(), String> {
        write_documents(root, identity, fonts, documents, false).map(|_| ())
    }
}

/// Write a record's documents, removing stale entries only when `remove_stale` is set, and the font
/// configuration and identity last.
fn write_documents(
    root: &Path,
    identity: &Identity,
    fonts: &str,
    documents: &[(DocumentRecord, Vec<u8>)],
    remove_stale: bool,
) -> Result<Vec<String>, String> {
    let directory = root.join("documents");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    let mut removed = Vec::new();
    if remove_stale {
        for entry in document_directories(&directory)? {
            let name = entry
                .strip_prefix(&directory)
                .unwrap_or(&entry)
                .to_string_lossy()
                .replace('\\', "/");
            if !documents.iter().any(|(document, _)| document.id == name) {
                std::fs::remove_dir_all(&entry).map_err(|error| {
                    format!("cannot remove the stale entry {}: {error}", entry.display())
                })?;
                removed.push(name);
            }
        }
    }
    for (document, pdf) in documents {
        let document = document.with_shape();
        let target = root.join(document.directory());
        std::fs::create_dir_all(&target)
            .map_err(|error| format!("cannot create {}: {error}", target.display()))?;
        let kept = target.join("produced.pdf");
        // A document the reference cannot lay out has no kept document; an old one is removed.
        if document.produced.digest.is_empty() {
            write_json(&target.join("document.json"), &document)?;
            let _ = std::fs::remove_file(&kept);
            continue;
        }
        // A kept document that no longer matches its entry is not kept: its digest and its pages
        // are both re-checked, so a corrupted file is repaired by the next recording instead of
        // surviving because its description did not change.
        let unchanged = read_json::<DocumentRecord>(&target.join("document.json"))
            .is_ok_and(|previous| same_document(&previous, &document))
            && kept_document(&document, &kept).is_ok();
        write_json(&target.join("document.json"), &document)?;
        if !unchanged {
            std::fs::write(&kept, pdf)
                .map_err(|error| format!("cannot write {}: {error}", kept.display()))?;
        }
    }
    std::fs::write(root.join("fonts.conf"), fonts).map_err(|error| {
        format!(
            "cannot write {}: {error}",
            root.join("fonts.conf").display()
        )
    })?;
    write_json(&root.join("identity.json"), identity)?;
    Ok(removed)
}

/// The digest of a serialized document record's JSON type skeleton, its own `shape` key excluded.
///
/// Object keys are sorted and nested, scalar kinds are kept, and an array is the sorted set of its
/// distinct element skeletons (an empty array is a plain array).
#[must_use]
pub fn shape_digest(value: &serde_json::Value) -> String {
    let skeleton = match value {
        serde_json::Value::Object(object) => object_skeleton(object, Some("shape")),
        other => skeleton(other),
    };
    crate::oracle::canonical::digest(skeleton.as_bytes())
}

/// The JSON type skeleton of one value.
fn skeleton(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".to_string(),
        serde_json::Value::Bool(_) => "bool".to_string(),
        serde_json::Value::Number(_) => "number".to_string(),
        serde_json::Value::String(_) => "string".to_string(),
        serde_json::Value::Array(items) => {
            let kinds: BTreeSet<String> = items.iter().map(skeleton).collect();
            if kinds.is_empty() {
                "array".to_string()
            } else {
                format!("array[{}]", kinds.into_iter().collect::<Vec<_>>().join(","))
            }
        }
        serde_json::Value::Object(object) => object_skeleton(object, None),
    }
}

/// The skeleton of an object, keys sorted, optionally omitting one key.
fn object_skeleton(
    object: &serde_json::Map<String, serde_json::Value>,
    omit: Option<&str>,
) -> String {
    let mut keys: Vec<&String> = object
        .keys()
        .filter(|key| Some(key.as_str()) != omit)
        .collect();
    keys.sort();
    let fields: Vec<String> = keys
        .into_iter()
        .map(|key| {
            let name = serde_json::to_string(key).unwrap_or_default();
            let value = object.get(key).expect("a key from the object");
            format!("{name}:{}", skeleton(value))
        })
        .collect();
    format!("object{{{}}}", fields.join(","))
}

/// Whether two records state the same description, ignoring the shape digest they both stamp and
/// the engine faces the kept PDF does not bind.
fn same_document(one: &DocumentRecord, other: &DocumentRecord) -> bool {
    let mut one = one.clone();
    let mut other = other.clone();
    one.shape.clear();
    other.shape.clear();
    one.engine_faces.clear();
    other.engine_faces.clear();
    one == other
}

/// Read a document entry, refusing one whose shape is absent or no longer the one it states.
fn read_document(path: &Path) -> Result<DocumentRecord, String> {
    let document_path = path.join("document.json");
    let text = read_text(&document_path)?;
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|error| {
        format!(
            "cannot parse {}: {error}\nthe record's shape is not this tool's: run the oracle's `record` mode to produce one",
            document_path.display()
        )
    })?;
    let stored = raw
        .get("shape")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let Some(stored) = stored else {
        return Err(format!(
            "{} states no shape: run the oracle's `record` mode to produce one",
            document_path.display()
        ));
    };
    let raw_shape = shape_digest(&raw);
    if raw_shape != stored {
        return Err(format!(
            "{} states shape {stored} and its content's shape is {raw_shape}: the entry was written by another shape or edited by hand; run the oracle's `record` mode to produce one",
            document_path.display()
        ));
    }
    let document: DocumentRecord = serde_json::from_value(raw).map_err(|error| {
        format!(
            "cannot parse {}: {error}\nthe record's shape is not this tool's: run the oracle's `record` mode to produce one",
            document_path.display()
        )
    })?;
    let current = shape_digest(
        &serde_json::to_value(&document).expect("a document record serialises as JSON"),
    );
    if current != stored {
        return Err(format!(
            "{} states shape {stored} and it reads as shape {current}: the entry was written by another shape or edited by hand; run the oracle's `record` mode to produce one",
            document_path.display()
        ));
    }
    validate_lines(&document.id, &document.pages.pages)?;
    Ok(document)
}

/// Refuse a record whose lines do not carry the runs that state their faces, or whose runs do not
/// concatenate to the line's own text.
fn validate_lines(id: &str, pages: &[PageRecord]) -> Result<(), String> {
    for page in pages {
        for (index, line) in page.lines.iter().enumerate() {
            if line.runs.is_empty() {
                return Err(format!(
                    "{id} page {} line {} carries no runs",
                    page.page,
                    index + 1
                ));
            }
            let joined: String = line.runs.iter().map(|run| run.text.as_str()).collect();
            if joined != line.text {
                return Err(format!(
                    "{id} page {} line {} states {:?} and its runs state {:?}",
                    page.page,
                    index + 1,
                    line.text,
                    joined
                ));
            }
        }
    }
    Ok(())
}

/// Read a kept document and refuse it unless it is the one its entry describes.
///
/// The check is the digest the entry states, then `describes`, whose blind spot and the reason for it
/// are the module's statement. One home for the check, so a check added here is a check both the
/// read and the keep decision apply.
fn kept_document(document: &DocumentRecord, path: &Path) -> Result<(), String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let digest = crate::oracle::canonical::pdf_digest(&bytes).map_err(|error| {
        format!(
            "{}: {error}: run the oracle's `record` mode to produce a record whose kept document can be read",
            path.display()
        )
    })?;
    if digest != document.produced.digest {
        return Err(format!(
            "the kept document at {} is now {digest}, and the entry states {}: the record was edited by hand or its kept file replaced — run the oracle's `record` mode to produce one",
            path.display(),
            document.produced.digest
        ));
    }
    describes(document, &bytes, path)
}

/// Refuse an entry that is not what its kept document shows: its pages' sizes, text and drawn faces,
/// and the pages that carry no ink.
///
/// This is the leg the digest cannot be: it sees what the digest excludes (see the module).
fn describes(document: &DocumentRecord, bytes: &[u8], kept: &Path) -> Result<(), String> {
    let mut described = crate::oracle::pages::describe(bytes).map_err(|error| {
        format!(
            "the kept document at {} cannot be described: {error}: run the oracle's `record` mode to produce one",
            kept.display()
        )
    })?;
    crate::oracle::corpus::apply_chart_pages(&document.id, &mut described.pages);
    let refused = |what: &str| {
        format!(
            "the entry at {} does not describe the kept document: {what}",
            kept.display()
        )
    };
    if document.pages.pages.len() != described.pages.len() {
        return Err(refused(&format!(
            "the entry describes {} pages and the file holds {}",
            document.pages.pages.len(),
            described.pages.len()
        )));
    }
    if let Some(difference) = document
        .pages
        .pages
        .iter()
        .zip(&described.pages)
        .flat_map(|(recorded, observed)| page_differences(recorded, observed, 0.0))
        .next()
    {
        return Err(refused(&difference));
    }
    let declared: Vec<u32> = document
        .pages
        .blank
        .iter()
        .map(|blank| blank.page)
        .collect();
    if described.blank != declared {
        return Err(refused(&format!(
            "the file's pages that carry no ink are {} and the entry states {}",
            numbers(&described.blank),
            numbers(&declared)
        )));
    }
    let used = used_faces(&described.pages);
    if used != document.faces.used {
        return Err(refused(&format!(
            "the file's pages draw in {} and the entry states {}",
            faces_text(&used),
            faces_text(&document.faces.used)
        )));
    }
    Ok(())
}

/// A list of page numbers as a sentence names it.
#[must_use]
pub(crate) fn numbers(pages: &[u32]) -> String {
    if pages.is_empty() {
        "none".to_string()
    } else {
        pages
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Read a JSON file. A file of an older shape is named as such: a record produced by another
/// version of this tool is re-recorded, never patched by hand.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = read_text(path)?;
    serde_json::from_str(&text).map_err(|error| {
        format!(
            "cannot parse {}: {error}\nthe record's shape is not this tool's: run the oracle's `record` mode to produce one",
            path.display()
        )
    })
}

/// Write a JSON file, pretty-printed and newline-terminated, so a deliberate re-record diffs by
/// line.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot serialise {}: {error}", path.display()))?;
    text.push('\n');
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Read a UTF-8 file.
fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The subdirectories of `directory`, sorted; an absent directory holds none.
fn read_directory(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!("cannot read {}: {error}", directory.display()));
        }
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
        if entry.path().is_dir() {
            out.push(entry.path());
        }
    }
    out.sort();
    Ok(out)
}

/// Every document directory under `documents`: `<family>/<name>`, two levels down.
fn document_directories(documents: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for family in read_directory(documents)? {
        out.extend(read_directory(&family)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, runs: &[&str]) -> LineRecord {
        LineRecord {
            text: text.to_string(),
            runs: runs
                .iter()
                .map(|text| RunRecord {
                    text: (*text).to_string(),
                    face: "Carlito".to_string(),
                })
                .collect(),
            x_pt: 0.0,
            y_pt: 0.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 0.0,
            order: 0,
        }
    }

    fn page(lines: Vec<LineRecord>) -> PageRecord {
        PageRecord {
            page: 1,
            width_pt: 0.0,
            height_pt: 0.0,
            kind: None,
            chart_frame: None,
            faces: Vec::new(),
            lines,
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
        }
    }

    #[test]
    fn a_line_without_runs_is_refused() {
        let error = validate_lines("doc", &[page(vec![line("text", &[])])])
            .expect_err("a line without runs is refused");
        assert!(error.contains("carries no runs"), "{error}");
    }

    #[test]
    fn a_line_whose_runs_do_not_state_its_text_is_refused() {
        let error = validate_lines("doc", &[page(vec![line("text", &["other"])])])
            .expect_err("a line whose runs disagree with its text is refused");
        assert!(error.contains("states \"text\""), "{error}");
    }
}
