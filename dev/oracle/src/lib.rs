//! The development oracle: what the outside programs show for the documents the engine produces,
//! and the few the corpus builds directly because no operation can.
//!
//! The record ([`record`], [`run`], [`workbook`]) captures what LibreOffice lays out for every
//! Office document the corpus declares, and the per-cell values it computes for a workbook. The
//! comparison ([`compare`]) judges the engine's own pages against that record, on structure and
//! pixels, and a PDF against PDFium, on pixels. They are a second opinion, never the truth:
//! LibreOffice's line heights can differ from the engine's, and PDFium and the engine round a
//! page's edges differently.
//!
//! This is a gate for what a page shows: a structural divergence no decision or statement covers,
//! a pixel regression, a stale decision or statement, or a failed control fails it.
//! `dev/oracle/README.md` states the invocations, and `compare/README.md` the comparison's contract.

pub mod canonical;
pub mod chain;
pub mod compare;
pub mod corpus;
pub mod engine;
pub(crate) mod equivalence;
pub mod fonts;
pub mod ink;
pub mod modes;
pub mod pages;
pub mod pdfium;
pub mod positions;
pub mod record;
pub mod reference;
pub mod run;
pub mod workbook;

/// The tool a record names as its writer. The committed record holds `"recorded_by": "page-oracle
/// 0.1.0"` and verification compares it, so the name is preserved rather than derived from the
/// crate this target is built into: `env!("CARGO_PKG_VERSION")` would read `document-engine`'s.
pub const RECORDED_BY: &str = "page-oracle 0.1.0";

/// The locale the reference is pinned to. It decides a workbook's default paper as well as the
/// number and date spellings a page shows, and a created workbook states no page setup of its own.
pub const LOCALE: &str = "en-US";

/// Top-level oracle sources that do not decide an extracted coordinate, each with the reason it
/// decides none: the record and survey harnesses, the corpus, the document chains, the outside
/// reference, the rasteriser, the canonical comparison model and the workbook reader. Every other
/// `.rs` file directly under `dev/oracle/src` is part of the extractor identity.
const EXTRACTOR_EXCLUDED: &[(&str, &str)] = &[
    (
        "canonical.rs",
        "the canonical comparison model: compares documents, does not decide an extracted coordinate",
    ),
    (
        "chain.rs",
        "the document chain harness: builds inputs, does not decide an extracted coordinate",
    ),
    (
        "corpus.rs",
        "the corpus declaration: lists documents, does not decide an extracted coordinate",
    ),
    (
        "engine.rs",
        "the engine invocation harness: runs the engine, does not decide an extracted coordinate",
    ),
    (
        "equivalence.rs",
        "the equivalence rules: compare outputs, do not decide an extracted coordinate",
    ),
    (
        "fonts.rs",
        "the recorded face set: names the faces, does not decide an extracted coordinate",
    ),
    (
        "pdfium.rs",
        "the PDFium loader and comparison: compares pages, does not decide an extracted coordinate",
    ),
    (
        "record.rs",
        "the recording harness: writes the record, does not decide an extracted coordinate",
    ),
    (
        "reference.rs",
        "the outside reference: invokes LibreOffice, does not decide an extracted coordinate",
    ),
    (
        "run.rs",
        "the run harness: runs modes, does not decide an extracted coordinate",
    ),
    (
        "workbook.rs",
        "the workbook value comparison: compares cells, does not decide an extracted coordinate",
    ),
];

/// Every `.rs` file directly under `dir` whose name `skip` does not exclude, in name order.
///
/// # Errors
///
/// The directory cannot be read.
fn sources_in(
    dir: &std::path::Path,
    skip: impl Fn(&str) -> bool,
) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    let mut sources = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(&skip)
        {
            continue;
        }
        sources.push(path);
    }
    sources.sort();
    Ok(sources)
}

/// The digest of `sources`, each named by its path under `root` and its bytes.
///
/// # Errors
///
/// A source cannot be read.
fn digest_sources(
    root: &std::path::Path,
    sources: Vec<std::path::PathBuf>,
) -> Result<String, String> {
    use sha2::{Digest as _, Sha256};
    let mut digest = Sha256::new();
    for source in sources {
        let relative = source
            .strip_prefix(root)
            .unwrap_or(&source)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(&source).map_err(|error| error.to_string())?;
        digest.update(relative.as_bytes());
        digest.update(bytes);
    }
    Ok(format!("{:x}", digest.finalize()))
}

/// Every source that decides an extracted coordinate: every top-level `.rs` module under
/// `dev/oracle/src` except the recording, reference, comparison and workbook harnesses named by
/// [`EXTRACTOR_EXCLUDED`].
///
/// # Errors
///
/// The source directory cannot be read.
pub(crate) fn extractor_sources(root: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
    sources_in(&root.join("dev/oracle/src"), |name| {
        EXTRACTOR_EXCLUDED
            .iter()
            .any(|(excluded, _)| *excluded == name)
    })
}

/// The tool that reads a produced PDF's page text and positions, as a record states it. The reading
/// is this target's own walk of the page's content streams ([`positions`]), not an outside crate, so
/// the record names the walk and the digest of the sources that decide every recorded coordinate:
/// every `.rs` module directly under `dev/oracle/src` except the non-extractor harnesses
/// ([`EXTRACTOR_EXCLUDED`]). That includes the walk ([`positions`]), the page it walks
/// ([`pages`]), the ink rule ([`ink`]), and this module's [`FORM_DEPTH`] and containment. A new
/// module joins the identity by directory until it is excluded for not deciding a coordinate. A
/// change to any of them moves the identity and makes the record stale until it is re-recorded; a
/// source tree that cannot be read answers an unavailable identity.
#[must_use]
pub fn page_text_extractor() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let sources = match extractor_sources(root) {
        Ok(sources) => sources,
        Err(error) => return format!("page-oracle positions unavailable ({error})"),
    };
    let digest = match digest_sources(root, sources) {
        Ok(digest) => digest,
        Err(error) => return format!("page-oracle positions unavailable ({error})"),
    };
    format!("page-oracle positions 2 ({})", &digest[..16])
}

/// Top-level oracle sources that drive recording, surveying or rendering rather than decide
/// equivalence. Every other `.rs` file under `dev/oracle/src` is part of the comparison identity.
const COMPARISON_EXCLUDED: &[&str] = &[
    "chain.rs",
    "corpus.rs",
    "engine.rs",
    "fonts.rs",
    "ink.rs",
    "lib.rs",
    "pages.rs",
    "pdfium.rs",
    "positions.rs",
    "record.rs",
    "reference.rs",
    "run.rs",
];
/// The comparison sources that format reports or generate allowances rather than decide
/// equivalence.
const COMPARISON_SKIPPED: &[&str] = &["report.rs", "generate.rs"];

/// Every source that decides what counts as the same document: the equivalence-deciding top-level
/// modules, then every comparison module except the report's formatting and the allowance
/// generator.
///
/// # Errors
///
/// The source or comparison directory cannot be read.
pub(crate) fn comparison_sources(
    root: &std::path::Path,
) -> Result<Vec<std::path::PathBuf>, String> {
    let base = root.join("dev/oracle/src");
    let mut sources = sources_in(&base, |name| COMPARISON_EXCLUDED.contains(&name))?;
    sources.extend(sources_in(&base.join("compare"), |name| {
        COMPARISON_SKIPPED.contains(&name)
    })?);
    Ok(sources)
}

/// The canonical comparison model, the equivalence rules and the comparison harness, as the record
/// names them. A change to what counts as the same document moves the identity and makes the record
/// stale until it is re-recorded; the report's formatting and the allowance generator are not part
/// of what decides equivalence. A source tree that cannot be read answers an unavailable identity,
/// which no record made from a readable tree states.
#[must_use]
pub fn comparison() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let sources = match comparison_sources(root) {
        Ok(sources) => sources,
        Err(error) => return format!("page-oracle comparison unavailable ({error})"),
    };
    let digest = match digest_sources(root, sources) {
        Ok(digest) => digest,
        Err(error) => return format!("page-oracle comparison unavailable ({error})"),
    };
    format!("page-oracle comparison 1 ({})", &digest[..16])
}

/// How deep a form `XObject` may be nested. A form that reaches itself, directly or through another
/// form, is a cycle rather than a page, and a page nested deeper than this is refused rather than
/// guessed at. Both readings of a page — its lines and pictures, and its ink — walk the same forms,
/// so the bound has one home.
pub const FORM_DEPTH: usize = 8;

/// A string as XML text spells it, for the configuration files this target writes.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// How far a page's recorded width or height may move between two surveys of the same document and
/// still be the same page, in points. Half a point is an order of magnitude above the reference's
/// own rounding unit — a twentieth of a point for Writer and Calc, a hundredth of a millimetre for
/// Impress — and far below a line of text. It is the record's own number, so it is named once, as
/// `identity.json`'s `re_record_tolerance_pt`; the comparison's page-size tolerance is a different
/// value with its own home in `calibration.json`.
pub const RE_RECORD_TOLERANCE_PT: f64 = 0.5;

/// One of the three Office families the record covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// A Word document.
    Docx,
    /// A PowerPoint presentation.
    Pptx,
    /// An Excel workbook.
    Xlsx,
}

impl Format {
    /// Every family the record covers, in the order the record states them.
    pub const ALL: [Self; 3] = [Self::Docx, Self::Pptx, Self::Xlsx];

    /// The name the engine's `format` value and the record use.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Xlsx => "xlsx",
        }
    }

    /// The export filter the reference converts this family with.
    #[must_use]
    pub fn filter(self) -> &'static str {
        match self {
            Self::Docx => "writer_pdf_Export",
            Self::Pptx => "impress_pdf_Export",
            Self::Xlsx => "calc_pdf_Export",
        }
    }

    /// The family a format name states, or `None` when it states no family the record covers.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }
}

/// Run `work`, answering a panic as the refusal it is. The PDF readers this target calls are not
/// written to be panic-free on a malformed file, and a document that makes one panic must be a
/// sentence like every other failure here rather than a crash of the run — and must not print a panic
/// report beside that sentence, so the process hook stays silent while a contained call runs, and
/// chains to the hook it found otherwise. A contained call inside another keeps the silence.
pub(crate) fn contained<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !CONTAINED.with(std::cell::Cell::get) {
                previous(info);
            }
        }));
    });
    let was_contained = CONTAINED.with(|flag| flag.replace(true));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    CONTAINED.with(|flag| flag.set(was_contained));
    outcome.unwrap_or_else(|_| {
        Err("the document could not be read: the reader panicked on it".to_string())
    })
}

thread_local! {
    /// Whether a contained call is running on this thread, so a panic it causes stays silent.
    static CONTAINED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A directory under the operating system's temporary area, removed when it drops. It never lives in
/// the workspace, and every run gets one of its own so two runs cannot collide.
pub struct TempArea {
    path: std::path::PathBuf,
}

impl TempArea {
    /// Create a fresh area named after `name`, refusing a name that already exists rather than
    /// reusing the directory of a run that is still going.
    ///
    /// # Errors
    ///
    /// The directory cannot be created.
    pub fn new(name: &str) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.subsec_nanos())
            .unwrap_or_default();
        Self::at(std::env::temp_dir().join(format!(
            "page-oracle-{name}-{}-{unique}-{nanos:08x}",
            std::process::id()
        )))
    }

    /// Take `path` as this run's area, refusing one that already exists: a directory this run did not
    /// create is never adopted and later deleted.
    fn at(path: std::path::PathBuf) -> Result<Self, String> {
        std::fs::create_dir(&path)
            .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
        Ok(Self { path })
    }

    /// Its path.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_in_a_reader_is_answered_as_a_sentence() {
        let refused: Result<u8, String> = contained(|| panic!("the reader gave up"));
        let message = refused.expect_err("a panic must be a refusal, not a crash");
        assert!(message.contains("panicked"), "{message}");
    }

    #[test]
    fn every_temporary_area_has_a_name_of_its_own() {
        let first = TempArea::new("same-name").expect("a temporary area");
        let second = TempArea::new("same-name").expect("a second temporary area");
        assert_ne!(first.path(), second.path());
        assert!(first.path().is_dir() && second.path().is_dir());
    }

    #[test]
    fn a_temporary_area_refuses_a_directory_that_already_exists() {
        let taken = TempArea::new("taken").expect("a temporary area");
        let refused = TempArea::at(taken.path().to_path_buf());
        assert!(
            refused.is_err(),
            "a directory this run did not create must be refused, not adopted"
        );
        assert!(
            taken.path().is_dir(),
            "the refused area must leave the existing directory alone"
        );
    }
}
