//! Reading: what a file is, its text and pictures, and one page of it rendered.
//!
//! [`detect`] is the whole-file, content-first classifier the crate shares with the producing
//! operations; [`read`] is the reading; [`render_page`] renders one page of a PDF to a picture.
//! A caller routes [`Kind::PlainText`] and [`Kind::Unsupported`] to its own ordinary read; every
//! other kind is this module's. Format detection and the PDF arm live here; the OOXML formats in
//! `crate::reading::ooxml`, their pre-OOXML ancestors in `crate::reading::legacy`, and what a PDF
//! says beside its page text in `crate::reading::marks`.
//!
//! # Invariants
//!
//! - **Synchronous and CPU-bound.** I/O is reading the input and writing artifacts; scheduling and
//!   limits are the caller's.
//! - **No panics of its own**, for any input: every fallible step degrades to a skipped artifact, a
//!   note, or [`Reading::Unreadable`]; the page tree is walked on the engine's own stack, and a
//!   declined page is reported (see `lib.rs`).
//! - **No input-size bound.** A reading reads the whole file it is given; a size gate belongs to
//!   the caller.
//! - **One page never costs another.** A page's text contributes however short, and a page without
//!   a usable text layer is rasterized.
//! - **A raster is drawn with the faces the set holds** — document, machine and crate — so a page
//!   naming an unembedded face shows that face.
//! - **Content-first detection.** Magic bytes decide the format and a container is opened to read
//!   what it holds; the name decides only what content cannot.
//! - **A spreadsheet formula is computed, never passed off as the file's.** The computed value
//!   prints beside the formula and names the file's own where they differ; [`read_with`] takes the
//!   moment and seed.
//! - **`out_dir` is created on demand** and is the only place artifacts are written; a colliding
//!   name is suffixed and the input is never overwritten.
//! - **The reading owns the pictures, the caller owns delivery.** Every picture is returned in its
//!   own order; capping and wording are the caller's.
//!
pub(crate) mod legacy;
pub(crate) mod marks;
pub(crate) mod ooxml;
pub(crate) mod output;
pub(crate) mod page_order;
pub(crate) mod page_tree;
pub(crate) mod pictures;
pub(crate) mod vector;

use crate::font::set::Faces;
use crate::reading::output::note;
use crate::reading::page_order::TextLayout;
use crate::reading::page_tree::PageEntry;
use crate::support::mark;
use crate::unshown::{Unshown, UnshownKind};
use hayro_current::hayro_interpret::{FontResolverFn, InterpreterSettings, WarningSinkFn};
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
        /// The families delivered page pictures were drawn in, sorted and deduplicated: a page
        /// without a usable text layer is rasterised, and the raster is drawn in faces the machine
        /// supplies. Empty unless a picture was delivered. A reading that names a family depends on
        /// the set the machine installs, which is why the instruments record that set beside the
        /// answer.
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
/// page whose file names a face and embeds none shows the machine's face rather than boxes, so the
/// picture is not machine-independent. The structure reader keeps a page's nearest `/Resources`
/// dictionary rather than the inherited set, so a page that inherits its resources renders without
/// them; a reading still extracts its pictures, because the engine carries the inheritance itself.
/// The page picture a reading writes is drawn with the same faces, so the two surfaces agree; a
/// character no face draws is drawn as the missing glyph, and naming it belongs to
/// [`crate::render`]'s answer, which reads every page's text.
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
    let answers = Arc::default();
    let picture = render_page_picture(page, long_side, max_scale, declared, &answers, &mut undrawn)
        .ok_or(RenderError::NoPixels)?;
    let (width, height) = picture.image.dimensions();
    Ok(Picture {
        width,
        height,
        rgba: picture.image.into_raw(),
    })
}

/// One page's picture: its pixels, the families it was drawn in, and the findings about its
/// drawing.
pub(crate) struct PagePicture {
    pub(crate) image: RgbaImage,
    /// The families the picture was drawn in, sorted: what a reading names when it delivers it.
    pub(crate) drawn: Vec<String>,
    /// What the drawing raised — a glyph it showed where the document stated several characters,
    /// text a bound of this reader's left out, and the missing-glyph boxes it drew — so a raster
    /// that lost text says so rather than dropping it in silence.
    pub(crate) findings: Vec<String>,
}

/// One page's picture: its visible area on white, scaled so its long side is `long_side` and never
/// enlarged past `max_scale`.
///
/// The picture is drawn with the faces the document embeds, the machine installs and the crate
/// carries — [`Faces::system`], the set [`crate::render`] draws a page with — so a page whose file
/// names a face and embeds none is drawn in the machine's face rather than in boxes. A composite
/// font the file does not embed is drawn one character at a time, in as many passes as the faces its
/// characters need; `declared` is what [`crate::font::pdf::prepare`] read of the file's own fonts.
/// The picture is not machine-independent, which is why a caller that records it records the
/// families beside it. `answers` is the document's shared record; the characters no face holds are
/// folded into `undrawn`.
pub(crate) fn render_page_picture(
    page: &Page<'_>,
    long_side: f32,
    max_scale: f32,
    declared: &crate::font::pdf::Facts,
    answers: &Arc<std::sync::Mutex<crate::font::pdf::Answers>>,
    undrawn: &mut crate::font::unicode::Undrawn,
) -> Option<PagePicture> {
    let faces = Arc::new(Faces::system().clone());
    let declared = Arc::new(declared.clone());
    let picture = crate::font::pdf::draw::page_picture(
        page, long_side, max_scale, &faces, &declared, answers, undrawn,
    );
    let drawn = |answers: &Arc<std::sync::Mutex<crate::font::pdf::Answers>>| {
        answers
            .lock()
            .map_or_default(|mut answers| answers.take_drawn())
    };
    let Some((image, findings)) = picture else {
        // A page that made no picture names no family: drop what it recorded rather than let the
        // next page's picture claim it.
        drawn(answers);
        return None;
    };
    Some(PagePicture {
        image,
        drawn: drawn(answers),
        findings,
    })
}

/// One page's pixels as an RGBA image, drawn with `fonts` for a face the file names and does not
/// embed.
///
/// The rule is the one [`render_page_picture`] states: the faces the document embeds, the machine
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
    warning_sink: Option<&WarningSinkFn>,
) -> Option<RgbaImage> {
    // `render_dimensions` clamps zero-area pages, so the long side is at least one and the scale
    // stays finite.
    let (width, height) = page.render_dimensions();
    let scale = (long_side / width.max(height)).min(max_scale);
    let mut settings = InterpreterSettings {
        font_resolver: Arc::clone(fonts),
        ..InterpreterSettings::default()
    };
    if let Some(sink) = warning_sink {
        settings.warning_sink = Arc::clone(sink);
    }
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
        /// The families a delivered page picture was drawn in: empty unless a picture was delivered.
        faces: Vec<String>,
    },
    /// A recognized format whose bytes could not be read (corrupt, or encrypted/password-
    /// protected). `reason` is user-facing and short.
    Unreadable { reason: String },
    /// A format this project does not convert.
    Unsupported,
}

impl DocOutcome {
    /// A reading whose page-text flag is whether it returned any text, and `all_page_text_lost`
    /// false.
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "the outcome owns the report, so the caller moves it rather than borrowing it"
    )]
    pub(crate) fn text(
        text: String,
        images: Vec<PathBuf>,
        notes: Vec<String>,
        unshown: Unshown,
    ) -> Self {
        let page_text = !text.is_empty();
        Self::Text {
            page_text,
            text,
            images,
            notes,
            unshown,
            all_page_text_lost: false,
            faces: Vec::new(),
        }
    }

    /// State whether the text is the document's own content rather than only its description or
    /// form list.
    pub(crate) fn with_page_text(mut self, value: bool) -> Self {
        if let Self::Text { page_text, .. } = &mut self {
            *page_text = value;
        }
        self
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
    // The raster of a page without text is drawn in the face the file names rather than in the
    // standard face its name resembles; [`crate::font::pdf::prepare`] states the rewrite and why the
    // reading names no faces per font.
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
    let entries = pdf.as_ref().map_or_default(page_tree::entries);
    ensure_out_dir(out_dir);
    // Where every picture of this reading goes.
    let place = OutputPlace { out_dir, input };
    let mut pages = read_pdf_pages(&reader, pdf.as_ref(), &entries, place, &declared);
    // The marks the pages carry (description, comments, form fields) are document content too:
    // the description leads, the page-named marks follow the pages, and none is gated on the
    // page text.
    let mut marks = pdf.as_ref().map_or_default(crate::reading::marks::read);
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
    // What a rasterised page's picture raised: the face sentences the document's answers state, the
    // findings about what the pictures drew, and the characters no face holds.
    notes.extend(picture_lines(&mut pages, &declared));
    notes.extend(page_picture_notes(&pages.pictured_pages));
    notes.extend(form_cap_notes(&pages.capped_form_pages));
    // The description is the document's own statement about itself, so it leads the reading.
    let mut blocks = pages.blocks;
    if let Some(description) = marks.description.take() {
        blocks.insert(0, description);
    }
    if let Some(block) = crate::reading::pictures::block(&pages.statements) {
        blocks.push(block);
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

/// What a rasterised page's pictures raised, once for the document: the reader's own limits and the
/// face sentences the document's `answers` state — both through
/// [`crate::font::pdf::Answers::lines`] — then the findings about what the pictures drew, and one
/// line counting the characters no face holds where the document states them.
///
/// A reading that delivered no picture carries no face sentence: a document whose text was copied
/// out as text was never drawn in any face. Each list is distinct — a cause every page raises is one
/// note — and each is bounded at `report_names_max` with the rest counted, so a file of many pages
/// cannot grow the reading's notes without bound.
fn picture_lines(pages: &mut PdfPageReading, declared: &crate::font::pdf::Facts) -> Vec<String> {
    let max = crate::vocabulary::vocabulary().render.report_names_max;
    let mut lines = if pages.pictured {
        pages
            .answers
            .lock()
            .map_or_default(|answers| answers.lines(declared))
    } else {
        Vec::new()
    };
    let notes = once_each(std::mem::take(&mut pages.notes));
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
    /// The families the delivered page pictures were drawn in: empty when no picture was delivered.
    faces: std::collections::BTreeSet<String>,
    /// Whether any page picture was delivered: the face sentences and the families the reading
    /// names belong to pictures it holds.
    pictured: bool,
    /// What a page's picture raised: a glyph it drew where the document stated several characters,
    /// what the plan could not draw, and the missing-glyph boxes it drew. The face sentences the
    /// document's `answers` state are added once for the document by [`picture_lines`].
    notes: Vec<String>,
    /// The characters no face holds where the document states them, kept distinct across the
    /// document so the reading can state once how many there are.
    undrawn: crate::font::unicode::Undrawn,
    /// The place statements for the embedded pictures delivered from pages delivered as text.
    statements: Vec<String>,
    /// The pages delivered as a picture rather than as text.
    pictured_pages: Vec<usize>,
    /// The pages whose form walk stopped at the visit cap.
    capped_form_pages: Vec<usize>,
    /// What the set answered for the faces the file names, shared across pages so a name answered
    /// on one page is not named absent on another.
    answers: Arc<std::sync::Mutex<crate::font::pdf::Answers>>,
}

/// One page-by-page pass over `pdf`: each page's text, and a raster of every page without text.
fn read_pdf_pages(
    reader: &PdfTextReader,
    pdf: Option<&Pdf>,
    entries: &[PageEntry<'_>],
    place: OutputPlace<'_>,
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
        undrawn: crate::font::unicode::Undrawn::default(),
        statements: Vec::new(),
        pictured_pages: Vec::new(),
        capped_form_pages: Vec::new(),
        unaligned: false,
        unread: UnreadablePages {
            total: page_count,
            ..UnreadablePages::default()
        },
        faces: std::collections::BTreeSet::new(),
        pictured: false,
        answers: Arc::default(),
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
            let mut delivery = PdfDelivery {
                page_number,
                place,
                written: &mut written,
                images: &mut reading.images,
                skipped: &mut reading.skipped,
                notes: &mut reading.notes,
                statements: &mut reading.statements,
                capped_form_pages: &mut reading.capped_form_pages,
                slot: 0,
                position: 0,
            };
            write_embedded_images(page, inherited, &mut delivery);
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

/// The one sentence a reading states for the pages it delivered as pictures: a single page is
/// named on its own, several collapse to their bounded page list.
fn page_picture_notes(pages: &[usize]) -> Vec<String> {
    if pages.is_empty() {
        return Vec::new();
    }
    if pages.len() == 1 {
        return vec![note("note_page_picture", &[("n", &pages[0].to_string())])];
    }
    vec![note("note_pages_picture", &[("pages", &page_list(pages))])]
}

/// The one sentence naming the pages whose form walk stopped at the visit cap.
fn form_cap_notes(pages: &[usize]) -> Vec<String> {
    if pages.is_empty() {
        return Vec::new();
    }
    let max = crate::vocabulary::vocabulary().reading.form_visits_max;
    vec![note(
        "note_pdf_form_visits_capped",
        &[("pages", &page_list(pages)), ("max", &max.to_string())],
    )]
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

impl From<crate::picture::DecodeError> for SkipReason {
    fn from(reason: crate::picture::DecodeError) -> Self {
        match reason {
            crate::picture::DecodeError::Oversized => Self::Oversized,
            crate::picture::DecodeError::Unsupported => Self::Unsupported,
            crate::picture::DecodeError::Failed => Self::Failed,
        }
    }
}

/// The images already written for the document, keyed by the visible result a page paints: one
/// producer shows one image on many pages, and a page that clips it differently is a different
/// picture. The stored name lets a later placement name the file it shares.
#[derive(Default)]
struct WrittenImages {
    files: HashMap<PdfImageKey, String>,
    /// The pictures already refused once, so a later page sharing the same image does not count
    /// the same refusal again.
    skipped: HashSet<PdfImageKey>,
    /// Crop-forced decodes performed so far, bounded by `reading.crop_decode_max`.
    crop_decodes: usize,
    /// The delivered files already named as uncropped when the crop decode limit was reached.
    crop_failed_noted: HashSet<String>,
    next_unique: usize,
}

/// The identity of one delivered PDF picture: its image object, the visible part it was painted
/// with, and whether the page named it without drawing it. Inline and direct images carry a unique
/// slot because they have no object identity to share.
#[derive(Clone, Hash, PartialEq, Eq)]
struct PdfImageKey {
    id: Option<ObjectIdentifier>,
    crop: Option<[u64; 4]>,
    clipped: bool,
    not_drawn: bool,
    unique: usize,
}

/// One image a page's content stream paints, with the visible part it paints and whether it is
/// clipped.
struct PdfPaint<'a> {
    source: PaintSource<'a>,
    crop: Option<[f64; 4]>,
    clipped: bool,
    object_id: Option<ObjectIdentifier>,
    not_drawn: bool,
}

enum PaintSource<'a> {
    Image(Stream<'a>),
    Inline(Result<InlineImage, SkipReason>),
}

/// One inline image's pixels: a lone DCT stream kept as its JPEG bytes, otherwise the decoded
/// raster waiting for the visible part and one encode.
enum InlineImage {
    Jpeg(Vec<u8>),
    Raster(RgbImage),
}

/// One graphics state while walking a page's content stream.
#[derive(Clone, Copy)]
struct PdfState {
    ctm: [f64; 6],
    clip: (f64, f64, f64, f64),
}

impl PdfState {
    fn identity(clip: (f64, f64, f64, f64)) -> Self {
        Self {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            clip,
        }
    }
}

/// One painted form XObject at one graphics state: a form reached twice at the same state paints
/// the same visible result and is walked once.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PaintedForm {
    id: ObjectIdentifier,
    ctm: [u64; 6],
    clip: [u64; 4],
}

impl PaintedForm {
    fn new(id: ObjectIdentifier, state: &PdfState) -> Self {
        let (x0, y0, x1, y1) = state.clip;
        Self {
            id,
            ctm: state.ctm.map(f64::to_bits),
            clip: [x0.to_bits(), y0.to_bits(), x1.to_bits(), y1.to_bits()],
        }
    }
}

/// The forms one page's content walk has entered: painted states are deduplicated, forms already
/// painted are not walked again as unpainted, and the visit count is bounded per page.
struct FormWalk {
    painted_states: HashSet<PaintedForm>,
    painted_ids: HashSet<ObjectIdentifier>,
    unpainted_ids: HashSet<ObjectIdentifier>,
    path: Vec<ObjectIdentifier>,
    visits: usize,
    max_visits: usize,
    /// Painted forms the visit cap stopped the walk from entering, and whether one of them had no
    /// object id to name it by. Images under these forms are not falsely stated as not drawn.
    skipped_painted_forms: HashSet<ObjectIdentifier>,
    skipped_painted_unknown: bool,
    truncated: bool,
}

impl FormWalk {
    fn new() -> Self {
        Self {
            painted_states: HashSet::new(),
            painted_ids: HashSet::new(),
            unpainted_ids: HashSet::new(),
            path: Vec::new(),
            visits: 0,
            max_visits: crate::vocabulary::vocabulary().reading.form_visits_max,
            skipped_painted_forms: HashSet::new(),
            skipped_painted_unknown: false,
            truncated: false,
        }
    }

    /// Record that the visit cap stopped the walk before `id` was entered; `painted` says whether
    /// the skipped form was reached through the page's painted walk.
    fn skip_form(&mut self, id: Option<ObjectIdentifier>, painted: bool) {
        self.truncated = true;
        if painted {
            if let Some(id) = id {
                self.skipped_painted_forms.insert(id);
            } else {
                self.skipped_painted_unknown = true;
            }
        }
    }
}

/// One content walk's shared inputs: the visible page area and the sinks it records into.
struct ContentWalk<'a, 'w> {
    visible: (f64, f64, f64, f64),
    events: &'w mut Vec<PdfPaint<'a>>,
    walk: &'w mut FormWalk,
}

/// The page's picture delivery state: the next file slot, the next place position, and the
/// document's written images and report sinks.
struct PdfDelivery<'s, 'p> {
    page_number: usize,
    place: OutputPlace<'p>,
    written: &'s mut WrittenImages,
    images: &'s mut Vec<PathBuf>,
    skipped: &'s mut SkippedImages,
    notes: &'s mut Vec<String>,
    statements: &'s mut Vec<String>,
    capped_form_pages: &'s mut Vec<usize>,
    slot: usize,
    position: usize,
}

impl PdfDelivery<'_, '_> {
    /// Write one painted or unpainted image, share an already-written file with the same visible
    /// result, and append its place statement.
    fn deliver(&mut self, event: &PdfPaint<'_>) {
        let unique = if event.object_id.is_some() {
            0
        } else {
            self.written.next_unique += 1;
            self.written.next_unique
        };
        let exact = PdfImageKey {
            id: event.object_id,
            crop: event.crop.map(|crop| crop.map(f64::to_bits)),
            clipped: event.clipped,
            not_drawn: event.not_drawn,
            unique,
        };
        if let Some(name) = self.written.files.get(&exact) {
            let name = name.clone();
            self.record(&name, event.clipped, event.not_drawn);
            return;
        }
        let max = crate::vocabulary::vocabulary().reading.crop_decode_max;
        let capped = event.clipped && event.crop.is_some() && self.written.crop_decodes >= max;
        let exact_skipped = self.written.skipped.contains(&exact);
        let mut key = exact;
        if capped {
            key.crop = None;
            key.clipped = false;
        }
        let clipped = event.clipped && !capped;
        let crop = if capped { None } else { event.crop };
        if exact_skipped || (capped && self.written.skipped.contains(&key)) {
            return;
        }
        let existing = capped
            .then(|| self.written.files.get(&key).cloned())
            .flatten();
        let name = if let Some(name) = existing {
            name
        } else {
            if clipped && crop.is_some() {
                self.written.crop_decodes += 1;
            }
            let jpeg = match &event.source {
                PaintSource::Image(stream) => {
                    if clipped && crop.is_some() {
                        embedded_image_cropped(stream, crop)
                    } else {
                        embedded_image_jpeg(stream)
                    }
                }
                PaintSource::Inline(image) => match image {
                    Ok(InlineImage::Jpeg(jpeg)) if clipped && crop.is_some() => {
                        crop_jpeg(jpeg, crop.unwrap_or_default())
                    }
                    Ok(InlineImage::Jpeg(jpeg)) => Ok(jpeg.clone()),
                    Ok(InlineImage::Raster(raster)) => {
                        let cropped = if clipped && crop.is_some() {
                            crop_rgb(raster, crop.unwrap_or_default())
                        } else {
                            None
                        };
                        encode_jpeg(cropped.as_ref().unwrap_or(raster))
                            .map_err(|()| SkipReason::Failed)
                    }
                    Err(reason) => Err(*reason),
                },
            };
            let jpeg = match jpeg {
                Ok(jpeg) => jpeg,
                Err(reason) => {
                    self.written.skipped.insert(key.clone());
                    self.skipped.add(reason);
                    return;
                }
            };
            match write_pdf_jpeg(
                jpeg,
                self.page_number,
                &mut self.slot,
                self.place,
                self.images,
            ) {
                Ok(name) => name,
                Err(reason) => {
                    self.written.skipped.insert(key.clone());
                    self.skipped.add(reason);
                    return;
                }
            }
        };
        self.written
            .files
            .entry(key)
            .or_insert_with(|| name.clone());
        if capped && self.written.crop_failed_noted.insert(name.clone()) {
            self.notes.push(note(
                "note_crop_decode_capped",
                &[("name", &name), ("max", &max.to_string())],
            ));
        }
        self.record(&name, clipped, event.not_drawn);
    }

    /// Append one place statement, advancing the page's place position.
    fn record(&mut self, name: &str, clipped: bool, not_drawn: bool) {
        self.position += 1;
        let mut placement = crate::reading::pictures::Placement::new(
            name.to_owned(),
            crate::reading::pictures::Place::Page {
                page: self.page_number,
                position: self.position,
            },
        );
        placement.clipped = clipped;
        placement.not_drawn = not_drawn;
        self.statements
            .push(crate::reading::pictures::statement_line(name, &placement));
    }
}

/// Write every image in scope for `page` — the images its content stream paints, in paint order,
/// each cropped to the visible part it shows and stated as clipped where it is, plus the images
/// its resources name and never paint, stated as not drawn — into `place`'s directory as
/// `page_<n>_img_<k>.jpg`. `inherited` is the `/Resources` chain the page tree gives the page, most
/// specific first.
fn write_embedded_images(
    page: &Page<'_>,
    inherited: &[Dict<'_>],
    delivery: &mut PdfDelivery<'_, '_>,
) {
    let (image_streams, form_streams) = page_image_streams(page, inherited);
    let crop_box = page.intersected_crop_box();
    let visible = (crop_box.x0, crop_box.y0, crop_box.x1, crop_box.y1);
    let resources = page_x_objects_named(page, inherited);
    let mut events = Vec::new();
    let mut walk = FormWalk::new();
    if let Some(content) = page.page_stream() {
        let mut sink = ContentWalk {
            visible,
            events: &mut events,
            walk: &mut walk,
        };
        walk_pdf_content(
            content,
            &resources,
            PdfState::identity(visible),
            0,
            false,
            &mut sink,
        );
    }
    // An image painted through a form is painted; an inline image in a form the page never paints
    // is still collected, stated as not drawn.
    for form in &form_streams {
        let id = form.dict().obj_id();
        if let Some(id) = id
            && (walk.painted_ids.contains(&id) || walk.unpainted_ids.contains(&id))
        {
            continue;
        }
        if walk.visits >= walk.max_visits {
            walk.skip_form(id, false);
            break;
        }
        if let Some(id) = id {
            walk.unpainted_ids.insert(id);
        }
        let Ok(form_content) = form.decoded() else {
            continue;
        };
        walk.visits += 1;
        let form_resources = form_x_objects_named(form);
        let mut sink = ContentWalk {
            visible,
            events: &mut events,
            walk: &mut walk,
        };
        walk_pdf_content(
            &form_content,
            &form_resources,
            PdfState::identity(visible),
            0,
            true,
            &mut sink,
        );
    }
    if walk.truncated {
        delivery.capped_form_pages.push(delivery.page_number);
    }
    let skipped_images = images_under_skipped_forms(&form_streams, &walk);
    let mut handled_ids: HashSet<ObjectIdentifier> = HashSet::new();
    let mut handled_streams: Vec<Stream<'_>> = Vec::new();
    for event in events {
        if let Some(id) = event.object_id {
            handled_ids.insert(id);
        } else if let PaintSource::Image(stream) = &event.source {
            handled_streams.push(stream.clone());
        }
        delivery.deliver(&event);
    }
    for stream in image_streams {
        let id = stream.dict().obj_id();
        if id.is_some_and(|id| handled_ids.contains(&id)) {
            continue;
        }
        if id.is_none() && handled_streams.contains(&stream) {
            continue;
        }
        let skipped = match id {
            Some(id) => skipped_images
                .iter()
                .any(|image| image.dict().obj_id() == Some(id)),
            None => skipped_images.contains(&stream),
        };
        let event = PdfPaint {
            source: PaintSource::Image(stream.clone()),
            crop: None,
            clipped: false,
            object_id: id,
            not_drawn: !walk.skipped_painted_unknown && !skipped,
        };
        delivery.deliver(&event);
    }
}

/// The image XObjects reachable through the painted forms the visit cap stopped the walk from
/// entering.
fn images_under_skipped_forms<'a>(forms: &[Stream<'a>], walk: &FormWalk) -> Vec<Stream<'a>> {
    let roots = forms
        .iter()
        .filter(|form| {
            form.dict()
                .obj_id()
                .is_some_and(|id| walk.skipped_painted_forms.contains(&id))
        })
        .cloned();
    reachable_x_objects(roots).0
}

/// Write one JPEG as `page_<n>_img_<k>.jpg`, advancing `slot`; a name that resolves to the file
/// being read is suffixed, so a reading never overwrites its input. The delivered file's base name
/// is returned for the place statement.
fn write_pdf_jpeg(
    jpeg: Vec<u8>,
    page_number: usize,
    slot: &mut usize,
    place: OutputPlace<'_>,
    images: &mut Vec<PathBuf>,
) -> Result<String, SkipReason> {
    let name = format!("page_{page_number}_img_{slot}.jpg");
    *slot += 1;
    let Some(path) = name_avoiding_input(place.out_dir, &name, place.input) else {
        return Err(SkipReason::Failed);
    };
    match std::fs::write(&path, jpeg) {
        Ok(()) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or(name);
            images.push(path);
            Ok(name)
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "document: failed to write embedded PDF image");
            Err(SkipReason::Failed)
        }
    }
}

/// Walk one content stream, recording each image it paints in paint order with the visible part the
/// current transform and clip give it. A form XObject it paints is walked through with the form's
/// matrix and resources, so an image painted through a form is painted by the page.
#[expect(
    clippy::too_many_lines,
    reason = "the content walk's graphics state, visible area and event sink"
)]
fn walk_pdf_content<'a>(
    content: &[u8],
    resources: &[(Name<'a>, Stream<'a>)],
    state: PdfState,
    depth: usize,
    unpainted: bool,
    sink: &mut ContentWalk<'a, '_>,
) {
    let max_depth = crate::vocabulary::vocabulary().reading.form_depth_max;
    if depth > max_depth {
        return;
    }
    let mut ctm = state.ctm;
    let mut clip = state.clip;
    let mut stack: Vec<PdfState> = Vec::new();
    let mut path: Option<(f64, f64, f64, f64)> = None;
    let mut pending_clip: Option<(f64, f64, f64, f64)> = None;
    let mut operations = TypedIter::new(content);
    while let Some(operation) = operations.next() {
        match operation {
            TypedInstruction::SaveState(_) => stack.push(PdfState { ctm, clip }),
            TypedInstruction::RestoreState(_) => {
                if let Some(saved) = stack.pop() {
                    ctm = saved.ctm;
                    clip = saved.clip;
                }
            }
            TypedInstruction::Transform(transform) => {
                let matrix = [
                    transform.0.as_f64(),
                    transform.1.as_f64(),
                    transform.2.as_f64(),
                    transform.3.as_f64(),
                    transform.4.as_f64(),
                    transform.5.as_f64(),
                ];
                ctm = concat_matrix(ctm, matrix);
            }
            TypedInstruction::MoveTo(point) => {
                add_path_point(
                    &mut path,
                    apply_matrix(ctm, point.0.as_f64(), point.1.as_f64()),
                );
            }
            TypedInstruction::LineTo(point) => {
                add_path_point(
                    &mut path,
                    apply_matrix(ctm, point.0.as_f64(), point.1.as_f64()),
                );
            }
            TypedInstruction::CubicTo(curve) => {
                for (x, y) in [(curve.0, curve.1), (curve.2, curve.3), (curve.4, curve.5)] {
                    add_path_point(&mut path, apply_matrix(ctm, x.as_f64(), y.as_f64()));
                }
            }
            TypedInstruction::CubicStartTo(curve) => {
                for (x, y) in [(curve.0, curve.1), (curve.2, curve.3)] {
                    add_path_point(&mut path, apply_matrix(ctm, x.as_f64(), y.as_f64()));
                }
            }
            TypedInstruction::CubicEndTo(curve) => {
                for (x, y) in [(curve.0, curve.1), (curve.2, curve.3)] {
                    add_path_point(&mut path, apply_matrix(ctm, x.as_f64(), y.as_f64()));
                }
            }
            TypedInstruction::RectPath(rect) => {
                let x = rect.0.as_f64();
                let y = rect.1.as_f64();
                let w = rect.2.as_f64();
                let h = rect.3.as_f64();
                for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                    add_path_point(&mut path, apply_matrix(ctm, px, py));
                }
            }
            TypedInstruction::ClipNonZero(_) | TypedInstruction::ClipEvenOdd(_) => {
                pending_clip = path;
            }
            TypedInstruction::StrokePath(_)
            | TypedInstruction::CloseAndStrokePath(_)
            | TypedInstruction::FillPathNonZero(_)
            | TypedInstruction::FillPathNonZeroCompatibility(_)
            | TypedInstruction::FillPathEvenOdd(_)
            | TypedInstruction::FillAndStrokeNonZero(_)
            | TypedInstruction::FillAndStrokeEvenOdd(_)
            | TypedInstruction::CloseFillAndStrokeNonZero(_)
            | TypedInstruction::CloseFillAndStrokeEvenOdd(_)
            | TypedInstruction::EndPath(_) => {
                if let Some(bbox) = pending_clip.take() {
                    clip = intersect_rect(clip, bbox).unwrap_or((0.0, 0.0, 0.0, 0.0));
                }
                path = None;
            }
            TypedInstruction::XObject(xobject) => {
                let name = xobject.0;
                let Some((_, stream)) = resources
                    .iter()
                    .find(|(resource, _)| resource.as_ref() == name.as_ref())
                else {
                    continue;
                };
                match x_object_subtype(stream) {
                    XObjectSubtype::Image => {
                        if !unpainted {
                            let (crop, clipped, outside) = visible_part(ctm, sink.visible, clip);
                            sink.events.push(PdfPaint {
                                source: PaintSource::Image(stream.clone()),
                                crop,
                                clipped,
                                object_id: stream.dict().obj_id(),
                                not_drawn: outside,
                            });
                        }
                    }
                    XObjectSubtype::Form => {
                        if depth >= max_depth {
                            continue;
                        }
                        let id = stream.dict().obj_id();
                        if unpainted {
                            if let Some(id) = id
                                && (sink.walk.painted_ids.contains(&id)
                                    || !sink.walk.unpainted_ids.insert(id))
                            {
                                continue;
                            }
                        } else if let Some(id) = id {
                            sink.walk.painted_ids.insert(id);
                        }
                        if id.is_some_and(|id| sink.walk.path.contains(&id)) {
                            continue;
                        }
                        let form_state = PdfState {
                            ctm: concat_matrix(ctm, form_matrix(stream)),
                            clip,
                        };
                        if !unpainted
                            && let Some(id) = id
                            && !sink
                                .walk
                                .painted_states
                                .insert(PaintedForm::new(id, &form_state))
                        {
                            continue;
                        }
                        if sink.walk.visits >= sink.walk.max_visits {
                            sink.walk.skip_form(id, !unpainted);
                            continue;
                        }
                        let Ok(form_content) = stream.decoded() else {
                            continue;
                        };
                        if let Some(id) = id {
                            sink.walk.path.push(id);
                        }
                        sink.walk.visits += 1;
                        let form_resources = form_x_objects_named(stream);
                        walk_pdf_content(
                            &form_content,
                            &form_resources,
                            form_state,
                            depth + 1,
                            unpainted,
                            sink,
                        );
                        if id.is_some() {
                            sink.walk.path.pop();
                        }
                    }
                    XObjectSubtype::Other => {}
                }
            }
            TypedInstruction::InlineImage(image) => {
                let (crop, clipped, outside) = if unpainted {
                    (None, false, true)
                } else {
                    visible_part(ctm, sink.visible, clip)
                };
                let jpeg = embedded_inline_image(image.0);
                sink.events.push(PdfPaint {
                    source: PaintSource::Inline(jpeg),
                    crop,
                    clipped,
                    object_id: None,
                    not_drawn: unpainted || outside,
                });
            }
            _ => {}
        }
    }
}

/// The matrix a form XObject states, or the identity when it states none.
fn form_matrix(form: &Stream<'_>) -> [f64; 6] {
    let Some(array) = form.dict().get::<Array<'_>>(b"Matrix") else {
        return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    };
    let mut matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for (index, number) in array
        .iter::<hayro_current::hayro_syntax::object::Number>()
        .take(6)
        .enumerate()
    {
        matrix[index] = number.as_f64();
    }
    matrix
}

/// Concatenate `matrix` onto `ctm` as PDF's `cm` does: a point is transformed by `matrix` and then
/// by `ctm`.
#[expect(
    clippy::many_single_char_names,
    reason = "PDF affine matrix entries are conventionally named a through f"
)]
fn concat_matrix(ctm: [f64; 6], matrix: [f64; 6]) -> [f64; 6] {
    let [a1, b1, c1, d1, e1, f1] = ctm;
    let [a, b, c, d, e, f] = matrix;
    [
        a1 * a + c1 * b,
        b1 * a + d1 * b,
        a1 * c + c1 * d,
        b1 * c + d1 * d,
        a1 * e + c1 * f + e1,
        b1 * e + d1 * f + f1,
    ]
}

/// One point transformed by a matrix.
#[expect(
    clippy::many_single_char_names,
    reason = "PDF affine matrix entries are conventionally named a through f"
)]
fn apply_matrix(ctm: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    let [a, b, c, d, e, f] = ctm;
    (a * x + c * y + e, b * x + d * y + f)
}

/// The inverse of a matrix, or `None` when it is degenerate.
#[expect(
    clippy::many_single_char_names,
    reason = "PDF affine matrix entries are conventionally named a through f"
)]
fn invert_matrix(ctm: [f64; 6]) -> Option<[f64; 6]> {
    let [a, b, c, d, e, f] = ctm;
    let determinant = a * d - b * c;
    if determinant.abs() < f64::EPSILON {
        return None;
    }
    Some([
        d / determinant,
        -b / determinant,
        -c / determinant,
        a / determinant,
        (c * f - d * e) / determinant,
        (b * e - a * f) / determinant,
    ])
}

fn add_path_point(path: &mut Option<(f64, f64, f64, f64)>, (x, y): (f64, f64)) {
    *path = Some(match *path {
        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        None => (x, y, x, y),
    });
}

fn intersect_rect(
    a: (f64, f64, f64, f64),
    b: (f64, f64, f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let rect = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    (rect.2 > rect.0 && rect.3 > rect.1).then_some(rect)
}

/// What the visible page area and clip leave of an image painted through `ctm`.
enum VisiblePart {
    /// The whole image is visible.
    Whole,
    /// Only this crop of the image is visible.
    Clipped([f64; 4]),
    /// The page shows none of the image.
    Outside,
}

/// The visible part of an image painted through `ctm` inside `visible` and the current `clip`.
fn visible_crop(
    ctm: [f64; 6],
    visible: (f64, f64, f64, f64),
    clip: (f64, f64, f64, f64),
) -> VisiblePart {
    let corners = [
        apply_matrix(ctm, 0.0, 0.0),
        apply_matrix(ctm, 1.0, 0.0),
        apply_matrix(ctm, 0.0, 1.0),
        apply_matrix(ctm, 1.0, 1.0),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (x, y) in corners {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let Some(rect) = intersect_rect(visible, clip) else {
        return VisiblePart::Outside;
    };
    let slack = 1e-6;
    if min_x >= rect.0 - slack
        && max_x <= rect.2 + slack
        && min_y >= rect.1 - slack
        && max_y <= rect.3 + slack
    {
        return VisiblePart::Whole;
    }
    let Some(inverse) = invert_matrix(ctm) else {
        return VisiblePart::Outside;
    };
    let ix0 = min_x.max(rect.0);
    let iy0 = min_y.max(rect.1);
    let ix1 = max_x.min(rect.2);
    let iy1 = max_y.min(rect.3);
    if ix1 <= ix0 || iy1 <= iy0 {
        return VisiblePart::Outside;
    }
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for (x, y) in [(ix0, iy0), (ix1, iy0), (ix0, iy1), (ix1, iy1)] {
        let (u, v) = apply_matrix(inverse, x, y);
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
    }
    let left = u_min.clamp(0.0, 1.0);
    let right = (1.0 - u_max).clamp(0.0, 1.0);
    let top = (1.0 - v_max).clamp(0.0, 1.0);
    let bottom = v_min.clamp(0.0, 1.0);
    if left < slack && right < slack && top < slack && bottom < slack {
        return VisiblePart::Whole;
    }
    VisiblePart::Clipped([left, top, right, bottom])
}

/// The crop, clipping flag and outside flag for one painted image.
fn visible_part(
    ctm: [f64; 6],
    visible: (f64, f64, f64, f64),
    clip: (f64, f64, f64, f64),
) -> (Option<[f64; 4]>, bool, bool) {
    match visible_crop(ctm, visible, clip) {
        VisiblePart::Whole => (None, false, false),
        VisiblePart::Clipped(crop) => (Some(crop), true, false),
        VisiblePart::Outside => (None, false, true),
    }
}

/// The `(image XObjects, form XObjects)` in scope for `page`: those its own resources and the
/// inherited page-tree resources name, plus those inside any form reachable from either — a
/// form is a container the page paints through, so its images are the page's images.
fn page_image_streams<'a>(
    page: &Page<'a>,
    inherited: &[Dict<'a>],
) -> (Vec<Stream<'a>>, Vec<Stream<'a>>) {
    reachable_x_objects(
        page_x_objects_named(page, inherited)
            .into_iter()
            .map(|(_, stream)| stream),
    )
}

/// The image and form XObjects reachable from `roots`: a form reached down more than one path is
/// entered once, which also bounds the walk.
fn reachable_x_objects<'a>(
    roots: impl IntoIterator<Item = Stream<'a>>,
) -> (Vec<Stream<'a>>, Vec<Stream<'a>>) {
    let mut images = Vec::new();
    let mut forms = Vec::new();
    let mut visited: HashSet<ObjectIdentifier> = HashSet::new();
    let mut pending: VecDeque<Stream<'a>> = roots.into_iter().collect();
    while let Some(stream) = pending.pop_front() {
        if let Some(id) = stream.dict().obj_id()
            && !visited.insert(id)
        {
            continue;
        }
        match x_object_subtype(&stream) {
            XObjectSubtype::Image => images.push(stream),
            XObjectSubtype::Form => {
                pending.extend(
                    form_x_objects_named(&stream)
                        .into_iter()
                        .map(|(_, stream)| stream),
                );
                forms.push(stream);
            }
            XObjectSubtype::Other => {}
        }
    }
    (images, forms)
}

/// The named XObjects in scope for `page`: the page's own resources first, then the `/Resources`
/// dictionaries it inherits from its ancestors — the structure reader keeps only the nearest, so
/// the inheritance is carried here. A name defined twice is taken from the most specific
/// definition.
fn page_x_objects_named<'a>(
    page: &Page<'a>,
    inherited: &[Dict<'a>],
) -> Vec<(Name<'a>, Stream<'a>)> {
    let mut seen: HashSet<Name<'a>> = HashSet::new();
    let mut streams = Vec::new();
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
                streams.push((name, stream));
            }
        }
    }
    streams
}

/// The named XObjects a form XObject's own resources name.
fn form_x_objects_named<'a>(form: &Stream<'a>) -> Vec<(Name<'a>, Stream<'a>)> {
    let Some(x_objects) = form
        .dict()
        .get::<Dict<'a>>(b"Resources")
        .and_then(|resources| resources.get::<Dict<'a>>(b"XObject"))
    else {
        return Vec::new();
    };
    x_objects
        .keys()
        .filter_map(|name| {
            x_objects
                .get::<Stream<'a>>(&name)
                .map(|stream| (name, stream))
        })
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
    declared_image_size(dict)?;
    // Checked before the colour space and bit depth: a JPEG whose dictionary misnames either is
    // still a complete JPEG.
    if is_lone_dct(dict) {
        return Ok(stream.raw_data().into_owned());
    }
    let raster = embedded_image_raster(stream)?;
    encode_jpeg(&raster).map_err(|()| SkipReason::Failed)
}

/// One inline image's pixels, keeping a lone JPEG as its bytes and decoding anything else once so
/// the visible part and the final encode happen at delivery.
fn embedded_inline_image(stream: &Stream<'_>) -> Result<InlineImage, SkipReason> {
    let dict = stream.dict();
    declared_image_size(dict)?;
    if is_lone_dct(dict) {
        return Ok(InlineImage::Jpeg(stream.raw_data().into_owned()));
    }
    let raster = embedded_image_raster(stream)?;
    Ok(InlineImage::Raster(raster))
}

/// The JPEG bytes of one image with its visible part applied: the decoded raster is cropped to the
/// part the page shows and encoded back.
fn embedded_image_cropped(
    stream: &Stream<'_>,
    crop: Option<[f64; 4]>,
) -> Result<Vec<u8>, SkipReason> {
    let Some(crop) = crop else {
        return embedded_image_jpeg(stream);
    };
    let raster = embedded_image_raster(stream)?;
    let raster = crop_rgb(&raster, crop).unwrap_or(raster);
    encode_jpeg(&raster).map_err(|()| SkipReason::Failed)
}

/// Crop a decoded RGB image to the fractions `left, top, right, bottom` removed from its sides.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the clamped fractions map to pixel counts bounded by the image's own dimensions"
)]
fn crop_rgb(image: &RgbImage, crop: [f64; 4]) -> Option<RgbImage> {
    let (x0, y0, x1, y1) =
        crate::reading::pictures::crop_rect(image.width(), image.height(), crop, false)?;
    Some(
        image::imageops::crop_imm(
            image,
            x0 as u32,
            y0 as u32,
            (x1 - x0) as u32,
            (y1 - y0) as u32,
        )
        .to_image(),
    )
}

/// Crop a lone-DCT inline JPEG to the fractions `left, top, right, bottom` removed from its sides.
fn crop_jpeg(jpeg: &[u8], crop: [f64; 4]) -> Result<Vec<u8>, SkipReason> {
    let decoded = crate::picture::decode(jpeg).map_err(SkipReason::from)?;
    let raster = image::DynamicImage::ImageRgba8(decoded.image).to_rgb8();
    let raster = crop_rgb(&raster, crop).unwrap_or(raster);
    encode_jpeg(&raster).map_err(|()| SkipReason::Failed)
}

/// The declared width and height of an image, bounded before any decode.
fn declared_image_size(dict: &Dict<'_>) -> Result<(u32, u32), SkipReason> {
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
    Ok((width, height))
}

/// Decode one image into an 8-bit RGB raster within the reading's decode envelope.
fn embedded_image_raster(stream: &Stream<'_>) -> Result<RgbImage, SkipReason> {
    let dict = stream.dict();
    let (width, height) = declared_image_size(dict)?;
    if is_lone_dct(dict) {
        let raw = stream.raw_data();
        let decoded = crate::picture::decode(&raw).map_err(SkipReason::from)?;
        return Ok(image::DynamicImage::ImageRgba8(decoded.image).to_rgb8());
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
    samples_to_raster(&shape, &decoded.data).ok_or(SkipReason::Failed)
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
        .map_or_default(|decode| decode.iter::<(f32, f32)>().collect());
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
/// the path onto its `images`, the families the picture was drawn in onto its `faces`, what the
/// picture could not draw onto its `notes`, and the characters no face holds into its `undrawn`,
/// saying whether the page ended up among them: `false` for a page the page tree has no entry for,
/// for one whose raster could not be built, and for one with no free name left. A name that resolves
/// to the file being read is suffixed instead, so the reading never overwrites its input.
fn rasterize_page(
    page: Option<&Page<'_>>,
    page_number: usize,
    place: OutputPlace<'_>,
    reading: &mut PdfPageReading,
    declared: &crate::font::pdf::Facts,
) -> bool {
    let Some(page) = page else {
        return false;
    };
    let Some(PagePicture {
        image,
        drawn,
        findings,
    }) = render_page_picture(
        page,
        raster_long_side_px(),
        raster_max_scale(),
        declared,
        &reading.answers,
        &mut reading.undrawn,
    )
    else {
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
                    reading.pictured = true;
                    reading.notes.extend(findings);
                    reading.pictured_pages.push(page_number);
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
struct OutputPlace<'a> {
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

/// The name a delivered picture takes: `file_name` unchanged when its extension already names
/// `format`, otherwise the same stem with `format`'s extension. A decoded picture is delivered as
/// PNG, so its name ends `.png`.
pub(crate) fn delivered_picture_name(file_name: &str, format: crate::picture::Format) -> String {
    if crate::picture::Format::of_name(file_name) == Some(format) {
        file_name.to_owned()
    } else {
        Path::new(file_name)
            .with_extension(format.extension())
            .to_string_lossy()
            .into_owned()
    }
}

/// Deliver one embedded picture by its bytes: a verbatim raster under its own name, a decodable
/// one decoded and written as PNG, and every other kind counted by [`ooxml::count_media`].
pub(crate) fn deliver_picture(
    out_dir: &Path,
    file_name: &str,
    data: &[u8],
    next_suffix: &mut HashMap<String, u32>,
    skipped: &mut SkippedImages,
    unshown: &mut Unshown,
    notes: &mut Vec<String>,
) -> Option<PathBuf> {
    match crate::picture::sniff(data).kind() {
        crate::picture::Kind::Raster(format) if format.verbatim() => {
            ensure_out_dir(out_dir);
            // A verbatim picture's bytes are delivered as they stand; a header this crate cannot
            // read dimensions from is no reason to withhold the part's own bytes.
            if let Err(crate::picture::DecodeError::Oversized) =
                crate::picture::check_dimensions(data, format)
            {
                skipped.add(SkipReason::Oversized);
                return None;
            }
            let name = delivered_picture_name(file_name, format);
            let path = write_picture(out_dir, &name, data, next_suffix, skipped)?;
            note_picture_frames(notes, &name, crate::picture::image_count(data));
            Some(path)
        }
        crate::picture::Kind::Raster(_) => {
            ensure_out_dir(out_dir);
            write_decoded_picture(out_dir, file_name, data, next_suffix, skipped, notes)
        }
        kind => {
            ooxml::count_media(file_name, kind, skipped, unshown);
            None
        }
    }
}

/// Decode a picture this crate reads but does not deliver verbatim and write it as PNG under the
/// same stem. A picture holding more than one image names the frame count; a refusal is counted
/// in `skipped` with its reason.
fn write_decoded_picture(
    out_dir: &Path,
    file_name: &str,
    data: &[u8],
    next_suffix: &mut HashMap<String, u32>,
    skipped: &mut SkippedImages,
    notes: &mut Vec<String>,
) -> Option<PathBuf> {
    let decoded = match crate::picture::decode(data) {
        Ok(decoded) => decoded,
        Err(reason) => {
            skipped.add(SkipReason::from(reason));
            return None;
        }
    };
    let Some(png) = crate::picture::encode_png(&decoded.image) else {
        skipped.add(SkipReason::Failed);
        return None;
    };
    let name = delivered_picture_name(file_name, crate::picture::Format::Png);
    let path = write_picture(out_dir, &name, &png, next_suffix, skipped)?;
    note_picture_frames(notes, &name, decoded.images);
    Some(path)
}

/// Name the frame count a multi-image picture carries, once its file is written.
pub(crate) fn note_picture_frames(notes: &mut Vec<String>, name: &str, images: usize) {
    if images > 1 {
        notes.push(crate::vocabulary::vocabulary().marks.format(
            "note_picture_frames",
            &[("name", name), ("count", &images.to_string())],
        ));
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

    /// A picture's findings reach the reading once per cause and bounded at the document, with the
    /// characters no face holds counted once.
    #[test]
    fn a_documents_picture_lines_are_stated_once_and_bounded() {
        let max = crate::vocabulary::vocabulary().render.report_names_max;
        let mut pages = PdfPageReading::default();
        for index in 0..=max {
            pages.notes.push(format!("note {index}"));
        }
        pages.notes.push("note 0".to_owned());
        // Two distinct characters, met more than once, are two.
        pages.undrawn.insert('\u{378}');
        pages.undrawn.insert('\u{378}');
        pages.undrawn.insert('\u{379}');
        let lines = picture_lines(&mut pages, &crate::font::pdf::Facts::default());
        // The findings, their counting line, and the count of characters no face holds.
        assert_eq!(lines.len(), (max + 1) + 1, "{lines:?}");
        assert_eq!(
            lines.iter().filter(|line| *line == "note 0").count(),
            1,
            "a cause every page raises is one note: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line == &format!("note {max}")),
            "the findings are bounded: {lines:?}"
        );
        assert!(
            lines
                .last()
                .is_some_and(|line| line.contains("2 characters") && line.contains("no face holds")),
            "the characters no face holds are counted once: {lines:?}"
        );
    }

    /// A verbatim picture whose stated dimensions exceed the raster envelope is skipped under the
    /// oversized reason rather than written out.
    #[test]
    fn an_oversized_verbatim_picture_is_skipped() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut next_suffix = HashMap::new();
        let mut skipped = SkippedImages::default();
        let mut unshown = Unshown::default();
        let mut notes = Vec::new();
        let result = deliver_picture(
            dir.path(),
            "image1.png",
            &crate::test_support::build::oversized_png_header(),
            &mut next_suffix,
            &mut skipped,
            &mut unshown,
            &mut notes,
        );
        assert!(result.is_none());
        assert!(
            skipped
                .notes()
                .iter()
                .any(|line| line.contains("over the image size limit")),
            "{:?}",
            skipped.notes()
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
                .map_or_default(|filter| format!(" /Filter /{filter}"));
            let decode_parms = self
                .decode_parms
                .map_or_default(|parms| format!(" /DecodeParms << {parms} >>"));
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

    /// A form chain past the form-depth bound is not painted through.
    #[test]
    fn a_form_chain_past_the_depth_bound_is_not_walked_as_painted() {
        let max = crate::vocabulary::vocabulary().reading.form_depth_max;
        let forms = max + 1;
        let first_form_id = 5;
        let content_id = first_form_id + forms;
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
                 << /Font << /F1 3 0 R >> /XObject << /Fm0 {first_form_id} 0 R >> >> \
                 /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        ];
        for index in 0..forms {
            let (body, resources) = if index + 1 < forms {
                (
                    format!("/Fm{} Do", index + 1),
                    format!(
                        " /Resources << /XObject << /Fm{} {} 0 R >> >>",
                        index + 1,
                        first_form_id + index + 1
                    ),
                )
            } else {
                (solid_rgb_inline_image(), String::new())
            };
            objects.push(
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792]{resources} \
                     /Length {} >>\nstream\n{body}\nendstream",
                    body.len()
                )
                .into_bytes(),
            );
        }
        let page_content = "/Fm0 Do".to_owned();
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{page_content}\nendstream",
                page_content.len()
            )
            .into_bytes(),
        );
        let pdf = Pdf::new(assemble_pdf(&objects)).expect("load the PDF structure");
        let page = pdf.pages().first().expect("one page");
        let resources = page_x_objects_named(page, &[]);
        let content = page.page_stream().expect("page content");
        let crop_box = page.intersected_crop_box();
        let visible = (crop_box.x0, crop_box.y0, crop_box.x1, crop_box.y1);
        let mut events = Vec::new();
        let mut walk = FormWalk::new();
        let mut sink = ContentWalk {
            visible,
            events: &mut events,
            walk: &mut walk,
        };
        walk_pdf_content(
            content,
            &resources,
            PdfState::identity(visible),
            0,
            false,
            &mut sink,
        );
        assert!(
            events.is_empty(),
            "no image is reached past the depth bound"
        );
    }

    /// A painted form reached twice through the same graphics state is walked once, so a diamond
    /// of form references cannot multiply its images.
    #[test]
    fn a_painted_form_reached_twice_at_one_state_is_walked_once() {
        let inline = solid_rgb_inline_image();
        let objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
              << /Font << /F1 3 0 R >> /XObject << /Fm0 6 0 R >> >> /Contents 5 0 R >>"
                .to_vec(),
            b"<< /Length 7 >>\nstream\n/Fm0 Do\nendstream".to_vec(),
            b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
              /Resources << /XObject << /Fm1 7 0 R /Fm2 8 0 R >> >> /Length 15 >>\nstream\n/Fm1 Do /Fm2 Do\nendstream"
                .to_vec(),
            b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
              /Resources << /XObject << /Fm3 9 0 R >> >> /Length 7 >>\nstream\n/Fm3 Do\nendstream"
                .to_vec(),
            b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
              /Resources << /XObject << /Fm3 9 0 R >> >> /Length 7 >>\nstream\n/Fm3 Do\nendstream"
                .to_vec(),
            format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Length {} >>\nstream\n{inline}\nendstream",
                inline.len()
            )
            .into_bytes(),
        ];
        let pdf = Pdf::new(assemble_pdf(&objects)).expect("load the PDF structure");
        let page = pdf.pages().first().expect("one page");
        let resources = page_x_objects_named(page, &[]);
        let content = page.page_stream().expect("page content");
        let crop_box = page.intersected_crop_box();
        let visible = (crop_box.x0, crop_box.y0, crop_box.x1, crop_box.y1);
        let mut events = Vec::new();
        let mut walk = FormWalk::new();
        let mut sink = ContentWalk {
            visible,
            events: &mut events,
            walk: &mut walk,
        };
        walk_pdf_content(
            content,
            &resources,
            PdfState::identity(visible),
            0,
            false,
            &mut sink,
        );
        assert_eq!(events.len(), 1, "the shared form is walked once");
    }

    /// An unpainted form reached through two paths is walked once, so its inline image is not
    /// delivered twice.
    #[test]
    fn an_unpainted_form_reached_twice_is_walked_once() {
        let inline = solid_rgb_inline_image();
        let page_content = "BT /F1 24 Tf 72 700 Td (Hello PDF text layer) Tj ET";
        let objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources \
              << /Font << /F1 3 0 R >> /XObject << /Fm0 5 0 R /Fm1 6 0 R >> >> \
              /Contents 8 0 R >>"
                .to_vec(),
            b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
              /Resources << /XObject << /Fm2 7 0 R >> >> /Length 7 >>\nstream\n/Fm2 Do\nendstream"
                .to_vec(),
            b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
              /Resources << /XObject << /Fm2 7 0 R >> >> /Length 7 >>\nstream\n/Fm2 Do\nendstream"
                .to_vec(),
            format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Length {} >>\nstream\n{inline}\nendstream",
                inline.len()
            )
            .into_bytes(),
            format!(
                "<< /Length {} >>\nstream\n{page_content}\nendstream",
                page_content.len()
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
        let DocOutcome::Text { text, images, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert_eq!(images.len(), 1);
        assert!(text.contains(mark("picture_not_drawn")), "{text:?}");
    }

    /// A form past the visit cap is named; a painted skipped form's image is not stated as not
    /// drawn, while an unpainted skipped form's image is.
    #[test]
    fn a_form_past_the_visit_cap_names_skipped_forms_by_painted_state() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            crate::test_support::build::pdf_with_form_visits_cap(),
            "form-cap.pdf",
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
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert_eq!(images.len(), 2, "the skipped forms' images are delivered");
        assert_eq!(
            text.matches(mark("picture_not_drawn")).count(),
            1,
            "only the unpainted skipped form's image is stated as not drawn: {text:?}"
        );
        let max = crate::vocabulary::vocabulary().reading.form_visits_max;
        assert!(
            notes.contains(&note(
                "note_pdf_form_visits_capped",
                &[("pages", "page 1"), ("max", &max.to_string())],
            )),
            "the page names the visit cap: {notes:?}"
        );
    }

    /// One A4 text page whose content paints `painted` empty forms, optionally beside an unpainted
    /// form whose resources hold a solid image.
    fn pdf_with_painted_forms(painted: usize, unpainted_image: bool) -> Vec<u8> {
        use std::fmt::Write as _;
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            Vec::new(),
            Vec::new(),
        ];
        let mut xobjects = String::new();
        let mut content = String::from("BT /F1 24 Tf 72 700 Td (Hello PDF text layer) Tj ET ");
        for index in 0..painted {
            let _ = write!(xobjects, "/Fm{index} {} 0 R ", 6 + index);
            let _ = write!(content, "/Fm{index} Do ");
        }
        for _ in 0..painted {
            objects.push(
                b"<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Length 0 >>\nstream\n\nendstream"
                    .to_vec(),
            );
        }
        if unpainted_image {
            let form_id = objects.len() + 1;
            let image_id = form_id + 1;
            let _ = write!(xobjects, "/FmU {form_id} 0 R ");
            objects.push(
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
                     /Resources << /XObject << /Im0 {image_id} 0 R >> >> /Length 0 >>\nstream\n\nendstream"
                )
                .into_bytes(),
            );
            objects.push(ImageXObject::rgb(4, 2, None, solid_rgb_samples()).body());
        }
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> /XObject << {xobjects} >> >> /Contents 5 0 R >>"
        )
        .into_bytes();
        objects[4] = format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        )
        .into_bytes();
        assemble_pdf(&objects)
    }

    /// A painted walk that exactly meets the visit cap has skipped nothing, so it names no cap.
    #[test]
    fn a_painted_walk_meeting_the_visit_cap_exactly_is_not_capped() {
        let max = crate::vocabulary::vocabulary().reading.form_visits_max;
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            pdf_with_painted_forms(max, false),
            "exact-cap.pdf",
            dir.path(),
            None,
            &crate::FormulaInput::default(),
        );
        let DocOutcome::Text { notes, .. } = outcome else {
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert!(
            !notes.contains(&note(
                "note_pdf_form_visits_capped",
                &[("pages", "page 1"), ("max", &max.to_string())],
            )),
            "nothing was skipped: {notes:?}"
        );
    }

    /// An image reachable only through an unpainted form skipped by the visit cap is still stated
    /// as not drawn on the page.
    #[test]
    fn an_image_under_a_skipped_unpainted_form_stays_not_drawn() {
        let max = crate::vocabulary::vocabulary().reading.form_visits_max;
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = convert_document(
            pdf_with_painted_forms(max, true),
            "unpainted-cap.pdf",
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
            panic!("expected Text outcome for a text-layer PDF");
        };
        assert_eq!(
            images.len(),
            1,
            "the skipped unpainted form's image is delivered"
        );
        assert!(
            text.contains(mark("picture_not_drawn")),
            "the skipped unpainted form's image is stated as not drawn: {text:?}"
        );
        assert!(
            notes.contains(&note(
                "note_pdf_form_visits_capped",
                &[("pages", "page 1"), ("max", &max.to_string())],
            )),
            "the page names the visit cap: {notes:?}"
        );
    }

    /// The visit cap is stated once for all the pages whose form walk stopped at it.
    #[test]
    fn form_cap_notes_collapse_pages() {
        let max = crate::vocabulary::vocabulary().reading.form_visits_max;
        assert_eq!(
            form_cap_notes(&[1, 2]),
            vec![note(
                "note_pdf_form_visits_capped",
                &[("pages", "pages 1, 2"), ("max", &max.to_string())],
            )]
        );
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
                "pages 2, 4 were delivered as pictures",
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
            vec![
                "the text of pages 1, 2 could not be read in full (2 of 2 pages)",
                "pages 1, 2 were delivered as pictures",
            ]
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
            vec![
                "the text of page 1 could not be read (1 of 1 pages)",
                "page 1 was delivered as a picture",
            ]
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
            vec![
                "the text of page 2 could not be read (1 of 2 pages)",
                "pages 1, 2 were delivered as pictures",
            ],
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
        assert_eq!(notes, ["page 3 was delivered as a picture"]);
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
        assert_eq!(notes, ["page 1 was delivered as a picture"]);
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
        assert_eq!(notes, ["pages 2, 3 were delivered as pictures",]);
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
        assert_eq!(notes, ["page 1 was delivered as a picture"]);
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
