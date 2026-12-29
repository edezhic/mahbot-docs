//! Rendering: a document drawn as its pages.
//!
//! One call, [`render`], takes a document of any family and answers its pages; [`render_with`] is
//! the same call for a caller that states the moment and the seed a formula is evaluated with, and
//! the moment a printed date or time field reads. Each
//! page carries its own size in points and, unless the page could not be produced, a picture of it
//! at one stated long side. The answer also carries the text lines the renderer placed, with their
//! position and size, the pictures it drew, and the faces it used — the description the outside
//! comparison reads — plus the report of what it found and did not draw, in the shape the reading
//! half uses.
//!
//! A document that cannot be read at all is refused with a class; a document that reads but holds
//! something the renderer cannot draw still renders, and the gap is named — on the page that could
//! not draw it, or in the document's report for a part no page draws. The two are never the same
//! answer.
//!
//! # The rule a page's text is drawn by
//!
//! A page draws each run of text in the face the document embeds for it, else the face it names for
//! that script, else a face the machine has that can draw it, else a face the crate carries, else
//! the characters are named undrawable; the face's own layout shapes the run; the paragraph's
//! direction orders it; and the answer names the faces it drew and the characters nothing could
//! draw. That choice is the set's own (`font::set`'s rule, stated in its module doc) and nothing here
//! decides it twice: the page asks the set for the glyphs a run is drawn as and places what it
//! answers.
//!
//! The renderer is native and consults no outside program. A run's placement, its line's breaking
//! and the gap between two runs are all measured on the glyphs that are drawn, so a document lays
//! out to the lines its own faces make, and the writer's frozen width tables — its page-count
//! estimate — are not consulted here. What the picture is therefore depends on the faces the caller
//! hands in: the machine's own set draws what a person on that machine sees, and the crate's set
//! draws the same picture everywhere. Which faces drew is a page's own statement; a family
//! substituted and a face that could not be read are the document's notes, while a script drawn in
//! another face and a weight synthesised are the page's that drew them. Where the choice moves a
//! line break away from the page-layout comparison, the divergence is named.
//!
//! A character no available face can draw is drawn as the shape it names when it is a bullet or a
//! mark, and as the missing-glyph box of the face the choice reached otherwise — its own missing
//! glyph, or the engine's box where the face states no outline — the ink an editor shows, at the
//! missing glyph's advance, and it is named through [`Rendered::Pages::unsupported`] all the
//! same. A blank no face maps draws nothing. A face a page draws text in is embedded as a subset of
//! exactly the glyphs that page names, by the path its own outlines take: a TrueType program or a
//! CFF one.
//!
//! An equation is drawn as what its markup says rather than as the order its runs read: its
//! fraction bars, its radical's vinculum, its growing delimiters and its limits are the engine's own
//! geometry, and its characters are drawn in the math face the crate carries beside the text face,
//! which an equation's run states by name. The layout is `math`'s rule, stated in its module doc; a
//! construct the layout cannot reach is named on the page, and an equation that is partly drawn is
//! not counted as one nothing drew. A deck's equations are the same content and are laid out by the
//! same module.
//!
//! What a page cannot draw is stated in the same report as a reading's: a kind and its count. What
//! has no kind — a run that lands outside the page, a run a group's scale collapsed to nothing, the
//! tabs past the tabs a paragraph may hold — is stated in one sentence per page. A page also states
//! what it is a picture of ([`RenderedPage::source`]) when the document names it: a deck's slide, a
//! workbook's sheet and the page within it, so a page the document hides or the renderer could not
//! produce never renumbers the pages after it.
//!
//! # What a workbook's formulas are drawn as
//!
//! A workbook's formulas are computed by the crate itself (`formula`'s rules, stated once in its
//! module doc), never trusted from the file. A formula cell draws the value the engine computed for
//! it, shown by the cell's own number format; the value an array formula's result fills — a spill's
//! target and a legacy array's rectangle, `#N/A` in a surplus included — is drawn in that cell, in
//! the anchor's own number format, so an array appears as the values a person would see. A formula
//! the engine could not compute draws the value the file stores
//! for it, and the document's notes state how many were drawn that way — a note, because the page
//! drew what the document stated. A formula with neither draws nothing, and the page that opens
//! the sheet names it among what it did not draw. A value that is nothing — an empty cell, an empty
//! string — draws nothing and is no loss: the cell is blank, which is what the workbook states.
//!
//! A chart is drawn as the chart its part states (`chart`): its plot area, axes, series in their
//! stated kind and stacking, legend, title and data labels, with an opaque chart area where the
//! document states none and a transparent one where it states no fill. A SmartArt diagram is drawn
//! from the cached drawing its data part names (`diagram`), an embedded object from the preview
//! picture the document carries, and a three-dimensional model, an ink drawing and an embedded
//! media frame from their still pictures; what cannot be drawn is named on the page that holds it,
//! and a part no page places stays a document-level line.
//!
//! # The report's one rule
//!
//! A loss is counted once, at the level that owns it: a part of the package that no page draws is
//! counted once at document level, however many references name it and whichever pages a render chose
//! to draw; content that sits on a page is named on that page; a frame is named by what it holds; and
//! nothing the document states is left undrawn without being named. What a frame holds is one
//! decision for all three Office families (`frame`): the element names, the relationship kinds and
//! the folder each family keeps its parts in are its data, not its rule. A chart, diagram or object
//! placed on a page is named there — on each page that holds it — and not also at document level.
//!
//! The cases are not listed here. The kinds state what each is for (`UnshownKind`), and the sentence
//! and the mark each prints are stated once, as data, in `vocabulary.json`: that data is the list of
//! cases.
//!
//! A line that states what was *drawn* — a run at a smaller size, a page's own margins, a placeholder
//! drawn where its kind puts it, an anchor resolved to the text's own place — is a note rather than a
//! loss, and joins [`Rendered::Pages::notes`] instead of either report: the report of what was not
//! drawn holds losses only, and its name is its contract.
//!
//! Its bounds — pages per call, page size, picture bytes, the bytes of the picture parts it reads,
//! things per page, the names one report line lists, the elements a part may hold, the tabs a
//! paragraph may state, and the one canvas a document stating none is drawn on — are read from
//! [`crate::vocabulary`], never restated here.

mod chart;
pub(crate) mod colour;
mod diagram;
mod docx;
mod draw;
mod finish;
mod frame;
mod graphic;
mod math;
mod package;
mod page;
mod pdf;
mod pdf_encoding;
mod pdf_scan;
mod picture;
mod pptx;
pub(crate) mod shape;
mod symbol;
mod table;
mod text;
mod theme;
mod xlsx;
mod xml;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use xlsx::print_areas as xlsx_print_areas;

use std::path::Path;

use crate::operation::Failure;
use crate::package::Package;
use crate::reading::Picture;
use crate::vocabulary::{Family, vocabulary};

#[cfg(any(test, feature = "test-support"))]
pub(crate) use page::Colour;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use page::PathSegment;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use page::Shape;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use page::canonical_orientation;
pub(crate) use page::{Item, Page, PageSlice, Rule, Text};

/// The faces a page may draw with.
///
/// A caller hands [`render`] the set the page's text is drawn from: [`Faces::system`] for what the
/// machine itself installs, or [`Faces::carried`] for the crate's own faces alone. A document's
/// embedded faces join the set the arm builds for it, so they outrank everything the caller's set
/// holds, and that set — the caller's own with the document's faces in front — keeps what the
/// drawing parses and chooses for as long as the document is drawn.
pub use crate::font::set::Faces;

/// One line of text the renderer placed, as the page-layout comparison reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLine {
    /// The line's characters, with a space between runs that do not touch.
    pub text: String,
    /// The left edge of its leftmost run, from the page's left edge, in points — for a right-to-left
    /// line, the last run in reading order.
    pub x_pt: f64,
    /// Its baseline, from the page's top edge, in points.
    pub y_pt: f64,
    /// The largest size on it, in points.
    pub size_pt: f64,
}

/// One picture the renderer drew, at its own box.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedImage {
    /// Its left edge, from the page's left edge, in points.
    pub x_pt: f64,
    /// Its top edge, from the page's top edge, in points.
    pub y_pt: f64,
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// Its turn about its own centre, in degrees clockwise.
    pub rotation_deg: f64,
    /// Whether the picture is mirrored horizontally about its centre.
    pub flip_h: bool,
    /// Whether the picture is mirrored vertically about its centre.
    pub flip_v: bool,
}
/// One page of a rendered document.
#[derive(Clone, Debug)]
pub struct RenderedPage {
    /// Its number in the document, counted from one. A Word or PDF page the file names and the
    /// renderer could not produce leaves a gap in the numbers rather than shortening every page after
    /// it; a deck's pages are its slides in the deck's own order, numbered in sequence, and a slide
    /// the deck hides or the package lacks keeps its identity in [`source`](Self::source) instead.
    pub number: usize,
    /// What the picture is a picture of, when the document names it: a deck's `slide 3`, a
    /// workbook's `sheet "First", page 2`. `None` for a Word or PDF page, whose number states it.
    pub source: Option<String>,
    /// Its width, in points.
    pub width_pt: f64,
    /// Its height, in points.
    pub height_pt: f64,
    /// Its picture, or `None` when the page could not be produced or the pictures already drawn
    /// reached the render's byte budget; [`unshown`](Self::unshown) then names it.
    pub picture: Option<Picture>,
    /// The text lines placed on it, in reading order. Empty for a PDF, whose drawing the outside
    /// comparison judges and whose text the reading states.
    pub lines: Vec<PlacedLine>,
    /// The pictures drawn on it. Empty for a PDF, as [`lines`](Self::lines) is.
    pub pictures: Vec<PlacedImage>,
    /// The faces it drew text in, in the order it first drew each, as the engine spells them — the
    /// family name a face states, named once however many members of the family drew text here.
    /// Empty for a PDF, as [`lines`](Self::lines) is.
    ///
    /// This is the page's half of the answer's attribution: *which* faces drew text here. What the
    /// page states about them is in its [`notes`](Self::notes) — the script that went to another
    /// face, a weight or a lean synthesised, a script the face states no layout for, a box standing
    /// where no face had a glyph — and what is true of the whole document is in
    /// [`Rendered::Pages::notes`]. [`Rendered::Pages::unsupported`] names the characters no face drew
    /// at all.
    pub faces: Vec<String>,
    /// What this page stated differently from the way it was drawn, one line each: the script whose
    /// text went to another face because the one the run names has no glyphs for it, a weight or a
    /// lean the face states no member for, a face that states no layout for a script, a face that
    /// could not be embedded in this page, a box standing where no face drew the character, a line
    /// standing on another face's height, a run drawn at a smaller size, an anchor the page could
    /// not measure, an equation it could not lay out. What is true of the whole document — the
    /// family a named face was drawn in, a face that could not be read — is in
    /// [`Rendered::Pages::notes`] instead, stated once rather than on every page that met it.
    pub notes: Vec<String>,
    /// What was found on it and not drawn — one line per kind, and one per fault no kind covers, such
    /// as a run that lands outside the page. A line that states what the page *did* draw is a note,
    /// never a line here.
    pub unshown: Vec<String>,
}

/// What one render answered.
#[derive(Clone, Debug)]
pub enum Rendered {
    /// The document's pages, its report of what was not drawn, and its notes.
    Pages {
        /// The family that was rendered.
        family: Family,
        /// Its pages, in order — and none at all for a document whose every slide or sheet is
        /// hidden, which is an answer with its report rather than a refusal.
        pages: Vec<RenderedPage>,
        /// What was found in the document and not drawn, one line per kind, and the faults no kind
        /// covers — a hidden slide, a sheet the workbook states and the package does not hold.
        unshown: Vec<String>,
        /// The characters no face the set holds has a glyph for at the position where they were
        /// stated, in the order the pages met them: the same channel an operation's `unsupported`
        /// field names a character its embedded font cannot draw with. A character is listed where no
        /// face placed it at the position where it was stated — never because another font of the
        /// file could not be drawn — so the same character drawn elsewhere on the page may appear
        /// there while it is named here. The page draws what an editor shows for it all the same: the
        /// missing glyph of the face the choice reached — or the engine's box where the face states
        /// no missing glyph with an outline — at the missing glyph's advance, and a character that
        /// names a shape as that shape. This list means that no face the set holds has a glyph for
        /// the character, not that the page drew nothing for it; a face that carries the character
        /// as a picture it cannot place is named in the page's notes. Every page's text is read for
        /// them, including the pages whose pictures the byte budget did not reach. The list is
        /// capped at `report_names_max`, and the document's notes carry the one line that states how
        /// many were not named: a character is a character here, so a sentence about the rest is a
        /// note rather than an entry.
        unsupported: Vec<String>,
        /// What the document stated differently from the way it was drawn, one line each, and only the
        /// facts that are true of the whole document: the family a named one was drawn in instead, a
        /// face that could not be read, a slide size one
        /// axis of which it left out, a paper code this renderer does not know, a placeholder drawn
        /// where its kind puts it, and what a formula pass came to.
        /// What one page found is that page's own
        /// [`notes`](RenderedPage::notes). Not losses — the report of what was not drawn holds
        /// those — so a reader learns what was done and neither list contradicts the other.
        notes: Vec<String>,
    },
    /// The document could not be read, or the engine has no renderer for it: the engine's own
    /// refusal, with the class that says which side can fix it.
    Refused(Failure),
}

/// Render the document at `path`, named `file_name`, into its pages, drawing with `faces`.
///
/// `file_name` decides only what the content cannot, exactly as [`crate::reading::detect`] does,
/// and is the name a workbook's printed header or footer `&F` prints. The picture's long side and
/// the page's bounds are the vocabulary's; a caller does not choose them. `faces` is the set the
/// document's text is drawn from, and the faces the document embeds join it, so one document drawn
/// with one set is one picture.
///
/// The moment and the seed a workbook's formulas are evaluated with are [`crate::FormulaInput`]'s
/// own default: a date or time function is uncomputed and draws the value the file stores, a
/// printed date or time field prints nothing and the page names it, and the random ones use a seed
/// derived from the shape of the document's formulas. A caller that states its own is
/// [`render_with`].
#[must_use]
pub fn render(path: &Path, file_name: &str, faces: &Faces) -> Rendered {
    render_with(path, file_name, faces, &crate::FormulaInput::default())
}

/// [`render`] with the moment and the seed a workbook's formulas are evaluated with, and the moment
/// a printed date or time field reads.
///
/// The input decides only what a formula cannot: the value a date or time function answers and the
/// seed the random ones draw from, and what a printed header or footer's date and time fields show.
/// With no moment stated those fields print nothing and the page names them. Every other page is the
/// same picture [`render`] draws.
#[must_use]
pub fn render_with(
    path: &Path,
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Rendered {
    crate::contained::contain_panics(|| render_inner(path, file_name, faces, formula))
        .unwrap_or_else(|_| Rendered::Refused(Failure::internal(crate::contained::engine_failed())))
}

/// [`render`] inside its panic boundary.
fn render_inner(
    path: &Path,
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Rendered {
    match laid_office_document(path, file_name, faces, formula) {
        Ok((family, laid, drawn_with)) => finish::finish(family, laid, |pages, pictures_for| {
            draw_laid(pages, pictures_for, &drawn_with)
        }),
        Err(rendered) => rendered,
    }
}

/// Lay out an Office document or render any other kind, handing back the pages and the set they
/// were drawn with when it is an Office package.
fn laid_office_document(
    path: &Path,
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<(Family, Laid, Faces), Rendered> {
    chart::with_cache(|| laid_office_document_inner(path, file_name, faces, formula))
}

/// [`laid_office_document`] with the render's chart cache in scope.
fn laid_office_document_inner(
    path: &Path,
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<(Family, Laid, Faces), Rendered> {
    let Ok(kind) = crate::reading::detect(path, file_name) else {
        return Err(refused_mark("render_unreadable"));
    };
    let (family, arm) = match kind {
        crate::reading::Kind::Docx => (Family::Docx, docx::render as Arm),
        crate::reading::Kind::Xlsx => (Family::Xlsx, xlsx::render as Arm),
        crate::reading::Kind::Pptx => (Family::Pptx, pptx::render as Arm),
        crate::reading::Kind::Pdf => return Err(pdf::render(path, faces)),
        crate::reading::Kind::LegacyDoc
        | crate::reading::Kind::LegacyXls
        | crate::reading::Kind::LegacyPpt => return Err(refused_mark("render_legacy")),
        crate::reading::Kind::Encrypted => return Err(refused_mark("render_password_protected")),
        crate::reading::Kind::PlainText | crate::reading::Kind::Unsupported => {
            return Err(refused_mark("render_unsupported"));
        }
        crate::reading::Kind::Unreadable => return Err(refused_mark("render_unreadable")),
    };
    let (laid, drawn_with) = office_laid(path, file_name, arm, faces, formula)?;
    Ok((family, laid, drawn_with))
}

/// The civil date (`YYYY-MM-DD`) and time (`HH:MM`) a stated moment names in its own zone, for a
/// printed date or time field.
pub(crate) fn moment_date_time(moment: crate::Moment) -> (String, String) {
    let local = moment
        .unix_seconds
        .saturating_add(i64::from(moment.zone_offset_minutes).saturating_mul(60));
    let days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    let (year, month, day) = crate::numfmt::civil_from_days(days);
    let (hour, minute) = (seconds / 3600, (seconds % 3600) / 60);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{hour:02}:{minute:02}"),
    )
}

/// Draw the pages the picture budget affords with the face set the arm drew them with.
fn draw_laid(
    pages: &mut [Page],
    pictures_for: usize,
    drawn_with: &Faces,
) -> Result<finish::Drawn, Failure> {
    draw::draw_pages(
        pages,
        pictures_for,
        vocabulary().reading.raster_long_side_px,
        vocabulary().reading.raster_max_scale,
        drawn_with,
    )
}

/// Refuse with one vocabulary mark as the reason.
fn refused_mark(key: &str) -> Rendered {
    Rendered::Refused(refusal(key))
}

/// The failure one vocabulary mark states: the shape an arm answers its caller's `Result` with.
pub(crate) fn refusal(key: &str) -> Failure {
    Failure::usage(crate::vocabulary::vocabulary().marks.get(key))
}

/// The document-level note naming the comments no page named — an unanchored comment, one on a
/// hidden slide, or one in a note definition the page does not draw — or `None` when every comment
/// was named on a page.
pub(crate) fn unanchored_comment_note(count: usize) -> Option<String> {
    (count > 0).then(|| {
        vocabulary().marks.format(
            "render_comment_document",
            &[
                ("count", &count.to_string()),
                ("s", crate::support::plural(count)),
            ],
        )
    })
}

/// An eight-bit RGB colour as the page's channels.
pub(crate) fn rgb(colour: [u8; 3]) -> page::Colour {
    [
        f64::from(colour[0]) / 255.0,
        f64::from(colour[1]) / 255.0,
        f64::from(colour[2]) / 255.0,
    ]
}

/// The note line naming the comments a page did not draw.
pub(crate) fn comment_note(count: usize) -> String {
    vocabulary().marks.format(
        "render_comment_note",
        &[
            ("count", &count.to_string()),
            ("s", crate::support::plural(count)),
        ],
    )
}

/// What a part's reader reached: one that nests past the depth bound is read down to it and the rest
/// of it is left out, one that holds more elements than the element bound is refused whole, one whose
/// bytes are not readable XML is named with the fault the reader found, one cut short states what it
/// reached and is named with the part, and one holding a chunk that is not valid UTF-8 states what
/// stands around the hole and is named with the part too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PartBound {
    /// It nests deeper than
    /// [`xml_element_depth_max`](crate::vocabulary::Limits::xml_element_depth_max), so the content
    /// below the bound is left out.
    Depth,
    /// It holds more elements than
    /// [`part_elements_max`](crate::vocabulary::RenderBounds::part_elements_max), so it is refused.
    Elements,
    /// Its bytes are not readable XML, with the fault the reader found.
    Malformed(String),
    /// It stops before the end of its bytes: what it states is read, and what it would have stated
    /// after that point is the loss.
    CutShort,
    /// A chunk of it is not valid UTF-8: what it states around the hole is read, and the chunk is
    /// the loss.
    LostChunk,
}

impl PartBound {
    /// The bound a walk that stopped on `fault` reached: a part nested past the depth bound, or one
    /// whose declaration cannot be unescaped, with the fault the reader found.
    pub(crate) fn of(fault: &crate::names::Fault) -> Self {
        match fault.malformed() {
            Some(reason) => Self::Malformed(reason.to_owned()),
            None => Self::Depth,
        }
    }

    /// The line a part that reached this bound states: the part and what is wrong with it — the bound
    /// it reached, or the fault the reader found — never only that the file could not be read. The
    /// name is folded where the sentence is built, so no part a document names can write into it.
    pub(crate) fn line(&self, part: &str) -> String {
        match self {
            Self::Depth => crate::support::too_deep_note(part),
            Self::Elements => {
                let vocabulary = crate::vocabulary::vocabulary();
                vocabulary.marks.format(
                    "render_part_too_many",
                    &[
                        ("name", &crate::support::sentence_value(part.to_owned())),
                        ("max", &vocabulary.render.part_elements_max.to_string()),
                    ],
                )
            }
            Self::Malformed(reason) => crate::support::part_malformed_note(part, reason),
            Self::CutShort => crate::support::part_cut_note(part),
            Self::LostChunk => crate::support::part_lost_chunk_note(part),
        }
    }

    /// The failure it states.
    pub(crate) fn failure(&self, part: &str) -> Failure {
        Failure::usage(self.line(part))
    }
}

/// The pages one family's arm laid out, with the report it built.
#[derive(Default)]
pub(crate) struct Laid {
    /// The set the pages were drawn with, when the arm built one for the document: the pages' glyphs
    /// and face ids belong to it, so the drawing half must be handed the same set. `None` for a family
    /// that draws nothing of its own — a PDF, whose pages the file holds.
    pub(crate) faces: Option<Faces>,
    /// Its pages, in order.
    pub(crate) pages: Vec<Page>,
    /// What was found in the whole document and not drawn.
    pub(crate) unshown: Vec<String>,
    /// What the document stated differently from the way it is drawn: a slide size one axis of
    /// which it left out, a paper code this renderer does not know. Not losses, so not in
    /// [`unshown`](Self::unshown). A flow that discovers one while drawing a page carries it on that
    /// page ([`Page::note`]), and the finishing pass folds every page's into this one list.
    pub(crate) notes: Vec<String>,
}

/// The arm that lays one family's package out as its pages, drawing with the set it is given and
/// answering the set it drew with — the caller's plus the faces the document embeds. The formula
/// input is the moment and the seed a workbook's formulas are evaluated with; a family that holds
/// no formula ignores it.
type Arm = fn(&[(String, Vec<u8>)], &str, &Faces, &crate::FormulaInput) -> Result<Laid, Failure>;

/// Lay out an OOXML package and return the set the pages were drawn with, or the refusal to state.
fn office_laid(
    path: &Path,
    file_name: &str,
    arm: Arm,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> Result<(Laid, Faces), Rendered> {
    let Ok(bytes) = crate::reading::read_whole(path) else {
        return Err(refused_mark("render_unreadable"));
    };
    let parts = match Package::open(&bytes).and_then(|mut package| package.read_all()) {
        Ok(parts) => parts,
        // A package past a bound is not a corrupt one: the renderer states the package layer's
        // sentence for the bound that was reached, so a caller can tell a file to fix from a
        // document too big.
        Err(error) => {
            let Some(note) = error.bound_note() else {
                return Err(refused_mark("render_unreadable"));
            };
            return Err(Rendered::Refused(Failure::usage(note)));
        }
    };
    match arm(&parts, file_name, faces, formula) {
        Ok(mut laid) => {
            // The pages' glyphs and face ids were recorded against the set the arm drew with, which
            // holds the faces the document embeds as well as the caller's.
            let drawn_with = laid.faces.take().unwrap_or_else(|| faces.clone());
            // What the set itself says is the document's note, not a page's loss: a face that could
            // not be read draws nothing, and a scan that stopped at its bound may have left a face
            // the text needed unfound. A machine may install a great many unreadable files, so the
            // list is capped like every other list of names the report prints.
            let max = vocabulary().render.report_names_max;
            let mut unreadable = drawn_with.unreadable().into_iter();
            for (name, form) in unreadable.by_ref().take(max) {
                let line = vocabulary().marks.format(
                    "render_face_untrusted",
                    &[
                        ("name", &crate::support::sentence_value(name)),
                        ("form", &crate::support::sentence_value(form)),
                    ],
                );
                laid.notes.push(line);
            }
            let rest = unreadable.count();
            if rest > 0 {
                laid.notes.push(vocabulary().marks.format(
                    "render_faces_unreadable_more",
                    &[
                        ("count", &rest.to_string()),
                        ("s", crate::support::plural(rest)),
                    ],
                ));
            }
            if drawn_with.cut_short() {
                laid.notes.push(vocabulary().marks.format(
                    "render_faces_cut_short",
                    &[("max", &vocabulary().render.faces_scanned_max.to_string())],
                ));
            }
            Ok((laid, drawn_with))
        }
        Err(failure) => Err(Rendered::Refused(failure)),
    }
}

/// Render an Office document and return its laid-out pages beside the answer, for the test-support
/// surface that lets the comparison read what the neutral page holds beyond its lines and pictures.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn office_marks(
    path: &Path,
    file_name: &str,
    faces: &Faces,
    formula: &crate::FormulaInput,
) -> (Rendered, Vec<Page>, Vec<bool>) {
    match laid_office_document(path, file_name, faces, formula) {
        Ok((family, laid, drawn_with)) => {
            finish::finish_with_pages(family, laid, |pages, pictures_for| {
                draw_laid(pages, pictures_for, &drawn_with)
            })
        }
        Err(rendered) => (rendered, Vec::new(), Vec::new()),
    }
}

/// One non-empty text item, with the width its line is measured by.
struct Run<'a> {
    width: f64,
    text: &'a Text,
    order: u32,
}

/// The text of a non-empty text item.
fn text_of(item: &Item) -> Option<&Text> {
    match item {
        Item::Text(text) if !text.text.is_empty() => Some(text),
        _ => None,
    }
}

/// Where a run is reported on the page: its baseline start, mapped through the shape transform it is
/// drawn under when it has one.
fn reported_place(text: &Text) -> (f64, f64) {
    let (x, baseline) = (text.geometry.x_pt, text.geometry.baseline_pt);
    match &text.geometry.transform {
        Some(transform) => transform.apply(x, baseline),
        None => (x, baseline),
    }
}

fn by_position(one: &Run<'_>, other: &Run<'_>) -> std::cmp::Ordering {
    one.text
        .geometry
        .baseline_pt
        .total_cmp(&other.text.geometry.baseline_pt)
        .then(one.text.geometry.x_pt.total_cmp(&other.text.geometry.x_pt))
        .then(one.order.cmp(&other.order))
}

fn by_x(one: &Run<'_>, other: &Run<'_>) -> std::cmp::Ordering {
    one.text
        .geometry
        .x_pt
        .total_cmp(&other.text.geometry.x_pt)
        .then(one.order.cmp(&other.order))
}

/// Split runs already sorted by position into bands whose baselines lie within `band` of the first.
fn baseline_bands(mut runs: Vec<Run<'_>>, band: f64) -> Vec<Vec<Run<'_>>> {
    runs.sort_by(by_position);
    let mut bands: Vec<Vec<Run<'_>>> = Vec::new();
    for run in runs {
        let joins = bands
            .last()
            .and_then(|part| part.first())
            .is_some_and(|first| {
                (first.text.geometry.baseline_pt - run.text.geometry.baseline_pt).abs() <= band
            });
        if joins && let Some(last) = bands.last_mut() {
            last.push(run);
        } else {
            bands.push(vec![run]);
        }
    }
    bands
}

/// One unknown-symbol mark a line carries: its byte span in the line's text and the face and printed
/// code it names.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug)]
pub(crate) struct LineSymbolMark {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) face: String,
    pub(crate) code: String,
}

/// The symbol marks a line carries: collected for the test-support surface, and no value in
/// production so no symbol-mark work is compiled there.
#[cfg(any(test, feature = "test-support"))]
type LineMarks = Vec<LineSymbolMark>;
#[cfg(not(any(test, feature = "test-support")))]
type LineMarks = ();

#[cfg(any(test, feature = "test-support"))]
fn record_symbol_mark(marks: &mut LineMarks, text: &Text, start: usize, end: usize) {
    if let Some((face, code)) = text.symbol_mark() {
        marks.push(LineSymbolMark {
            start,
            end,
            face: face.to_owned(),
            code: code.to_owned(),
        });
    }
}

#[cfg(not(any(test, feature = "test-support")))]
fn record_symbol_mark(_: &mut LineMarks, _: &Text, _: usize, _: usize) {}

/// Group a page's text items into visual lines and hand each band and its placed line to `finish`.
///
/// Runs carrying a visual line id are grouped and ordered by their flow and line id, so a page's
/// header, body, notes and footer keep that order, and a column's lines and a table row's cells keep
/// the flow's reading order; runs without one are grouped by baselines within [`line_band_pt`], the
/// same band the page-layout comparison's extractor uses. A footnote marker stands a fraction of
/// its size above the text it belongs to and is part of that line while that fraction is inside the
/// band. A line's position is its first run in reading order when transformed, otherwise its widest
/// run's baseline — the text, not the marker — and its size is the largest on it.
///
/// Two runs are joined by a space when the document states one between them, or when the gap between
/// them is wider than [`line_gap_pt`]. The first rule is what a run the document states separately
/// says — a spreadsheet's adjacent cells are two values however narrow the gap between them; the
/// second is the comparison's own, which is all a PDF's content stream says about a space.
///
/// A line of a right-to-left paragraph is read from its right edge, so its runs are joined in that
/// order: the line's text is the document's own (logical) one, not the mirror of it that a reader
/// scanning the page left to right would spell. A mixed paragraph is left-to-right at the line's own
/// level — the Hebrew inside it is one run of its own — so its text is joined the way it reads.
///
/// [`line_band_pt`]: crate::vocabulary::RenderBounds::line_band_pt
/// [`line_gap_pt`]: crate::vocabulary::RenderBounds::line_gap_pt
#[expect(
    clippy::too_many_lines,
    reason = "one page's runs grouped into visual lines in reading order, with their text"
)]
fn banded<T>(
    items: &[Item],
    mut finish: impl FnMut(&[Run<'_>], &Run<'_>, PlacedLine, LineMarks) -> T,
) -> Vec<T> {
    let runs: Vec<Run<'_>> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            text_of(item).map(|text| Run {
                width: text.width(),
                text,
                order: u32::try_from(index).unwrap_or(u32::MAX),
            })
        })
        .collect();
    let band = vocabulary().render.line_band_pt;
    let order = |text: &Text| text.word_order();
    let flow = |text: &Text| order(text).0;
    let line = |text: &Text| order(text).1;
    let lines_stated = runs.iter().any(|run| line(run.text).is_some());
    let mut bands: Vec<Vec<Run<'_>>> = Vec::new();
    if lines_stated {
        let mut by_line: std::collections::BTreeMap<(page::Flow, page::LineId), Vec<Run<'_>>> =
            std::collections::BTreeMap::new();
        let mut unstated: std::collections::BTreeMap<page::Flow, Vec<Run<'_>>> =
            std::collections::BTreeMap::new();
        for run in runs {
            if let Some(line) = line(run.text) {
                by_line.entry((flow(run.text), line)).or_default().push(run);
            } else {
                unstated.entry(flow(run.text)).or_default().push(run);
            }
        }
        for (_, group) in by_line {
            for mut part in baseline_bands(group, band) {
                part.sort_by(by_x);
                bands.push(part);
            }
        }
        for (rank, group) in unstated {
            for mut part in baseline_bands(group, band) {
                let baseline = part[0].text.geometry.baseline_pt;
                if let Some(existing) = bands.iter_mut().find(|existing| {
                    flow(existing[0].text) == rank
                        && (existing[0].text.geometry.baseline_pt - baseline).abs() <= band
                }) {
                    existing.append(&mut part);
                    existing.sort_by(by_x);
                } else {
                    part.sort_by(by_x);
                    let at = bands
                        .iter()
                        .rposition(|existing| flow(existing[0].text) <= rank)
                        .map_or(0, |index| index + 1);
                    bands.insert(at, part);
                }
            }
        }
    } else {
        bands = baseline_bands(runs, band);
    }
    let mut lines = Vec::with_capacity(bands.len());
    for mut band in bands {
        band.sort_by(by_x);
        let Some(anchor) = band
            .iter()
            .max_by(|one, other| one.width.total_cmp(&other.width))
        else {
            continue;
        };
        let right_to_left = band[0].text.style.direction == crate::font::order::Direction::Rtl;
        let Some(first) = (if right_to_left {
            band.last()
        } else {
            band.first()
        }) else {
            continue;
        };
        let (line_x, line_y) = if band.iter().any(|run| run.text.geometry.transform.is_some()) {
            reported_place(first.text)
        } else {
            (band[0].text.geometry.x_pt, anchor.text.geometry.baseline_pt)
        };
        let mut line = PlacedLine {
            text: String::new(),
            x_pt: line_x,
            y_pt: line_y,
            size_pt: 0.0,
        };
        let gap = vocabulary().render.line_gap_pt;
        // The first run in reading order: the leftmost of a left-to-right line and the rightmost of a
        // right-to-left one.
        let mut end = if right_to_left {
            let last = &band[band.len() - 1];
            last.text.geometry.x_pt + last.width
        } else {
            band[0].text.geometry.x_pt
        };
        let ordered: Vec<&Run<'_>> = if right_to_left {
            band.iter().rev().collect()
        } else {
            band.iter().collect()
        };
        let mut symbol_marks = LineMarks::default();
        for run in ordered {
            if !line.text.is_empty() {
                let space = if right_to_left {
                    end - (run.text.geometry.x_pt + run.width)
                } else {
                    run.text.geometry.x_pt - end
                };
                if run.text.style.spaced || space > gap {
                    line.text.push(' ');
                }
            }
            let start = line.text.len();
            line.text
                .push_str(run.text.reported.as_deref().unwrap_or(&run.text.text));
            record_symbol_mark(&mut symbol_marks, run.text, start, line.text.len());
            line.size_pt = line.size_pt.max(run.text.geometry.size_pt);
            end = if right_to_left {
                run.text.geometry.x_pt
            } else {
                run.text.geometry.x_pt + run.width
            };
        }
        lines.push(finish(&band, anchor, line, symbol_marks));
    }
    lines
}

/// The lines a page's text items make, grouped into visual lines and sorted for reading.
pub(crate) fn lines_of(items: &[Item]) -> Vec<PlacedLine> {
    banded(items, |_, _, line, _| line)
}

/// One placed line with the questions the comparison asks that [`PlacedLine`] does not state: its
/// width, the colour of its anchor run and the place it was drawn in the page's paint order.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug)]
pub(crate) struct DetailLine {
    pub(crate) line: PlacedLine,
    pub(crate) width_pt: f64,
    pub(crate) colour: Colour,
    pub(crate) order: u32,
    pub(crate) symbol_marks: Vec<LineSymbolMark>,
}

/// The lines a page's text items make, with the detail the test-support surface reads.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn detail_lines(items: &[Item]) -> Vec<DetailLine> {
    banded(items, |band, anchor, line, symbol_marks| {
        let min_x = band
            .iter()
            .map(|run| run.text.geometry.x_pt)
            .fold(f64::INFINITY, f64::min);
        let max_x = band
            .iter()
            .map(|run| run.text.geometry.x_pt + run.width)
            .fold(f64::NEG_INFINITY, f64::max);
        DetailLine {
            line,
            width_pt: (max_x - min_x).max(0.0),
            colour: anchor.text.style.colour,
            order: band.iter().map(|run| run.order).min().unwrap_or(0),
            symbol_marks,
        }
    })
}

/// The rectangular frame a picture fill paints, as the bounds of its transformed paths, after the
/// picture floor: the one box convention the public answer and the drawn marks share.
pub(crate) fn picture_frame(paths: &[&page::ShapePath]) -> Option<page::Frame> {
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    for path in paths {
        for segment in &path.segments {
            let points: &[(f64, f64)] = match segment {
                page::PathSegment::Move(x, y) | page::PathSegment::Line(x, y) => &[(*x, *y)],
                page::PathSegment::Curve(x1, y1, x2, y2, x, y) => {
                    &[(*x1, *y1), (*x2, *y2), (*x, *y)]
                }
            };
            for &(x, y) in points {
                bounds = Some(match bounds {
                    Some((left, top, right, bottom)) => {
                        (left.min(x), top.min(y), right.max(x), bottom.max(y))
                    }
                    None => (x, y, x, y),
                });
            }
        }
    }
    let (left, top, right, bottom) = bounds?;
    let (width, height) = (right - left, bottom - top);
    (width >= vocabulary().render.min_picture_pt && height >= vocabulary().render.min_picture_pt)
        .then_some(page::Frame {
            x: left,
            y: top,
            width,
            height,
        })
}

/// The pictures a page's shapes drew, each once at the frame its picture fill is placed in, once the
/// picture floor is applied.
pub(crate) fn pictures_of(items: &[Item]) -> Vec<PlacedImage> {
    let mut pictures: Vec<PlacedImage> = Vec::new();
    for item in items {
        let Item::Shape(shape) = item else {
            continue;
        };
        for (_, paths) in shape::pictures(shape) {
            let Some(frame) = picture_frame(&paths) else {
                continue;
            };
            let path = paths[0];
            pictures.push(PlacedImage {
                x_pt: frame.x,
                y_pt: frame.y,
                width_pt: frame.width,
                height_pt: frame.height,
                rotation_deg: path.space.transform.rotation_deg,
                flip_h: path.space.transform.flip_h,
                flip_v: path.space.transform.flip_v,
            });
        }
    }
    pictures
}

/// A number a document states in text, or `None` when it is not a finite one. A length, a size or a
/// scale a part states is drawn from, so a NaN or an infinity the file carries never reaches a page.
pub(crate) fn parsed(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// A number as a mark states it: at most two decimals, with no trailing zeroes. It is a mark's
/// value, not the content stream's number — [`crate::writing::pdf::draw::number`] writes that.
pub(crate) fn mark_value(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::PartBound;

    /// Every arm of a part's sentence folds the part's name, so a name a document states cannot
    /// write into a render's report. The arms that delegate are pinned where their sentences are
    /// built ([`crate::support`]); the one that builds its own is pinned here.
    #[test]
    fn the_element_bound_sentence_folds_the_part_name() {
        let part = "word/a\nb\u{1b}[31m.xml";
        let line = PartBound::Elements.line(part);
        assert!(
            !line.chars().any(char::is_control) && !line.contains('\n'),
            "one line, no control character: {line:?}"
        );
        assert!(line.contains("word/a\\nb_[31m.xml"), "{line:?}");
    }
}
