//! Reading: what a file is, its text and pictures, and one page of it rendered.
//!
//! [`detect`] is the whole-file, content-first classifier the crate shares with the producing
//! operations; [`read`] is the reading; [`render_page`] renders one page of a PDF to a picture.
//! A caller routes [`Kind::PlainText`] and [`Kind::Unsupported`] to its own ordinary read; every
//! other kind is this module's.
//!
//! Format detection and the PDF arm live here; the OOXML formats in `crate::reading::ooxml`,
//! their pre-OOXML ancestors in `crate::reading::legacy`, and what a PDF says beside its page
//! text in `crate::reading::marks`.
//!
//! # Invariants
//!
//! - **Synchronous and CPU-bound.** The only I/O is reading the input bytes and writing artifacts.
//!   Scheduling, wall-clock limits and how many readings run at once are the caller's business.
//! - **No panics of its own**, for any input including empty or truncated bytes: every fallible
//!   step degrades to a skipped artifact, a note, or [`Reading::Unreadable`]. The structure parse
//!   and the `pdf-extract` text pass run inside `contain_panics`, so a panic costs the pass it
//!   happens in: in the text pass one page, unless it strikes while the reader is opened, when it
//!   costs every page. A stack overflow is not a panic, so containment cannot answer one: the page
//!   tree is walked with the engine's own stack (`reading::page_tree`), and the pages the structure
//!   reader declines are reported rather than dropped. Which nesting that covers, and what it leaves
//!   open, is the crate's own claim (`lib.rs`).
//! - **No input-size bound.** A reading reads the whole file it is given, however large; a gate
//!   that refuses a file for its size belongs to the caller, above the reading.
//! - **One page never costs another.** Every page that produced any text contributes it, however
//!   short, and a page whose text could not be read is named in a note; pages without a usable text
//!   layer are rasterized so the document is still delivered.
//! - **A raster is drawn with the machine's faces.** A page picture — [`render_page`]'s and the one
//!   written beside a page without a text layer — is drawn with the faces the document embeds, the
//!   machine installs and the crate carries, so a page whose file names a face and embeds none shows
//!   that face rather than blank boxes. The picture therefore depends on the machine's own files for
//!   such a face: that is the point, not a defect, because it is what a person on that machine sees.
//!   A rasterised page names the families it was drawn in, on the answer, so a caller that records a
//!   picture records what it depends on; a character nothing drew is named by the page view's own
//!   answer ([`crate::render`]), which interprets the page for the characters its faces answered
//!   `.notdef` for, and by the reading's report where the file states one.
//! - **Content-first detection.** Magic bytes decide the format, and a container is opened to read
//!   what it really holds (see the crate's content-first classifier). The name decides only what
//!   the content cannot, so a renamed file is read for what it is.
//! - **A spreadsheet formula is computed, and the file's own value is never passed off as the
//!   engine's.** A workbook's formulas are evaluated from the package itself, and the reading prints
//!   the computed value beside the formula, naming the value the file states where the two differ.
//!   A formula the engine could not compute shows the value the file stores and the reason it has
//!   none. An array formula's line names the range its result filled, and the rectangle the file
//!   declares when the two differ: a legacy array fills the whole rectangle it was entered over — a
//!   result of one value repeated across it, `#N/A` in a surplus, a longer result truncated — and a
//!   dynamic one, which the cell metadata marks, fills what its result reaches. The date and time
//!   functions read the moment and the random functions a seed, which [`read_with`] takes from the
//!   caller ([`FormulaInput`](crate::FormulaInput)): [`read`] states neither, so a date or time
//!   function is uncomputed and the random functions derive a seed from the document, which the
//!   reading's notes say once.
//! - **`out_dir` is created on demand** and is the only place artifacts are written. No artifact
//!   name carries a path a file supplies: a package's media entry contributes its base name, a
//!   legacy picture is named from its slot. The file being read is never overwritten, however the
//!   caller points `out_dir`: a colliding name is suffixed. Any other name already present behaves
//!   as the writers always have — a package or legacy picture is suffixed, a PDF page or embedded
//!   image is written over.
//! - **The reading owns the pictures, the caller owns delivery.** Every picture the reading
//!   produced is returned, in its own order; capping how many are delivered, spilling the text and
//!   wording the sentences around them belong to the caller.
//!
//! # Divergences from the reference
//!
//! The reading half answers these shapes differently on purpose. A corpus reading that is one of
//! them is a declared reading divergence: the gate names the field that differs and the reason, so
//! the gain stays visible instead of being recorded away as a difference nobody looked at.
//!
//! - **A workbook's formulas.** The reference prints a formula cell's own text and never evaluates
//!   it, and it copies a shared formula's master text verbatim; the engine computes the value,
//!   prints a shared follower's translated expression, marks a value the file does not state as
//!   computed, names a value the file states differently, names an uncomputed formula's reason,
//!   prints each cell the file states as the array computes it, names the range an array filled and
//!   the rectangle the file declares when the two differ, and names a data table. A formula-bearing
//!   workbook is a declared reading divergence for this reason.
//! - **A page the page tree names twice.** The reference lists it twice: its reading carries the
//!   page's text twice and, for a page without usable text, two rasters of it. The structure reader
//!   delivers it once, so the reading keeps both namings' text, draws the page once and reports the
//!   second naming as not shown — `page-named-twice.pdf` gives two text blocks, no picture and one
//!   page not shown, and `page-named-twice-with-a-raster.pdf` gives two text blocks, `page_1.jpg`
//!   and one page not shown where the reference writes `page_1.jpg` and `page_2.jpg`. A repeated
//!   naming is reported out of one budget for the document — see `reading::page_tree` — so a hostile
//!   `/Count` adds no more than the pages the document delivers, or one when it delivers none. What
//!   bounds the report is the pages the two readers name, not the pages the file holds: a page the
//!   text reader names and the library did not deliver is reported as one. The public page renderer
//!   answers with the same single page: a request for the second naming is
//!   [`RenderError::NoSuchPage`] with the count the reader resolved.
//! - **A page whose dictionary nests past the structure reader's bound.** The reference parses it;
//!   the reader declines it, so the page is reported as not shown, and a document all of whose
//!   pages are declined that way answers that its pages could not be read rather than reading as a
//!   document that holds no text. The public page renderer answers from the reader's page list, so
//!   a document whose only page nests that deep has no page there: a request for it is
//!   [`RenderError::NoSuchPage`] with a count of zero, where the reference renders it.
//! - **A `/Kids` entry the file does not resolve.** A reference to an object the file does not hold,
//!   or one nested past the reader's bound: the reader delivers nothing of either, so the reading
//!   reports one page not shown — where the reference renders the nested page (the bullet above) and
//!   skips a missing object silently. The bound is what makes a nested object unresolvable, so the
//!   two are one shape here. A kid the walk visits once is reported whatever the repeated namings'
//!   budget says; one the tree names again is a repeated naming, reported as that bullet says. An
//!   entry that resolves to something other than a dictionary is not a page, and both readers skip
//!   it however often the tree names it.
//! - **A page position the two page lists name differently.** The text pass numbers its pages from
//!   its own list, so the text printed at such a position belongs to another page. The reading
//!   draws the page the tree names there and says in a note that the text's numbering is not the
//!   tree's, rather than pairing a picture with text by position.
//! - **A page's text delivered in the order a person reads it.** The text pass delivers a page's
//!   characters in the order its content stream draws them, so a two-column page interleaves its
//!   columns and a line a converter drew twice arrives twice. The engine reads a page whose layout
//!   it can establish down one column and then the next, and delivers the same text drawn again in
//!   the same place once; a page whose layout it cannot establish keeps the order the pass delivers,
//!   which is the pass's own apart from a suppressed duplicate draw. A page whose pass failed
//!   part-way is not reordered: it is a picture of itself anyway, and its partial text is delivered
//!   as the pass gave it. What counts as evidence of a layout is stated once, in `page_order`'s
//!   module doc. The gate declares the difference on `["reading"]["text"]` alone for
//!   `two-columns.pdf`, `tagged-two-columns.pdf`, `rotated-two-columns.pdf` and
//!   `right-to-left-two-columns.pdf`.
//! - **A rasterised page whose text is in a face the file names and does not embed.** A page without
//!   a usable text layer is rasterised so the document is still delivered, and that picture is drawn
//!   with the faces the document embeds, the machine installs and the crate carries: the face the
//!   file names, or its metric substitute. The reference draws the page with its library's own
//!   resolver, so the two pictures differ while everything the reading states about the page — its
//!   text, notes and report — agrees. The gate declares the difference on `["reading"]["images"]`
//!   alone for `basic.pdf`, `lost-text.pdf`, `partial-text.pdf` and `without-media-box.pdf`.
//! - **A slide's layout and a table's cells.** The reference prints a slide's title and body text,
//!   its notes and comments and a diagram's text; it never says which layout a slide is built on nor
//!   which layouts the deck offers, and a table's cells arrive as ordinary body lines with nothing
//!   saying which cell they came from. The engine prints the deck's layouts before the first slide
//!   (one line per layout: its 1-based position and its `p:cSld/@name`, or `(no name)`), each
//!   slide's own layout with its position and name, and each table as a summary line followed by one
//!   line per grid row, the cells separated by ` | `, a merged cell's origin carrying its range and
//!   the cells it absorbs left empty — so a caller can name a layout and address a cell instead of
//!   learning either from a failed call. A table stating more columns than the reader reads has the
//!   columns past its bound named in a note rather than dropped silently. The gate declares the
//!   difference on `["reading"]["text"]` alone for `basic.pptx`, `template.pptx`,
//!   `many-pictures.pptx`, `diagram-media.pptx`, `broken-deck.pptx`, `rich.pptx`,
//!   `layout-deck.pptx` and `two-tables.pptx`, and on `["reading"]["text"]` and
//!   `["reading"]["notes"]` for `wide-table.pptx`, whose note names the columns it left out.
//!
//! What is not a divergence but a limit of the public page renderer: the structure reader keeps a
//! page's nearest `/Resources` dictionary rather than the inherited set, so a page whose own
//! dictionary states only part of what it inherits renders without the inherited part. Its
//! pictures are still extracted, because the engine carries the inheritance itself.

pub(crate) mod legacy;
pub(crate) mod marks;
pub(crate) mod ooxml;
pub(crate) mod output;
pub(crate) mod page_order;
pub(crate) mod page_tree;

use crate::font::set::Faces;
use crate::reading::output::note;
use crate::reading::page_order::TextLayout;
use crate::reading::page_tree::PageEntry;
use crate::support::mark;
use crate::unshown::{Unshown, UnshownKind};
use hayro_current::hayro_interpret::{FontResolverFn, InterpreterSettings};
use hayro_current::hayro_syntax::content::TypedIter;
use hayro_current::hayro_syntax::content::ops::TypedInstruction;
use hayro_current::hayro_syntax::object::dict::Dict;
use hayro_current::hayro_syntax::object::stream::{ImageColorSpace, ImageDecodeParams, Stream};
use hayro_current::hayro_syntax::object::{Array, Name, Object, ObjectIdentifier, Rect};
use hayro_current::hayro_syntax::page::{Page, Rotation};
use hayro_current::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro_current::vello_cpu::color::palette::css::WHITE;
use hayro_current::vello_cpu::peniko::ImageAlphaType;
use hayro_current::{PixmapSettings, RenderCache, RenderSettings};
use image::codecs::jpeg::JpegEncoder;
use image::{RgbImage, RgbaImage};
use pdf_extract::{Document, PlainTextOutput, Transform, output_doc_page};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use crate::detect::Kind;

/// Minimum text-layer length for a page to need no image of itself: shorter is
/// page-number/decoration noise, so such a page is rasterized too (see [`is_usable_page_text`]).
fn min_page_text_chars() -> usize {
    crate::vocabulary::vocabulary().reading.min_page_text_chars
}

/// Slack, in points, on a page's crop box when deciding whether something is visible: a character
/// whose origin, or a rule whose extent, sits on the edge is content the page shows.
fn crop_edge_slack() -> f64 {
    crate::vocabulary::vocabulary().reading.crop_edge_slack
}

/// Target pixel size of the long side of a rasterized page.
#[expect(
    clippy::cast_precision_loss,
    reason = "a pixel budget far below the f32 integer range"
)]
fn raster_long_side_px() -> f32 {
    crate::vocabulary::vocabulary().reading.raster_long_side_px as f32
}

/// Maximum rasterization scale, so a tiny page is not blown up past usefulness.
fn raster_max_scale() -> f32 {
    crate::vocabulary::vocabulary().reading.raster_max_scale
}

/// JPEG quality for rasterized pages: small print stays legible, a page stays a few hundred KB.
fn raster_jpeg_quality() -> u8 {
    crate::vocabulary::vocabulary().reading.raster_jpeg_quality
}

/// One picture a reading wrote, identified by name and content rather than by bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageArtifact {
    /// The name the reading gave the file inside the caller's directory.
    pub name: String,
    /// The digest of its bytes, lowercase hexadecimal — or [`UNREADABLE_ARTIFACT`] when the
    /// picture was named but could not be read back.
    pub sha256: String,
    /// Its length in bytes, or zero when the picture could not be read back and
    /// [`sha256`](Self::sha256) is [`UNREADABLE_ARTIFACT`].
    pub len: u64,
}

/// The digest field's value for a picture the reading named but could not read back: a marker, not
/// a digest, because a read failure depends on the machine and the moment and must not turn into a
/// mismatch that can never be explained.
pub const UNREADABLE_ARTIFACT: &str = "unreadable";

/// What a reading answered, in the vocabulary every document reading shares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Reading {
    /// The reading produced text, pictures, or both.
    Text {
        /// The document's readable content: page, sheet, slide and story blocks, plus its own
        /// description and form fields where it has them. A PDF page's text is in the order a person
        /// reads it — down one column and then the next, with the same text drawn again in the same
        /// place delivered once — where the reading can establish that order, and in the order its
        /// content stream draws it otherwise. A structure tree's own order is not consulted.
        text: String,
        /// Every picture the reading wrote into the caller's directory, in its own order.
        images: Vec<ImageArtifact>,
        /// Non-fatal, already user-facing: what the reading left out and why, including the lines a
        /// page's picture raised about the text the renderer that drew it could not draw.
        notes: Vec<String>,
        /// The report's own lines, one per kind of content a reader met and left out.
        unshown: Vec<String>,
        /// The reader failed on every page it was asked for: the text was lost, not absent.
        all_page_text_lost: bool,
        /// Whether any page produced text of its own.
        page_text: bool,
        /// The families a page picture was drawn in, sorted and deduplicated: a page without a
        /// usable text layer is rasterised, and the raster is drawn in faces the machine supplies.
        /// Empty when no page was drawn, which is every reading whose pictures are the document's
        /// own. A reading that names a family depends on the set the machine installs, which is why
        /// the instruments record that set beside the answer.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        faces: Vec<String>,
    },
    /// The bytes could not be read as the document they claim to be, or the engine has no reading
    /// for them.
    Unreadable { reason: String },
    /// The engine does not read this kind of file.
    Unsupported,
}

/// One rendered page: its size in pixels and its RGBA samples, row-major, four bytes a pixel.
///
/// The picture carries no lines of its own: what its faces could not draw is a reading's answer,
/// stated once for the document (see [`crate::reading::read`]), and a caller that renders one page
/// asks for its pixels alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Why a page could not be rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The file could not be read.
    Io,
    /// Its bytes do not form a PDF this engine can read.
    NotPdf,
    /// It needs a password.
    PasswordProtected,
    /// The document has no such page; `pages` is how many it has.
    NoSuchPage { pages: usize },
    /// The page produced no pixels.
    NoPixels,
    /// The page could not be rendered: the decoder failed on a document it had parsed.
    RenderFailed,
    /// The engine could not carry out the request: a defect in the engine, not a document
    /// condition.
    Internal,
    /// The requested page size is not usable: the long side and the scale must be positive and
    /// finite.
    InvalidSize,
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let marks = &crate::vocabulary::vocabulary().marks;
        match self {
            Self::Io => f.write_str(marks.get("render_unreadable")),
            Self::NotPdf => f.write_str(marks.get("picture_not_pdf")),
            Self::PasswordProtected => f.write_str(marks.get("render_password_protected")),
            Self::NoSuchPage { pages } => {
                f.write_str(&marks.format("picture_no_such_page", &[("pages", &pages.to_string())]))
            }
            Self::NoPixels => f.write_str(marks.get("picture_no_pixels")),
            Self::RenderFailed => f.write_str(marks.get("picture_failed")),
            Self::Internal => f.write_str(crate::contained::engine_failed()),
            Self::InvalidSize => f.write_str(marks.get("picture_invalid_size")),
        }
    }
}

impl std::error::Error for RenderError {}

/// Decide what the engine makes of the file at `path`, named `file_name`.
///
/// Content decides first; `file_name` — the name the file was given, which need not be the path's
/// own — decides only what the content cannot. The whole file is read and classified exactly as
/// [`read`] classifies it, so detection and the reading cannot disagree.
///
/// # Errors
///
/// The file could not be opened or read, or the engine itself failed.
pub fn detect(path: &Path, file_name: &str) -> std::io::Result<Kind> {
    crate::contained::contain_panics(|| {
        let bytes = read_whole(path)?;
        Ok(crate::detect::classify(&bytes, file_name))
    })
    .unwrap_or_else(|_| Err(std::io::Error::other(crate::contained::engine_failed())))
}

/// Read the document at `path`, named `file_name`, writing its pictures into `out_dir`.
///
/// A document answers [`Reading::Text`]: `text` is its readable content — page blocks for a PDF,
/// sheet blocks for a workbook, slide blocks for a presentation, story blocks for a Word document,
/// plus the document's own description and form fields where it has them — and `images` names every
/// picture the reading wrote into `out_dir`, each by name, digest and length. `notes` are non-fatal
/// and already user-facing, and `unshown` has one line per kind of content a reader met and left
/// out.
///
/// `page_text` says whether any page produced text of its own. A document with no text layer
/// answers `Text` with its page pictures and no page text; `all_page_text_lost` says the reader
/// failed on every page it was asked for — the text was lost, not absent. A file that cannot be
/// read at all answers [`Reading::Unreadable`] with the vocabulary's own reason; an encrypted
/// package carries the password reason; bytes the engine does not read are
/// [`Reading::Unsupported`].
///
/// Plain text is returned as it is. No size bound applies: the whole file is read. It is
/// [`read_with`] with no moment and no seed stated: a date or time formula is uncomputed and the
/// value the file stores is what the reading shows, and the random functions derive a seed from the
/// shape of the document's formulas.
#[must_use]
pub fn read(path: &Path, file_name: &str, out_dir: &Path) -> Reading {
    read_with(path, file_name, out_dir, &crate::FormulaInput::default())
}

/// [`read`], with the moment and the seed a spreadsheet's formulas are computed under.
///
/// A formula whose value depends on when it is evaluated — `TODAY`, `NOW` and their kin — reads
/// `formula.moment`; with none stated it is uncomputed and the file's own value is what the reading
/// shows. `formula.seed` makes the random functions reproducible; with none stated the engine
/// derives one from the shape of the document's formulas, so one document always answers the same
/// way, and the reading's `notes` say that it did.
#[must_use]
pub fn read_with(
    path: &Path,
    file_name: &str,
    out_dir: &Path,
    formula: &crate::FormulaInput,
) -> Reading {
    // A decoder's panic costs the reading, never the process, and prints nothing.
    match crate::contained::contain_panics(|| read_inner(path, file_name, out_dir, formula)) {
        Ok(reading) => reading,
        // The fallback is the vocabulary's fixed reason for a file it could not read: the embedded
        // file is part of this crate, so the lookup cannot fail on caller input.
        Err(_) => Reading::Unreadable {
            reason: reason(crate::vocabulary::REASON_COULD_NOT_BE_READ),
        },
    }
}

/// The reading itself, inside [`read_with`]'s panic boundary.
fn read_inner(
    path: &Path,
    file_name: &str,
    out_dir: &Path,
    formula: &crate::FormulaInput,
) -> Reading {
    let Ok(bytes) = read_whole(path) else {
        return Reading::Unreadable {
            reason: reason(crate::vocabulary::REASON_COULD_NOT_BE_READ),
        };
    };
    // The one file a reading must never overwrite, however the caller points `out_dir`.
    let input = InputFile::new(path);
    outcome(convert_document(
        bytes,
        file_name,
        out_dir,
        input.as_ref(),
        formula,
    ))
}

/// One vocabulary mark's text.
fn reason(key: &str) -> String {
    mark(key).to_string()
}

/// The whole file's bytes. A directory, a FIFO or a device is not a document: refusing it here
/// keeps a caller from blocking on a stream that has no end.
pub(crate) fn read_whole(path: &Path) -> std::io::Result<Vec<u8>> {
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    std::fs::read(path)
}

/// Render one page of the PDF at `path` to a picture.
///
/// `page` is 1-based. The picture is scaled so its long side is `long_side_px` and never enlarged
/// past `max_scale`, exactly as the caller asks: a limit on either belongs to the caller. A
/// non-positive or non-finite size is [`RenderError::InvalidSize`]. The page is drawn on white.
///
/// It is drawn with the faces the document embeds, the machine installs and the crate carries: a
/// page whose file names a face and embeds none shows the machine's face rather than boxes. The
/// picture is therefore not machine-independent — see the module's own note. The page picture a
/// reading writes is drawn with the same faces, so the two surfaces agree; a character no face draws
/// is drawn as the missing glyph, and naming it belongs to [`crate::render`]'s answer, which reads
/// every page's text.
///
/// # Errors
///
/// The requested size is not usable, the file could not be read, is not a readable PDF, needs a
/// password, has no such page, produced no pixels, failed while being rendered, or the engine
/// itself failed.
pub fn render_page(
    path: &Path,
    page: u32,
    long_side_px: u32,
    max_scale: f32,
) -> Result<Picture, RenderError> {
    crate::contained::contain_panics(|| render_page_inner(path, page, long_side_px, max_scale))
        .unwrap_or(Err(RenderError::Internal))
}

/// [`render_page`] inside its panic boundary.
#[expect(
    clippy::cast_precision_loss,
    reason = "a pixel budget far below the f32 integer range"
)]
fn render_page_inner(
    path: &Path,
    page: u32,
    long_side_px: u32,
    max_scale: f32,
) -> Result<Picture, RenderError> {
    if long_side_px == 0 || !max_scale.is_finite() || max_scale <= 0.0 {
        return Err(RenderError::InvalidSize);
    }
    let bytes = read_whole(path).map_err(|_| RenderError::Io)?;
    render_bytes(bytes, page, long_side_px as f32, max_scale)
}

/// [`render_page`] over the file's bytes, taken by value so the parser owns them without a copy.
fn render_bytes(
    bytes: Vec<u8>,
    page: u32,
    long_side: f32,
    max_scale: f32,
) -> Result<Picture, RenderError> {
    // The file's own font dictionaries are read first, exactly as the page view reads them: a
    // composite font whose name would be taken for a standard face is renamed to a token so that the
    // renderer's question about it reaches the resolver. The reading names the families its pictures
    // were drawn in and nothing per font, so the rewrite costs it nothing.
    let mut prepared = crate::font::pdf::prepare(bytes);
    // The parse is one boundary: a panic in it means bytes this engine cannot read.
    let parse = |bytes: Vec<u8>| {
        crate::contained::contain_panics(|| {
            let pdf = match Pdf::new(bytes) {
                Ok(pdf) => pdf,
                Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
                    return crate::font::pdf::Attempt::Refused;
                }
                Err(_) => return crate::font::pdf::Attempt::Unreadable,
            };
            let pages = pdf.pages().len();
            crate::font::pdf::Attempt::Read((pdf, pages))
        })
        .unwrap_or(crate::font::pdf::Attempt::Unreadable)
    };
    let (pdf, pages) = match prepared.read(parse) {
        crate::font::pdf::Attempt::Read(opened) => opened,
        crate::font::pdf::Attempt::Refused => return Err(RenderError::PasswordProtected),
        crate::font::pdf::Attempt::Unreadable => return Err(RenderError::NotPdf),
    };
    let declared = prepared.facts;
    let index = usize::try_from(page)
        .ok()
        .filter(|page| *page >= 1 && *page <= pages)
        .ok_or(RenderError::NoSuchPage { pages })?;
    // The render is a second boundary: a decoder panic on a document that parsed is a render
    // failure, not a claim that its bytes are no PDF.
    crate::contained::contain_panics(|| {
        let page = pdf.pages().get(index - 1).ok_or(RenderError::NoPixels)?;
        let picture = render_one(page, long_side, max_scale, &declared)?;
        let pixels = picture.width as usize * picture.height as usize;
        if pixels == 0 || picture.rgba.len() != pixels * 4 {
            return Err(RenderError::NoPixels);
        }
        Ok(picture)
    })
    .unwrap_or(Err(RenderError::RenderFailed))
}

/// One page's pixels: its visible area on white, scaled so its long side is `long_side` and never
/// enlarged past `max_scale`.
///
/// The picture's own lines — what its faces could not draw — are not returned: a [`Picture`] has no
/// notes channel, and the reading states them once for the document in [`read`]. A caller that
/// renders one page is asking for its pixels alone.
fn render_one(
    page: &Page<'_>,
    long_side: f32,
    max_scale: f32,
    declared: &crate::font::pdf::Facts,
) -> Result<Picture, RenderError> {
    let mut undrawn = crate::font::unicode::Undrawn::default();
    let (image, _, _) = render_page_picture(page, long_side, max_scale, declared, &mut undrawn)
        .ok_or(RenderError::NoPixels)?;
    let (width, height) = image.dimensions();
    Ok(Picture {
        width,
        height,
        rgba: image.into_raw(),
    })
}

/// One page's pixels as an RGBA image, the families the picture was drawn in, and what the picture
/// could not draw: its visible area on white, scaled so its long side is `long_side` and never
/// enlarged past `max_scale`.
///
/// The picture is drawn with the faces the document embeds, the machine installs and the crate
/// carries — [`Faces::system`], the set [`crate::render`] draws a page with — so a page whose file
/// names a face and embeds none is drawn in the machine's face rather than in boxes. A composite
/// font the file does not embed is drawn one character at a time, in as many passes as the faces its
/// characters need; `declared` is what [`crate::font::pdf::prepare`] read of the file's own fonts.
/// The picture is not machine-independent, which is why a caller that records it records the
/// families beside it. The lines are the renderer's own about the picture it drew — a glyph it showed
/// where the document stated several characters, and text a bound of this reader's left out — so a
/// raster that lost text says so rather than dropping it in silence; the reader's own limits are
/// kept apart from them, so a reading states them first and never drops one behind a finding. The
/// characters nothing drew are folded into `undrawn`, so a reading states once, for the document, how
/// many characters its pictures draw nothing for where the document states them.
pub(crate) fn render_page_picture(
    page: &Page<'_>,
    long_side: f32,
    max_scale: f32,
    declared: &crate::font::pdf::Facts,
    undrawn: &mut crate::font::unicode::Undrawn,
) -> Option<(RgbaImage, Vec<String>, crate::font::pdf::draw::PictureLines)> {
    let answers = Arc::new(std::sync::Mutex::new(crate::font::pdf::Answers::default()));
    let faces = Arc::new(Faces::system().clone());
    let declared = Arc::new(declared.clone());
    let (image, lines) = crate::font::pdf::draw::page_picture(
        page, long_side, max_scale, &faces, &declared, &answers, undrawn,
    )?;
    let drawn = answers
        .lock()
        .map(|answers| answers.drawn())
        .unwrap_or_default();
    Some((image, drawn, lines))
}

/// One page's pixels as an RGBA image, drawn with `fonts` for a face the file names and does not
/// embed.
///
/// The rule is the one [`render_page_image`] states: the faces the document embeds, the machine
/// installs and the crate carries. This is the seam the renderer passes its own resolver through,
/// which is the reading's plus the record of what it answered; everything else — the white
/// background, the long side, the cap on enlargement, the text settings that make a raster
/// reproducible — is one set of decisions for both callers.
#[must_use]
pub(crate) fn render_page_image_with(
    page: &Page<'_>,
    long_side: f32,
    max_scale: f32,
    fonts: &FontResolverFn,
) -> Option<RgbaImage> {
    // `render_dimensions` clamps zero-area pages, so the long side is at least one and the scale
    // stays finite.
    let (width, height) = page.render_dimensions();
    let scale = (long_side / width.max(height)).min(max_scale);
    let settings = InterpreterSettings {
        font_resolver: Arc::clone(fonts),
        ..InterpreterSettings::default()
    };
    let pixmap = hayro_current::render(
        page,
        &RenderCache::new(),
        &settings,
        &RenderSettings {
            // The renderer's text defaults are off: hinted and cached glyphs are pixels a reading
            // has never produced, and off is what makes a raster the same file it was before.
            hinting: false,
            glyph_caching: false,
            ..RenderSettings::default()
        },
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let (pixel_width, pixel_height) = (pixmap.width(), pixmap.height());
    let raw = pixmap.take_rgba8(ImageAlphaType::Alpha);
    RgbaImage::from_raw(u32::from(pixel_width), u32::from(pixel_height), raw)
}

/// The result of converting one document: the readers' own answer, before it is named and its
/// pictures are digested for the caller.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "one variant carries the reading's whole answer and the others are its refusal; a \
              caller reads it once, so boxing its parts would only allocate per page"
)]
pub(crate) enum DocOutcome {
    /// Text was extracted. `text` may be empty when the document has no text layer; `images` are
    /// files written into `out_dir`; `notes` are non-fatal, already user-facing; `unshown` is the
    /// report of the content the reading found and did not show.
    Text {
        text: String,
        images: Vec<PathBuf>,
        notes: Vec<String>,
        unshown: Unshown,
        /// The reader failed on every page it was asked for, producing no text at all: the
        /// document's text was lost, not absent, so a caller must not report it as one that has
        /// no text. A page whose text survived — even partially — clears this.
        all_page_text_lost: bool,
        /// Whether the text the reading returned is the document's own content rather than only
        /// its description or form list.
        page_text: bool,
        /// The families a page picture was drawn in: empty when no page was rasterised.
        faces: Vec<String>,
    },
    /// A recognized format whose bytes could not be read (corrupt, or encrypted/password-
    /// protected). `reason` is user-facing and short.
    Unreadable { reason: String },
    /// A format this project does not convert.
    Unsupported,
}

impl DocOutcome {
    /// A reading whose text is the document's own content: `page_text` is whether it printed
    /// anything, and `all_page_text_lost` is false.
    pub(crate) fn text(
        text: String,
        images: Vec<PathBuf>,
        notes: Vec<String>,
        unshown: Unshown,
    ) -> Self {
        Self::Text {
            page_text: !text.is_empty(),
            text,
            images,
            notes,
            unshown,
            all_page_text_lost: false,
            faces: Vec::new(),
        }
    }
}

/// The reader's outcome as the caller's [`Reading`], with every picture it wrote named and
/// digested.
fn outcome(outcome: DocOutcome) -> Reading {
    match outcome {
        DocOutcome::Text {
            text,
            images,
            notes,
            unshown,
            all_page_text_lost,
            page_text,
            faces,
        } => Reading::Text {
            text,
            images: images.iter().map(|path| artifact(path)).collect(),
            notes,
            unshown: unshown.lines(),
            all_page_text_lost,
            page_text,
            faces,
        },
        DocOutcome::Unreadable { reason } => Reading::Unreadable { reason },
        DocOutcome::Unsupported => Reading::Unsupported,
    }
}

/// One written picture, by the name it was given and the digest of its bytes. A file that cannot
/// be read back is recorded as such rather than dropped, so a comparison never silently ignores a
/// picture the reading named.
fn artifact(path: &Path) -> ImageArtifact {
    use sha2::Digest as _;
    // The compared name is the picture's base name: every picture is written flat into the output
    // directory, so the path's last component is the name it was given.
    let name = path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    match std::fs::read(path) {
        Ok(bytes) => ImageArtifact {
            name,
            sha256: format!("{:x}", sha2::Sha256::digest(&bytes)),
            len: bytes.len() as u64,
        },
        Err(_) => ImageArtifact {
            name,
            sha256: UNREADABLE_ARTIFACT.to_string(),
            len: 0,
        },
    }
}

/// Convert `bytes` named `file_name`, writing extracted page/embedded images into `out_dir`
/// (created if missing). Synchronous and CPU-bound; format detection is content-first, with the
/// name as a secondary signal. `input` is the file being read, canonicalized: the only path an
/// artifact must never take. `formula` is the moment and seed a workbook's formulas are computed
/// under.
#[must_use]
fn convert_document(
    bytes: Vec<u8>,
    file_name: &str,
    out_dir: &Path,
    input: Option<&InputFile>,
    formula: &crate::FormulaInput,
) -> DocOutcome {
    match crate::detect::classify(&bytes, file_name) {
        // The PDF arm takes the bytes it was handed: its two passes and its font rewrite each want
        // to own them, and a file read once is not copied again for it.
        Kind::Pdf => convert_pdf(bytes, out_dir, input),
        Kind::Encrypted => DocOutcome::Unreadable {
            reason: reason(crate::vocabulary::REASON_PASSWORD_PROTECTED),
        },
        Kind::Docx => crate::reading::ooxml::convert_docx(&bytes, out_dir),
        Kind::Xlsx => crate::reading::ooxml::convert_xlsx(&bytes, out_dir, formula),
        Kind::Pptx => crate::reading::ooxml::convert_pptx(&bytes, out_dir),
        Kind::LegacyDoc => crate::reading::legacy::convert(
            &bytes,
            crate::reading::legacy::Family::Doc,
            Some(out_dir),
        ),
        Kind::LegacyXls => crate::reading::legacy::convert(
            &bytes,
            crate::reading::legacy::Family::Xls,
            Some(out_dir),
        ),
        Kind::LegacyPpt => crate::reading::legacy::convert(
            &bytes,
            crate::reading::legacy::Family::Ppt,
            Some(out_dir),
        ),
        Kind::PlainText => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            DocOutcome::text(text, Vec::new(), Vec::new(), Unshown::default())
        }
        Kind::Unsupported => DocOutcome::Unsupported,
        Kind::Unreadable => DocOutcome::Unreadable {
            reason: reason(crate::vocabulary::REASON_COULD_NOT_BE_READ),
        },
    }
}

/// Extract text, page rasters and embedded images from a PDF: every page that produced any
/// text comes back as a `Page <n>:` block, in page order, however short. A page with a usable
/// text layer also has its decodable image XObjects inlined, while a page without one is
/// rasterized at [`raster_long_side_px()`] instead, which already carries them. The document's
/// own `Description:` leads the reading, and its annotations and form fields follow the pages
/// (crate::reading::marks). `page_text` says whether any page produced text of its own.
///
/// The text pass is per page ([`PdfTextReader`]), so a page the reader cannot read costs that
/// page and nothing else; [`UnreadablePages`] names them. A page's text is limited to what
/// its `/CropBox` shows.
///
/// The engine walks the page tree itself (`page_tree`) rather than trusting the structure reader's
/// page list; that module states what the walk adds to it.
fn convert_pdf(bytes: Vec<u8>, out_dir: &Path, input: Option<&InputFile>) -> DocOutcome {
    // The file's own font dictionaries are read first, exactly as the page view reads them: a
    // composite font whose name would be taken for a standard face is renamed to a token so that the
    // renderer's question about it reaches the resolver, and the raster of a page without text is
    // drawn in the face the file names rather than in the standard face its name resembles. The
    // reading names the families its pictures were drawn in and nothing per font, so the rewrite costs
    // it nothing.
    let mut prepared = crate::font::pdf::prepare(bytes);
    // The text pass and the structure parse read the same bytes, and the same attempt: the text reader
    // is built inside the parse so that a rewrite the structure parse could not read does not leave
    // the text pass reading the bytes the rewrite wrote. The reader keeps nothing of them.
    let mut reader = None;
    // The structure parse also settles encryption: it decrypts with the empty user password, so an
    // owner-password-only document opens, while one that needs a password reports `Decryption`. A
    // panic in the parse is caught like one in the text pass below it.
    let parse = |bytes: Vec<u8>| {
        reader = Some(PdfTextReader::open(&bytes));
        match std::panic::catch_unwind(|| Pdf::new(bytes)) {
            Ok(Ok(pdf)) => crate::font::pdf::Attempt::Read(Some(pdf)),
            Ok(Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected))) => {
                crate::font::pdf::Attempt::Refused
            }
            Ok(Err(_)) | Err(_) => crate::font::pdf::Attempt::Unreadable,
        }
    };
    let pdf = match prepared.read(parse) {
        crate::font::pdf::Attempt::Read(pdf) => pdf,
        crate::font::pdf::Attempt::Refused => {
            return DocOutcome::Unreadable {
                reason: reason(crate::vocabulary::REASON_PASSWORD_PROTECTED),
            };
        }
        // Neither pass can read the bytes: the text pass may still deliver, and what is below
        // decides whether it did.
        crate::font::pdf::Attempt::Unreadable => None,
    };
    let reader = reader.unwrap_or(PdfTextReader::Unavailable);
    let declared = prepared.facts;
    // Neither pass can read the bytes: nothing to deliver in any form.
    if matches!(reader, PdfTextReader::Unavailable) && pdf.is_none() {
        return DocOutcome::Unreadable {
            reason: reason(crate::vocabulary::REASON_COULD_NOT_BE_PARSED),
        };
    }
    let entries = pdf.as_ref().map(page_tree::entries).unwrap_or_default();
    ensure_out_dir(out_dir);
    // Where every picture of this reading goes.
    let place = Place { out_dir, input };
    let mut pages = read_pdf_pages(&reader, pdf.as_ref(), &entries, place, &declared);
    // The marks the pages carry (description, comments, form fields) are document content too:
    // the description leads, the page-named marks follow the pages, and none is gated on the
    // page text.
    let mut marks = pdf
        .as_ref()
        .map(crate::reading::marks::read)
        .unwrap_or_default();
    let mut unshown = pages.unshown;
    unshown.merge(&marks.unshown);
    // Aggregated into one log line rather than one per page: a page the page tree does not hold,
    // or one whose raster could not be built, is one degradation.
    let undelivered = unshown.count(UnshownKind::Page);
    if undelivered > 0 {
        tracing::warn!(
            pages = undelivered,
            "document: pages could not be delivered as images"
        );
    }
    // The unread pages lead: they qualify the text and the notes below them.
    let mut notes = pages.unread.notes();
    if pages.unaligned {
        notes.push(note("note_pages_unaligned", &[]));
    }
    notes.extend(marks.notes);
    notes.extend(pages.skipped.notes());
    // What a rasterised page's picture raised: text a bound of this reader's left out of it, and a
    // glyph it drew where the document stated several characters.
    notes.extend(picture_lines(&mut pages));
    // The description is the document's own statement about itself, so it leads the reading.
    let mut blocks = pages.blocks;
    if let Some(description) = marks.description.take() {
        blocks.insert(0, description);
    }
    blocks.extend(marks.annotations.take());
    blocks.extend(marks.fields.take());
    // A document whose pages the structure reader declined, and whose reading would otherwise be
    // empty, is not one that holds no text: it says its pages could not be read. Text and marks
    // win, because the text pass reads pages of its own.
    if !entries.is_empty() && entries.iter().all(PageEntry::is_declined) && blocks.is_empty() {
        return DocOutcome::Unreadable {
            reason: reason(crate::vocabulary::REASON_PAGES_COULD_NOT_BE_READ),
        };
    }
    DocOutcome::Text {
        text: blocks.join("\n\n"),
        images: pages.images,
        notes,
        unshown,
        all_page_text_lost: pages.unread.lost_all_page_text(),
        page_text: pages.page_text,
        faces: pages.faces.into_iter().collect(),
    }
}

/// What a rasterised page's pictures raised, once for the document: the reader's own limits first,
/// then the findings about what the pictures drew and could not draw, and one line counting the
/// characters the pictures draw nothing for where the document states them.
///
/// Each list is distinct — a cause every page raises is one note — and each is bounded at
/// `report_names_max` with the rest counted, so a file of many pages cannot grow the reading's notes
/// without bound. The limits are bounded by `draw::counted`, which names the fonts it leaves out, so
/// a limit is never dropped in silence or behind a finding.
fn picture_lines(pages: &mut PdfPageReading) -> Vec<String> {
    let max = crate::vocabulary::vocabulary().render.report_names_max;
    let limits = once_each(std::mem::take(&mut pages.limits));
    let notes = once_each(std::mem::take(&mut pages.notes));
    // The limits lead: a picture that could not draw text says so before the findings about what it
    // drew, so a report that prints one list whole never drops a limit for a finding.
    let mut lines = crate::font::pdf::draw::counted(limits, max, "render_limits_more", "fonts");
    let (notes, notes_more) = crate::support::capped(notes, max);
    lines.extend(notes);
    if !notes_more.is_empty() {
        let count = notes_more.len();
        lines.push(note(
            "render_picture_notes_more",
            &[
                ("count", &count.to_string()),
                ("s", crate::support::plural(count)),
            ],
        ));
    }
    let undrawn = pages.undrawn.count();
    if undrawn > 0 {
        lines.push(note(
            "render_picture_undrawn",
            &[
                ("count", &undrawn.to_string()),
                ("s", crate::support::plural(undrawn)),
            ],
        ));
    }
    lines
}

/// `lines` without repeats, in the order they were first raised: a cause every page raises is one
/// note for the document.
fn once_each<T: Ord + Clone>(lines: Vec<T>) -> Vec<T> {
    let mut seen = std::collections::BTreeSet::new();
    lines
        .into_iter()
        .filter(|line| seen.insert(line.clone()))
        .collect()
}

/// What the page-by-page pass produced: its blocks, whether a page produced text, and what it lost.
#[derive(Default)]
struct PdfPageReading {
    blocks: Vec<String>,
    /// Whether a page produced usable text. A description or a form list can be all a reading
    /// says, so a caller reporting no page text reads this rather than testing for emptiness.
    page_text: bool,
    images: Vec<PathBuf>,
    skipped: SkippedImages,
    unshown: Unshown,
    unread: UnreadablePages,
    /// Whether the text pass's page and the tree's page differ at some position, so page text and
    /// page pictures may be numbered differently.
    unaligned: bool,
    /// The families the page pictures were drawn in: empty when no page was rasterised.
    faces: std::collections::BTreeSet<String>,
    /// What a page's picture raised: a glyph it drew where the document stated several characters,
    /// and text a bound of this reader's left out of the picture.
    notes: Vec<String>,
    /// The reader's own limits a page's picture raised, each with the font it is about: a map that
    /// states no character for the codes its page draws, and a font the item bound stopped. Kept apart
    /// from `notes` so a reading states them first and never drops one behind a finding; the reading
    /// bounds the document's list once with `draw::counted`, naming the fonts it leaves out.
    limits: Vec<(String, String)>,
    /// The characters the pictures draw nothing for where the document states them, kept distinct
    /// across the document so the reading can state once how many there are.
    undrawn: crate::font::unicode::Undrawn,
}

/// One page-by-page pass over `pdf`: each page's text, and a raster of every page without text.
fn read_pdf_pages(
    reader: &PdfTextReader,
    pdf: Option<&Pdf>,
    entries: &[PageEntry<'_>],
    place: Place<'_>,
    declared: &crate::font::pdf::Facts,
) -> PdfPageReading {
    // Every page either list names: the tree's entries include the reader's pages, so either list
    // running short degrades safely — a page past the text pass has no text to inline, and one past
    // the tree has nothing to render.
    let page_count = reader.page_ids().len().max(entries.len());
    let mut reading = PdfPageReading {
        blocks: Vec::new(),
        page_text: false,
        images: Vec::new(),
        skipped: SkippedImages::default(),
        unshown: Unshown::default(),
        notes: Vec::new(),
        limits: Vec::new(),
        undrawn: crate::font::unicode::Undrawn::default(),
        unaligned: false,
        unread: UnreadablePages {
            total: page_count,
            ..UnreadablePages::default()
        },
        faces: std::collections::BTreeSet::new(),
    };
    // The images already written for the document, shared across pages ([`write_embedded_images`]).
    let mut written = WrittenImages::default();
    for index in 0..page_count {
        let page_number = index + 1;
        let entry = entries.get(index);
        // Whether the text pass's page at this position is the tree's page at this position. Where
        // they differ, the text printed under this number belongs to another page: the page is drawn
        // from its own entry rather than described by that text, and the note says so. A position
        // only one list names is not a misalignment.
        let paired = match (entry, reader.page_ids().get(index)) {
            (Some(entry), Some(number)) => entry.number() == Some(*number),
            _ => true,
        };
        reading.unaligned |= !paired;
        // The page the structure reader delivered for this entry, with the `/Resources` it inherits.
        // A page it declined has no index, so there is neither, and nothing can be rendered or read
        // from it. Both come from the entry, so they are present together.
        let delivered = entry.and_then(|entry| {
            let page = pdf?.pages().get(entry.delivered()?)?;
            Some((page, entry.resources()))
        });
        let page = delivered.map(|(page, _)| page);
        // What the page shows is what it reads as: a crop box that hides part of the page hides
        // its text too.
        let visible = page.and_then(VisibleArea::of);
        // The page's own orientation, so its text is judged in the orientation a person sees it in
        // — the one its picture is drawn in.
        let rotation = page.map_or(Rotation::None, Page::rotation);
        // `None` for a page outside the reader's page list — nothing to read and nothing lost;
        // a reader that could not be opened fails every page.
        let page_read = reader.read_page(page_number, visible, rotation);
        if page_read.is_some() {
            // The reader was asked for this page, so its text could have been produced: what
            // [`UnreadablePages`] counts.
            reading.unread.attempted += 1;
        }
        // What the reader produced for this page, and whether it could finish it.
        let (page_text, failed) = match page_read {
            Some(PageRead::Read(page_text)) => (page_text, false),
            Some(PageRead::Failed(page_text)) => (page_text, true),
            None => (PageText::default(), false),
        };
        // Trim so the "\n\n" join does not double up with the extractor's own trailing whitespace.
        let text = page_text.text.trim();
        let has_text = !text.is_empty();
        // Any text the page produced is content, however short: it is kept under the page's label.
        if has_text {
            reading.page_text = true;
            reading.blocks.push(page_block(page_number, text));
        }
        if failed {
            // The page's text stops where the reader did, so an image carries the rest.
            if has_text {
                reading.unread.partial.push(page_number);
            } else {
                reading.unread.lost.push(page_number);
            }
        }
        // Whether the page needs a picture of itself: its text failed, it has no usable text, or the
        // text at this position is another page's, so the page is drawn rather than described by a
        // page it is not.
        let needs_picture = failed || !is_usable_page_text(page_text.shown) || !paired;
        if entry.is_some_and(PageEntry::is_declined) {
            // A page the tree names and the structure reader did not deliver — a page nested past
            // the reader's bound, or one the tree names twice. It is reported whatever the text
            // pass found, so a declined page that carries text is not silently stripped of its
            // pictures.
            reading.unshown.add(UnshownKind::Page, 1);
        } else if needs_picture {
            if !rasterize_page(page, page_number, place, &mut reading, declared) {
                reading.unshown.add(UnshownKind::Page, 1);
            }
        } else if let Some((page, inherited)) = delivered {
            // The page's own pictures, from its own resources and the ones it inherits.
            write_embedded_images(
                page,
                inherited,
                page_number,
                place,
                &mut written,
                &mut reading.images,
                &mut reading.skipped,
            );
        }
    }
    reading
}

/// What the text pass made of one page.
#[derive(Default)]
struct PageText {
    /// The page's text: in the order a person reads it where the reconstruction established one, and
    /// in the order the pass delivered it otherwise.
    text: String,
    /// The number of characters in the pass's text, trimmed, with every draw counted. The picture
    /// decision is made on this, so neither a suppressed duplicate nor a reorder changes whether the
    /// page is delivered as a picture.
    shown: usize,
}

/// What the reader made of one page.
enum PageRead {
    /// The page was read. The text is still empty for a page with no text layer, which is ordinary.
    Read(PageText),
    /// The page could not be read; the text holds whatever it produced first.
    Failed(PageText),
}

/// The pinned reader's per-page text pass over one document. The reader's whole-document entry
/// points stop at the first page that errors, silently costing every page after it, so its
/// page-level entry point is driven per page here. Each call re-walks the page tree and
/// rebuilds the processor — the accepted price of the pages after a failing one.
#[expect(clippy::large_enum_variant)] // the engine it holds is inherently large
enum PdfTextReader {
    /// The document opened: `doc` is the reader's engine and `ids` the object number each page is,
    /// in the reader's page order. Its length is how many pages the reader holds — a page past it is
    /// one the reader does not know, and is never named as unread — and its numbers pair its text
    /// with a page the tree names.
    Open { doc: Document, ids: Vec<u32> },
    /// The document could not be opened at all, or holds no page: each of its pages counts as
    /// one whose text failed.
    Unavailable,
}

impl PdfTextReader {
    /// Open `bytes` for reading: [`Self::Unavailable`] when the reader cannot read the file at
    /// all, or finds no page in it — the text is then missing for every page, which is a loss
    /// rather than a document without text. Encrypted documents are decrypted with the empty user
    /// password, so an owner-password-only one is readable. A panic in either step is caught like
    /// an error and costs the reader, not one page.
    fn open(bytes: &[u8]) -> Self {
        let Ok(Ok(mut doc)) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Document::load_mem(bytes)))
        else {
            return Self::Unavailable;
        };
        if doc.is_encrypted() {
            let decrypted =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| doc.decrypt("")));
            if !matches!(decrypted, Ok(Ok(()))) {
                return Self::Unavailable;
            }
        }
        let Ok(ids) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            doc.get_pages()
                .into_values()
                .map(|(number, _generation)| number)
                .collect::<Vec<u32>>()
        })) else {
            return Self::Unavailable;
        };
        if ids.is_empty() {
            return Self::Unavailable;
        }
        Self::Open { doc, ids }
    }

    /// The object number each page is, in the reader's page order: its length is how many pages the
    /// reader holds, and empty for one that did not open.
    fn page_ids(&self) -> &[u32] {
        match self {
            Self::Open { ids, .. } => ids,
            Self::Unavailable => &[],
        }
    }

    /// The text of 1-based `page_number`, or `None` for a page the reader's page tree does not
    /// hold — a page it does not know is not an unreadable one. The reader numbers its pages by
    /// tree order, which is what pairs one page's text with its raster. `visible` limits the text
    /// to the part the crop box leaves visible, and `rotation` is the page's own, which decides
    /// where its columns stand on the page a person sees. A panic is contained like an error, and
    /// the text produced before the failure is kept in [`PageRead::Failed`].
    fn read_page(
        &self,
        page_number: usize,
        visible: Option<VisibleArea>,
        rotation: Rotation,
    ) -> Option<PageRead> {
        let Self::Open { doc, ids } = self else {
            // The reader never opened: nothing was produced and the read failed.
            return Some(PageRead::Failed(PageText::default()));
        };
        // The reader holds pages `1..=ids.len()` in its own `u32` numbering: a page outside that
        // range is one it does not know.
        if !(1..=ids.len()).contains(&page_number) {
            return None;
        }
        // Page numbers count in that numbering and `ids.len()` is its count, so the number fits a
        // `u32`. `allow`, not `expect`: an unfired expectation would itself warn on 32-bit targets.
        #[allow(clippy::cast_possible_truncation)]
        let number = page_number as u32;
        // The pass writes the page's text in the order its content stream states it as the page is
        // walked, so the arrival order costs no second walk; a page whose order or duplicate draws
        // change its text is written again into the same buffer.
        let mut text = String::new();
        let (finished, collected) = {
            let mut pass = PlainTextOutput::new(&mut text);
            let mut output = TextLayout::new(&mut pass, visible, rotation);
            let outcome =
                crate::contained::contain_panics(|| output_doc_page(doc, &mut output, number));
            // A page whose pass failed part-way is not reordered: it is delivered as a picture of
            // itself, and the partial text is delivered as the pass gave it. A panic while the
            // words are split out is contained like the pass's, so the page delivers the pass's
            // text.
            if matches!(outcome.as_ref(), Ok(Ok(()))) {
                let collected = crate::contained::contain_panics(|| output.take_collected())
                    .ok()
                    .flatten();
                (true, collected)
            } else {
                (false, None)
            }
        };
        // The picture floor is measured on the pass's own text, every draw counted: a reorder or a
        // suppressed duplicate never turns a text page into a picture.
        let shown = text.trim().chars().count();
        // `deliver` clears the buffer before it writes, so a contained panic here leaves a
        // truncated text: the page is then a failed one, which is delivered as a picture. A page
        // with nothing to deliver keeps the pass's text, which is intact.
        let intact = match collected {
            Some(collected) => {
                crate::contained::contain_panics(|| collected.deliver(&mut text)).is_ok()
            }
            None => true,
        };
        let text = PageText { text, shown };
        Some(if finished && intact {
            PageRead::Read(text)
        } else {
            PageRead::Failed(text)
        })
    }
}

/// The part of a page's media box its crop box leaves visible, in the page space hayro reports
/// both boxes in. A page reads as it is drawn: text a crop box hides is not page content, and a
/// page that prints two variants of a line and crops one out must not deliver both.
#[derive(Clone, Copy)]
struct VisibleArea {
    /// The crop box, already intersected with the media box.
    crop: Rect,
}

impl VisibleArea {
    /// The visible area of `page`, or `None` when its crop box leaves the whole media box
    /// visible — the ordinary page, which reads through the plain output untouched. The boxes
    /// are equal up to a tolerance. A crop box the media box does not intersect, or one that
    /// leaves nothing visible, is read as having no crop rather than as having lost its text.
    fn of(page: &Page<'_>) -> Option<Self> {
        /// Difference below which two box edges are the same edge, in points.
        const TOLERANCE: f64 = 1e-6;
        let crop = page.intersected_crop_box();
        let media = page.media_box();
        if crop.width() <= 0.0 || crop.height() <= 0.0 {
            return None;
        }
        let whole_page = (crop.x0 - media.x0).abs() <= TOLERANCE
            && (crop.y0 - media.y0).abs() <= TOLERANCE
            && (crop.x1 - media.x1).abs() <= TOLERANCE
            && (crop.y1 - media.y1).abs() <= TOLERANCE;
        (!whole_page).then_some(Self { crop })
    }

    /// Whether a character drawn at `trm`'s origin, whose glyph runs `width` character-widths at
    /// `font_size`, is inside the visible area. Both points are user-space ones, so no flip is
    /// involved. A character on the edge, or one the crop cuts through, is shown.
    fn shows(&self, trm: &Transform, width: f64, font_size: f64) -> bool {
        // The far end of the glyph's advance: the origin alone would drop a glyph that reaches
        // into the box.
        let advance = width * font_size;
        self.contains(trm.m31, trm.m32)
            || self.contains(trm.m11 * advance + trm.m31, trm.m12 * advance + trm.m32)
    }

    /// The crop box in page space: `(x0, y0, x1, y1)`.
    fn bounds(&self) -> (f64, f64, f64, f64) {
        (self.crop.x0, self.crop.y0, self.crop.x1, self.crop.y1)
    }

    /// Whether a user-space point is inside the visible area.
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.crop.x0 - crop_edge_slack()
            && x <= self.crop.x1 + crop_edge_slack()
            && y >= self.crop.y0 - crop_edge_slack()
            && y <= self.crop.y1 + crop_edge_slack()
    }
}

/// Pages whose text the reader could not read: missing text, as against a document with none.
#[derive(Debug, Default)]
struct UnreadablePages {
    /// 1-based numbers of pages that produced no text that could be kept — a loss, not an absence.
    lost: Vec<usize>,
    /// Those that produced text, kept for the delivery, and failed after it.
    partial: Vec<usize>,
    /// How many pages the reader was asked for — every page it could read at all. With `lost` it
    /// separates a reader failure from a document with no text.
    attempted: usize,
    /// The document's page count, for the count in the note.
    total: usize,
}

impl UnreadablePages {
    /// Whether the text of every page the reader was asked for was lost — the case in which a
    /// document that delivered no text is not one that has none.
    fn lost_all_page_text(&self) -> bool {
        self.attempted > 0 && self.lost.len() == self.attempted
    }

    /// One compact line per cause, lost pages before partial ones: page ranges plus a count.
    fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        for (pages, key) in [
            (&self.lost, "note_page_text_lost"),
            (&self.partial, "note_page_text_partial"),
        ] {
            if !pages.is_empty() {
                notes.push(note(
                    key,
                    &[
                        ("pages", &page_list(pages)),
                        ("count", &pages.len().to_string()),
                        ("total", &self.total.to_string()),
                    ],
                ));
            }
        }
        notes
    }
}

/// How many ranges a lost-text note names before it stops: the note shares a caller's output
/// budget with the delivered text.
fn max_note_ranges() -> usize {
    crate::vocabulary::rules()["note_page_ranges_max"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok())
        .expect("the vocabulary states how many page ranges a note names")
}

/// `pages 3, 7-9` for the 1-based `pages`, which are ascending.
pub(crate) fn page_list(pages: &[usize]) -> String {
    let marks = &crate::vocabulary::vocabulary().marks;
    let noun = if pages.len() == 1 {
        marks.get("note_page_noun_one")
    } else {
        marks.get("note_page_noun_many")
    };
    format!("{noun} {}", page_ranges(pages))
}

/// `3, 7-9, 12` for ascending `pages`: a run of three or more collapses, [`max_note_ranges`] bound.
fn page_ranges(pages: &[usize]) -> String {
    let max = max_note_ranges();
    let mut ranges: Vec<String> = Vec::new();
    let mut remaining = pages.iter().copied().peekable();
    while let Some(first) = remaining.next() {
        let mut last = first;
        while remaining.peek() == Some(&(last + 1)) {
            last = remaining.next().unwrap_or(last);
        }
        if ranges.len() == max {
            ranges.push("…".to_string());
            break;
        }
        ranges.push(match last - first {
            0 => first.to_string(),
            1 => format!("{first}, {last}"),
            _ => format!("{first}-{last}"),
        });
    }
    ranges.join(", ")
}

/// Embedded images left out of the conversion, by cause: a format this pipeline does not
/// convert, one whose image could not be read or written, and one over the shared raster
/// envelope. Content of a kind a reading never shows — a video, a drawing — is counted for
/// [`crate::unshown::Unshown`] instead.
#[derive(Default, Clone, Copy)]
pub(crate) struct SkippedImages {
    /// Format, colour space or bit depth this module does not convert.
    unsupported: usize,
    /// Decoding, reading or writing the image failed.
    failed: usize,
    /// Declared geometry over the shared raster envelope.
    oversized: usize,
}

impl SkippedImages {
    pub(crate) fn add(&mut self, reason: SkipReason) {
        match reason {
            SkipReason::Unsupported => self.unsupported += 1,
            SkipReason::Failed => self.failed += 1,
            SkipReason::Oversized => self.oversized += 1,
        }
    }

    /// One note per cause that happened: never a decode failure for a format not converted.
    pub(crate) fn notes(&self) -> Vec<String> {
        let marks = &crate::vocabulary::vocabulary().marks;
        let mut notes = Vec::new();
        for (count, key) in [
            (self.unsupported, "note_skipped_unsupported"),
            (self.failed, "note_skipped_failed"),
            (self.oversized, "note_skipped_oversized"),
        ] {
            if count > 0 {
                notes.push(marks.format(
                    "note_skipped_images",
                    &[("count", &count.to_string()), ("reason", marks.get(key))],
                ));
            }
        }
        notes
    }
}

/// Why one embedded image is not in the conversion.
#[derive(Clone, Copy)]
pub(crate) enum SkipReason {
    /// Format, colour space or bit depth this reader does not convert.
    Unsupported,
    /// Decoding, reading, writing or placing the image failed.
    Failed,
    /// Declared geometry over the raster envelope.
    Oversized,
}

/// Extensions of the pictures this pipeline delivers: an embedded picture of one of these
/// formats is written through to `out_dir` verbatim. Every other format would need a
/// transcoding the readings avoid, and a reading names it instead. Shared by the OOXML arms'
/// media walk and the legacy arms' picture list, so the two cannot drift.
pub(crate) const DELIVERABLE_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp"];

/// Extensions of the embedded media that are vector drawings rather than pixels: a reading
/// names them as the drawings they are. Like [`DELIVERABLE_IMAGE_EXTENSIONS`] it is asked of a
/// file name and shared by both readers, because both meet it — a package as a media part's
/// name, a legacy file as a BLIP record type's.
pub(crate) const DRAWING_EXTENSIONS: &[&str] = &["emf", "wmf", "svg", "pict"];

/// The images already written for the document: image XObject identities plus the form
/// XObjects whose inline images have been collected. A producer shows one image on many pages.
#[derive(Default)]
struct WrittenImages {
    x_objects: HashSet<ObjectIdentifier>,
    forms: HashSet<ObjectIdentifier>,
}

/// Write every image in scope for `page` — its image XObjects, plus the inline images its own
/// content stream and those of the forms it paints through draw — into `place`'s directory as
/// `page_<n>_img_<k>.jpg`, pushing each path onto `images` and counting each one left out onto
/// `skipped`. `inherited` is the `/Resources` chain the page tree gives the page, most specific
/// first; `written` carries what the document has already written: an image object is skipped when
/// an earlier page wrote it, and a form when an earlier page collected its images.
fn write_embedded_images(
    page: &Page<'_>,
    inherited: &[Dict<'_>],
    page_number: usize,
    place: Place<'_>,
    written: &mut WrittenImages,
    images: &mut Vec<PathBuf>,
    skipped: &mut SkippedImages,
) {
    let mut slot = 0;
    let (image_streams, form_streams) = page_image_streams(page, inherited);
    for stream in image_streams {
        if let Some(id) = stream.dict().obj_id()
            && !written.x_objects.insert(id)
        {
            continue;
        }
        if let Some(reason) = write_embedded_image(&stream, page_number, &mut slot, place, images) {
            skipped.add(reason);
        }
    }
    if let Some(content) = page.page_stream() {
        write_inline_images(content, page_number, &mut slot, place, images, skipped);
    }
    // A form is a content stream an inline image can sit in just as well.
    for form in form_streams {
        if let Some(id) = form.dict().obj_id()
            && !written.forms.insert(id)
        {
            continue;
        }
        if let Ok(content) = form.decoded() {
            write_inline_images(&content, page_number, &mut slot, place, images, skipped);
        }
    }
}

/// Write one decoded image as `page_<n>_img_<k>.jpg`, advancing `slot`; a name that resolves to the
/// file being read is suffixed, so a reading never overwrites its input. An image that could not be
/// written or placed is as absent as one that could not be decoded.
fn write_embedded_image(
    stream: &Stream<'_>,
    page_number: usize,
    slot: &mut usize,
    place: Place<'_>,
    images: &mut Vec<PathBuf>,
) -> Option<SkipReason> {
    let jpeg = match embedded_image_jpeg(stream) {
        Ok(jpeg) => jpeg,
        Err(reason) => return Some(reason),
    };
    // The slot advances before the name search, so a picture that cannot be placed does not make
    // the next one reuse its number.
    let name = format!("page_{page_number}_img_{slot}.jpg");
    *slot += 1;
    let Some(path) = name_avoiding_input(place.out_dir, &name, place.input) else {
        return Some(SkipReason::Failed);
    };
    match std::fs::write(&path, jpeg) {
        Ok(()) => {
            images.push(path);
            None
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "document: failed to write embedded PDF image");
            Some(SkipReason::Failed)
        }
    }
}

/// Write the inline images (`BI`/`ID`/`EI`) a content stream paints, counting each one left
/// out onto `skipped`. They carry no object identity to deduplicate by, and are painted once.
fn write_inline_images(
    content: &[u8],
    page_number: usize,
    slot: &mut usize,
    place: Place<'_>,
    images: &mut Vec<PathBuf>,
    skipped: &mut SkippedImages,
) {
    let mut operations = TypedIter::new(content);
    while let Some(operation) = operations.next() {
        if let TypedInstruction::InlineImage(image) = operation
            && let Some(reason) = write_embedded_image(image.0, page_number, slot, place, images)
        {
            skipped.add(reason);
        }
    }
}

/// The `(image XObjects, form XObjects)` in scope for `page`: those its own resources and the
/// inherited page-tree resources name, plus those inside any form reachable from either — a
/// form is a container the page paints through, so its images are the page's images.
fn page_image_streams<'a>(
    page: &Page<'a>,
    inherited: &[Dict<'a>],
) -> (Vec<Stream<'a>>, Vec<Stream<'a>>) {
    let mut images = Vec::new();
    let mut forms = Vec::new();
    // A form reachable down more than one path is entered once, which also bounds the walk.
    let mut visited: HashSet<ObjectIdentifier> = HashSet::new();
    let mut pending: VecDeque<Stream<'a>> = page_x_objects(page, inherited).into();
    while let Some(stream) = pending.pop_front() {
        if let Some(id) = stream.dict().obj_id()
            && !visited.insert(id)
        {
            continue;
        }
        match x_object_subtype(&stream) {
            XObjectSubtype::Image => images.push(stream),
            XObjectSubtype::Form => {
                pending.extend(form_x_objects(&stream));
                forms.push(stream);
            }
            XObjectSubtype::Other => {}
        }
    }
    (images, forms)
}

/// The XObjects in scope for `page`: the page's own resources first, then the `/Resources`
/// dictionaries it inherits from its ancestors — the structure reader keeps only the nearest, so
/// the inheritance is carried here. A name defined twice is taken from the most specific
/// definition.
fn page_x_objects<'a>(page: &Page<'a>, inherited: &[Dict<'a>]) -> Vec<Stream<'a>> {
    let mut seen: HashSet<Name<'a>> = HashSet::new();
    let mut streams = Vec::new();
    // A page the tree walk did not name has no chain to carry: the reader's nearest resources are
    // all there is.
    let nearest = inherited
        .is_empty()
        .then(|| page.resources().x_objects.clone());
    let levels = inherited
        .iter()
        .filter_map(|level| level.get::<Dict<'a>>(b"XObject"))
        .chain(nearest);
    for x_objects in levels {
        for name in x_objects.keys() {
            if seen.insert(name.clone())
                && let Some(stream) = x_objects.get::<Stream<'a>>(&name)
            {
                streams.push(stream);
            }
        }
    }
    streams
}

/// The XObjects a form XObject's own resources name.
fn form_x_objects<'a>(form: &Stream<'a>) -> Vec<Stream<'a>> {
    let Some(x_objects) = form
        .dict()
        .get::<Dict<'a>>(b"Resources")
        .and_then(|resources| resources.get::<Dict<'a>>(b"XObject"))
    else {
        return Vec::new();
    };
    x_objects
        .keys()
        .filter_map(|name| x_objects.get::<Stream<'a>>(&name))
        .collect()
}

/// What a `/XObject` entry holds: only images carry samples, only forms nest further resources.
enum XObjectSubtype {
    Image,
    Form,
    Other,
}

fn x_object_subtype(stream: &Stream<'_>) -> XObjectSubtype {
    match stream.dict().get::<Name<'_>>(b"Subtype").as_deref() {
        Some(b"Image") => XObjectSubtype::Image,
        Some(b"Form") => XObjectSubtype::Form,
        _ => XObjectSubtype::Other,
    }
}

/// The JPEG bytes of one image — an image XObject, or an inline image painted by a content
/// stream: a lone `DCTDecode` stream is passed through verbatim, and anything else goes through
/// the filter chain into an 8-bit RGB raster at the bounded raster size. Every key is read in
/// both spellings, because an inline image abbreviates all of them.
fn embedded_image_jpeg(stream: &Stream<'_>) -> Result<Vec<u8>, SkipReason> {
    let dict = stream.dict();
    let width = dict
        .get::<u32>(b"Width")
        .or_else(|| dict.get::<u32>(b"W"))
        .filter(|width| *width > 0)
        .ok_or(SkipReason::Unsupported)?;
    let height = dict
        .get::<u32>(b"Height")
        .or_else(|| dict.get::<u32>(b"H"))
        .filter(|height| *height > 0)
        .ok_or(SkipReason::Unsupported)?;
    // A declared size an image decoder could not allocate is a header bomb rather than a big
    // image, checked before the passthrough below.
    let largest = crate::vocabulary::vocabulary()
        .reading
        .raster_decode_max_dimension_px;
    if width > largest || height > largest {
        return Err(SkipReason::Oversized);
    }
    // Checked before the colour space and bit depth: a JPEG whose dictionary misnames either is
    // still a complete JPEG.
    if is_lone_dct(dict) {
        return Ok(stream.raw_data().into_owned());
    }
    let is_mask = dict
        .get::<bool>(b"ImageMask")
        .or_else(|| dict.get::<bool>(b"IM"))
        .unwrap_or(false);
    let colour = if is_mask {
        // A stencil mask is one component — "paint here or do not" — and has no
        // colour space of its own.
        ColourSpace::Gray
    } else {
        let colour_space = dict
            .get::<Object<'_>>(b"ColorSpace")
            .or_else(|| dict.get::<Object<'_>>(b"CS"))
            .ok_or(SkipReason::Unsupported)?;
        parse_colour_space(colour_space).ok_or(SkipReason::Unsupported)?
    };
    let bits_per_component = dict
        .get::<u8>(b"BitsPerComponent")
        .or_else(|| dict.get::<u8>(b"BPC"))
        .unwrap_or(if is_mask { 1 } else { 8 });
    if !matches!(bits_per_component, 1 | 2 | 4 | 8 | 16) {
        return Err(SkipReason::Unsupported);
    }
    // The filter chain expands the samples at the declared size, so a declared buffer over the
    // decode budget is refused rather than allocated.
    let declared_samples = u64::from(width)
        * u64::from(height)
        * u64::from(colour.components())
        * u64::from(bits_per_component)
        / 8;
    if declared_samples
        > crate::vocabulary::vocabulary()
            .reading
            .raster_decode_max_alloc_bytes
    {
        return Err(SkipReason::Oversized);
    }
    let decoded = stream
        .decoded_image(&ImageDecodeParams {
            is_indexed: matches!(colour, ColourSpace::Indexed(_)),
            bpc: Some(bits_per_component),
            num_components: Some(colour.components()),
            target_dimension: Some(scaled_dimensions(width, height)),
            width,
            height,
        })
        .map_err(|_| SkipReason::Failed)?;
    // A filter chain that returns nothing for a non-empty image failed leniently: the image is
    // undecodable, not blank.
    if decoded.data.is_empty() {
        return Err(SkipReason::Failed);
    }
    // What a decoder reports about its own output is authoritative over the dictionary.
    let (width, height, bits_per_component, colour) = match &decoded.image_data {
        Some(data) => {
            // An indexed image keeps its palette: the decoder reports only the base space's count.
            let colour = if matches!(colour, ColourSpace::Indexed(_)) {
                colour
            } else {
                colour_space_of(data.color_space).map_err(|()| SkipReason::Unsupported)?
            };
            (data.width, data.height, data.bits_per_component, colour)
        }
        None => (width, height, bits_per_component, colour),
    };
    if !matches!(bits_per_component, 1 | 2 | 4 | 8 | 16) {
        return Err(SkipReason::Unsupported);
    }
    let decode = decode_ranges(dict, colour.components());
    let shape = ImageShape {
        width,
        height,
        bits_per_component,
        colour,
        decode,
        alpha: decoded
            .image_data
            .as_ref()
            .and_then(|data| data.alpha.as_deref()),
    };
    let raster = samples_to_raster(&shape, &decoded.data).ok_or(SkipReason::Failed)?;
    encode_jpeg(&raster).map_err(|()| SkipReason::Failed)
}

/// Whether `dict`'s only filter is `DCTDecode` (or `DCT`), i.e. the raw bytes are already a JPEG.
fn is_lone_dct(dict: &Dict<'_>) -> bool {
    /// `DCT` is the abbreviation the spec allows for `/DCTDecode`.
    fn is_dct(name: &Name<'_>) -> bool {
        name.as_ref() == b"DCTDecode" || name.as_ref() == b"DCT"
    }
    match dict
        .get::<Object<'_>>(b"Filter")
        .or_else(|| dict.get::<Object<'_>>(b"F"))
    {
        Some(Object::Name(name)) => is_dct(&name),
        Some(Object::Array(filters)) => {
            let mut entries = filters.iter::<Name<'_>>();
            entries.next().is_some_and(|name| is_dct(&name)) && entries.next().is_none()
        }
        _ => false,
    }
}

/// Map a decoder-reported colour space onto the shapes this module converts. A multi-band
/// decoder whose colour space the dictionary did not describe cannot be converted.
fn colour_space_of(colour_space: Option<ImageColorSpace>) -> Result<ColourSpace, ()> {
    match colour_space {
        Some(ImageColorSpace::Gray) => Ok(ColourSpace::Gray),
        Some(ImageColorSpace::Rgb) => Ok(ColourSpace::Rgb),
        Some(ImageColorSpace::Cmyk) => Ok(ColourSpace::Cmyk),
        Some(ImageColorSpace::Unknown(_)) | None => Err(()),
    }
}

/// A colour space an image's samples can be converted from. Anything with a transform of its
/// own — Lab, Separation, DeviceN, a pattern, an unknown ICC profile — is not one of these.
enum ColourSpace {
    Gray,
    Rgb,
    Cmyk,
    /// A single index sample into an RGB palette.
    Indexed(Vec<[u8; 3]>),
}

impl ColourSpace {
    /// Samples per pixel: the component count the filter chain packs its output with.
    fn components(&self) -> u8 {
        match self {
            Self::Gray | Self::Indexed(_) => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
        }
    }
}

/// Parse an image XObject's `/ColorSpace`: a name, or a family array whose first entry is the
/// family name.
fn parse_colour_space(object: Object<'_>) -> Option<ColourSpace> {
    parse_colour_space_within(object, true)
}

/// [`parse_colour_space`] with `allow_indexed` cleared for the base of an `/Indexed` space: a
/// crafted chain of nested arrays cannot deepen the walk.
fn parse_colour_space_within(object: Object<'_>, allow_indexed: bool) -> Option<ColourSpace> {
    let name = match &object {
        Object::Name(name) => name.clone(),
        Object::Array(entries) => entries.iter::<Name<'_>>().next()?,
        _ => return None,
    };
    match name.as_ref() {
        b"DeviceGray" | b"CalGray" | b"G" => Some(ColourSpace::Gray),
        b"DeviceRGB" | b"CalRGB" | b"RGB" => Some(ColourSpace::Rgb),
        b"DeviceCMYK" | b"CMYK" => Some(ColourSpace::Cmyk),
        b"ICCBased" => match icc_components(object.into_array()?.iter::<Object<'_>>().nth(1)?)? {
            1 => Some(ColourSpace::Gray),
            3 => Some(ColourSpace::Rgb),
            4 => Some(ColourSpace::Cmyk),
            _ => None,
        },
        b"Indexed" | b"I" => {
            if !allow_indexed {
                return None;
            }
            // `[/Indexed base hival lookup]`: `hival + 1` entries of the base space.
            let mut entries = object.into_array()?.iter::<Object<'_>>();
            let base = parse_colour_space_within(entries.nth(1)?, false)?;
            let hival = usize::try_from(entries.next()?.into_i32()?).ok()?;
            Some(ColourSpace::Indexed(palette_entries(
                &base,
                hival,
                entries.next()?,
            )?))
        }
        _ => None,
    }
}

/// The component count (`/N`) of an `/ICCBased` profile stream, limited to the models converted.
fn icc_components(profile: Object<'_>) -> Option<u8> {
    let components = match profile {
        Object::Stream(stream) => stream.dict().get::<u8>(b"N")?,
        Object::Dict(dict) => dict.get::<u8>(b"N")?,
        _ => return None,
    };
    matches!(components, 1 | 3 | 4).then_some(components)
}

/// The RGB palette of an `/Indexed` colour space, from a string or a (filtered) stream lookup.
/// Only a gray or RGB base converts.
fn palette_entries(base: &ColourSpace, hival: usize, lookup: Object<'_>) -> Option<Vec<[u8; 3]>> {
    let entry_len = match base {
        ColourSpace::Gray => 1,
        ColourSpace::Rgb => 3,
        _ => return None,
    };
    let lookup = match lookup {
        Object::String(lookup) => lookup.as_bytes().to_vec(),
        Object::Stream(lookup) => lookup.decoded().ok()?.into_owned(),
        _ => return None,
    };
    let len = hival.checked_add(1)?.checked_mul(entry_len)?;
    if lookup.len() < len {
        return None;
    }
    Some(
        lookup[..len]
            .chunks_exact(entry_len)
            .map(|entry| match *entry {
                [gray] => [gray; 3],
                [red, green, blue] => [red, green, blue],
                _ => [0, 0, 0],
            })
            .collect(),
    )
}

/// The effective shape of the samples an image's filter chain returned.
struct ImageShape<'a> {
    width: u32,
    height: u32,
    bits_per_component: u8,
    colour: ColourSpace,
    /// One affine range per component, from the `/Decode` array.
    decode: Vec<(f32, f32)>,
    /// Per-pixel opacity (JPEG 2000 only), composited over white.
    alpha: Option<&'a [u8]>,
}

/// The `/Decode` ranges of an image, one per component; a missing one uses the default `(0, 1)`.
fn decode_ranges(dict: &Dict<'_>, components: u8) -> Vec<(f32, f32)> {
    let declared: Vec<(f32, f32)> = dict
        .get::<Array<'_>>(b"Decode")
        .or_else(|| dict.get::<Array<'_>>(b"D"))
        .map(|decode| decode.iter::<(f32, f32)>().collect())
        .unwrap_or_default();
    (0..components)
        .map(|component| {
            declared
                .get(usize::from(component))
                .copied()
                .unwrap_or((0.0, 1.0))
        })
        .collect()
}

/// Convert decoded samples into an RGB raster, built directly at the bounded target size (see
/// [`scaled_dimensions`]): a target pixel samples the source position scaled onto it, so the
/// allocation is bounded for any declared geometry. Samples are packed big-endian at the
/// shape's bit depth, every row padded to a byte boundary, and a short stream padded with zeroes.
fn samples_to_raster(shape: &ImageShape<'_>, data: &[u8]) -> Option<RgbImage> {
    let (width, height) = scaled_dimensions(shape.width, shape.height);
    let components = usize::from(shape.colour.components());
    let mut raster = Vec::new();
    for y in 0..height {
        let sy = scaled_index(y, shape.height, height);
        for x in 0..width {
            let sx = scaled_index(x, shape.width, width);
            let mut samples = [0u16; 4];
            for (component, sample) in samples.iter_mut().take(components).enumerate() {
                *sample = source_sample(shape, data, sx, sy, component);
            }
            // The alpha channel is indexed by the *source* pixel (`sy`, `sx`), not the target.
            let pixel = pixel_rgb(shape, &samples, sy * shape.width as usize + sx);
            raster.extend_from_slice(&pixel);
        }
    }
    RgbImage::from_raw(width, height, raster)
}

/// The source index one target index samples — `target * source_len / target_len` — so a
/// target with the source's own length maps one-to-one.
fn scaled_index(target: u32, source_len: u32, target_len: u32) -> usize {
    target as usize * source_len as usize / target_len as usize
}

/// One sample of the packed source samples at (`sx`, `sy`), component `component`: random
/// access, because one target row can sample any source row. A position past the end of `data`
/// reads as zero.
fn source_sample(
    shape: &ImageShape<'_>,
    data: &[u8],
    sx: usize,
    sy: usize,
    component: usize,
) -> u16 {
    let bits = usize::from(shape.bits_per_component);
    let components = usize::from(shape.colour.components());
    let row_bits = (shape.width as usize * components * bits).div_ceil(8) * 8;
    let bit = sy * row_bits + (sx * components + component) * bits;
    let byte = |index: usize| data.get(index).copied().unwrap_or(0);
    if bits == 16 {
        // A 16-bit sample is two big-endian bytes.
        return u16::from(byte(bit / 8)) << 8 | u16::from(byte(bit / 8 + 1));
    }
    // A sample is never split across two bytes, so it ends at a known distance from its byte's end.
    let shift = 8 - bits - bit % 8;
    (u16::from(byte(bit / 8)) >> shift) & ((1 << bits) - 1)
}

/// The 8-bit RGB value of the pixel whose `components` samples were just read, composited over
/// white when there is an alpha channel. `source_pixel` is its linear position in the source.
fn pixel_rgb(shape: &ImageShape<'_>, samples: &[u16], source_pixel: usize) -> [u8; 3] {
    // A `/Decode` entry maps the normalised sample through an affine range, the default `(0, 1)`.
    let channel = |component: usize| {
        let range = shape.decode.get(component).copied().unwrap_or((0.0, 1.0));
        scale_sample(samples[component], shape.bits_per_component, range)
    };
    let rgb = match &shape.colour {
        // An indexed sample is the palette index itself: no `/Decode` range is applied to it.
        ColourSpace::Indexed(palette) => palette
            .get(usize::from(samples[0]))
            .copied()
            .unwrap_or([0, 0, 0]),
        ColourSpace::Gray => [channel(0); 3],
        ColourSpace::Rgb => [channel(0), channel(1), channel(2)],
        // Ink is what a channel subtracts from white, the key channel from all three.
        ColourSpace::Cmyk => {
            let key = channel(3);
            [
                subtractive(channel(0), key),
                subtractive(channel(1), key),
                subtractive(channel(2), key),
            ]
        }
    };
    match shape.alpha {
        // JPEG has no alpha channel: a translucent pixel is composited over the white beneath it.
        Some(alpha) => over_white(rgb, alpha.get(source_pixel).copied().unwrap_or(u8::MAX)),
        None => rgb,
    }
}

/// One ink channel of a CMYK pixel: the ink and the key ink are what the channel takes from white.
fn subtractive(ink: u8, key: u8) -> u8 {
    255 - ink.saturating_add(key)
}

/// Composite one opaque RGB pixel over white with `alpha` of 255 meaning fully opaque.
fn over_white(rgb: [u8; 3], alpha: u8) -> [u8; 3] {
    rgb.map(|channel| {
        let alpha = u32::from(alpha);
        let blended = (u32::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255;
        u8::try_from(blended).unwrap_or(u8::MAX)
    })
}

/// One sample as a full 8-bit channel: the `/Decode` range is applied to the sample normalised
/// to `0..=1`, so the default is a rescale onto the byte range.
fn scale_sample(sample: u16, bits_per_component: u8, (min, max): (f32, f32)) -> u8 {
    let full = f32::from(u16::try_from((1u32 << bits_per_component) - 1).unwrap_or(u16::MAX));
    let decoded = min + (max - min) * (f32::from(sample) / full);
    to_byte(decoded)
}

/// A normalised channel value as a byte, clamped: a `/Decode` range can map outside `0..=1`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to the byte range first"
)]
fn to_byte(value: f32) -> u8 {
    (value * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// The pixel size an image is written at: the long side bounded by [`raster_long_side_px()`].
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel dimensions are far below the f32 integer range and the scaled sides are clamped to at least one pixel"
)]
fn scaled_dimensions(width: u32, height: u32) -> (u32, u32) {
    let long_side = width.max(height) as f32;
    if long_side <= raster_long_side_px() {
        return (width, height);
    }
    let scale = raster_long_side_px() / long_side;
    (
        ((width as f32 * scale).round() as u32).max(1),
        ((height as f32 * scale).round() as u32).max(1),
    )
}

/// JPEG-encode a raster at the same quality as a rasterized page.
fn encode_jpeg(image: &RgbImage) -> Result<Vec<u8>, ()> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, raster_jpeg_quality())
        .encode_image(image)
        .map_err(|_| ())?;
    Ok(jpeg)
}

/// Rasterize `page` (1-based `page_number`) to `<out_dir>/page_<n>.jpg` and fold it into `reading`:
/// the path onto its `images`, the families it drew in onto its `faces`, what the picture could not
/// draw onto its `notes` and the reader's own limits onto its `limits`, and the characters it draws
/// nothing for into its `undrawn`, saying whether the page ended up among them: `false` for a page the
/// page tree has no entry for, for one whose raster could not be built, and for one with no free name
/// left. A name that resolves to the file being read is suffixed instead, so the reading never
/// overwrites its input.
fn rasterize_page(
    page: Option<&Page<'_>>,
    page_number: usize,
    place: Place<'_>,
    reading: &mut PdfPageReading,
    declared: &crate::font::pdf::Facts,
) -> bool {
    let Some(page) = page else {
        return false;
    };
    let Some((image, drawn, lines)) = render_page_picture(
        page,
        raster_long_side_px(),
        raster_max_scale(),
        declared,
        &mut reading.undrawn,
    ) else {
        tracing::warn!(
            page = page_number,
            "document: rasterized page has no pixels"
        );
        return false;
    };
    let name = format!("page_{page_number}.jpg");
    let Some(path) = name_avoiding_input(place.out_dir, &name, place.input) else {
        return false;
    };
    match std::fs::File::create(&path) {
        Ok(file) => {
            let mut encoder = JpegEncoder::new_with_quality(file, raster_jpeg_quality());
            match encoder.encode_image(&image) {
                Ok(()) => {
                    reading.images.push(path);
                    reading.faces.extend(drawn);
                    reading.notes.extend(lines.findings);
                    reading.limits.extend(lines.limits);
                    true
                }
                Err(e) => {
                    tracing::warn!(page = page_number, error = %e, "document: JPEG encoding failed for rasterized page");
                    false
                }
            }
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "document: failed to create rasterized page file");
            false
        }
    }
}

/// Where one reading's pictures are written: the caller's directory, and the file being read, which
/// an artifact name must never resolve to.
#[derive(Clone, Copy)]
struct Place<'a> {
    out_dir: &'a Path,
    input: Option<&'a InputFile>,
}

/// The file being read, as the one name a picture must never take. The identity is the file's own
/// device and inode, so a symlink or a hard link to it is recognized as the same file; the
/// canonical path is the fallback where the platform reports no inode.
struct InputFile {
    canonical: PathBuf,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

impl InputFile {
    fn new(path: &Path) -> Option<Self> {
        let canonical = path.canonicalize().ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let metadata = std::fs::metadata(&canonical).ok()?;
            Some(Self {
                canonical,
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        }
        #[cfg(not(unix))]
        {
            Some(Self { canonical })
        }
    }

    /// Whether `candidate` is this file. Metadata follows a symlink and reports the same device
    /// and inode for a hard link, so neither a link nor a second name evades the check; a
    /// candidate that does not exist cannot be this file.
    fn collides(&self, candidate: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            if let Ok(metadata) = std::fs::metadata(candidate) {
                return metadata.dev() == self.device && metadata.ino() == self.inode;
            }
        }
        candidate
            .canonicalize()
            .is_ok_and(|candidate| candidate == self.canonical)
    }
}

/// The most suffixes tried before a picture is skipped. Only one file is protected, so a thousand
/// collisions mean a hostile directory, not a reading.
const MAX_NAME_SUFFIXES: u32 = 1000;

/// `name` in `out_dir`, suffixed `_2`, `_3`, … until it is not `input` — the file being read.
/// Only that one file is protected: any other name already present is used as it stands, as the
/// writers always did. `None` when the bounded search finds no free name, so the caller skips the
/// picture rather than overwrite the input.
fn name_avoiding_input(out_dir: &Path, name: &str, input: Option<&InputFile>) -> Option<PathBuf> {
    let collides = |candidate: &Path| input.is_some_and(|input| input.collides(candidate));
    for n in 1..=MAX_NAME_SUFFIXES {
        let candidate = out_dir.join(crate::support::suffixed_name(name, n));
        if !collides(&candidate) {
            return Some(candidate);
        }
    }
    // A directory can hold hard links to the input under many names, so the search can exhaust;
    // `None` is then the honest answer rather than a name that resolves to the input.
    None
}

/// Create `out_dir` when missing. A failure is logged here and surfaces as an artifact-write one.
pub(crate) fn ensure_out_dir(out_dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        tracing::warn!(path = %out_dir.display(), error = %e, "document: failed to create extraction output dir");
    }
}

/// Write one embedded picture into `out_dir` under the name the caller states — a package's
/// media part by its own base name, a legacy BLIP by its slot — and return the path it landed
/// at. A name already taken is suffixed `_2`, `_3`, … ([`crate::support::suffixed_name`]); the
/// check is against the directory because `out_dir` also holds the attachment, and a package
/// can hold one base name under two directories. `next_suffix` memoizes the first suffix still
/// worth trying per name.
///
/// A write failure is counted into `skipped`, never raised: the document itself was read.
pub(crate) fn write_picture(
    out_dir: &Path,
    file_name: &str,
    data: &[u8],
    next_suffix: &mut HashMap<String, u32>,
    skipped: &mut SkippedImages,
) -> Option<PathBuf> {
    let n = next_suffix.entry(file_name.to_owned()).or_insert(1);
    while out_dir
        .join(crate::support::suffixed_name(file_name, *n))
        .exists()
    {
        *n += 1;
    }
    let path = out_dir.join(crate::support::suffixed_name(file_name, *n));
    match std::fs::write(&path, data) {
        Ok(()) => Some(path),
        Err(e) => {
            tracing::warn!(%file_name, error = %e, "document: failed to write an embedded picture");
            skipped.add(SkipReason::Failed);
            None
        }
    }
}

/// Whether a page's text layer is long enough that the page needs no image of itself: at least
/// [`min_page_text_chars()`] characters of what the page shows, duplicate draws included — so
/// delivering a coincident duplicate once never turns a text page into a picture. Only the
/// *rasterization* trigger — the text is delivered beside the image either way (see
/// [`convert_pdf`]).
fn is_usable_page_text(shown: usize) -> bool {
    shown >= min_page_text_chars()
}

/// One page's block: the page's own physical number — the numbering the raster file names and the
/// notes use — and the page's text, kept verbatim rather than indented because it is the document's
/// own text and is copied out of the answer. Only a page that produced text gets a block.
fn page_block(page_number: usize, text: &str) -> String {
    let header = crate::vocabulary::vocabulary()
        .marks
        .format("block_page", &[("n", &page_number.to_string())]);
    format!("{header}\n{text}")
}

/// Builders shared by this module's own tests, so every fixture is assembled the one way.
#[cfg(test)]
pub(crate) mod test_fixtures {
    /// Assemble numbered objects into a PDF with a valid xref table, computing offsets as it goes.
    pub(crate) fn assemble_pdf(objects: &[Vec<u8>]) -> Vec<u8> {
        assemble_pdf_with_trailer(objects, "")
    }

    /// [`assemble_pdf`] with `trailer_extra` written into the trailer — the one hook a fixture
    /// has for `/Info`, which lives there rather than in the catalog.
    pub(crate) fn assemble_pdf_with_trailer(objects: &[Vec<u8>], trailer_extra: &str) -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(object);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let start_xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R{trailer_extra} >>\nstartxref\n{start_xref}\n\
                 %%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    /// A multi-page PDF: one font, and for every entry a page dictionary carrying `entries` plus
    /// its own content stream.
    pub(crate) fn multi_page_pdf(pages: &[(&str, &[u8])]) -> Vec<u8> {
        let kids: Vec<String> = (0..pages.len())
            .map(|slot| format!("{} 0 R", 4 + 2 * slot))
            .collect();
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                pages.len()
            )
            .into_bytes(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        ];
        for (slot, (entries, content)) in pages.iter().enumerate() {
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R {entries} /Resources \
                     << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                    5 + 2 * slot
                )
                .into_bytes(),
            );
            objects.push(
                format!(
                    "<< /Length {} >>\nstream\n{}\nendstream",
                    content.len(),
                    String::from_utf8_lossy(content)
                )
                .into_bytes(),
            );
        }
        assemble_pdf(&objects)
    }

    /// One page's text that ends where the reader gives up: it panics on an operand it cannot
    /// show, keeping what it showed before.
    pub(crate) const PAGE_THAT_FAILS_MIDWAY: &[u8] =
        b"BT /F1 24 Tf 72 700 Td (Kept page text long enough) Tj ET BT /F1 24 Tf 72 600 Td 42 Tj ET";

    /// A two-page PDF whose every page yields text and then fails the reader part-way: no page
    /// reads to the end, yet no text is lost.
    pub(crate) fn pdf_with_all_pages_failing_midway() -> Vec<u8> {
        let page = ("/MediaBox [0 0 612 792]", PAGE_THAT_FAILS_MIDWAY);
        multi_page_pdf(&[page, page])
    }

    /// A PDF under construction, assembled by [`assemble_pdf`] (which numbers objects from 1).
    /// Object 1 is reserved for the catalog [`build`](PdfFixture::build) writes last, because the
    /// trailer's `/Root` must point at it while its entries are only known once the objects they
    /// name exist. A fixture neither validates PDF syntax nor references: it only refuses a body
    /// set twice or left missing.
    pub(crate) struct PdfFixture {
        /// One slot per object, index 0 holding object 1; `None` is reserved
        /// but not yet written.
        bodies: Vec<Option<Vec<u8>>>,
    }

    impl PdfFixture {
        #[must_use]
        pub(crate) fn new() -> Self {
            // Slot 0 is object 1, the catalog, which `build` writes.
            Self { bodies: vec![None] }
        }

        /// Reserve the next object number and return its `"{n} 0 R"` reference.
        pub(crate) fn reserve(&mut self) -> String {
            self.bodies.push(None);
            format!("{} 0 R", self.bodies.len())
        }

        /// Write `body` as the body of the object `reference` names (not already written).
        pub(crate) fn set(&mut self, reference: &str, body: String) {
            let number = reference
                .split(' ')
                .next()
                .and_then(|number| number.parse::<usize>().ok())
                .filter(|number| (2..=self.bodies.len()).contains(number))
                .unwrap_or_else(|| panic!("PDF fixture reference {reference} was never reserved"));
            let slot = &mut self.bodies[number - 1];
            assert!(
                slot.is_none(),
                "PDF fixture object {number} already has a body"
            );
            *slot = Some(body.into_bytes());
        }

        /// Reserve, write and return a reference — [`reserve`](Self::reserve) + [`set`](Self::set).
        pub(crate) fn push(&mut self, body: String) -> String {
            let reference = self.reserve();
            self.set(&reference, body);
            reference
        }

        /// Write the catalog as object 1 with `entries` (beside `/Type /Catalog`) and build.
        pub(crate) fn build(self, entries: &str) -> Vec<u8> {
            self.build_with_trailer(entries, "")
        }

        /// [`build`](Self::build) with `trailer_extra` written into the trailer.
        pub(crate) fn build_with_trailer(mut self, entries: &str, trailer_extra: &str) -> Vec<u8> {
            assert!(
                self.bodies[0].is_none(),
                "PDF fixture object 1 is the catalog"
            );
            self.bodies[0] = Some(format!("<< /Type /Catalog {entries} >>").into_bytes());
            let objects = self
                .bodies
                .into_iter()
                .map(|body| body.unwrap_or_else(|| panic!("PDF fixture object body missing")))
                .collect::<Vec<_>>();
            assemble_pdf_with_trailer(&objects, trailer_extra)
        }
    }

    /// A one-page PDF on `fixture` — whose already-pushed objects `page_entries` and
    /// `catalog_extra` can name — with a Helvetica font resource, `content` as the content
    /// stream, and the entries merged. The `/MediaBox` is the caller's: a page that must fail
    /// the reader leaves it out.
    pub(crate) fn one_page_pdf(
        mut fixture: PdfFixture,
        content: &[u8],
        page_entries: &str,
        catalog_extra: &str,
    ) -> Vec<u8> {
        let font =
            fixture.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
        let contents = fixture.push(format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            String::from_utf8_lossy(content)
        ));
        let page = fixture.reserve();
        let pages = fixture.push(format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"));
        fixture.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /Resources << /Font << /F1 {font} >> >> \
                 /Contents {contents}{page_entries} >>"
            ),
        );
        fixture.build(&format!("/Pages {pages}{catalog_extra}"))
    }

    /// A PDF literal string holding `text`: hex-encoded UTF-16BE with a BOM, the shape every
    /// non-ASCII annotation and form value in the tests takes.
    pub(crate) fn pdf_text_string(text: &str) -> String {
        let mut bytes = vec![0xFE, 0xFF];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        format!("<{}>", crate::support::hex_string(&bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::test_fixtures::*;
    use super::*;
    // The CFB container and `.doc` package recipes live with the readers that consume them.
    use crate::reading::legacy::test_fixtures::{cfb, doc_fixture};
    // The ZIP/OOXML fixtures live with the arm that reads them.
    use crate::reading::ooxml::test_fixtures::zip_fixture;
    use std::io::Write;

    /// A picture's lines reach the reading once per cause, with the reader's own limits first and
    /// bounded at the document with the fonts they leave out named: a document whose every page raises
    /// the same cause says it once, a limit is never dropped in silence or behind a finding, and a file
    /// of many pages cannot grow the reading's notes without bound.
    #[test]
    fn a_documents_picture_lines_are_stated_once_and_bounded() {
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let mut pages = PdfPageReading::default();
        // The same limit on two pages is one line; the rest past the cap are counted, naming the
        // fonts they belong to.
        pages
            .limits
            .push(("same limit".to_owned(), "Font A".to_owned()));
        pages
            .limits
            .push(("same limit".to_owned(), "Font A".to_owned()));
        for index in 0..max {
            pages
                .limits
                .push((format!("limit {index}"), format!("Font {index}")));
        }
        for index in 0..=max {
            pages.notes.push(format!("note {index}"));
        }
        // Two distinct characters, met more than once, are two.
        pages.undrawn.insert('\u{378}');
        pages.undrawn.insert('\u{378}');
        pages.undrawn.insert('\u{379}');
        let lines = picture_lines(&mut pages);
        // The limits, their counting line, the findings, their counting line, and the count of
        // characters the pictures draw nothing for.
        assert_eq!(lines.len(), (max + 1) + (max + 1) + 1, "{lines:?}");
        assert_eq!(
            lines.iter().filter(|line| *line == "same limit").count(),
            1,
            "a cause every page raises is one note: {lines:?}"
        );
        let limits_more = lines
            .iter()
            .position(|line| line.contains("more limit"))
            .expect("the limits' counting line");
        assert!(
            lines[limits_more].contains(&format!("Font {}", max - 1)),
            "the font the count left out is named: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line == &format!("note {max}")),
            "the findings are bounded: {lines:?}"
        );
        let first_note = lines
            .iter()
            .position(|line| line == "note 0")
            .expect("a finding");
        assert!(
            limits_more < first_note,
            "the reader's limits lead the findings: {lines:?}"
        );
        assert!(
            lines
                .last()
                .is_some_and(|line| line.contains("2 characters") && line.contains("do not draw")),
            "the characters the pictures draw nothing for are counted once: {lines:?}"
        );
    }

    /// A picture the reading named but cannot read back is a marker, not a digest that depends on
    /// the machine or the moment.
    #[test]
    fn an_unreadable_picture_is_a_marker_not_a_digest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let artifact = artifact(&dir.path().join("picture.jpg"));
        assert_eq!(artifact.sha256, UNREADABLE_ARTIFACT);
        assert_eq!(artifact.len, 0);
    }

    /// A Markdown file and an extensionless UTF-8 file are accepted as text,
    /// byte for byte.
    #[test]
    fn markdown_and_extensionless_utf8_are_text() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            convert_document(b"# Title\n\nBody".to_vec(), "notes.md", dir.path(), None, &crate::FormulaInput::default()),
            DocOutcome::Text { text, .. } if text == "# Title\n\nBody"
        ));
        assert!(matches!(
            convert_document(b"plain words".to_vec(), "README", dir.path(), None, &crate::FormulaInput::default()),
            DocOutcome::Text { text, .. } if text == "plain words"
        ));
    }

    /// One embedded image XObject for [`pdf_fixture`]: dictionary entries are written verbatim,
    /// and the stream bytes are raw so real Flate streams can be built.
    struct ImageXObject {
        width: u32,
        height: u32,
        colour_space: &'static str,
        /// The single `/Filter`, omitted entirely when the samples are raw.
        filter: Option<&'static str>,
        decode_parms: Option<&'static str>,
        data: Vec<u8>,
    }

    impl ImageXObject {
        /// An 8-bit RGB image whose samples are `data`, already encoded by `filter`.
        fn rgb(width: u32, height: u32, filter: Option<&'static str>, data: Vec<u8>) -> Self {
            Self {
                width,
                height,
                colour_space: "/DeviceRGB",
                filter,
                decode_parms: None,
                data,
            }
        }

        fn decode_parms(mut self, decode_parms: &'static str) -> Self {
            self.decode_parms = Some(decode_parms);
            self
        }

        /// The object body: dictionary plus stream.
        fn body(&self) -> Vec<u8> {
            let filter = self
                .filter
                .map(|filter| format!(" /Filter /{filter}"))
                .unwrap_or_default();
            let decode_parms = self
                .decode_parms
                .map(|parms| format!(" /DecodeParms << {parms} >>"))
                .unwrap_or_default();
            let mut body = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} \
                 /BitsPerComponent 8{filter}{decode_parms} /Length {} >>\nstream\n",
                self.width,
                self.height,
                self.colour_space,
                self.data.len()
            )
            .into_bytes();
            body.extend_from_slice(&self.data);
            body.extend_from_slice(b"\nendstream");
            body
        }
    }

    /// A zlib stream of `data`, as a `/FlateDecode` stream carries it.
    fn flate(data: &[u8]) -> Vec<u8> {
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).expect("write flate data");
        encoder.finish().expect("finish flate stream")
    }

    /// Build a one-page PDF from `content_stream` and `images` (one XObject per entry, `/Im0`, …).
    fn pdf_fixture(content_stream: &[u8], images: &[ImageXObject]) -> Vec<u8> {
        // 1 catalog, 2 page tree, 3 font, 4 page, one object per image, then the
        // content stream.
        let contents_id = 5 + images.len();
        let xobjects = if images.is_empty() {
            String::new()
        } else {
            let refs: Vec<String> = (0..images.len())
                .map(|slot| format!(" /Im{slot} {} 0 R", 5 + slot))
                .collect();
            format!(" /XObject <<{} >>", refs.concat())
        };
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
                 << /Font << /F1 3 0 R >>{xobjects} >> /Contents {contents_id} 0 R >>"
            )
            .into_bytes(),
        ];
        objects.extend(images.iter().map(ImageXObject::body));
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content_stream.len(),
                String::from_utf8_lossy(content_stream)
            )
            .into_bytes(),
        );
        assemble_pdf(&objects)
    }

    /// A one-page PDF with a Helvetica text layer.
    fn text_pdf(images: &[ImageXObject]) -> Vec<u8> {
        pdf_fixture(
            b"BT /F1 24 Tf 72 700 Td (Hello PDF text layer) Tj ET",
            images,
        )
    }

    /// The colour of the uniform 4x2 image the embedded-image tests use.
    const SOLID_RGB: [u8; 3] = [200, 40, 40];

    /// That image's raw samples, in row order.
    fn solid_rgb_samples() -> Vec<u8> {
        SOLID_RGB.repeat(8)
    }

    /// An inline image (`BI`/`ID`/`EI`) painting the solid 4x2 RGB samples, ASCIIHex-encoded.
    fn solid_rgb_inline_image() -> String {
        let hex = crate::support::hex_string(&solid_rgb_samples());
        format!("BI /W 4 /H 2 /CS /RGB /BPC 8 /F /AHx ID {hex}> EI")
    }

    /// A one-page PDF with a painted rectangle and no text layer: the page has
    /// to be rasterized.
    fn image_only_pdf() -> Vec<u8> {
        let image = ImageXObject::rgb(4, 2, Some("FlateDecode"), flate(&solid_rgb_samples()));
        pdf_fixture(b"0.1 0.5 0.9 rg 0 0 612 792 re f", &[image])
    }

    /// A CFB container's own directory, never the file's name, decides what it is — and a real
    /// legacy Word `.doc` is the case the name gets wrong: under a modern name it must still read
    /// with its own reader, not be called a password-protected package.
    #[test]
    fn legacy_doc_named_docx_is_read_as_a_legacy_document() {
        let bytes = doc_fixture("Hello legacy doc", &[], false);
        assert_eq!(
            crate::detect::real_family(&bytes),
            crate::detect::RealFamily::LegacyDoc
        );
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["words.docx", "words.docm", "words.bin"] {
            assert!(
                matches!(
                    convert_document(bytes.clone(), name, dir.path(), None, &crate::FormulaInput::default()),
                    DocOutcome::Text { text, .. } if text == "Hello legacy doc"
                ),
                "{name} must read as the old document its container says it is"
            );
            assert_ne!(
                crate::detect::classify(&bytes, name),
                Kind::PlainText,
                "{name} must be extracted, not returned as bytes"
            );
        }
    }

    /// Genuine encryption is a password prompt under any name: the two streams an encrypted
    /// package declares are what matters.
    #[test]
    fn encrypted_cfb_is_password_protected_whatever_the_name() {
        let bytes = cfb(&[
            ("EncryptionInfo", b"info".as_slice()),
            ("EncryptedPackage", b"package".as_slice()),
        ]);
        assert_eq!(
            crate::detect::real_family(&bytes),
            crate::detect::RealFamily::Encrypted
        );
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["secret.docx", "book.xlsx", "old.doc", "old.xls", "blob.bin"] {
            assert!(
                matches!(
                    convert_document(bytes.clone(), name, dir.path(), None, &crate::FormulaInput::default()),
                    DocOutcome::Unreadable { reason } if reason == "password-protected"
                ),
                "{name} must be a password prompt"
            );
        }
    }

    /// The container's own streams name the legacy family, and a container whose directory names
    /// no Office document is decided by its name: a `.docx`-named one reaches the package reader
    /// as a corrupt `.docx`, and a name claiming no document leaves it to the ordinary read.
    #[test]
    fn a_cfb_is_classified_by_its_contents_then_its_name() {
        assert_eq!(
            crate::detect::real_family(&cfb(&[("Workbook", b"workbook".as_slice())])),
            crate::detect::RealFamily::LegacyXls
        );
        assert_eq!(
            crate::detect::real_family(&cfb(&[("Book", b"book".as_slice())])),
            crate::detect::RealFamily::LegacyXls
        );
        assert_eq!(
            crate::detect::real_family(&cfb(&[("PowerPoint Document", b"deck".as_slice())])),
            crate::detect::RealFamily::LegacyPpt
        );
        // A container this reader cannot even open has no family either — the
        // bare magic is not a document.
        assert_eq!(
            crate::detect::real_family(crate::detect::CFB_MAGIC),
            crate::detect::RealFamily::Other
        );

        let bytes = cfb(&[("__properties_version1.0", b"outlook".as_slice())]);
        assert_eq!(
            crate::detect::real_family(&bytes),
            crate::detect::RealFamily::Other
        );
        let dir = tempfile::tempdir().expect("tempdir");
        // A container whose own directory names no Office document is the name's verdict: a
        // package name makes it that package, an old format's name hands it to that reader, and
        // any other name leaves it to the ordinary read.
        for (name, kind) in [
            ("mail.docx", Kind::Docx),
            ("mail.doc", Kind::LegacyDoc),
            ("mail.msg", Kind::Unsupported),
            ("blob.bin", Kind::Unsupported),
        ] {
            assert_eq!(crate::detect::classify(&bytes, name), kind, "{name}");
        }
        for name in ["mail.msg", "blob.bin"] {
            assert!(
                matches!(
                    convert_document(
                        bytes.clone(),
                        name,
                        dir.path(),
                        None,
                        &crate::FormulaInput::default()
                    ),
                    DocOutcome::Unsupported
                ),
                "{name} names no document, so the ordinary read applies"
            );
        }
        assert!(
            matches!(
                convert_document(bytes.clone(), "mail.docx", dir.path(), None, &crate::FormulaInput::default()),
                DocOutcome::Unreadable { reason } if reason == "corrupt or unsupported .docx"
            ),
            "a package name makes the reader answer a corrupt .docx"
        );
        assert!(
            matches!(
                convert_document(bytes.clone(), "mail.doc", dir.path(), None, &crate::FormulaInput::default()),
                DocOutcome::Unreadable { reason } if reason == "corrupt or unreadable .doc"
            ),
            "an old format's name hands the container to that reader"
        );
    }

    #[test]
    fn garbage_pdf_is_reported_unreadable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            b"%PDF-1.7\nthis is not a PDF body at all".to_vec(),
            "x.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        assert!(
            matches!(outcome, DocOutcome::Unreadable { reason } if reason == "could not be parsed")
        );
    }

    /// A ZIP holding no OOXML package keeps the name's verdict: only a name of one of the three
    /// families is read, and a plain archive is not converted.
    #[test]
    fn zip_with_non_ooxml_extension_is_unsupported() {
        let bytes = zip_fixture(&[("readme.txt", b"plain archive contents")]);
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["bundle.zip", "bundle.bin"] {
            assert!(matches!(
                convert_document(
                    bytes.clone(),
                    name,
                    dir.path(),
                    None,
                    &crate::FormulaInput::default()
                ),
                DocOutcome::Unsupported
            ));
            assert_eq!(crate::detect::classify(&bytes, name), Kind::Unsupported);
        }
    }

    /// A one-sheet `.xlsx` package: the workbook part, its relationships and one
    /// inline-string cell.
    fn one_cell_xlsx() -> Vec<u8> {
        zip_fixture(&[
            (
                "xl/workbook.xml",
                br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>cell</t></is></c></row></sheetData></worksheet>"#,
            ),
        ])
    }

    /// A ZIP named as one of the new OOXML formats reaches that format's reader
    /// rather than the single Word arm.
    #[test]
    fn ooxml_zip_packages_dispatch_to_their_arm() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            convert_document(one_cell_xlsx(), "book.xlsx", dir.path(), None, &crate::FormulaInput::default()),
            DocOutcome::Text { text, .. } if text == "Sheet \"S\":\n  A1: cell"
        ));

        let pptx = zip_fixture(&[
            (
                "ppt/presentation.xml",
                br#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>hello</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
        ]);
        assert!(matches!(
            convert_document(pptx.clone(), "deck.pptx", dir.path(), None, &crate::FormulaInput::default()),
            DocOutcome::Text { text, .. } if text == "Slide 1:\n  hello"
        ));
    }

    /// The source colour, within JPEG's own rounding.
    fn assert_solid_rgb(actual: [u8; 3]) {
        for (channel, expected) in actual.into_iter().zip(SOLID_RGB) {
            assert!(
                channel.abs_diff(expected) <= 20,
                "expected {SOLID_RGB:?}, got {actual:?}"
            );
        }
    }

    /// Convert a text-layer page carrying `image` and decode the one image file the page wrote.
    fn decode_written_embedded_image(image: ImageXObject) -> image::RgbImage {
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            text_pdf(&[image]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
        assert_eq!(images, vec![dir.path().join("page_1_img_0.jpg")]);
        image::open(&images[0])
            .expect("decode the written image")
            .to_rgb8()
    }

    /// A text-layer page is never rasterized, so its embedded images have to be decoded and
    /// written: without that pass the model gets no figures.
    #[test]
    fn pdf_text_page_writes_embedded_flate_image() {
        let written = decode_written_embedded_image(ImageXObject::rgb(
            4,
            2,
            Some("FlateDecode"),
            flate(&solid_rgb_samples()),
        ));
        assert_eq!(written.dimensions(), (4, 2));
        assert_solid_rgb(written.get_pixel(0, 0).0);
    }

    /// A form XObject is a container the page paints through, so the images in its own resources
    /// and content are the page's images; a text page is never rasterized, so both passes walk
    /// the forms.
    #[test]
    fn a_form_xobject_hands_its_images_to_the_page() {
        let content = "BT /F1 24 Tf 72 700 Td (Hello PDF text layer) Tj ET";
        // (label, the form's content stream, the form's own resources)
        let cases = [
            (
                "an embedded image in the form's resources",
                "/Im0 Do".to_string(),
                " /Resources << /XObject << /Im0 6 0 R >> >>",
            ),
            (
                "an inline image in the form's content",
                solid_rgb_inline_image(),
                "",
            ),
        ];
        for (label, form, form_resources) in cases {
            let objects = vec![
                b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
                b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
                  << /Font << /F1 3 0 R >> /XObject << /Fm0 5 0 R >> >> /Contents 7 0 R >>"
                    .to_vec(),
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792]{form_resources} \
                     /Length {} >>\nstream\n{form}\nendstream",
                    form.len()
                )
                .into_bytes(),
                ImageXObject::rgb(4, 2, Some("FlateDecode"), flate(&solid_rgb_samples())).body(),
                format!(
                    "<< /Length {} >>\nstream\n{content}\nendstream",
                    content.len()
                )
                .into_bytes(),
            ];

            let dir = tempfile::tempdir().expect("tempdir");
            let outcome = convert_document(
                assemble_pdf(&objects),
                "scan.pdf",
                dir.path(),
                None,
                &crate::FormulaInput::default(),
            );
            let DocOutcome::Text { images, notes, .. } = outcome else {
                panic!("{label}: expected Text outcome for a text-layer PDF");
            };
            assert!(notes.is_empty(), "{label}: nothing was skipped: {notes:?}");
            assert_eq!(
                images,
                vec![dir.path().join("page_1_img_0.jpg")],
                "{label}: the image is the page's"
            );
        }
    }

    /// An inline image lives in the content stream, not the resources, so a text page needs this
    /// pass to show it.
    #[test]
    fn pdf_text_page_writes_inline_image() {
        let content = format!(
            "BT /F1 24 Tf 72 700 Td (Hello PDF text layer) Tj ET {}",
            solid_rgb_inline_image()
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            pdf_fixture(content.as_bytes(), &[]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
        assert_eq!(images, vec![dir.path().join("page_1_img_0.jpg")]);
        let written = image::open(&images[0])
            .expect("decode the written image")
            .to_rgb8();
        assert_eq!(written.dimensions(), (4, 2));
        assert_solid_rgb(written.get_pixel(0, 0).0);
    }

    /// A PNG predictor in `/DecodeParms` is what most producers emit, and the filter chain has to
    /// undo it before the samples can be converted.
    #[test]
    fn pdf_text_page_writes_png_predictor_image() {
        // A 4x2 image in PNG "Up" rows: the first row is raw, the second row's deltas are zero.
        let mut encoded = vec![2];
        encoded.extend_from_slice(&SOLID_RGB.repeat(4));
        encoded.push(2);
        encoded.extend_from_slice(&[0; 12]);
        let written = decode_written_embedded_image(
            ImageXObject::rgb(4, 2, Some("FlateDecode"), flate(&encoded))
                .decode_parms("/Predictor 12 /Colors 3 /Columns 4 /BitsPerComponent 8"),
        );
        assert_eq!(written.dimensions(), (4, 2));
        assert_solid_rgb(written.get_pixel(0, 0).0);
    }

    /// An embedded image that cannot be decoded is skipped, and a text page is never rasterized —
    /// without a note it vanishes.
    #[test]
    fn pdf_notes_embedded_images_that_cannot_be_decoded() {
        // JPEG 2000 bytes this module's decoder rejects outright.
        let image = ImageXObject::rgb(2, 2, Some("JPXDecode"), b"RGBRGB12".to_vec());
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            text_pdf(&[image]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(
            images.is_empty(),
            "an undecodable embedded image yields no file"
        );
        assert_eq!(
            notes,
            ["skipped 1 embedded image(s) that could not be extracted"]
        );
    }

    /// The guard's own envelope: a declared geometry over it is refused before any sample is
    /// decoded, so the note must say that rather than claim a decode failure.
    #[test]
    fn pdf_notes_a_declared_geometry_over_the_raster_envelope() {
        let image = ImageXObject::rgb(20_000, 20_000, None, Vec::new());
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            text_pdf(&[image]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(
            images.is_empty(),
            "an image over the envelope yields no file"
        );
        assert_eq!(
            notes,
            ["skipped 1 embedded image(s) over the image size limit"]
        );
    }

    /// A lone `DCTDecode` stream already is a complete JPEG: it is written through verbatim.
    #[test]
    fn pdf_text_page_passes_jpeg_through_verbatim() {
        let source = RgbImage::from_pixel(4, 2, image::Rgb(SOLID_RGB));
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, raster_jpeg_quality())
            .encode_image(&source)
            .expect("encode the source JPEG");
        let image = ImageXObject::rgb(4, 2, Some("DCTDecode"), jpeg.clone());
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            text_pdf(&[image]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
        assert_eq!(images, vec![dir.path().join("page_1_img_0.jpg")]);
        assert_eq!(
            std::fs::read(&images[0]).expect("read the written image"),
            jpeg
        );
    }

    /// An `/Indexed` image's samples are palette indices, not gray levels.
    #[test]
    fn pdf_indexed_image_uses_its_palette() {
        let image = ImageXObject {
            width: 16,
            height: 4,
            colour_space: "[/Indexed /DeviceRGB 3 <FF000000FF000000FF000000FF>]",
            filter: None,
            decode_parms: None,
            // Four columns each of a palette entry: red, green, blue, white.
            data: [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3].repeat(4),
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            text_pdf(&[image]),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { images, notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
        assert_eq!(images, vec![dir.path().join("page_1_img_0.jpg")]);
        let written = image::open(&images[0])
            .expect("decode the written image")
            .to_rgb8();
        assert_eq!(written.dimensions(), (16, 4));
        let [red, green, blue] = written.get_pixel(5, 0).0;
        assert!(
            green > red && green > blue,
            "the second palette entry is green, got {red},{green},{blue}"
        );
    }

    /// A page the reader cannot read costs that page and no other: the pages around it keep their
    /// text, a page that produced text before failing keeps it under its own label, and the note
    /// names the lost pages. A page whose text could not be read is never confused with a page
    /// that has none.
    #[expect(clippy::too_many_lines)] // the reader's failure modes, one fixture each
    #[test]
    fn pdf_keeps_what_the_reader_could_read_and_names_what_it_could_not() {
        // Page 2 has no MediaBox at all, so the reader panics before it reads
        // anything from that page; page 4 gives text and then fails mid-page.
        let bytes = multi_page_pdf(&[
            (
                "/MediaBox [0 0 612 792]",
                b"BT /F1 24 Tf 72 700 Td (Page one text long enough) Tj ET",
            ),
            (
                "",
                b"BT /F1 24 Tf 72 700 Td (Page two text long enough) Tj ET",
            ),
            (
                "/MediaBox [0 0 612 792]",
                b"BT /F1 24 Tf 72 700 Td (Page three text long enough) Tj ET",
            ),
            ("/MediaBox [0 0 612 792]", PAGE_THAT_FAILS_MIDWAY),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "report.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a PDF whose pages partly read");
        };
        assert!(
            text.contains("Page 1:\nPage one text long enough"),
            "page 1 carries its own label: {text:?}"
        );
        assert!(
            text.contains("Page 3:\nPage three text long enough"),
            "page 3 carries its own label: {text:?}"
        );
        assert!(
            text.contains("Page 4:\nKept page text long enough"),
            "what a page produced before it failed is kept under its label: {text:?}"
        );
        assert!(
            !text.contains("Page two text long enough"),
            "the reader panics on page 2 before reading it: {text:?}"
        );
        assert!(
            !text.contains("Page 2:"),
            "the page whose text was lost gets no label: {text:?}"
        );
        assert_eq!(
            images,
            vec![dir.path().join("page_2.jpg"), dir.path().join("page_4.jpg")],
            "only the pages whose text could not be read are rasterized"
        );
        assert_eq!(
            notes,
            vec![
                "the text of page 2 could not be read (1 of 4 pages)",
                "the text of page 4 could not be read in full (1 of 4 pages)",
            ]
        );
        assert!(!all_page_text_lost);

        // Every page yields text and then fails part-way: all of it is kept, but a page that
        // delivered text is not a loss — the flag must clear.
        let bytes = pdf_with_all_pages_failing_midway();
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "report.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a PDF whose every page failed part-way");
        };
        assert_eq!(
            text.matches("Kept page text long enough").count(),
            2,
            "both pages delivered the text they produced before failing: {text:?}"
        );
        assert_eq!(
            images,
            vec![dir.path().join("page_1.jpg"), dir.path().join("page_2.jpg")],
            "every page whose text could not be read in full is rasterized"
        );
        assert_eq!(
            notes,
            vec!["the text of pages 1, 2 could not be read in full (2 of 2 pages)"]
        );
        assert!(
            !all_page_text_lost,
            "no page's text was lost: both delivered what they produced"
        );

        // The reader's page table cannot be followed at all while the pages parse: every page's
        // text is lost, which the note says.
        let mut bytes = text_pdf(&[]);
        // One byte inserted after the header: every xref offset is one short, so the reader cannot
        // find a page (hayro's structure scan still finds the one the document has).
        bytes.insert(b"%PDF-1.4\n".len(), b' ');
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "report.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a PDF whose pages parse");
        };
        assert!(text.trim().is_empty(), "nothing was read: {text:?}");
        assert_eq!(images, vec![dir.path().join("page_1.jpg")]);
        assert_eq!(
            notes,
            vec!["the text of page 1 could not be read (1 of 1 pages)"]
        );
        assert!(all_page_text_lost);

        // A text-free page beside one the reader could not read: only the second is named, and the
        // document is not one whose text failed.
        let bytes = multi_page_pdf(&[
            (
                "/MediaBox [0 0 612 792]",
                b"0.1 0.5 0.9 rg 0 0 612 792 re f",
            ),
            (
                "",
                b"BT /F1 24 Tf 72 700 Td (Page two text long enough) Tj ET",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a scan with one unreadable page");
        };
        assert!(text.trim().is_empty(), "no text layer to extract: {text:?}");
        assert_eq!(
            images,
            vec![dir.path().join("page_1.jpg"), dir.path().join("page_2.jpg")],
            "the text-free page and the unreadable one are both delivered as images"
        );
        assert_eq!(
            notes,
            vec!["the text of page 2 could not be read (1 of 2 pages)"],
            "only the page that could not be read is named"
        );
        assert!(
            !all_page_text_lost,
            "page 1 was read and has nothing to read: the document is not one \
             whose text the reader failed on"
        );
    }

    /// The text of 1-based `page_number` as the reader's plain output produces it: what a page
    /// with no crop box must still read as.
    fn plain_page_text(bytes: &[u8], page_number: u32) -> String {
        let doc = Document::load_mem(bytes).expect("load the PDF");
        let mut text = String::new();
        {
            let mut output = PlainTextOutput::new(&mut text);
            output_doc_page(&doc, &mut output, page_number).expect("read the page");
        }
        text
    }

    /// What the reading derives as 1-based `page_number`'s visible area.
    fn visible_area(bytes: &[u8], page_number: usize) -> Option<VisibleArea> {
        let pdf = Pdf::new(bytes.to_vec()).expect("load the PDF structure");
        VisibleArea::of(pdf.pages().get(page_number - 1)?)
    }

    /// The text a page's crop box hides is not page content: the word the crop cuts off is not
    /// delivered and leaves no gap, and a glyph the crop cuts through is kept.
    #[test]
    fn pdf_page_text_is_limited_to_its_crop_box() {
        // "Visible line of text" ends before x=320 and the second word starts at
        // x=372, so the crop box keeps the first and covers the second. The third
        // page's crop starts at x=100 while its text starts at x=90, so the first
        // glyph straddles the edge.
        const CONTENT: &[u8] =
            b"BT /F1 24 Tf 72 700 Td (Visible line of text) Tj 300 0 Td (Hidden marker) Tj ET";
        let bytes = multi_page_pdf(&[
            ("/MediaBox [0 0 612 792] /CropBox [0 0 320 792]", CONTENT),
            (
                "/MediaBox [0 0 612 792]",
                b"BT /F1 24 Tf 72 700 Td (Page two text long enough) Tj ET",
            ),
            (
                "/MediaBox [0 0 612 792] /CropBox [100 0 512 792]",
                b"BT /F1 24 Tf 90 700 Td (Straddling edge) Tj ET",
            ),
        ]);
        assert!(
            visible_area(&bytes, 1).is_some(),
            "a crop box that hides part of the page is a visible area"
        );
        assert!(visible_area(&bytes, 2).is_none(), "page 2 has no crop");
        assert!(
            plain_page_text(&bytes, 1).contains("Hidden marker"),
            "the fixture must set the hidden word inside the page but outside the crop"
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "cropped.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { text, notes, .. } = outcome else {
            panic!("expected Text outcome for a PDF with cropped pages");
        };
        assert!(
            text.contains("Page 1:\nVisible line of text"),
            "the text inside the crop box is delivered: {text:?}"
        );
        assert!(
            text.contains("Straddling edge"),
            "a glyph the crop cuts through is not text it hides: {text:?}"
        );
        assert!(
            !text.contains("Hidden"),
            "the text the crop box hides is not delivered: {text:?}"
        );
        assert!(
            text.contains(&page_block(2, plain_page_text(&bytes, 2).trim())),
            "the uncropped page reads exactly as the plain output reads it: {text:?}"
        );
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// A page that could not be delivered is not silently absent: the report names it.
    #[test]
    fn a_page_that_cannot_be_written_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A file where the artifact directory should be: no raster can be written, and the page is
        // one the reading could not deliver.
        let blocked = dir.path().join("not-a-directory");
        std::fs::write(&blocked, b"").expect("write the file standing in for the directory");
        // A text-free page, so the reading has to deliver it as a raster.
        let bytes = multi_page_pdf(&[(
            "/MediaBox [0 0 612 792]",
            b"0.1 0.5 0.9 rg 0 0 612 792 re f",
        )]);
        let outcome = convert_document(
            bytes.clone(),
            "scan.pdf",
            &blocked,
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            images, unshown, ..
        } = outcome
        else {
            panic!("expected Text outcome for a PDF whose page could not be written");
        };
        assert!(images.is_empty(), "nothing was written: {images:?}");
        assert_eq!(unshown.lines(), ["1 page(s) not shown"]);
    }

    /// The note is a bounded contract: ranges, a count, and a stop — never one number per lost
    /// page — and the "reader failed" flag only when no page the reader read produced text.
    #[test]
    fn unreadable_page_notes_name_ranges_within_a_bound() {
        let unread = UnreadablePages {
            lost: vec![1, 2, 3, 7, 9, 11, 13, 15, 17, 19, 21],
            partial: vec![30, 31],
            attempted: 44,
            total: 44,
        };
        assert_eq!(
            unread.notes(),
            vec![
                "the text of pages 1-3, 7, 9, 11, 13, 15, 17, 19, … could not be read (11 of 44 pages)",
                "the text of pages 30, 31 could not be read in full (2 of 44 pages)",
            ]
        );
        assert!(!unread.lost_all_page_text(), "33 pages kept their text");
        assert_eq!(page_list(&[5]), "page 5");
        assert!(
            UnreadablePages {
                lost: vec![1, 2],
                attempted: 2,
                total: 3,
                ..UnreadablePages::default()
            }
            .lost_all_page_text(),
            "the reader could only read pages 1 and 2, and failed on both"
        );
        assert!(
            !UnreadablePages {
                lost: vec![2],
                attempted: 2,
                total: 2,
                ..UnreadablePages::default()
            }
            .lost_all_page_text(),
            "page 1 has no text, which is not the reader failing"
        );
        assert!(
            !UnreadablePages {
                lost: vec![],
                partial: vec![30, 31],
                attempted: 2,
                ..UnreadablePages::default()
            }
            .lost_all_page_text(),
            "both pages delivered the text they produced, so none was lost"
        );
    }

    /// The only coverage of the rasterization path (render → unpremultiply → JPEG), including the
    /// scale that bounds the rendered page's long side.
    #[test]
    fn pdf_page_without_text_layer_is_rasterized() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            image_only_pdf(),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for an image-only PDF");
        };
        assert!(text.trim().is_empty(), "no text layer to extract: {text:?}");
        assert_eq!(images, vec![dir.path().join("page_1.jpg")]);
        assert!(notes.is_empty(), "nothing was skipped: {notes:?}");
        let page = image::open(&images[0]).expect("decode the rasterized page");
        // The 792 px letter page is scaled onto the raster_long_side_px() target, short of it by
        // pixel-grid rounding.
        let long_side = f64::from(page.width().max(page.height()));
        let target = f64::from(raster_long_side_px());
        assert!(
            long_side <= target && long_side > target - 5.0,
            "long side {long_side} must be the raster_long_side_px() target"
        );
    }

    /// Every page that produced text is labeled with its own physical number, however short: a
    /// page below [`min_page_text_chars()`] is still rasterized, its text kept beside the image.
    #[test]
    fn pdf_labels_each_page_that_produced_text_and_keeps_the_short_ones() {
        let bytes = multi_page_pdf(&[
            (
                "/MediaBox [0 0 612 792]",
                b"BT /F1 24 Tf 72 700 Td (Page one text long enough) Tj ET",
            ),
            (
                "/MediaBox [0 0 612 792]",
                b"0.1 0.5 0.9 rg 0 0 612 792 re f",
            ),
            (
                "/MediaBox [0 0 612 792]",
                b"BT /F1 24 Tf 72 700 Td (Hi) Tj ET",
            ),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "report.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a report with a short text page");
        };
        assert_eq!(
            text, "Page 1:\nPage one text long enough\n\nPage 3:\nHi",
            "each page that produced text is labeled with its own number, and the \
             text-free page gets none"
        );
        assert_eq!(
            images,
            vec![dir.path().join("page_2.jpg"), dir.path().join("page_3.jpg")],
            "the text-free page and the short page are both rasterized"
        );
        assert!(notes.is_empty(), "nothing failed: {notes:?}");
        assert!(!all_page_text_lost);
    }

    /// The marks a PDF carries are document content too: annotations and filled form values
    /// follow the page blocks, each naming its page.
    #[test]
    fn pdf_delivers_annotations_and_form_values_as_document_text() {
        const CONTENT: &[u8] = b"BT /F1 24 Tf 72 700 Td (Page one text long enough) Tj ET";
        let mut fixture = PdfFixture::new();
        let highlight = fixture.push(format!(
            "<< /Subtype /Highlight /T {} /Contents {} >>",
            pdf_text_string("Иван Петров"),
            pdf_text_string("проверьте третью фигуру")
        ));
        let field = fixture.push(
            "<< /Subtype /Widget /FT /Tx /T (Name) /V (value) /Rect [0 0 0 0] >>".to_string(),
        );
        let acroform = fixture.push(format!("<< /Fields [{field}] >>"));
        let bytes = one_page_pdf(
            fixture,
            CONTENT,
            &format!("/MediaBox [0 0 612 792] /Annots [{highlight} {field}]"),
            &format!(" /AcroForm {acroform}"),
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "form.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a PDF with marks");
        };
        assert_eq!(
            text,
            "Page 1:\nPage one text long enough\n\nAnnotations:\n\
             highlight (Иван Петров) on page 1:\n  проверьте третью фигуру\n\n\
             Form fields:\nName (text) on page 1: value"
        );
        assert!(
            images.is_empty(),
            "the text page is delivered as text, not rasterized: {images:?}"
        );
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// A page whose text layer is absent still delivers the form values it carries: the marks are
    /// never gated on the page text, and nothing counts as lost — the page simply has no text. The
    /// reading says so through `page_text`, and a form with no filled value still names its field.
    #[test]
    fn pdf_delivers_its_marks_and_description_beside_the_page_text() {
        const CONTENT: &[u8] = b"0.1 0.5 0.9 rg 0 0 612 792 re f";
        const PAGE: &[u8] = b"BT /F1 24 Tf 72 700 Td (Page one text long enough) Tj ET";
        let mut fixture = PdfFixture::new();
        let field = fixture.push(
            "<< /Subtype /Widget /FT /Tx /T (Name) /V (value) /Rect [0 0 0 0] >>".to_string(),
        );
        let acroform = fixture.push(format!("<< /Fields [{field}] >>"));
        let bytes = one_page_pdf(
            fixture,
            CONTENT,
            &format!("/MediaBox [0 0 612 792] /Annots [{field}]"),
            &format!(" /AcroForm {acroform}"),
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "scan.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text {
            text,
            images,
            notes,
            all_page_text_lost,
            page_text,
            ..
        } = outcome
        else {
            panic!("expected Text outcome for a scan with a form");
        };
        assert_eq!(text, "Form fields:\nName (text) on page 1: value");
        assert_eq!(images, vec![dir.path().join("page_1.jpg")]);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(!page_text, "the only text is the form list");
        assert!(
            !all_page_text_lost,
            "the page has no text, so none was lost"
        );

        // The description is the document's statement about itself, and it leads
        // the reading; a blank field still names itself.
        let mut fixture = PdfFixture::new();
        let field =
            fixture.push("<< /Subtype /Widget /FT /Tx /T (Name) /Rect [0 0 0 0] >>".to_string());
        let acroform = fixture.push(format!("<< /Fields [{field}] >>"));
        let info = fixture.push(format!(
            "<< /Title {} /Author {} /CreationDate (D:20240102030405Z) >>",
            pdf_text_string("Annual report"),
            pdf_text_string("Иван Петров"),
        ));
        let font =
            fixture.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
        let contents = fixture.push(format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            PAGE.len(),
            String::from_utf8_lossy(PAGE)
        ));
        let page = fixture.reserve();
        let pages = fixture.push(format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"));
        fixture.set(
            &page,
            format!(
                "<< /Type /Page /Parent {pages} /MediaBox [0 0 612 792] /Resources \
                 << /Font << /F1 {font} >> >> /Contents {contents} /Annots [{field}] >>"
            ),
        );
        let bytes = fixture.build_with_trailer(
            &format!("/Pages {pages} /AcroForm {acroform}"),
            &format!(" /Info {info}"),
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            bytes.clone(),
            "described.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { text, notes, .. } = outcome else {
            panic!("expected Text outcome for a described PDF");
        };
        assert_eq!(
            text,
            "Description:\n  title: Annual report\n  author: Иван Петров\n  \
             created: 2024-01-02T03:04:05Z\n\nPage 1:\nPage one text long enough\n\n\
             Form fields:\nName (text) on page 1: (no value)"
        );
        assert!(notes.is_empty(), "{notes:?}");
    }
}
