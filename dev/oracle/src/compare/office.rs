//! The Office comparison: the engine's own pages against the committed record, and a workbook's own
//! computed values against the values the record holds.
//!
//! Every document the run names — the whole corpus by default — is produced by the engine's writer,
//! or by the builder a direct document names, rendered by
//! [`document_engine::render`], and compared page by page with the entry the record holds for it. A
//! workbook is also compared cell by cell ([`super::cells`]), because a page draws a formatted
//! display and a cell's own answer is not a display. Nothing outside the workspace is needed: the
//! record is committed, the renderer and rasteriser are the engine's, and this half starts no
//! process. It therefore runs on a
//! machine whose faces match the record's — the set's own digest, and the digest of every face's file
//! the record pins — and reports the Office cases as not compared when they do not: the engine draws
//! a character its own face cannot in a face this machine installs, so another set, or another
//! version of a face in it, is another picture. The cell comparison is not gated on the face set: no
//! face decides a value.
//!
//! # What is compared
//!
//! - the page count;
//! - each page's size in points, within [`OfficeTolerances::page_size_pt`];
//! - each page's lines: a recorded line and an engine line are the same line when their texts are
//!   equal after a run of whitespace is counted as one space (case is kept, so a word glued to its
//!   neighbour is a different line) and their start and size are within the tolerances; a line
//!   drawn in another colour is a `colour` divergence. Matching is one-to-one and greedy by nearest
//!   position, so two identical lines on a page are never counted twice. An empty line is not
//!   compared;
//! - each page's pictures, by their box, within the picture tolerances;
//! - each page's painted areas — rules, borders and fills — in the normalised model, by extent,
//!   colour and alpha;
//! - each page's stroked paths whose geometry is not an axis-aligned area, by geometry, width,
//!   colour and alpha;
//! - the draw order of matched elements whose boxes overlap on both sides;
//! - whether a page drew text at all;
//! - each claimed page's pixels, rasterised on both sides at the same long side and ratcheted
//!   against the recorded fraction ([`super::paint`]).
//!
//! # What is not compared, and why
//!
//! A face's **shape** is not compared structurally: the record states the set the engine drew with
//! and the digest of every face its pages drew text in, and a run whose set differs — or whose copy
//! of a face is another file — reports the Office cases as not compared, but two faces that name the
//! same family and draw different outlines still pass the structure comparison. Only whether a page
//! drew text at all is compared there, and the pixel metric sees what the rasteriser draws.
//! [`super::OFFICE_NOT_COMPARED`] states each gap in the report, including picture crop and the
//! paints the record's model cannot express.
//!
//! # What a decision has to accept
//!
//! Every divergence states the [`Cause`] the comparison itself can show it to be — the page's words
//! agree, only a run of dots differs, a picture stands at the recorded box elsewhere, the page is
//! the stated default paper — and a recorded decision or document-level statement must cover it. A
//! divergence neither covers fails the run.
//!
//! # What a failure means
//!
//! A divergence is a difference between the engine's page and the record's, printed and keyed so a
//! decision can attach to it; an undecided one fails the run. A document the record covers and the
//! engine refuses to render is a **mechanism failure** ([`MechanismKind::EngineRefused`]): the
//! outside opinion exists and the engine produced none of its own. A document the record does not
//! cover is **not compared**, with the reason.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use document_engine::reading::Picture;
use document_engine::render::{Faces, Rendered, RenderedPage};
use document_engine::test_support::drawn::{MarkedLine, MarkedPicture, PageMarks};
use document_engine::vocabulary::{Family, symbols};

use crate::oracle::chain::Assets;
use crate::oracle::compare::cases::Class;
use crate::oracle::compare::cells::{self, CellOutcome};
use crate::oracle::compare::fractions::{
    Fractions, PageMeasurement, Ratchet, fraction_string, measure_page, ratchet,
};
use crate::oracle::compare::metric::{
    Attribution, Cause, Control, Divergence, DivergenceKind, DocumentOutcome, MechanismFailure,
    MechanismKind, NotCompared, OfficePixel, OfficePixelOutcome, OfficeTolerances, PageOutcome,
    PageState, Stated, StatedKind, is_symbol_face, key,
};
use crate::oracle::compare::paint::{self, Area, Box as PaintBox, OfficePixelClass, PathMark};
use crate::oracle::compare::statements;
use crate::oracle::compare::{Error, RecordEntry, record_entry};
use crate::oracle::corpus::{self, Document};
use crate::oracle::record::{DocumentRecord, LineRecord, PageRecord, PictureRecord, Record};
use crate::oracle::{Format, TempArea, engine, run};

/// One feature the Office comparison promises, and what exercises it.
///
/// A row states either the corpus document whose recorded pages exercise the feature, or the reason
/// no recorded document exercises it. A feature with neither is a gap in this table rather than a gap in the
/// corpus, so [`coverage`] refuses one.
#[derive(Clone, Debug, Serialize)]
pub struct Feature {
    /// The feature, in the words a reader of the report knows it by.
    pub feature: &'static str,
    /// The corpus document that exercises it, when one does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<&'static str>,
    /// Why no recorded document exercises it, when none does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// What the record exercises, feature by feature, and what it cannot.
///
/// The list is deliberate and closed: every feature this comparison promises appears once, with the
/// document that exercises it or the reason no recorded document does. It is printed in the report so a reader
/// sees what the comparison has actually been shown.
pub const COVERAGE: &[(&str, Option<&str>, Option<&str>)] = &[
    ("Word headings", Some("docx/report"), None),
    ("Word paragraphs", Some("docx/report"), None),
    ("Word lists", Some("docx/report"), None),
    ("Word tables", Some("docx/report"), None),
    ("table borders", Some("docx/report"), None),
    (
        "a template fill's repeated table row",
        Some("docx/filled-report"),
        None,
    ),
    ("Word inline pictures", Some("docx/picture"), None),
    (
        "Word anchored pictures and wrap",
        Some("docx/multi-section"),
        None,
    ),
    (
        "Word sections, page sizes, margins and start types",
        Some("docx/multi-section"),
        None,
    ),
    (
        "a Word face named by an edit",
        Some("docx/multi-section"),
        None,
    ),
    ("Word headers", Some("docx/header-only-page"), None),
    ("Word footers", Some("docx/header-only-page"), None),
    ("Word footnotes", Some("docx/report"), None),
    ("Word page breaks", Some("docx/blank-page"), None),
    ("PowerPoint slides", Some("pptx/deck"), None),
    ("PowerPoint shapes", Some("pptx/deck"), None),
    ("PowerPoint text", Some("pptx/deck"), None),
    ("PowerPoint tables", Some("pptx/deck"), None),
    ("PowerPoint pictures", Some("pptx/deck"), None),
    ("PowerPoint notes are not pages", Some("pptx/deck"), None),
    (
        "a slide built on the deck's own layout",
        Some("pptx/layout-deck"),
        None,
    ),
    (
        "PowerPoint shape fills and outlines",
        Some("pptx/fills-outlines"),
        None,
    ),
    (
        "a cropped picture's placement and pixels",
        Some("pptx/cropped-picture"),
        None,
    ),
    ("a drawn page's pixels", Some("docx/report"), None),
    ("Excel cells", Some("xlsx/workbook"), None),
    ("Excel values", Some("xlsx/workbook"), None),
    ("Excel merged ranges", Some("xlsx/workbook"), None),
    ("Excel number formats", Some("xlsx/workbook"), None),
    ("Excel hidden rows", Some("xlsx/hidden-filter"), None),
    ("Excel filters", Some("xlsx/hidden-filter"), None),
    (
        "Excel frozen panes",
        None,
        Some(
            "the export draws no frozen-pane boundary, so the record cannot judge a pane the engine keeps",
        ),
    ),
    ("Excel formulas", Some("xlsx/formulas"), None),
    (
        "Excel spills and array formulas",
        Some("xlsx/formulas-tables"),
        None,
    ),
    (
        "Excel dates in the 1904 system",
        Some("xlsx/formulas-dates"),
        None,
    ),
    (
        "Excel volatile functions",
        Some("xlsx/formulas-volatile"),
        None,
    ),
    (
        "a workbook page break",
        None,
        Some(
            "the writer emits no page break and states no page setup, so a created workbook's pages break only where the reference's own pagination puts them",
        ),
    ),
    ("Word run colours", Some("docx/report"), None),
    ("PowerPoint run colours", Some("pptx/layout-deck"), None),
    (
        "picture crop",
        None,
        Some(
            "the record holds a picture's box and not how much of the picture is shown; the crop is stated in the not-compared list and a cropped picture's effect is judged by its page's pixels",
        ),
    ),
    ("Word shapes", Some("docx/shape"), None),
    ("Excel shapes", Some("xlsx/shape"), None),
    ("shape rotation", Some("pptx/shape"), None),
    ("shape transparency", Some("pptx/shape"), None),
    ("non-rectangular filled shapes", Some("pptx/shape"), None),
    ("custom shape outlines", Some("pptx/custom-outline"), None),
    ("gradient fills", Some("pptx/gradient-fill"), None),
    ("picture fills", Some("pptx/picture-fill"), None),
    (
        "pattern fills",
        None,
        Some("the engine draws no pattern fill and names it; the record holds no pattern paint"),
    ),
    (
        "non-axis-aligned stroked path geometry",
        Some("pptx/shape"),
        None,
    ),
    (
        "outline dash, cap, join, compound and arrowheads",
        None,
        Some(
            "the record holds a stroke's path, width, colour and alpha, not its dash pattern, cap, join, compound lines or arrowheads; the page's pixels judge them and the engine's unshown report names an outline it cannot draw",
        ),
    ),
    (
        "shape effects",
        None,
        Some(
            "the record holds no effect: an outer shadow and a reflection are drawn as far as a page description allows and a glow or soft edge is named, judged by the page's pixels and unshown report",
        ),
    ),
    (
        "a line whose runs state more than one colour",
        None,
        Some(
            "the record holds one colour per line, its anchor run's; no recorded line draws its runs in two colours",
        ),
    ),
    (
        "clipping of fills and strokes",
        None,
        Some(
            "the record applies a clipping path to a picture's box; a fill's extent and a stroke's geometry are recorded as painted, and no recorded page clips a fill or stroke narrower than its own path",
        ),
    ),
    (
        "paragraph alignment other than left",
        None,
        Some(
            "the writer states no alignment but a deck title's own left one, so no recorded page shows a centred, right-aligned or justified line",
        ),
    ),
    ("Word section columns", Some("docx/columns-paginated"), None),
    (
        "stated column widths and row heights",
        Some("xlsx/cell-paint"),
        None,
    ),
    (
        "a workbook page setup",
        Some("xlsx/print-area-header"),
        None,
    ),
    ("an Excel print area", Some("xlsx/print-area-header"), None),
    (
        "Excel printed headers and footers",
        Some("xlsx/print-area-header"),
        None,
    ),
    (
        "Excel page order, centring, black-and-white, printed headings, fit-to-page, first-page numbering and header/footer variants",
        None,
        Some(
            "the recorded reference ignores black-and-white in PDF export and no recorded workbook exercises page order, centring, headings, fit-to-page, a first-page number or the odd/even and first-page variants; the renderer's own tests witness each",
        ),
    ),
    (
        "a deck's inherited master and layout shapes",
        Some("pptx/master-background"),
        None,
    ),
    (
        "a theme-referenced slide background",
        Some("pptx/master-background"),
        None,
    ),
    (
        "a deck stating no slide size",
        None,
        Some(
            "the reference cannot export a deck stating no slide size, so the record holds no pages and the comparison reports its pages not compared with that reason; the renderer's own test witnesses the assumed 720 by 540 point page",
        ),
    ),
    (
        "a Word page background",
        Some("docx/background-tall-header"),
        None,
    ),
    (
        "a header taller than the top margin",
        Some("docx/background-tall-header"),
        None,
    ),
    (
        "a slide master placeholder",
        None,
        Some(
            "a created deck places its text in frames of its own rather than in a master's placeholder, so no recorded page draws one",
        ),
    ),
    (
        "the engine's face set",
        None,
        Some(
            "the record states the set the engine drew with and the digest of every face its pages drew text in and of each of those faces' files; a run whose set differs, or whose copy of a drawn face is another file, reports the Office cases as not compared, so a picture is only compared under the set it was drawn with",
        ),
    ),
    ("a classic chart drawn as a chart", Some("docx/chart"), None),
    (
        "a chart whose values live only in an attached workbook",
        Some("docx/chart-workbook"),
        None,
    ),
    (
        "an unreadable chart part",
        Some("docx/chart-unreadable"),
        None,
    ),
    ("an extended chart kind", Some("docx/chart-extended"), None),
    (
        "a workbook's chart sheet as a page",
        Some("xlsx/chart-sheet"),
        None,
    ),
    (
        "a SmartArt diagram drawn from its cached drawing",
        Some("pptx/diagram"),
        None,
    ),
    (
        "a SmartArt diagram with no cached drawing",
        Some("pptx/diagram-no-cache"),
        None,
    ),
    (
        "a 3-D model drawn from its fallback picture",
        Some("pptx/model"),
        None,
    ),
    (
        "an embedded object drawn from its preview",
        Some("pptx/object-preview"),
        None,
    ),
    (
        "an ink drawing drawn from its still picture",
        Some("pptx/ink"),
        None,
    ),
    (
        "an embedded media frame drawn from its still picture",
        Some("pptx/media-frame"),
        None,
    ),
    (
        "legacy .doc, .xls and .ppt",
        None,
        Some(
            "outside this comparison: the engine reads those formats only, with their structure lost, and rendering them is a separate body of work",
        ),
    ),
    (
        "equations",
        None,
        Some("the writer emits no equation, so no recorded page carries one"),
    ),
    ("picture flip", Some("pptx/flipped-picture"), None),
    ("picture rotation", Some("pptx/rotated-picture"), None),
    (
        "picture transparency",
        Some("pptx/transparent-picture"),
        None,
    ),
    ("picture effects", Some("pptx/picture-effects"), None),
    (
        "pictures clipped to a preset shape",
        Some("pptx/clipped-picture"),
        None,
    ),
    ("metafile pictures", Some("pptx/metafile-picture"), None),
    ("non-PNG raster pictures", Some("pptx/gif-picture"), None),
    (
        "floating pictures and wrap",
        Some("docx/floating-picture-wrap"),
        None,
    ),
];

/// The coverage table, checked and in the report's shape.
///
/// # Errors
///
/// A feature names no corpus document and states no reason, names both a document and a reason,
/// names a document the corpus does not declare, or states an empty reason.
pub fn coverage() -> Result<Vec<Feature>, String> {
    checked(COVERAGE)
}

/// The same check over a stated table, so a test can put a contradictory row in front of the rule
/// without editing [`COVERAGE`].
pub(crate) fn checked(
    table: &[(&'static str, Option<&'static str>, Option<&'static str>)],
) -> Result<Vec<Feature>, String> {
    let known: BTreeSet<&str> = corpus::documents()
        .iter()
        .map(|document| document.id)
        .collect();
    let mut rows = Vec::with_capacity(table.len());
    for (feature, document, reason) in table {
        if feature.trim().is_empty() {
            return Err("the coverage table states a feature with no name".to_string());
        }
        match (document, reason) {
            (None, None) => {
                return Err(format!(
                    "the coverage table states no document and no reason for {feature}"
                ));
            }
            (Some(_), Some(_)) => {
                return Err(format!(
                    "the coverage table states both a document and a reason for {feature}"
                ));
            }
            (None, Some(reason)) if reason.trim().is_empty() => {
                return Err(format!(
                    "the coverage table states an empty reason for {feature}"
                ));
            }
            (Some(document), _) if !known.contains(document) => {
                return Err(format!(
                    "the coverage table names {document} for {feature}, and the corpus declares no such document"
                ));
            }
            _ => {}
        }
        rows.push(Feature {
            feature,
            document: *document,
            reason: *reason,
        });
    }
    Ok(rows)
}

/// What the Office half judged.
#[derive(Debug)]
pub struct Judged {
    /// Each corpus document's outcome.
    pub outcomes: Vec<DocumentOutcome>,
    /// Each workbook's cell comparison, in corpus order.
    pub cells: Vec<CellOutcome>,
    /// Why the Office half judged nothing, when this machine's face set is not the record's. The
    /// Office cases are then reported as not compared — neither a pass nor a failure — because a
    /// picture is only comparable under the set it was drawn with. The workbook cells are compared
    /// either way: no face decides a value.
    pub not_compared: Option<String>,
    /// The pixel metric's controls, run whenever the Office half compares pages.
    pub controls: Vec<Control>,
}

/// Compare the named corpus documents against the record at `root` — every document the corpus
/// declares when `documents` is empty.
///
/// Each document is produced in a temporary area that is removed when the call ends — by the writer,
/// or by the builder a direct document names — and the record is read from its committed home. A
/// record that cannot be read is not a failure
/// of this half: every document is then reported as not compared, with the record's own sentence,
/// so a reader sees that the outside opinion is missing rather than that the engine disagreed with
/// it.
///
/// A record written under another ambient state — another reading of the pages, another comparison,
/// another line band, gap or picture floor — is **refused**: the record's lines, pictures and paints
/// were grouped by those numbers, so judging with different ones would report the difference as a
/// drawing defect.
/// The refusal is the same one `verify` answers, and it is answered before a page is judged.
///
/// The Office half runs on a machine whose faces match the record's, and says so when they do not:
/// the engine draws a character its own face cannot in a face this machine installs, so another set
/// is another picture, and its pages are reported as not compared rather than judged. The set's own
/// digest is the whole check: it folds in every face's family, weight, slant and file digest, so a set
/// that holds another face, or another version of one, is another picture whatever its pages do. A
/// run whose digest matches therefore draws with the files the record drew with, and its pages are
/// compared.
///
/// # Errors
///
/// The record was produced under another identity ([`Error::Refused`]); the temporary area cannot be
/// created, the corpus's assets cannot be written, the record holds no pixel fraction for a compared
/// page, or the engine's writer does not produce a document the corpus declares ([`Error::Failed`]).
/// A render the engine refuses is a mechanism failure in the document's outcome, not an error of the
/// run.
pub fn run(
    tolerances: &OfficeTolerances,
    root: &std::path::Path,
    documents: &[String],
) -> Result<Judged, Error> {
    let temp = TempArea::new("office").map_err(Error::Failed)?;
    let assets =
        Assets::write(&temp.path().join("assets"), corpus::ASSETS).map_err(Error::Failed)?;
    let wanted: BTreeSet<&str> = documents.iter().map(String::as_str).collect();
    let mut fonts_map: BTreeMap<String, String> = BTreeMap::new();
    let mut run_families: BTreeSet<String> = BTreeSet::new();
    // The ambient state is checked from the identity alone, before any document is read: a record
    // grouped by other numbers means something else, whatever its documents do.
    let (record, pages_absence) = match Record::identity(root) {
        Ok((identity, _)) => {
            let ambient = identity.ambient_differences(&run::ambient());
            if !ambient.is_empty() {
                return Err(Error::Refused(format!(
                    "the record was produced under another identity: {}",
                    ambient.join("; ")
                )));
            }
            let set = Faces::system().digest();
            let absence = (identity.engine_fonts.digest != set).then(|| {
                format!(
                    "the engine's face set is {set}, and the record states {}; a picture is only \
                     comparable under the set it was drawn with, so run the oracle's `record` \
                     mode on a machine whose faces match",
                    identity.engine_fonts.digest
                )
            });
            for face in &identity.fonts.faces {
                fonts_map.insert(face.face.clone(), face.family.clone());
            }
            run_families = Faces::system().names().into_iter().collect();
            (Record::read(root, identity), absence)
        }
        Err(reason) => (Err(reason), None),
    };
    let fractions = match (&record, &pages_absence) {
        (Ok(record), None) => match Fractions::read_for(root, record) {
            Ok(fractions) => Some(fractions),
            Err(reason) => return Err(Error::Refused(reason)),
        },
        _ => None,
    };
    let mut outcomes = Vec::with_capacity(corpus::documents().len());
    let mut cells = Vec::new();
    let mut controls = Vec::new();
    let mut controls_done = false;
    for document in corpus::documents()
        .iter()
        .filter(|document| wanted.is_empty() || wanted.contains(document.id))
    {
        let built = engine::build(document, temp.path(), &assets).map_err(|error| {
            Error::Failed(format!(
                "the engine's writer did not produce {}: {error}",
                document.id
            ))
        })?;
        // A page is compared only under the face set it was drawn with; a cell's value is decided by
        // no face, so the workbook comparison runs whatever this machine's faces are.
        if pages_absence.is_none() {
            // The record was written by an outside program drawing with this machine's own faces, so
            // the engine draws with them too: the comparison is of two pictures of one machine's
            // fonts.
            let (rendered, marks) = document_engine::test_support::drawn::render_with_marks(
                &built.path,
                document.name(),
                Faces::system(),
            );
            let mut outcome = match &record {
                Ok(record) => compare_entry_with_marks(
                    document,
                    record_entry(record, document.id),
                    &rendered,
                    &marks,
                    tolerances,
                ),
                Err(reason) => uncovered(
                    document,
                    &rendered,
                    &format!("the record cannot be read: {reason}"),
                ),
            };
            if let (Ok(record), Some(fractions)) = (&record, &fractions) {
                compare_pixels(
                    document,
                    record.documents.get(document.id),
                    &rendered,
                    &marks,
                    &mut outcome,
                    root,
                    fractions,
                    &fonts_map,
                    &run_families,
                    tolerances,
                    &mut controls,
                    &mut controls_done,
                )?;
            }
            // A refusal can carry a path; the report must not change between runs.
            outcome.redact(&[temp.path()]);
            outcomes.push(outcome);
        }
        if document.format == Format::Xlsx {
            let mut outcome = match &record {
                Ok(record) => cells::compare(document, &built, record_entry(record, document.id)),
                Err(reason) => CellOutcome::uncovered(
                    document.id,
                    format!("the record cannot be read: {reason}"),
                ),
            };
            outcome.redact(&[temp.path()]);
            cells.push(outcome);
        }
    }
    if pages_absence.is_none()
        && !controls_done
        && outcomes.iter().any(DocumentOutcome::any_page_compared)
    {
        controls.extend(fallback_pixel_controls(
            root,
            record.as_ref().ok(),
            tolerances,
        ));
    }
    Ok(Judged {
        outcomes,
        cells,
        not_compared: pages_absence,
        controls,
    })
}

/// Compare one corpus document with its record entry, with the engine page's drawn marks supplied
/// by the test-support surface: the painted areas, paths, line colours and paint order the public
/// answer does not carry.
///
/// A document the record does not cover — refused or absent — is reported as not compared rather
/// than as a divergence: the comparison has no outside opinion to judge against.
#[must_use]
pub fn compare_entry_with_marks(
    document: &Document,
    entry: RecordEntry<'_>,
    rendered: &Rendered,
    marks: &[PageMarks],
    tolerances: &OfficeTolerances,
) -> DocumentOutcome {
    let entry = match entry {
        RecordEntry::Entry(entry) => entry,
        RecordEntry::Refused(reason) => {
            return uncovered(
                document,
                rendered,
                &format!("the record refused {}: {reason}", document.id),
            );
        }
        RecordEntry::Missing => {
            return uncovered(
                document,
                rendered,
                &format!(
                    "the record holds no entry for {}: run the oracle's `record` mode to cover it",
                    document.id
                ),
            );
        }
    };
    let family = family_of(document.format);
    let mut outcome = DocumentOutcome {
        document: document.id.to_string(),
        family,
        class: Class::Text,
        engine_pages: None,
        outside_pages: Some(entry.pages.pages.len() as u32),
        pages: Vec::new(),
        divergences: Vec::new(),
        stated: Vec::new(),
        not_compared: Vec::new(),
        mechanism_failures: Vec::new(),
    };
    let Rendered::Pages { pages, .. } = rendered else {
        let Rendered::Refused(failure) = rendered else {
            unreachable!("`Rendered` has two arms")
        };
        outcome.mechanism_failures.push(MechanismFailure {
            page: None,
            kind: MechanismKind::EngineRefused,
            detail: format!(
                "the engine refused to render {}, which the record covers ({}): {}",
                document.id, failure.class, failure.reason
            ),
        });
        return outcome;
    };
    outcome.engine_pages = Some(pages.len() as u32);
    // A workbook whose layout is not claimed states no geometry, so each side lays its cells out
    // on its own defaults: its pages are not a picture claim, and the record says so. Every page is
    // reported with that statement rather than compared, and the page count is not a divergence
    // either — what such a document is recorded for is the cell comparison, which runs below. A
    // document the reference cannot lay out is not a picture claim either, with its own reason.
    let unclaimed = match document.layout {
        corpus::Layout::PagesClaimed => None,
        corpus::Layout::CellsOnly => Some(corpus::LAYOUT_NOT_CLAIMED),
        corpus::Layout::ReferenceRefused(reason) => Some(reason),
    };
    if let Some(reason) = unclaimed {
        for page in pages {
            outcome.pages.push(PageOutcome {
                page: page.number as u32,
                engine: None,
                outside: None,
                outside_points: None,
                engine_points: Some((page.width_pt, page.height_pt)),
                pixels: None,
                office_pixels: None,
                outcome: PageState::NotCompared,
            });
            outcome.not_compared.push(NotCompared {
                page: Some(page.number as u32),
                reason: reason.to_string(),
            });
        }
        return outcome;
    }
    if pages.len() as u32 != entry.pages.pages.len() as u32 {
        outcome.divergences.push(Divergence::new(
            None,
            DivergenceKind::PageCount,
            Attribution::Undetermined,
            format!(
                "the engine holds {} and the record holds {}",
                page_count(pages.len()),
                page_count(entry.pages.pages.len())
            ),
        ));
    }
    for engine_page in pages {
        let number = engine_page.number as u32;
        let Some(record_page) = entry
            .pages
            .pages
            .iter()
            .find(|record| record.page == number)
        else {
            outcome.pages.push(PageOutcome {
                page: number,
                engine: None,
                outside: None,
                outside_points: None,
                engine_points: Some((engine_page.width_pt, engine_page.height_pt)),
                pixels: None,
                office_pixels: None,
                outcome: PageState::NotCompared,
            });
            outcome.not_compared.push(NotCompared {
                page: Some(number),
                reason: "the record holds no such page".to_string(),
            });
            continue;
        };
        let page_marks = marks
            .iter()
            .find(|page| page.number as u32 == number)
            .expect("the renderer returns marks for every page");
        let (page, divergences) =
            compare_page(number, record_page, engine_page, page_marks, tolerances);
        outcome.pages.push(page);
        outcome.divergences.extend(divergences);
    }
    for record_page in &entry.pages.pages {
        if pages
            .iter()
            .any(|engine_page| engine_page.number as u32 == record_page.page)
        {
            continue;
        }
        outcome.pages.push(PageOutcome {
            page: record_page.page,
            engine: None,
            outside: None,
            outside_points: Some((record_page.width_pt, record_page.height_pt)),
            engine_points: None,
            pixels: None,
            office_pixels: None,
            outcome: PageState::NotCompared,
        });
        outcome.not_compared.push(NotCompared {
            page: Some(record_page.page),
            reason: "the engine holds no such page".to_string(),
        });
    }
    for divergence in &mut outcome.divergences {
        divergence.key = key(
            family,
            document.id,
            divergence.page,
            divergence.kind,
            &divergence.sub,
        );
    }
    // The record's line height is a fraction of a point taller than the engine's for the same face
    // and size, and the difference accumulates down a long page; the witness documents are the ones
    // the report states it for.
    if statements::line_height_document(&outcome) {
        let substituted: Vec<&str> = entry
            .faces
            .not_metric_compatible
            .iter()
            .map(|face| face.face.as_str())
            .collect();
        let script = if substituted.is_empty() {
            String::new()
        } else {
            format!(
                " A line of script text is drawn in a face the reference substituted on this machine \
                 ({}), whose height and advances differ, so such a line can sit much further and \
                 break elsewhere.",
                substituted.join(", ")
            )
        };
        outcome.stated.push(Stated {
            page: None,
            kind: StatedKind::LineHeight,
            detail: format!(
                "the record's line height is a fraction of a point taller than the engine's own for \
                 the same face and size (11.55 points against 11.499 at ten); every recorded page \
                 is within the tolerance, the difference accumulates down a long page, and its cause \
                 is not established.{script} Nearly every divergence above is that difference; one \
                 that is not a line's placement, a line's break or a page's count is not explained \
                 by it"
            ),
        });
    }
    outcome
}

/// A document the comparison has no outside opinion for, with the reason.
fn uncovered(document: &Document, rendered: &Rendered, reason: &str) -> DocumentOutcome {
    let engine_pages = match rendered {
        Rendered::Pages { pages, .. } => Some(pages.len() as u32),
        Rendered::Refused(_) => None,
    };
    DocumentOutcome {
        document: document.id.to_string(),
        family: family_of(document.format),
        class: Class::Text,
        engine_pages,
        outside_pages: None,
        pages: Vec::new(),
        divergences: Vec::new(),
        stated: Vec::new(),
        not_compared: vec![NotCompared {
            page: None,
            reason: reason.to_string(),
        }],
        mechanism_failures: Vec::new(),
    }
}

/// The vocabulary's family for a corpus format.
fn family_of(format: Format) -> Family {
    match format {
        Format::Docx => Family::Docx,
        Format::Pptx => Family::Pptx,
        Format::Xlsx => Family::Xlsx,
    }
}

/// One matched pair of elements across the two pages, with where each side puts it and paints it.
#[derive(Clone)]
struct Matched {
    what: String,
    record_box: PaintBox,
    engine_box: PaintBox,
    record_order: u32,
    engine_order: u32,
}

/// The overlap of two boxes, or `None` when they do not overlap.
fn intersect(one: PaintBox, other: PaintBox) -> Option<PaintBox> {
    if !one.overlaps(other) {
        return None;
    }
    let left = one.x.max(other.x);
    let top = one.y.max(other.y);
    let right = (one.x + one.width).min(other.x + other.width);
    let bottom = (one.y + one.height).min(other.y + other.height);
    Some(PaintBox {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    })
}

/// One page's comparison: its size, its lines, its pictures, its painted areas and strokes, their
/// order, and whether it drew text.
fn compare_page(
    number: u32,
    record: &PageRecord,
    engine: &RenderedPage,
    marks: &PageMarks,
    tolerances: &OfficeTolerances,
) -> (PageOutcome, Vec<Divergence>) {
    let mut divergences = Vec::new();
    let (engine_lines, engine_pictures, engine_fills, engine_paths) = (
        marks.lines.as_slice(),
        marks.pictures.as_slice(),
        marks.fills.as_slice(),
        marks.paths.as_slice(),
    );
    // What the page itself shows: whether the two sides say the same words in the same order,
    // whether they agree once a dot leader is set aside, and whether the only word one side lacks
    // is a formula value it named.
    let recorded_texts: Vec<String> = record
        .lines
        .iter()
        .map(recorded_line_comparison_text)
        .collect();
    let drawn_texts: Vec<String> = engine_lines.iter().map(folded_engine_line).collect();
    let recorded_words = words_of(recorded_texts.iter().map(String::as_str));
    let drawn_words = words_of(drawn_texts.iter().map(String::as_str));
    let text_cause = if recorded_words == drawn_words {
        Cause::WordsAgree
    } else if without_leaders(&page_text(recorded_texts.iter().map(String::as_str)))
        == without_leaders(&page_text(drawn_texts.iter().map(String::as_str)))
    {
        Cause::DotsDiffer
    } else if is_subsequence(&drawn_words, &recorded_words) && names_formula(engine) {
        // The workbook states a formula and no value for it, so the engine draws nothing where the
        // record holds the value the outside suite computed. What the engine drew is what the
        // workbook says; the word it could not draw is named in its own report.
        Cause::FormulaValue
    } else {
        Cause::Unexplained
    };
    if engine.picture.is_none() && !marks.picture_over_budget {
        divergences.push(Divergence::new(
            Some(number),
            DivergenceKind::EngineFailed,
            Attribution::Engine,
            "the engine produced no picture for a page the record holds".to_string(),
        ));
    }
    if (record.width_pt - engine.width_pt).abs() > tolerances.page_size_pt
        || (record.height_pt - engine.height_pt).abs() > tolerances.page_size_pt
    {
        // A page printed on the vocabulary's own default paper is the one a document that states no
        // page setup asks for; any other size is a page the comparison cannot account for.
        let canvas = &document_engine::vocabulary::vocabulary().page;
        let default_paper = (engine.width_pt - canvas.width_pt).abs() <= tolerances.page_size_pt
            && (engine.height_pt - canvas.height_pt).abs() <= tolerances.page_size_pt;
        divergences.push(
            Divergence::new(
                Some(number),
                DivergenceKind::PageSize,
                Attribution::Undetermined,
                format!(
                    "the record holds a page of {:.3} by {:.3} pt and the engine draws {:.3} by \
                     {:.3} pt",
                    record.width_pt, record.height_pt, engine.width_pt, engine.height_pt
                ),
            )
            .because(if default_paper {
                Cause::DefaultPaper
            } else {
                Cause::Unexplained
            }),
        );
    }
    let mut matched = Vec::new();
    let (line_divergences, line_matched) =
        compare_lines(number, &record.lines, engine_lines, tolerances, text_cause);
    divergences.extend(line_divergences);
    matched.extend(line_matched);
    let (picture_divergences, picture_matched) =
        compare_pictures(number, &record.pictures, engine_pictures, tolerances);
    divergences.extend(picture_divergences);
    matched.extend(picture_matched);
    let (record_areas, record_paths) = paint::record_paint(record);
    let page_area = record.width_pt * record.height_pt;
    let chart_page = record.kind.as_deref() == Some("chart");
    let (engine_areas, engine_paths) =
        paint::engine_paint(engine_fills, engine_paths, page_area, chart_page);
    let (area_divergences, area_matched) =
        compare_areas(number, &record_areas, &engine_areas, tolerances);
    divergences.extend(area_divergences);
    matched.extend(area_matched);
    let (path_divergences, path_matched) =
        compare_paths(number, &record_paths, &engine_paths, tolerances);
    divergences.extend(path_divergences);
    matched.extend(path_matched);
    divergences.extend(compare_order(number, &matched));
    let recorded = drew_text(&record.faces, tolerances);
    let drawn = drew_text(&engine.faces, tolerances);
    if recorded != drawn {
        let detail = if recorded {
            "the record's page drew text and the engine's page drew none"
        } else {
            "the engine's page drew text and the record's page drew none"
        };
        divergences.push(Divergence::new(
            Some(number),
            DivergenceKind::Faces,
            Attribution::Undetermined,
            detail.to_string(),
        ));
    }
    if chart_page && engine.picture.is_some() {
        let frame = record.chart_frame.as_ref();
        let position = tolerances.fill_position_tolerance_pt;
        let extent = tolerances.fill_extent_tolerance_pt;
        let covers_frame = |fill: &Area, frame: &crate::oracle::record::FrameRecord| {
            (fill.x - frame.x_pt).abs() <= position
                && (fill.y - frame.y_pt).abs() <= position
                && (fill.width - frame.width_pt).abs() <= extent
                && (fill.height - frame.height_pt).abs() <= extent
        };
        let full_page = |area: &Area| {
            page_area > 0.0
                && area.width * area.height >= crate::oracle::ink::BACKGROUND_FRACTION * page_area
        };
        let other_paint = !engine_lines.is_empty()
            || !engine_pictures.is_empty()
            || !engine_paths.is_empty()
            || engine_areas.iter().any(|area| !full_page(area));
        let background = |area: &Area| {
            full_page(area)
                && !(other_paint && frame.is_some_and(|frame| covers_frame(area, frame)))
        };
        let content_areas: Vec<&Area> = engine_areas
            .iter()
            .filter(|area| !background(area))
            .collect();
        if let Some(frame) = frame {
            let area = PaintBox {
                x: frame.x_pt,
                y: frame.y_pt,
                width: frame.width_pt,
                height: frame.height_pt,
            };
            let covers = content_areas.iter().any(|fill| covers_frame(fill, frame));
            let mut union: Option<(f64, f64, f64, f64)> = None;
            let mut include = |candidate: PaintBox| {
                let Some(clipped) = intersect(candidate, area) else {
                    return;
                };
                union = Some(match union {
                    Some((left, top, right, bottom)) => (
                        left.min(clipped.x),
                        top.min(clipped.y),
                        right.max(clipped.x + clipped.width),
                        bottom.max(clipped.y + clipped.height),
                    ),
                    None => (
                        clipped.x,
                        clipped.y,
                        clipped.x + clipped.width,
                        clipped.y + clipped.height,
                    ),
                });
            };
            for fill in &content_areas {
                include(PaintBox {
                    x: fill.x,
                    y: fill.y,
                    width: fill.width,
                    height: fill.height,
                });
            }
            for line in engine_lines {
                let text = paint::line_box(line.x_pt, line.y_pt, line.size_pt, line.width_pt);
                include(PaintBox {
                    x: text.x,
                    y: text.y,
                    width: text.width,
                    height: text.height,
                });
            }
            for picture in engine_pictures {
                include(PaintBox {
                    x: picture.x_pt,
                    y: picture.y_pt,
                    width: picture.width_pt,
                    height: picture.height_pt,
                });
            }
            for path in &engine_paths {
                if let Some((left, top, right, bottom)) = paint::geometry_bounds(&path.segments) {
                    include(PaintBox {
                        x: left,
                        y: top,
                        width: (right - left).max(0.0),
                        height: (bottom - top).max(0.0),
                    });
                }
            }
            let occupies = union.is_some_and(|(left, top, right, bottom)| {
                right - left >= area.width * 0.5 && bottom - top >= area.height * 0.5
            });
            if !covers && !occupies {
                divergences.push(Divergence::new(
                    Some(number),
                    DivergenceKind::ChartFrame,
                    Attribution::Engine,
                    format!(
                        "the chart page's declared frame ({:.1}, {:.1}, {:.1} by {:.1} pt) holds no chart drawing",
                        frame.x_pt, frame.y_pt, frame.width_pt, frame.height_pt
                    ),
                ));
            }
        }
        let blank = engine_lines.is_empty()
            && content_areas.is_empty()
            && engine_paths.is_empty()
            && engine_pictures.is_empty();
        if blank {
            divergences.push(Divergence::new(
                Some(number),
                DivergenceKind::ChartBlank,
                Attribution::Engine,
                "a declared chart page draws nothing".to_string(),
            ));
        }
    }
    let outcome = PageOutcome {
        page: number,
        engine: None,
        outside: None,
        outside_points: Some((record.width_pt, record.height_pt)),
        engine_points: Some((engine.width_pt, engine.height_pt)),
        pixels: None,
        office_pixels: None,
        outcome: if divergences.is_empty() {
            PageState::Pass
        } else {
            PageState::Divergence
        },
    };
    (outcome, divergences)
}

/// One paired record and engine line for the draw-order comparison.
fn line_matched(line: &LineRecord, placed: &MarkedLine) -> Matched {
    Matched {
        what: format!("the line {:?}", recorded_line_text(line)),
        record_box: paint::line_box(line.x_pt, line.y_pt, line.size_pt, line.width_pt),
        engine_box: paint::line_box(placed.x_pt, placed.y_pt, placed.size_pt, placed.width_pt),
        record_order: line.order,
        engine_order: placed.order,
    }
}

/// The lines the record holds and the engine does not draw, the ones it draws elsewhere, and the
/// matched pairs whose colour and place in the paint order are compared.
fn compare_lines(
    number: u32,
    recorded: &[LineRecord],
    drawn: &[MarkedLine],
    tolerances: &OfficeTolerances,
    cause: Cause,
) -> (Vec<Divergence>, Vec<Matched>) {
    let recorded: Vec<(&LineRecord, String)> = recorded
        .iter()
        .map(|line| (line, normalise(&recorded_line_comparison_text(line))))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    let drawn: Vec<(&MarkedLine, String)> = drawn
        .iter()
        .map(|line| (line, normalise(&folded_engine_line(line))))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    let (mut matched_record, matched_engine) = pair_candidates(
        &recorded,
        &drawn,
        |(recorded_line, text), (drawn_line, other)| {
            if text != other {
                return None;
            }
            let dx = (recorded_line.x_pt - drawn_line.x_pt).abs();
            let dy = (recorded_line.y_pt - drawn_line.y_pt).abs();
            let size = (recorded_line.size_pt - drawn_line.size_pt).abs();
            (dx <= tolerances.line_position_tolerance_pt
                && dy <= tolerances.line_position_tolerance_pt
                && size <= tolerances.line_size_tolerance_pt)
                .then_some(dx * dx + dy * dy)
        },
    );
    let mut claimed = claimed_by(&matched_engine);
    let mut divergences = Vec::new();
    let mut matched = Vec::new();
    for (index, (line, text)) in recorded.iter().enumerate() {
        if let Some(other) = matched_record[index] {
            let (placed, _) = drawn[other];
            if let Some(divergence) =
                line_colour_divergence(number, line, placed, cause, tolerances)
            {
                divergences.push(divergence);
            }
            matched.push(line_matched(line, placed));
            continue;
        }
        let mut nearest: Option<(f64, usize)> = None;
        for (other, (placed, candidate)) in drawn.iter().enumerate() {
            if claimed[other] || candidate != text {
                continue;
            }
            let distance = (line.x_pt - placed.x_pt).powi(2) + (line.y_pt - placed.y_pt).powi(2);
            if nearest.is_none_or(|(best, _)| distance < best) {
                nearest = Some((distance, other));
            }
        }
        if let Some((_, other)) = nearest {
            claimed[other] = true;
            matched_record[index] = Some(other);
            let (placed, _) = drawn[other];
            let moved = (line.x_pt - placed.x_pt).abs() > tolerances.line_position_tolerance_pt
                || (line.y_pt - placed.y_pt).abs() > tolerances.line_position_tolerance_pt;
            let resized = (line.size_pt - placed.size_pt).abs() > tolerances.line_size_tolerance_pt;
            let shown = recorded_line_text(line);
            let note = substitute_symbol_note(line, tolerances);
            if moved {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Text,
                        "moved",
                        Attribution::Undetermined,
                        format!(
                            "the recorded line {:?} is at ({:.3}, {:.3}) pt and the engine draws \
                             it at ({:.3}, {:.3}) pt: beyond the position tolerance{}",
                            shown, line.x_pt, line.y_pt, placed.x_pt, placed.y_pt, note
                        ),
                    )
                    .because(cause),
                );
            }
            if resized {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Text,
                        "resized",
                        Attribution::Undetermined,
                        format!(
                            "the recorded line {:?} is in {:.3} pt and the engine draws it in \
                             {:.3} pt: beyond the size tolerance{}",
                            shown, line.size_pt, placed.size_pt, note
                        ),
                    )
                    .because(cause),
                );
            }
            if let Some(divergence) =
                line_colour_divergence(number, line, placed, cause, tolerances)
            {
                divergences.push(divergence);
            }
            matched.push(line_matched(line, placed));
        }
    }
    push_missing_extra(
        &recorded,
        &drawn,
        &matched_record,
        &claimed,
        &mut divergences,
        |_, (line, _)| {
            Divergence::about(
                Some(number),
                DivergenceKind::Text,
                "missing",
                Attribution::Undetermined,
                format!(
                    "the recorded line {:?} at ({:.3}, {:.3}) pt is missing from the engine's \
                     page{}",
                    recorded_line_text(line),
                    line.x_pt,
                    line.y_pt,
                    substitute_symbol_note(line, tolerances)
                ),
            )
            .because(cause)
        },
        |_, (line, _)| {
            Divergence::about(
                Some(number),
                DivergenceKind::Text,
                "extra",
                Attribution::Undetermined,
                format!(
                    "the engine draws the line {:?} at ({:.3}, {:.3}) pt, which the record does \
                     not hold",
                    line.text, line.x_pt, line.y_pt
                ),
            )
            .because(cause)
        },
    );
    (divergences, matched)
}

/// The colour divergence between one recorded line and the engine line paired with it, when their
/// eight-bit colours differ.
fn line_colour_divergence(
    number: u32,
    line: &LineRecord,
    placed: &MarkedLine,
    cause: Cause,
    tolerances: &OfficeTolerances,
) -> Option<Divergence> {
    let drawn = paint::quantise(placed.colour);
    (line.colour != drawn).then(|| {
        Divergence::about(
            Some(number),
            DivergenceKind::Text,
            "colour",
            Attribution::Undetermined,
            format!(
                "the recorded line {:?} is drawn in {} and the engine draws it in {}{}",
                recorded_line_text(line),
                colour_text(line.colour),
                colour_text(drawn),
                substitute_symbol_note(line, tolerances)
            ),
        )
        .because(cause)
    })
}

/// One paired record and engine picture for the draw-order comparison.
fn picture_matched(picture: &PictureRecord, drawn: &MarkedPicture) -> Matched {
    Matched {
        what: format!(
            "the picture at ({:.3}, {:.3}) pt",
            picture.x_pt, picture.y_pt
        ),
        record_box: PaintBox {
            x: picture.x_pt,
            y: picture.y_pt,
            width: picture.width_pt,
            height: picture.height_pt,
        },
        engine_box: PaintBox {
            x: drawn.x_pt,
            y: drawn.y_pt,
            width: drawn.width_pt,
            height: drawn.height_pt,
        },
        record_order: picture.order,
        engine_order: drawn.order,
    }
}

/// The pictures the record holds and the engine does not draw, and the ones it draws and the record
/// does not hold.
fn compare_pictures(
    number: u32,
    recorded: &[PictureRecord],
    drawn: &[MarkedPicture],
    tolerances: &OfficeTolerances,
) -> (Vec<Divergence>, Vec<Matched>) {
    let (matched_record, matched_engine) = pair_candidates(recorded, drawn, |recorded, drawn| {
        let dx = (recorded.x_pt - drawn.x_pt).abs();
        let dy = (recorded.y_pt - drawn.y_pt).abs();
        let width = (recorded.width_pt - drawn.width_pt).abs();
        let height = (recorded.height_pt - drawn.height_pt).abs();
        (dx <= tolerances.picture_position_tolerance_pt
            && dy <= tolerances.picture_position_tolerance_pt
            && width <= tolerances.picture_size_tolerance_pt
            && height <= tolerances.picture_size_tolerance_pt)
            .then_some(dx * dx + dy * dy)
    });
    let claimed = claimed_by(&matched_engine);
    let mut matched = Vec::new();
    for (index, picture) in recorded.iter().enumerate() {
        if let Some(other) = matched_record[index] {
            matched.push(picture_matched(picture, &drawn[other]));
        }
    }
    // A picture whose box moved but still overlaps its recorded box is paired for the draw-order
    // comparison; it remains missing and extra structurally because its box is beyond the picture
    // tolerance. An unrelated same-size picture elsewhere is not treated as the moved one.
    let unmatched_recorded: Vec<&PictureRecord> = recorded
        .iter()
        .enumerate()
        .filter(|(index, _)| matched_record[*index].is_none())
        .map(|(_, picture)| picture)
        .collect();
    let unmatched_drawn: Vec<&MarkedPicture> = drawn
        .iter()
        .enumerate()
        .filter(|(index, _)| !claimed[*index])
        .map(|(_, picture)| picture)
        .collect();
    let (moved_record, _) = pair_candidates(
        &unmatched_recorded,
        &unmatched_drawn,
        |picture, drawn_picture| {
            let same_size = (picture.width_pt - drawn_picture.width_pt).abs()
                <= tolerances.picture_size_tolerance_pt
                && (picture.height_pt - drawn_picture.height_pt).abs()
                    <= tolerances.picture_size_tolerance_pt;
            let record_box = PaintBox {
                x: picture.x_pt,
                y: picture.y_pt,
                width: picture.width_pt,
                height: picture.height_pt,
            };
            let drawn_box = PaintBox {
                x: drawn_picture.x_pt,
                y: drawn_picture.y_pt,
                width: drawn_picture.width_pt,
                height: drawn_picture.height_pt,
            };
            (same_size && record_box.overlaps(drawn_box)).then_some(
                (picture.x_pt - drawn_picture.x_pt).powi(2)
                    + (picture.y_pt - drawn_picture.y_pt).powi(2),
            )
        },
    );
    for (picture, pair) in unmatched_recorded.iter().zip(moved_record) {
        if let Some(other) = pair {
            matched.push(picture_matched(picture, unmatched_drawn[other]));
        }
    }
    let moved = recorded.iter().enumerate().any(|(index, picture)| {
        matched_record[index].is_none()
            && drawn.iter().any(|drawn| {
                (picture.width_pt - drawn.width_pt).abs() <= tolerances.picture_size_tolerance_pt
                    && (picture.height_pt - drawn.height_pt).abs()
                        <= tolerances.picture_size_tolerance_pt
            })
    });
    let cause = if moved {
        Cause::PictureMoved
    } else {
        Cause::Unexplained
    };
    let mut divergences = Vec::new();
    for (index, picture) in recorded.iter().enumerate() {
        let Some(other) = matched_record[index] else {
            continue;
        };
        let drawn_picture = &drawn[other];
        let raw = (picture.rotation_deg - drawn_picture.rotation_deg).rem_euclid(360.0);
        let difference = raw.min(360.0 - raw);
        if difference > 0.5
            || picture.flip_h != drawn_picture.flip_h
            || picture.flip_v != drawn_picture.flip_v
        {
            divergences.push(
                Divergence::about(
                    Some(number),
                    DivergenceKind::Picture,
                    "orientation",
                    Attribution::Undetermined,
                    format!(
                        "the recorded picture is turned {:.3} deg (flip h {}, v {}) and the engine \
                         draws it turned {:.3} deg (flip h {}, v {})",
                        picture.rotation_deg,
                        picture.flip_h,
                        picture.flip_v,
                        drawn_picture.rotation_deg,
                        drawn_picture.flip_h,
                        drawn_picture.flip_v
                    ),
                )
                .because(cause),
            );
        }
    }
    push_missing_extra(
        recorded,
        drawn,
        &matched_record,
        &claimed,
        &mut divergences,
        |_, picture| {
            Divergence::about(
                Some(number),
                DivergenceKind::Picture,
                "missing",
                Attribution::Undetermined,
                format!(
                    "the recorded picture at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, is missing from \
                     the engine's page",
                    picture.x_pt, picture.y_pt, picture.width_pt, picture.height_pt
                ),
            )
            .because(cause)
        },
        |_, picture| {
            Divergence::about(
                Some(number),
                DivergenceKind::Picture,
                "extra",
                Attribution::Undetermined,
                format!(
                    "the engine draws a picture at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, which the \
                     record does not hold",
                    picture.x_pt, picture.y_pt, picture.width_pt, picture.height_pt
                ),
            )
            .because(cause)
        },
    );
    (divergences, matched)
}

/// One paired record and engine painted area for the draw-order comparison.
fn area_matched(area: &Area, drawn_area: &Area) -> Matched {
    Matched {
        what: format!("the painted area at ({:.3}, {:.3}) pt", area.x, area.y),
        record_box: PaintBox {
            x: area.x,
            y: area.y,
            width: area.width,
            height: area.height,
        },
        engine_box: PaintBox {
            x: drawn_area.x,
            y: drawn_area.y,
            width: drawn_area.width,
            height: drawn_area.height,
        },
        record_order: area.order,
        engine_order: drawn_area.order,
    }
}

/// The painted areas — rules, borders and fills — the two pages hold.
fn compare_areas(
    number: u32,
    recorded: &[Area],
    drawn: &[Area],
    tolerances: &OfficeTolerances,
) -> (Vec<Divergence>, Vec<Matched>) {
    let (mut matched_record, matched_engine) =
        pair_candidates(recorded, drawn, |recorded, drawn| {
            let dx = (recorded.x - drawn.x).abs();
            let dy = (recorded.y - drawn.y).abs();
            let width = (recorded.width - drawn.width).abs();
            let height = (recorded.height - drawn.height).abs();
            (dx <= tolerances.fill_position_tolerance_pt
                && dy <= tolerances.fill_position_tolerance_pt
                && width <= tolerances.fill_extent_tolerance_pt
                && height <= tolerances.fill_extent_tolerance_pt)
                .then_some(dx * dx + dy * dy)
        });
    let mut claimed = claimed_by(&matched_engine);
    let mut divergences = Vec::new();
    let mut matched = Vec::new();
    for (index, area) in recorded.iter().enumerate() {
        if let Some(other) = matched_record[index] {
            let drawn_area = &drawn[other];
            divergences.extend(area_paint_divergences(
                number, area, drawn_area, tolerances, true,
            ));
            matched.push(area_matched(area, drawn_area));
            continue;
        }
        let moved = drawn.iter().enumerate().find(|(other, candidate)| {
            !claimed[*other]
                && (area.width - candidate.width).abs() <= tolerances.fill_extent_tolerance_pt
                && (area.height - candidate.height).abs() <= tolerances.fill_extent_tolerance_pt
        });
        if let Some((other, candidate)) = moved {
            claimed[other] = true;
            matched_record[index] = Some(other);
            divergences.push(
                Divergence::about(
                    Some(number),
                    DivergenceKind::Fill,
                    "moved",
                    Attribution::Undetermined,
                    format!(
                        "the recorded painted area at ({:.3}, {:.3}) pt is painted by the engine at \
                         ({:.3}, {:.3}) pt",
                        area.x, area.y, candidate.x, candidate.y
                    ),
                )
                .because(Cause::Unexplained),
            );
            divergences.extend(area_paint_divergences(
                number, area, candidate, tolerances, false,
            ));
            matched.push(area_matched(area, candidate));
            continue;
        }
        let resized = drawn.iter().enumerate().find(|(other, candidate)| {
            !claimed[*other]
                && (area.x - candidate.x).abs() <= tolerances.fill_position_tolerance_pt
                && (area.y - candidate.y).abs() <= tolerances.fill_position_tolerance_pt
        });
        if let Some((other, candidate)) = resized {
            claimed[other] = true;
            matched_record[index] = Some(other);
            divergences.push(
                Divergence::about(
                    Some(number),
                    DivergenceKind::Fill,
                    "resized",
                    Attribution::Undetermined,
                    format!(
                        "the recorded painted area at ({:.3}, {:.3}) pt is {:.3} by {:.3} pt and the \
                         engine paints it {:.3} by {:.3} pt",
                        area.x, area.y, area.width, area.height, candidate.width, candidate.height
                    ),
                )
                .because(Cause::Unexplained),
            );
            divergences.extend(area_paint_divergences(
                number, area, candidate, tolerances, false,
            ));
            matched.push(area_matched(area, candidate));
        }
    }
    push_missing_extra(
        recorded,
        drawn,
        &matched_record,
        &claimed,
        &mut divergences,
        |_, area| {
            Divergence::about(
                Some(number),
                DivergenceKind::Fill,
                "missing",
                Attribution::Undetermined,
                format!(
                    "the recorded painted area at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, {} is \
                     missing from the engine's page",
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                    colour_text(area.colour)
                ),
            )
            .because(Cause::Unexplained)
        },
        |_, area| {
            Divergence::about(
                Some(number),
                DivergenceKind::Fill,
                "extra",
                Attribution::Undetermined,
                format!(
                    "the engine paints an area at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, {}, which \
                     the record does not hold",
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                    colour_text(area.colour)
                ),
            )
            .because(Cause::Unexplained)
        },
    );
    (divergences, matched)
}

/// The geometry, colour and alpha divergences between one recorded painted area and the engine
/// area paired with it, whichever matching branch paired them.
fn area_paint_divergences(
    number: u32,
    area: &Area,
    drawn_area: &Area,
    tolerances: &OfficeTolerances,
    check_geometry: bool,
) -> Vec<Divergence> {
    let mut divergences = Vec::new();
    let recorded_relative = paint::shifted(&area.segments, -area.x, -area.y);
    let drawn_relative = paint::shifted(&drawn_area.segments, -drawn_area.x, -drawn_area.y);
    if check_geometry
        && !same_geometry(
            &recorded_relative,
            &drawn_relative,
            tolerances.path_geometry_tolerance_pt,
        )
    {
        divergences.push(
            Divergence::about(
                Some(number),
                DivergenceKind::Fill,
                "geometry",
                Attribution::Undetermined,
                format!(
                    "the recorded painted area at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, has a \
                     geometry the engine does not draw within the {:.3} pt tolerance",
                    area.x, area.y, area.width, area.height, tolerances.path_geometry_tolerance_pt
                ),
            )
            .because(Cause::Unexplained),
        );
    }
    if area.colour != drawn_area.colour {
        divergences.push(
            Divergence::about(
                Some(number),
                DivergenceKind::Fill,
                "colour",
                Attribution::Undetermined,
                format!(
                    "the recorded painted area at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, is {} and \
                     the engine draws it {}",
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                    colour_text(area.colour),
                    colour_text(drawn_area.colour),
                ),
            )
            .because(Cause::Unexplained),
        );
    }
    if area.alpha != drawn_area.alpha {
        divergences.push(
            Divergence::about(
                Some(number),
                DivergenceKind::Fill,
                "alpha",
                Attribution::Undetermined,
                format!(
                    "the recorded painted area at ({:.3}, {:.3}) pt, {:.3} by {:.3} pt, has alpha \
                     {} and the engine paints it with alpha {}",
                    area.x, area.y, area.width, area.height, area.alpha, drawn_area.alpha,
                ),
            )
            .because(Cause::Unexplained),
        );
    }
    divergences
}

/// The stroked paths whose geometry is not an axis-aligned painted area.
fn compare_paths(
    number: u32,
    recorded: &[PathMark],
    drawn: &[PathMark],
    tolerances: &OfficeTolerances,
) -> (Vec<Divergence>, Vec<Matched>) {
    let tolerance = tolerances.path_geometry_tolerance_pt;
    let (matched_record, matched_engine) = pair_candidates(recorded, drawn, |recorded, drawn| {
        let (recorded_box, drawn_box) = (path_box(&recorded.segments), path_box(&drawn.segments));
        let distance = match (recorded_box, drawn_box) {
            (Some(a), Some(b)) => (a.x - b.x).powi(2) + (a.y - b.y).powi(2),
            _ => 0.0,
        };
        let near = matches!(
            (recorded_box, drawn_box),
            (Some(a), Some(b)) if boxes_near(a, b, tolerance)
        );
        (same_shape(&recorded.segments, &drawn.segments) || near).then_some(distance)
    });
    let claimed = claimed_by(&matched_engine);
    let mut divergences = Vec::new();
    let mut matched = Vec::new();
    for (index, path) in recorded.iter().enumerate() {
        if let Some(other) = matched_record[index] {
            let drawn_path = &drawn[other];
            if !same_geometry(
                &path.segments,
                &drawn_path.segments,
                tolerances.path_geometry_tolerance_pt,
            ) {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Path,
                        "geometry",
                        Attribution::Undetermined,
                        format!(
                            "the recorded stroked path's geometry differs from the engine's beyond \
                             the {:.3} pt tolerance",
                            tolerances.path_geometry_tolerance_pt
                        ),
                    )
                    .because(Cause::Unexplained),
                );
            }
            if (path.width - drawn_path.width).abs() > tolerances.stroke_width_tolerance_pt {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Path,
                        "width",
                        Attribution::Undetermined,
                        format!(
                            "the recorded stroked path is {:.3} pt wide and the engine draws it \
                             {:.3} pt wide",
                            path.width, drawn_path.width
                        ),
                    )
                    .because(Cause::Unexplained),
                );
            }
            if path.colour != drawn_path.colour {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Path,
                        "colour",
                        Attribution::Undetermined,
                        format!(
                            "the recorded stroked path is {} and the engine draws it {}",
                            colour_text(path.colour),
                            colour_text(drawn_path.colour)
                        ),
                    )
                    .because(Cause::Unexplained),
                );
            }
            if path.alpha != drawn_path.alpha {
                divergences.push(
                    Divergence::about(
                        Some(number),
                        DivergenceKind::Path,
                        "alpha",
                        Attribution::Undetermined,
                        format!(
                            "the recorded stroked path has alpha {} and the engine draws it with \
                             alpha {}",
                            path.alpha, drawn_path.alpha
                        ),
                    )
                    .because(Cause::Unexplained),
                );
            }
            if let (Some(recorded_box), Some(engine_box)) =
                (path_box(&path.segments), path_box(&drawn_path.segments))
            {
                matched.push(Matched {
                    what: "a stroked path".to_string(),
                    record_box: recorded_box,
                    engine_box,
                    record_order: path.order,
                    engine_order: drawn_path.order,
                });
            }
            continue;
        }
    }
    push_missing_extra(
        recorded,
        drawn,
        &matched_record,
        &claimed,
        &mut divergences,
        |_, _| {
            Divergence::about(
                Some(number),
                DivergenceKind::Path,
                "missing",
                Attribution::Undetermined,
                "a recorded stroked path is missing from the engine's page".to_string(),
            )
            .because(Cause::Unexplained)
        },
        |_, path| {
            Divergence::about(
                Some(number),
                DivergenceKind::Path,
                "extra",
                Attribution::Undetermined,
                format!(
                    "the engine strokes a path {} which the record does not hold",
                    colour_text(path.colour)
                ),
            )
            .because(Cause::Unexplained)
        },
    );
    (divergences, matched)
}

/// Whether two paths have the same segment kinds and count.
fn same_shape(one: &[paint::Segment], other: &[paint::Segment]) -> bool {
    one.len() == other.len()
        && one.iter().zip(other).all(|(a, b)| {
            matches!(
                (a, b),
                (paint::Segment::Move(..), paint::Segment::Move(..))
                    | (paint::Segment::Line(..), paint::Segment::Line(..))
                    | (paint::Segment::Curve(..), paint::Segment::Curve(..))
            )
        })
}

/// Whether two path bounding boxes have every edge within `tolerance`.
fn boxes_near(one: PaintBox, other: PaintBox, tolerance: f64) -> bool {
    (one.x - other.x).abs() <= tolerance
        && (one.y - other.y).abs() <= tolerance
        && (one.x + one.width - (other.x + other.width)).abs() <= tolerance
        && (one.y + one.height - (other.y + other.height)).abs() <= tolerance
}

/// Whether two paths' geometry matches within `tolerance`: pointwise when they have the same
/// segment kinds, and by dense sampled point distance when one is segmented differently.
fn same_geometry(one: &[paint::Segment], other: &[paint::Segment], tolerance: f64) -> bool {
    if same_shape(one, other)
        && one.iter().zip(other).all(|(a, b)| match (a, b) {
            (paint::Segment::Move(ax, ay), paint::Segment::Move(bx, by)) => {
                pointwise_within(&[(ax, bx), (ay, by)], tolerance)
            }
            (paint::Segment::Line(ax, ay, az, aw), paint::Segment::Line(bx, by, bz, bw)) => {
                pointwise_within(&[(ax, bx), (ay, by), (az, bz), (aw, bw)], tolerance)
            }
            (
                paint::Segment::Curve(ax1, ay1, ax2, ay2, ax, ay),
                paint::Segment::Curve(bx1, by1, bx2, by2, bx, by),
            ) => pointwise_within(
                &[
                    (ax1, bx1),
                    (ay1, by1),
                    (ax2, bx2),
                    (ay2, by2),
                    (ax, bx),
                    (ay, by),
                ],
                tolerance,
            ),
            _ => false,
        })
    {
        return true;
    }
    let (Some(one_points), Some(other_points)) = (flatten(one), flatten(other)) else {
        return false;
    };
    let close =
        |points: &[(f64, f64)], target: &[(f64, f64)]| close_within(points, target, tolerance);
    !one_points.is_empty()
        && !other_points.is_empty()
        && close(&one_points, &other_points)
        && close(&other_points, &one_points)
}

/// Whether every point of `points` lies within `tolerance` of some point of `target`.
fn close_within(points: &[(f64, f64)], target: &[(f64, f64)], tolerance: f64) -> bool {
    use std::collections::HashMap;
    let within = |x: f64, y: f64, tx: f64, ty: f64| (x - tx).hypot(y - ty) <= tolerance;
    if !tolerance.is_finite() {
        return false;
    }
    if tolerance <= 0.0 {
        let target: std::collections::HashSet<(u64, u64)> = target
            .iter()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .map(|&(x, y)| (x.to_bits(), y.to_bits()))
            .collect();
        return points
            .iter()
            .all(|&(x, y)| target.contains(&(x.to_bits(), y.to_bits())));
    }
    // Half the tolerance keeps any two points in one cell within tolerance, so a populated cell
    // answers without scanning its points.
    let cell = tolerance / 2.0;
    let index = |value: f64| -> Option<i64> {
        if !value.is_finite() || !cell.is_finite() || cell <= 0.0 {
            return None;
        }
        let scaled = (value / cell).floor();
        if !scaled.is_finite() || scaled < i64::MIN as f64 || scaled > i64::MAX as f64 {
            None
        } else {
            Some(scaled as i64)
        }
    };
    let mut grid: HashMap<(i64, i64), Vec<(f64, f64)>> = HashMap::new();
    let mut griddable = true;
    for &(x, y) in target {
        let (Some(gx), Some(gy)) = (index(x), index(y)) else {
            griddable = false;
            break;
        };
        grid.entry((gx, gy)).or_default().push((x, y));
    }
    let points_griddable = points
        .iter()
        .all(|&(x, y)| index(x).is_some() && index(y).is_some());
    if !griddable || !points_griddable {
        return direct_close_within(points, target, tolerance);
    }
    points.iter().all(|&(x, y)| {
        let (Some(cx), Some(cy)) = (index(x), index(y)) else {
            return false;
        };
        if grid.contains_key(&(cx, cy)) {
            return true;
        }
        (-2..=2).any(|dx| {
            (-2..=2).any(|dy| {
                if dx == 0 && dy == 0 {
                    return false;
                }
                let (gx, gy) = (cx.saturating_add(dx), cy.saturating_add(dy));
                let Some(bucket) = grid.get(&(gx, gy)) else {
                    return false;
                };
                let (min_x, max_x) = (gx as f64 * cell, gx.saturating_add(1) as f64 * cell);
                let (min_y, max_y) = (gy as f64 * cell, gy.saturating_add(1) as f64 * cell);
                let gap_x = (min_x - x).max(x - max_x).max(0.0);
                let gap_y = (min_y - y).max(y - max_y).max(0.0);
                if gap_x.hypot(gap_y) > tolerance {
                    return false;
                }
                bucket.iter().any(|&(tx, ty)| within(x, y, tx, ty))
            })
        })
    })
}

/// A bounded fallback for coordinates the grid cannot index: scan only the target points whose
/// x lies within the tolerance, and give up rather than hanging past the safety cap.
fn direct_close_within(points: &[(f64, f64)], target: &[(f64, f64)], tolerance: f64) -> bool {
    const MAX_SCANS: usize = 20_000_000;
    let mut target: Vec<(f64, f64)> = target
        .iter()
        .copied()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect();
    target.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut scans = 0_usize;
    points.iter().all(|&(x, y)| {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let low = target.partition_point(|&(tx, _)| tx < x - tolerance);
        let high = target.partition_point(|&(tx, _)| tx <= x + tolerance);
        target[low..high].iter().any(|&(tx, ty)| {
            if scans >= MAX_SCANS {
                return false;
            }
            scans += 1;
            (x - tx).hypot(y - ty) <= tolerance
        })
    })
}

/// Sample a path into points at most half a point apart, so differently segmented curves can be
/// compared by the distance between what they draw. Returns `None` for a non-finite coordinate or a
/// path too long to sample within the safety bound.
fn flatten(segments: &[paint::Segment]) -> Option<Vec<(f64, f64)>> {
    const STEP_PT: f64 = 0.5;
    const MAX_SAMPLES: usize = 200_000;
    const MAX_COORD: f64 = 1.0e9;
    let finite = |values: &[f64]| {
        values
            .iter()
            .all(|value| value.is_finite() && value.abs() <= MAX_COORD)
    };
    let samples = |span: f64, used: usize| -> Option<usize> {
        let raw = (span / STEP_PT).ceil();
        if !raw.is_finite() || raw < 0.0 || raw > MAX_SAMPLES as f64 {
            return None;
        }
        let count = (raw as usize).max(1);
        (used.checked_add(count)? <= MAX_SAMPLES).then_some(count)
    };
    let mut points = Vec::new();
    let mut current: Option<(f64, f64)> = None;
    for segment in segments {
        match *segment {
            paint::Segment::Move(x, y) => {
                if !finite(&[x, y]) || points.len() >= MAX_SAMPLES {
                    return None;
                }
                points.push((x, y));
                current = Some((x, y));
            }
            paint::Segment::Line(x0, y0, x1, y1) => {
                if !finite(&[x0, y0, x1, y1]) {
                    return None;
                }
                let (fx, fy) = current.unwrap_or((x0, y0));
                let count = samples((x1 - fx).hypot(y1 - fy), points.len())?;
                for step in 1..=count {
                    let t = step as f64 / count as f64;
                    points.push((fx + (x1 - fx) * t, fy + (y1 - fy) * t));
                }
                current = Some((x1, y1));
            }
            paint::Segment::Curve(x1, y1, x2, y2, x3, y3) => {
                if !finite(&[x1, y1, x2, y2, x3, y3]) {
                    return None;
                }
                let (fx, fy) = current.unwrap_or((x1, y1));
                let span =
                    (x1 - fx).hypot(y1 - fy) + (x2 - x1).hypot(y2 - y1) + (x3 - x2).hypot(y3 - y2);
                let count = samples(span, points.len())?.max(8);
                if points.len().checked_add(count)? > MAX_SAMPLES {
                    return None;
                }
                for step in 1..=count {
                    let t = step as f64 / count as f64;
                    let u = 1.0 - t;
                    let x = u * u * u * fx
                        + 3.0 * u * u * t * x1
                        + 3.0 * u * t * t * x2
                        + t * t * t * x3;
                    let y = u * u * u * fy
                        + 3.0 * u * u * t * y1
                        + 3.0 * u * t * t * y2
                        + t * t * t * y3;
                    points.push((x, y));
                }
                current = Some((x3, y3));
            }
        }
    }
    Some(points)
}

/// Whether every paired coordinate lies within `tolerance`.
fn pointwise_within(pairs: &[(&f64, &f64)], tolerance: f64) -> bool {
    pairs
        .iter()
        .all(|(one, other)| (**one - **other).abs() <= tolerance)
}

/// The bounding box of a path's points, for overlap tests.
fn path_box(segments: &[paint::Segment]) -> Option<PaintBox> {
    if let Some((left, top, right, bottom)) = paint::geometry_bounds(segments) {
        return Some(PaintBox {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        });
    }
    None
}
/// Draw order among matched elements that overlap on both sides.
fn compare_order(number: u32, matched: &[Matched]) -> Vec<Divergence> {
    let mut divergences = Vec::new();
    for (index, one) in matched.iter().enumerate() {
        for other in &matched[index + 1..] {
            if !one.record_box.overlaps(other.record_box)
                || !one.engine_box.overlaps(other.engine_box)
            {
                continue;
            }
            if one.record_order == other.record_order || one.engine_order == other.engine_order {
                continue;
            }
            if (one.record_order < other.record_order) != (one.engine_order < other.engine_order) {
                divergences.push(
                    Divergence::new(
                        Some(number),
                        DivergenceKind::Order,
                        Attribution::Undetermined,
                        format!(
                            "{} and {} overlap and are painted in another order",
                            one.what, other.what
                        ),
                    )
                    .because(Cause::Unexplained),
                );
            }
        }
    }
    divergences
}

/// A colour as the report and a detail sentence state it.
fn colour_text(colour: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", colour[0], colour[1], colour[2])
}

/// The pixel comparison of one document's claimed pages: rasterise the record's own produced PDF
/// one page at a time with the engine's rasteriser, compare it with the engine's page picture, and
/// check the recorded fraction.
#[expect(
    clippy::too_many_arguments,
    reason = "one document's rendered pages, record files and accumulating outcomes in one place"
)]
fn compare_pixels(
    document: &Document,
    entry: Option<&DocumentRecord>,
    rendered: &Rendered,
    marks: &[PageMarks],
    outcome: &mut DocumentOutcome,
    root: &std::path::Path,
    fractions: &Fractions,
    fonts: &BTreeMap<String, String>,
    run_families: &BTreeSet<String>,
    tolerances: &OfficeTolerances,
    controls: &mut Vec<Control>,
    controls_done: &mut bool,
) -> Result<(), Error> {
    if document.layout != corpus::Layout::PagesClaimed {
        return Ok(());
    }
    let Some(entry) = entry else {
        return Ok(());
    };
    let Rendered::Pages { pages, .. } = rendered else {
        return Ok(());
    };
    let record_pdf = entry.produced_path(root);
    for record_page in &entry.pages.pages {
        let Some(engine_page) = pages
            .iter()
            .find(|page| page.number as u32 == record_page.page)
        else {
            continue;
        };
        let Some(page_index) = outcome
            .pages
            .iter()
            .position(|page| page.page == record_page.page)
        else {
            continue;
        };
        if outcome.pages[page_index].outcome == PageState::NotCompared {
            continue;
        }
        let picture_over_budget = marks
            .iter()
            .find(|page| page.number as u32 == record_page.page)
            .is_some_and(|page| page.picture_over_budget);
        let measured = match measure_page(
            record_page,
            engine_page,
            picture_over_budget,
            &record_pdf,
            fonts,
            run_families,
            tolerances,
        ) {
            PageMeasurement::Measured(measured) => measured,
            PageMeasurement::Suppressed(reason) => {
                suppress_pixels(outcome, page_index, reason);
                continue;
            }
            PageMeasurement::Failed(detail) => {
                outcome.mechanism_failures.push(MechanismFailure {
                    page: Some(record_page.page),
                    kind: MechanismKind::OutsideFailed,
                    detail,
                });
                continue;
            }
        };
        let class = measured.class;
        if !*controls_done {
            let picture = engine_page
                .picture
                .as_ref()
                .expect("a measured page has a picture");
            controls.extend(pixel_controls(picture, class, tolerances));
            *controls_done = true;
        }
        let Some(recorded) = fractions.find(document.id, record_page.page) else {
            return Err(Error::Refused(format!(
                "the record holds no pixel fraction for {} page {}; run the oracle's `record` mode \
                 to record it",
                document.id, record_page.page
            )));
        };
        let changed = measured.changed_pixels;
        let total = measured.total_pixels;
        let threshold = tolerances.pixel.threshold(class);
        let fraction = changed as f64 / total as f64;
        let trend = ratchet(recorded, changed, total);
        let regression = trend == Ratchet::Regression;
        let improvement = trend == Ratchet::Improvement;
        outcome.pages[page_index].office_pixels = Some(OfficePixelOutcome {
            class,
            changed_pixels: changed,
            total_pixels: total,
            fraction: fraction_string(changed, total),
            threshold: format!("{threshold:.6}"),
            recorded_fraction: recorded.fraction.clone(),
            known_gap: fraction > threshold,
            regression,
            improvement,
        });
    }
    Ok(())
}

/// State that a page's pixels were not compared, while its structure still was.
fn suppress_pixels(outcome: &mut DocumentOutcome, page_index: usize, reason: String) {
    let page = outcome.pages[page_index].page;
    outcome.stated.push(Stated {
        page: Some(page),
        kind: StatedKind::PixelSuppressed,
        detail: reason,
    });
    if outcome.pages[page_index].outcome == PageState::Pass {
        outcome.pages[page_index].outcome = PageState::Stated;
    }
}

/// The names of the two Office pixel controls, shared by the live and fallback paths.
const OFFICE_PIXEL_SELF_CONTROL: &str = "office-pixels-self";
const OFFICE_PIXEL_PERTURBED_CONTROL: &str = "office-pixels-perturbed";

/// The two controls proving the Office pixel metric can see: a page compared with itself is zero,
/// and a page whose picture is deliberately perturbed exceeds its class's target. A picture that
/// cannot be measured does not fire its control.
fn pixel_controls(
    picture: &Picture,
    class: OfficePixelClass,
    tolerances: &OfficeTolerances,
) -> Vec<Control> {
    let channel = tolerances.pixel.channel_threshold;
    let threshold = tolerances.pixel.threshold(class);
    let (self_fired, self_detail) = match paint::pixel_fraction(picture, picture, channel) {
        Ok((changed, total)) => (
            changed == 0,
            format!("a page compared with itself changed {changed} of {total} pixels"),
        ),
        Err(error) => (
            false,
            format!("a page compared with itself could not be compared: {error}"),
        ),
    };
    let perturbed = paint::perturb(picture);
    let (perturbed_fired, perturbed_detail) =
        match paint::pixel_fraction(picture, &perturbed, channel) {
            Ok((changed, total)) => {
                let fraction = changed as f64 / total as f64;
                (
                    fraction > threshold,
                    format!(
                        "a page compared with its perturbed copy changed {changed} of {total} \
                         pixels ({fraction:.6}), against the {} target {threshold:.6}",
                        class.as_str()
                    ),
                )
            }
            Err(error) => (
                false,
                format!("a page compared with its perturbed copy could not be compared: {error}"),
            ),
        };
    vec![
        Control {
            name: OFFICE_PIXEL_SELF_CONTROL.to_string(),
            quantity: None,
            fired: self_fired,
            detail: self_detail,
        },
        Control {
            name: OFFICE_PIXEL_PERTURBED_CONTROL.to_string(),
            quantity: None,
            fired: perturbed_fired,
            detail: perturbed_detail,
        },
    ]
}

/// Controls for a run where no compared page produced a picture: rasterise one record page so the
/// metric still proves it can see through the real rasteriser; when none can be rasterised the
/// controls fail rather than passing against a synthetic picture.
fn fallback_pixel_controls(
    root: &std::path::Path,
    record: Option<&Record>,
    tolerances: &OfficeTolerances,
) -> Vec<Control> {
    let vocabulary = document_engine::vocabulary::vocabulary();
    let Some(record) = record else {
        return failed_pixel_controls("the record could not be read for the Office pixel controls");
    };
    for document in corpus::documents()
        .iter()
        .filter(|document| document.layout == corpus::Layout::PagesClaimed)
    {
        let Some(entry) = record.documents.get(document.id) else {
            continue;
        };
        let Some(page) = entry.pages.pages.first() else {
            continue;
        };
        let produced = entry.produced_path(root);
        if let Ok(picture) = document_engine::reading::render_page(
            &produced,
            page.page,
            vocabulary.reading.raster_long_side_px,
            vocabulary.reading.raster_max_scale,
        ) {
            let class = paint::page_class(page);
            return pixel_controls(&picture, class, tolerances);
        }
    }
    failed_pixel_controls("no record page could be rasterised for the Office pixel controls")
}

/// The two Office pixel controls, both marked as not fired, carrying `detail`.
fn failed_pixel_controls(detail: &str) -> Vec<Control> {
    [OFFICE_PIXEL_SELF_CONTROL, OFFICE_PIXEL_PERTURBED_CONTROL]
        .into_iter()
        .map(|name| Control {
            name: name.to_string(),
            quantity: None,
            fired: false,
            detail: detail.to_string(),
        })
        .collect()
}

/// A recorded line's text with each part drawn in a symbol face mapped through the table.
fn recorded_line_text(line: &LineRecord) -> String {
    let table = symbols();
    let mut out = String::new();
    for run in &line.runs {
        if let Some(family) = table.family(&run.face) {
            out.push_str(&table.reading_run_family(&run.face, family, &run.text));
        } else {
            out.push_str(&run.text);
        }
    }
    out
}

/// A recorded line's comparison text: its symbol runs mapped through the table, with the face
/// spelling inside each unknown-symbol mark folded for comparison.
fn recorded_line_comparison_text(line: &LineRecord) -> String {
    let table = symbols();
    let mut out = String::new();
    for run in &line.runs {
        if let Some(family) = table.family(&run.face) {
            out.push_str(&table.comparison_run_family(&run.face, family, &run.text));
        } else {
            out.push_str(&run.text);
        }
    }
    out
}

/// An engine line's comparison text: the face spelling inside each unknown-symbol mark the line
/// structurally carries is folded, while literal text is left exactly as drawn.
fn folded_engine_line(line: &MarkedLine) -> String {
    let table = symbols();
    let mut out = String::with_capacity(line.text.len());
    let mut at = 0;
    for mark in &line.symbol_marks {
        if mark.start < at || mark.end > line.text.len() {
            continue;
        }
        let Some(before) = line.text.get(at..mark.start) else {
            continue;
        };
        if line.text.get(mark.start..mark.end).is_none() {
            continue;
        }
        out.push_str(before);
        out.push_str(&table.folded_mark(&mark.face, &mark.code));
        at = mark.end;
    }
    out.push_str(&line.text[at..]);
    out
}

/// The note appended to a divergence for a recorded line whose symbol text the table cannot map
/// because the reference drew it through a substitute face with its own numbering.
fn substitute_symbol_note(line: &LineRecord, tolerances: &OfficeTolerances) -> String {
    let table = symbols();
    line.runs
        .iter()
        .find_map(|run| {
            (is_symbol_face(&run.face, tolerances)
                && table.family(&run.face).is_none()
                && run
                    .text
                    .chars()
                    .any(|character| table.character_code(character).is_some()))
            .then(|| {
                format!(
                    "; the reference drew the symbol through substitute face {}, whose numbering \
                     the table does not know",
                    run.face
                )
            })
        })
        .unwrap_or_default()
}

/// A line's characters with every run of whitespace counted as one space, so the two readings of a
/// line agree on what it says whatever each did with its spacing, while a word glued to its
/// neighbour stays a different line. Case is kept: two lines differing in case are two different
/// lines.
fn normalise(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A page's words in the order they read, each line's words after the one before it. A word
/// dropped, added, changed or glued to its neighbour changes the sequence, so the sequence is what
/// a decision about a page's placement has to leave alone.
fn words_of<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    lines
        .flat_map(str::split_whitespace)
        .map(str::to_string)
        .collect()
}

/// A page's text with every dot leader set aside: a run of dots and the whitespace around it is
/// removed, and every other run of whitespace counts as one space. A contents entry's leader is
/// filled with as many dots as the face allows and the two extractors space the page number
/// differently, and neither is what the page says; every word and every boundary between words is
/// kept, so a changed word or a glued pair is still a difference.
fn without_leaders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_dots = false;
    for character in text.chars() {
        if character == '.' {
            in_dots = true;
            while out.ends_with(' ') {
                out.pop();
            }
        } else if character.is_whitespace() {
            if !in_dots && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            in_dots = false;
            out.push(character);
        }
    }
    out.trim_end().to_string()
}

/// The page's whole text, one line after another.
fn page_text<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines.collect::<Vec<_>>().join(" ")
}

/// Whether `small` appears in `big` in its own order, with other entries between its own. A page
/// that holds every word the other does, in the same order, differs by what one side left out.
fn is_subsequence(small: &[String], big: &[String]) -> bool {
    let mut big = big.iter();
    small
        .iter()
        .all(|word| big.any(|candidate| candidate == word))
}

/// Whether the page's report names a formula value the workbook states no value for.
fn names_formula(engine: &RenderedPage) -> bool {
    // The mark's own words, without its count or that count's plural: a page may hold one formula
    // value or several, and each is the same cause. Matching the mark's text with its count would
    // recognise only the first.
    let template = document_engine::vocabulary::vocabulary()
        .marks
        .get("render_unshown_formula");
    let words: Vec<&str> = template
        .split(['{', '}'])
        .step_by(2)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    engine
        .unshown
        .iter()
        .any(|line| words.iter().all(|word| line.contains(word)))
}

/// Whether a page drew text at all, not counting the faces that draw a symbol rather than the
/// document's text. A face's shape is not compared, so a page drawn in one face on one side and in
/// two on the other still agrees on this quantity; the set the engine drew with is recorded, and a
/// run whose set differs is not compared at all.
fn drew_text(stated: &[String], tolerances: &OfficeTolerances) -> bool {
    stated.iter().any(|face| !is_symbol_face(face, tolerances))
}

/// Pair recorded and drawn elements by the best score `score` gives each possible pair.
fn pair_candidates<R, D>(
    recorded: &[R],
    drawn: &[D],
    mut score: impl FnMut(&R, &D) -> Option<f64>,
) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let mut candidates = Vec::new();
    for (recorded_index, recorded) in recorded.iter().enumerate() {
        for (drawn_index, drawn) in drawn.iter().enumerate() {
            if let Some(distance) = score(recorded, drawn) {
                candidates.push((distance, recorded_index, drawn_index));
            }
        }
    }
    pair_up(candidates, recorded.len(), drawn.len())
}

/// Which drawn elements a pairing already claimed.
fn claimed_by(matched_engine: &[Option<usize>]) -> Vec<bool> {
    matched_engine.iter().map(Option::is_some).collect()
}

/// Emit a `missing` divergence for every unmatched recorded element and an `extra` one for every
/// unclaimed drawn element.
fn push_missing_extra<R, D>(
    recorded: &[R],
    drawn: &[D],
    matched_record: &[Option<usize>],
    claimed: &[bool],
    divergences: &mut Vec<Divergence>,
    mut missing: impl FnMut(usize, &R) -> Divergence,
    mut extra: impl FnMut(usize, &D) -> Divergence,
) {
    for (index, item) in recorded.iter().enumerate() {
        if matched_record[index].is_none() {
            divergences.push(missing(index, item));
        }
    }
    for (index, item) in drawn.iter().enumerate() {
        if !claimed[index] {
            divergences.push(extra(index, item));
        }
    }
}

/// Pair candidate matches one-to-one, nearest first, so no element is counted twice.
///
/// A pair's distance decides; the order is the distance, then the record's index, then the engine's,
/// so the assignment is deterministic when two pairs are equally near.
fn pair_up(
    mut candidates: Vec<(f64, usize, usize)>,
    recorded: usize,
    drawn: usize,
) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    candidates.sort_by(|one, other| {
        one.0
            .total_cmp(&other.0)
            .then(one.1.cmp(&other.1))
            .then(one.2.cmp(&other.2))
    });
    let mut matched_record: Vec<Option<usize>> = vec![None; recorded];
    let mut matched_engine: Vec<Option<usize>> = vec![None; drawn];
    for (_, recorded_index, drawn_index) in candidates {
        if matched_record[recorded_index].is_none() && matched_engine[drawn_index].is_none() {
            matched_record[recorded_index] = Some(drawn_index);
            matched_engine[drawn_index] = Some(recorded_index);
        }
    }
    (matched_record, matched_engine)
}

/// "1 page", "2 pages".
fn page_count(count: usize) -> String {
    if count == 1 {
        "1 page".to_string()
    } else {
        format!("{count} pages")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::compare::fractions::pixel_blocker;

    fn tolerances() -> OfficeTolerances {
        let mut classes = BTreeMap::new();
        classes.insert("text".to_string(), 0.01);
        classes.insert("shapes".to_string(), 0.03);
        classes.insert("picture".to_string(), 0.05);
        OfficeTolerances {
            page_size_pt: 2.0,
            line_position_tolerance_pt: 2.0,
            line_size_tolerance_pt: 0.5,
            picture_position_tolerance_pt: 2.0,
            picture_size_tolerance_pt: 2.0,
            fill_position_tolerance_pt: 2.0,
            fill_extent_tolerance_pt: 0.5,
            stroke_width_tolerance_pt: 0.5,
            path_geometry_tolerance_pt: 2.0,
            symbol_faces: Vec::new(),
            pixel: OfficePixel {
                channel_threshold: 16,
                classes,
            },
        }
    }

    fn path(segments: Vec<paint::Segment>) -> PathMark {
        PathMark {
            segments,
            width: 1.0,
            colour: [0, 0, 0],
            alpha: 255,
            order: 0,
        }
    }

    #[test]
    fn path_geometry_holds_within_tolerance_and_rejects_a_moved_point() {
        let one = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 10.0, 5.0),
            paint::Segment::Curve(0.0, 0.0, 3.0, 3.0, 5.0, 1.0),
        ];
        let same = [
            paint::Segment::Move(1.5, 1.5),
            paint::Segment::Line(1.5, 1.5, 11.0, 6.5),
            paint::Segment::Curve(1.5, 1.5, 4.0, 4.5, 6.5, 2.5),
        ];
        assert!(same_geometry(&one, &same, 2.0));
        let mut moved = same;
        moved[2] = paint::Segment::Curve(0.0, 0.0, 3.0, 3.0, 8.0, 1.0);
        assert!(!same_geometry(&one, &moved, 2.0));

        let line = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 10.0, 0.0),
        ];
        let split = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 5.0, 0.0),
            paint::Segment::Line(5.0, 0.0, 10.0, 0.0),
        ];
        assert!(same_geometry(&line, &split, 2.0));
        let bent = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 5.0, 5.0),
            paint::Segment::Line(5.0, 5.0, 10.0, 0.0),
        ];
        assert!(!same_geometry(&line, &bent, 2.0));
    }

    #[test]
    fn a_tiny_tolerance_does_not_collapse_or_underflow_path_points() {
        let target = [(1.0e308, 1.0e308)];
        let points = [(1.0e308, 1.0e308 - 1.0e300)];
        assert!(!close_within(&points, &target, 1.0e-300));
        assert!(!close_within(&[(1.0e-300, 0.0)], &[(0.0, 0.0)], 5.0e-301));
        assert!(close_within(&[(1.0e-300, 0.0)], &[(0.0, 0.0)], 1.0e-300));
    }

    #[test]
    fn a_long_curve_keeps_its_geometry_under_another_segmentation() {
        let one = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Curve(1000.0, 3000.0, 2000.0, 3000.0, 3000.0, 0.0),
        ];
        let split = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Curve(500.0, 1500.0, 1000.0, 2250.0, 1500.0, 2250.0),
            paint::Segment::Curve(2000.0, 2250.0, 2500.0, 1500.0, 3000.0, 0.0),
        ];
        assert!(same_geometry(&one, &split, 2.0));
    }

    #[test]
    fn an_identical_stroked_path_does_not_diverge_and_a_changed_shape_does() {
        let recorded = path(vec![
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 20.0, 20.0),
        ]);
        let (divergences, matched) = compare_paths(
            1,
            std::slice::from_ref(&recorded),
            std::slice::from_ref(&recorded),
            &tolerances(),
        );
        assert!(divergences.is_empty(), "{divergences:?}");
        assert_eq!(matched.len(), 1);

        let changed = path(vec![
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 20.0, 30.0),
        ]);
        let (divergences, _) = compare_paths(
            1,
            std::slice::from_ref(&recorded),
            &[changed],
            &tolerances(),
        );
        assert_eq!(divergences.len(), 1, "{divergences:?}");
        assert_eq!(divergences[0].kind, DivergenceKind::Path);
        assert_eq!(divergences[0].sub, "geometry");
    }

    #[test]
    fn a_picture_that_gave_way_to_the_budget_is_suppressed_by_name() {
        let page = PageRecord {
            page: 1,
            width_pt: 100.0,
            height_pt: 100.0,
            kind: None,
            chart_frame: None,
            faces: Vec::new(),
            lines: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
        };
        let engine = RenderedPage {
            number: 1,
            source: None,
            width_pt: 100.0,
            height_pt: 100.0,
            picture: None,
            lines: Vec::new(),
            pictures: Vec::new(),
            faces: Vec::new(),
            notes: Vec::new(),
            unshown: Vec::new(),
        };
        let tolerances = tolerances();
        let budget = pixel_blocker(
            &page,
            &engine,
            true,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &tolerances,
        )
        .expect("a page without a picture is blocked");
        assert!(budget.contains("byte picture budget"), "{budget}");
        let generic = pixel_blocker(
            &page,
            &engine,
            false,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &tolerances,
        )
        .expect("a page without a picture is blocked");
        assert_eq!(generic, "the engine produced no picture for the page");

        let marks = PageMarks {
            number: 1,
            lines: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
            picture_over_budget: true,
        };
        let (_, divergences) = compare_page(1, &page, &engine, &marks, &tolerances);
        assert!(
            !divergences
                .iter()
                .any(|divergence| divergence.kind == DivergenceKind::EngineFailed),
            "{divergences:?}"
        );
        let not_budget = PageMarks {
            picture_over_budget: false,
            ..marks
        };
        let (_, divergences) = compare_page(1, &page, &engine, &not_budget, &tolerances);
        assert!(
            divergences
                .iter()
                .any(|divergence| divergence.kind == DivergenceKind::EngineFailed),
            "{divergences:?}"
        );
    }

    #[test]
    fn a_malformed_picture_does_not_fire_the_pixel_controls() {
        let picture = Picture {
            width: 2,
            height: 1,
            rgba: vec![0; 4],
        };
        let controls = pixel_controls(&picture, OfficePixelClass::Text, &tolerances());
        assert!(
            controls.iter().all(|control| !control.fired),
            "{controls:?}"
        );
        assert!(
            controls
                .iter()
                .all(|control| control.detail.contains("could not be compared")),
            "{controls:?}"
        );
    }

    #[test]
    fn the_pixel_controls_fire_without_a_measured_page() {
        let root = crate::oracle::run::record_root();
        let record = Record::load(&root).expect("the committed record");
        let controls = fallback_pixel_controls(&root, Some(&record), &tolerances());
        assert_eq!(controls.len(), 2, "{controls:?}");
        assert!(controls.iter().all(|control| control.fired), "{controls:?}");
    }

    #[test]
    fn fallback_pixel_controls_name_an_unreadable_record_rather_than_a_rasterised_page() {
        let root = crate::oracle::run::record_root();
        let controls = fallback_pixel_controls(&root, None, &tolerances());
        assert_eq!(controls.len(), 2, "{controls:?}");
        assert!(
            controls.iter().all(|control| !control.fired),
            "{controls:?}"
        );
        assert!(
            controls
                .iter()
                .all(|control| control.detail.contains("could not be read")),
            "{controls:?}"
        );
    }

    #[test]
    fn a_moved_picture_enters_the_draw_order_comparison_only_when_it_overlaps_its_recorded_box() {
        let recorded = PictureRecord {
            x_pt: 10.0,
            y_pt: 10.0,
            width_pt: 100.0,
            height_pt: 100.0,
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            order: 0,
        };
        let drawn = MarkedPicture {
            x_pt: 20.0,
            y_pt: 20.0,
            width_pt: 100.0,
            height_pt: 100.0,
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            order: 5,
        };
        let (divergences, matched) =
            compare_pictures(1, std::slice::from_ref(&recorded), &[drawn], &tolerances());
        assert_eq!(matched.len(), 1, "{divergences:?}");
        let other = Matched {
            what: "an overlapping element".to_string(),
            record_box: PaintBox {
                x: 50.0,
                y: 50.0,
                width: 20.0,
                height: 20.0,
            },
            engine_box: PaintBox {
                x: 50.0,
                y: 50.0,
                width: 20.0,
                height: 20.0,
            },
            record_order: 1,
            engine_order: 2,
        };
        let order = compare_order(1, &[matched[0].clone(), other]);
        assert_eq!(order.len(), 1, "{order:?}");

        let far = MarkedPicture {
            x_pt: 500.0,
            y_pt: 500.0,
            width_pt: 100.0,
            height_pt: 100.0,
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            order: 5,
        };
        let (divergences, matched) =
            compare_pictures(1, std::slice::from_ref(&recorded), &[far], &tolerances());
        assert!(matched.is_empty(), "{divergences:?}");
        assert_eq!(divergences.len(), 2, "{divergences:?}");
    }

    #[test]
    fn a_changed_picture_with_unchanged_structure_is_a_pixel_regression() {
        let id = "pptx/fills-outlines";
        let root = crate::oracle::run::record_root();
        let document = crate::oracle::corpus::documents()
            .iter()
            .find(|document| document.id == id)
            .expect("the corpus declares the fills-and-outlines deck");
        let record = crate::oracle::record::Record::load(&root).expect("the committed record");
        let entry = record
            .documents
            .get(id)
            .expect("the record covers the deck");
        let fractions = Fractions::read(&root, &record.documents).expect("the committed fractions");
        let temp = crate::oracle::TempArea::new("office-ratchet").unwrap();
        let assets = crate::oracle::chain::Assets::write(
            &temp.path().join("assets"),
            crate::oracle::corpus::ASSETS,
        )
        .unwrap();
        let built = crate::oracle::engine::build(document, temp.path(), &assets).unwrap();
        let (mut rendered, marks) = document_engine::test_support::drawn::render_with_marks(
            &built.path,
            document.name(),
            document_engine::render::Faces::system(),
        );
        let tolerances = tolerances();
        let mut outcome = compare_entry_with_marks(
            document,
            RecordEntry::Entry(entry),
            &rendered,
            &marks,
            &tolerances,
        );
        // The structure stays byte for byte the same; only the drawn picture changes.
        let document_engine::render::Rendered::Pages { pages, .. } = &mut rendered else {
            panic!("the engine renders the fills-and-outlines deck");
        };
        pages[0].picture = pages[0].picture.as_ref().map(paint::perturb);
        let mut controls = Vec::new();
        let mut controls_done = false;
        compare_pixels(
            document,
            Some(entry),
            &rendered,
            &marks,
            &mut outcome,
            &root,
            &fractions,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &tolerances,
            &mut controls,
            &mut controls_done,
        )
        .unwrap();
        let pixels = outcome.pages[0]
            .office_pixels
            .as_ref()
            .expect("the page's pixels are compared");
        assert!(pixels.regression, "{pixels:?}");
        assert!(!pixels.improvement, "{pixels:?}");
    }

    #[test]
    fn a_suppressed_page_with_a_recorded_fraction_is_stated() {
        let id = "pptx/fills-outlines";
        let root = crate::oracle::run::record_root();
        let document = crate::oracle::corpus::documents()
            .iter()
            .find(|document| document.id == id)
            .expect("the corpus declares the fills-and-outlines deck");
        let record = Record::load(&root).expect("the committed record");
        let entry = record
            .documents
            .get(id)
            .expect("the record covers the deck");
        let fractions = Fractions::read(&root, &record.documents).expect("the committed fractions");
        let temp = crate::oracle::TempArea::new("office-suppressed").unwrap();
        let assets = crate::oracle::chain::Assets::write(
            &temp.path().join("assets"),
            crate::oracle::corpus::ASSETS,
        )
        .unwrap();
        let built = crate::oracle::engine::build(document, temp.path(), &assets).unwrap();
        let (mut rendered, marks) = document_engine::test_support::drawn::render_with_marks(
            &built.path,
            document.name(),
            document_engine::render::Faces::system(),
        );
        let document_engine::render::Rendered::Pages { pages, .. } = &mut rendered else {
            panic!("the engine renders the fills-and-outlines deck");
        };
        pages[0].width_pt += 10.0;
        let tolerances = tolerances();
        let mut outcome = compare_entry_with_marks(
            document,
            RecordEntry::Entry(entry),
            &rendered,
            &marks,
            &tolerances,
        );
        let mut controls = Vec::new();
        let mut controls_done = false;
        compare_pixels(
            document,
            Some(entry),
            &rendered,
            &marks,
            &mut outcome,
            &root,
            &fractions,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &tolerances,
            &mut controls,
            &mut controls_done,
        )
        .unwrap();
        assert!(
            outcome
                .stated
                .iter()
                .any(|stated| stated.kind == StatedKind::PixelSuppressed),
            "{:?}",
            outcome.stated
        );
    }

    #[test]
    fn a_stroked_path_reports_colour_and_alpha_independently() {
        let recorded = path(vec![
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 20.0, 20.0),
        ]);
        let mut changed = recorded.clone();
        changed.colour = [255, 0, 0];
        changed.alpha = 128;
        let (divergences, _) = compare_paths(
            1,
            std::slice::from_ref(&recorded),
            &[changed],
            &tolerances(),
        );
        let subs: BTreeSet<&str> = divergences
            .iter()
            .map(|divergence| divergence.sub.as_str())
            .collect();
        assert_eq!(subs, BTreeSet::from(["alpha", "colour"]));
    }

    #[test]
    fn a_non_finite_or_huge_path_is_not_sampled() {
        let finite = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 10.0, 0.0),
        ];
        let infinite = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, f64::INFINITY, 0.0),
        ];
        assert!(!same_geometry(&finite, &infinite, 2.0));
        let huge = [
            paint::Segment::Move(0.0, 0.0),
            paint::Segment::Line(0.0, 0.0, 1.0e12, 0.0),
        ];
        assert!(flatten(&huge).is_none());
    }

    #[test]
    fn a_moved_line_still_reports_a_colour_change() {
        let recorded = LineRecord {
            text: "hello".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "hello".to_string(),
                face: "Carlito".to_string(),
            }],
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 12.0,
            colour: [0, 0, 0],
            width_pt: 30.0,
            order: 0,
        };
        let drawn = MarkedLine {
            text: "hello".to_string(),
            x_pt: 80.0,
            y_pt: 60.0,
            size_pt: 12.0,
            width_pt: 30.0,
            colour: [1.0, 0.0, 0.0],
            order: 0,
            symbol_marks: Vec::new(),
        };
        let (divergences, matched) = compare_lines(
            1,
            std::slice::from_ref(&recorded),
            std::slice::from_ref(&drawn),
            &tolerances(),
            Cause::Unexplained,
        );
        let subs: BTreeSet<&str> = divergences
            .iter()
            .map(|divergence| divergence.sub.as_str())
            .collect();
        assert_eq!(subs, BTreeSet::from(["colour", "moved"]));
        assert_eq!(matched.len(), 1);

        let resized = MarkedLine {
            size_pt: 20.0,
            ..drawn
        };
        let (divergences, _) = compare_lines(
            1,
            std::slice::from_ref(&recorded),
            &[resized],
            &tolerances(),
            Cause::Unexplained,
        );
        let subs: BTreeSet<&str> = divergences
            .iter()
            .map(|divergence| divergence.sub.as_str())
            .collect();
        assert!(subs.contains("moved"), "{subs:?}");
        assert!(subs.contains("resized"), "{subs:?}");
    }

    #[test]
    fn a_moved_or_resized_area_still_reports_colour_and_alpha() {
        let recorded = Area {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 10.0,
            colour: [0, 0, 0],
            alpha: 255,
            segments: Vec::new(),
            order: 0,
        };
        let moved = Area {
            x: 90.0,
            y: 70.0,
            width: 30.0,
            height: 10.0,
            colour: [255, 0, 0],
            alpha: 64,
            segments: recorded.segments.clone(),
            order: 0,
        };
        let (divergences, matched) =
            compare_areas(1, std::slice::from_ref(&recorded), &[moved], &tolerances());
        let subs: BTreeSet<&str> = divergences
            .iter()
            .map(|divergence| divergence.sub.as_str())
            .collect();
        assert!(subs.contains("moved"), "{subs:?}");
        assert!(subs.contains("colour"), "{subs:?}");
        assert!(subs.contains("alpha"), "{subs:?}");
        assert_eq!(matched.len(), 1);

        let resized = Area {
            x: 10.0,
            y: 20.0,
            width: 60.0,
            height: 10.0,
            colour: [0, 255, 0],
            alpha: 128,
            segments: recorded.segments.clone(),
            order: 0,
        };
        let (divergences, _) = compare_areas(
            1,
            std::slice::from_ref(&recorded),
            &[resized],
            &tolerances(),
        );
        let subs: BTreeSet<&str> = divergences
            .iter()
            .map(|divergence| divergence.sub.as_str())
            .collect();
        assert!(subs.contains("resized"), "{subs:?}");
        assert!(subs.contains("colour"), "{subs:?}");
        assert!(subs.contains("alpha"), "{subs:?}");
    }

    #[test]
    fn an_ellipse_drawn_as_its_bounding_rectangle_is_a_fill_geometry_divergence() {
        let ellipse = Area {
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 60.0,
            colour: [0, 0, 0],
            alpha: 255,
            segments: vec![
                paint::Segment::Move(60.0, 10.0),
                paint::Segment::Curve(87.6, 10.0, 110.0, 23.4, 110.0, 40.0),
                paint::Segment::Curve(110.0, 56.6, 87.6, 70.0, 60.0, 70.0),
                paint::Segment::Curve(32.4, 70.0, 10.0, 56.6, 10.0, 40.0),
                paint::Segment::Curve(10.0, 23.4, 32.4, 10.0, 60.0, 10.0),
            ],
            order: 0,
        };
        let rectangle = Area {
            segments: paint::rectangle_segments(10.0, 10.0, 100.0, 60.0),
            ..ellipse.clone()
        };
        let (divergences, matched) = compare_areas(
            1,
            std::slice::from_ref(&ellipse),
            &[rectangle],
            &tolerances(),
        );
        assert_eq!(matched.len(), 1, "the extents still pair");
        assert!(
            divergences
                .iter()
                .any(|divergence| divergence.kind == DivergenceKind::Fill
                    && divergence.sub == "geometry"),
            "{divergences:?}"
        );
    }

    #[test]
    fn non_overlapping_elements_may_be_painted_in_any_order() {
        let box_ = |x: f64| PaintBox {
            x,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let matched = [
            Matched {
                what: "one".to_string(),
                record_box: box_(0.0),
                engine_box: box_(0.0),
                record_order: 0,
                engine_order: 1,
            },
            Matched {
                what: "two".to_string(),
                record_box: box_(20.0),
                engine_box: box_(20.0),
                record_order: 1,
                engine_order: 0,
            },
        ];
        let divergences = compare_order(1, &matched);
        assert!(divergences.is_empty(), "{divergences:?}");
    }

    #[test]
    fn each_overlapping_inversion_is_its_own_order_divergence() {
        let box_ = |x: f64| PaintBox {
            x,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let matched = [
            Matched {
                what: "one".to_string(),
                record_box: box_(0.0),
                engine_box: box_(0.0),
                record_order: 0,
                engine_order: 2,
            },
            Matched {
                what: "two".to_string(),
                record_box: box_(0.0),
                engine_box: box_(0.0),
                record_order: 1,
                engine_order: 1,
            },
            Matched {
                what: "three".to_string(),
                record_box: box_(0.0),
                engine_box: box_(0.0),
                record_order: 2,
                engine_order: 0,
            },
        ];
        let divergences = compare_order(1, &matched);
        assert_eq!(divergences.len(), 3, "{divergences:?}");
    }

    #[test]
    fn a_symbol_face_run_maps_its_slots_and_leaves_other_characters() {
        let line = LineRecord {
            text: "\u{F0FE}\u{2611} Task".to_string(),
            runs: vec![
                crate::oracle::record::RunRecord {
                    text: "\u{F0FE}\u{2611} ".to_string(),
                    face: "Wingdings-Regular".to_string(),
                },
                crate::oracle::record::RunRecord {
                    text: "Task".to_string(),
                    face: "Carlito".to_string(),
                },
            ],
            x_pt: 0.0,
            y_pt: 0.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 0.0,
            order: 0,
        };
        assert_eq!(recorded_line_text(&line), "\u{1F5F9}\u{2611} Task");
        let plain = LineRecord {
            text: "\u{F0FC}".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "\u{F0FC}".to_string(),
                face: "Carlito".to_string(),
            }],
            ..line
        };
        assert_eq!(recorded_line_text(&plain), "\u{F0FC}");
        let unknown = LineRecord {
            text: "\u{F0FF}\u{AD}".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "\u{F0FF}\u{AD}".to_string(),
                face: "Wingdings-Regular".to_string(),
            }],
            ..line
        };
        let mark = document_engine::vocabulary::vocabulary().marks.format(
            "symbol_unknown",
            &[("face", "Wingdings-Regular"), ("code", "F0FF")],
        );
        assert_eq!(
            recorded_line_text(&unknown),
            format!("{mark}\u{AD}"),
            "an unknown slot keeps the recorded face spelling and a soft hyphen stays ordinary"
        );
    }

    #[test]
    fn a_symbol_mark_compares_equal_across_face_spellings() {
        let recorded = LineRecord {
            text: "\u{F0FF}".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "\u{F0FF}".to_string(),
                face: "Wingdings-Regular".to_string(),
            }],
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 10.0,
            order: 0,
        };
        let text = document_engine::vocabulary::vocabulary().marks.format(
            "symbol_unknown",
            &[("face", "Wing-dings"), ("code", "F0FF")],
        );
        let drawn = MarkedLine {
            symbol_marks: vec![document_engine::test_support::drawn::MarkedSymbolMark {
                start: 0,
                end: text.len(),
                face: "Wing-dings".to_string(),
                code: "F0FF".to_string(),
            }],
            text,
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            width_pt: 10.0,
            colour: [0.0, 0.0, 0.0],
            order: 0,
        };
        let (divergences, _) = compare_lines(
            1,
            std::slice::from_ref(&recorded),
            std::slice::from_ref(&drawn),
            &tolerances(),
            Cause::Unexplained,
        );
        assert!(divergences.is_empty(), "{divergences:?}");
    }

    #[test]
    fn literal_text_that_mimics_a_symbol_mark_is_not_folded() {
        let recorded = LineRecord {
            text: "[symbol Wingdings-Regular F0FF]".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "[symbol Wingdings-Regular F0FF]".to_string(),
                face: "Carlito".to_string(),
            }],
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 10.0,
            order: 0,
        };
        let drawn = MarkedLine {
            text: "[symbol wingdings F0FF]".to_string(),
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            width_pt: 10.0,
            colour: [0.0, 0.0, 0.0],
            order: 0,
            symbol_marks: Vec::new(),
        };
        let (divergences, _) = compare_lines(
            1,
            std::slice::from_ref(&recorded),
            std::slice::from_ref(&drawn),
            &tolerances(),
            Cause::Unexplained,
        );
        assert!(
            !divergences.is_empty(),
            "literal text is compared as drawn, not as a symbol mark"
        );
    }

    #[test]
    fn a_symbol_mark_folds_a_face_containing_the_mark_delimiters() {
        let raw = document_engine::vocabulary::vocabulary().marks.format(
            "symbol_unknown",
            &[("face", "Foo] 00FF]"), ("code", "00FF")],
        );
        let drawn = MarkedLine {
            symbol_marks: vec![document_engine::test_support::drawn::MarkedSymbolMark {
                start: 0,
                end: raw.len(),
                face: "Foo] 00FF]".to_string(),
                code: "00FF".to_string(),
            }],
            text: raw,
            x_pt: 0.0,
            y_pt: 0.0,
            size_pt: 10.0,
            width_pt: 10.0,
            colour: [0.0, 0.0, 0.0],
            order: 0,
        };
        assert_eq!(folded_engine_line(&drawn), "[symbol foo00ff 00FF]");
    }

    #[test]
    fn a_substitute_symbol_face_is_named_in_the_missing_line_reason() {
        let mut tolerances = tolerances();
        tolerances.symbol_faces = vec!["OpenSymbol".to_string()];
        let recorded = LineRecord {
            text: "\u{F0FC}".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "\u{F0FC}".to_string(),
                face: "OpenSymbol".to_string(),
            }],
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 10.0,
            order: 0,
        };
        let (divergences, _) = compare_lines(
            1,
            std::slice::from_ref(&recorded),
            &[],
            &tolerances,
            Cause::Unexplained,
        );
        assert_eq!(divergences.len(), 1, "{divergences:?}");
        assert!(
            divergences[0].detail.contains(
                "the reference drew the symbol through substitute face OpenSymbol, whose numbering \
                 the table does not know"
            ),
            "{}",
            divergences[0].detail
        );
    }

    #[test]
    fn a_listed_symbol_face_matches_case_and_spacing_insensitively() {
        let mut tolerances = tolerances();
        tolerances.symbol_faces = vec!["Wingdings 2".to_string(), "OpenSymbol".to_string()];
        assert!(is_symbol_face("Wingdings2-Regular", &tolerances));
        assert!(is_symbol_face("ABCDEF+Wingdings 2", &tolerances));
        assert!(is_symbol_face("OpenSymbol-Regular", &tolerances));
        assert!(!is_symbol_face("Wingdings-Regular", &tolerances));
    }

    fn chart_page(marks: &PageMarks) -> Vec<DivergenceKind> {
        let page = PageRecord {
            page: 1,
            width_pt: 100.0,
            height_pt: 100.0,
            kind: Some("chart".to_string()),
            chart_frame: Some(crate::oracle::record::FrameRecord {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 100.0,
                height_pt: 100.0,
            }),
            faces: Vec::new(),
            lines: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
        };
        let engine = RenderedPage {
            number: 1,
            source: None,
            width_pt: 100.0,
            height_pt: 100.0,
            picture: Some(Picture {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            }),
            lines: Vec::new(),
            pictures: Vec::new(),
            faces: Vec::new(),
            notes: Vec::new(),
            unshown: Vec::new(),
        };
        let (_, divergences) = compare_page(1, &page, &engine, marks, &tolerances());
        divergences
            .into_iter()
            .map(|divergence| divergence.kind)
            .filter(|kind| {
                matches!(
                    kind,
                    DivergenceKind::ChartFrame | DivergenceKind::ChartBlank
                )
            })
            .collect()
    }

    fn empty_marks() -> PageMarks {
        PageMarks {
            number: 1,
            lines: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            paths: Vec::new(),
            picture_over_budget: false,
        }
    }

    #[test]
    fn a_transparent_chart_page_is_judged_by_its_paint_inside_the_frame() {
        let mut marks = empty_marks();
        marks
            .paths
            .push(document_engine::test_support::drawn::MarkedPath {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                alpha: 1.0,
                segments: vec![
                    document_engine::test_support::drawn::MarkedSegment::Move(10.0, 10.0),
                    document_engine::test_support::drawn::MarkedSegment::Line(90.0, 90.0),
                ],
                order: 0,
            });
        assert!(chart_page(&marks).is_empty());
    }

    #[test]
    fn a_chart_page_with_only_a_background_fill_is_blank_and_unoccupied() {
        let mut marks = empty_marks();
        marks
            .fills
            .push(document_engine::test_support::drawn::MarkedFill {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 100.0,
                height_pt: 100.0,
                colour: [0.5, 0.5, 0.5],
                alpha: 1.0,
                segments: Vec::new(),
                order: 0,
            });
        let kinds = chart_page(&marks);
        assert!(kinds.contains(&DivergenceKind::ChartBlank), "{kinds:?}");
        assert!(kinds.contains(&DivergenceKind::ChartFrame), "{kinds:?}");
    }

    #[test]
    fn a_full_bleed_chart_fill_is_not_a_background() {
        let mut marks = empty_marks();
        marks
            .fills
            .push(document_engine::test_support::drawn::MarkedFill {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 100.0,
                height_pt: 100.0,
                colour: [1.0, 1.0, 1.0],
                alpha: 1.0,
                segments: Vec::new(),
                order: 0,
            });
        marks
            .paths
            .push(document_engine::test_support::drawn::MarkedPath {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                alpha: 1.0,
                segments: vec![
                    document_engine::test_support::drawn::MarkedSegment::Move(10.0, 10.0),
                    document_engine::test_support::drawn::MarkedSegment::Line(90.0, 90.0),
                ],
                order: 0,
            });
        assert!(chart_page(&marks).is_empty());
    }

    #[test]
    fn a_shrunk_chart_does_not_occupy_its_frame() {
        let mut marks = empty_marks();
        marks
            .paths
            .push(document_engine::test_support::drawn::MarkedPath {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 1.0,
                colour: [0.0, 0.0, 0.0],
                alpha: 1.0,
                segments: vec![
                    document_engine::test_support::drawn::MarkedSegment::Move(40.0, 40.0),
                    document_engine::test_support::drawn::MarkedSegment::Line(60.0, 60.0),
                ],
                order: 0,
            });
        let kinds = chart_page(&marks);
        assert_eq!(kinds, vec![DivergenceKind::ChartFrame]);
    }

    #[test]
    fn a_text_only_transparent_chart_page_is_not_blank() {
        let mut marks = empty_marks();
        marks.lines.push(MarkedLine {
            text: "Title".to_string(),
            x_pt: 10.0,
            y_pt: 20.0,
            size_pt: 10.0,
            width_pt: 30.0,
            colour: [0.0, 0.0, 0.0],
            order: 0,
            symbol_marks: Vec::new(),
        });
        let kinds = chart_page(&marks);
        assert!(!kinds.contains(&DivergenceKind::ChartBlank), "{kinds:?}");
    }

    #[test]
    fn a_transparent_chart_pages_title_and_labels_occupy_its_frame() {
        let mut marks = empty_marks();
        for (text, y_pt) in [("Title", 10.0), ("Labels", 90.0)] {
            marks.lines.push(MarkedLine {
                text: text.to_string(),
                x_pt: 10.0,
                y_pt,
                size_pt: 10.0,
                width_pt: 60.0,
                colour: [0.0, 0.0, 0.0],
                order: 0,
                symbol_marks: Vec::new(),
            });
        }
        assert!(chart_page(&marks).is_empty());
    }
}
