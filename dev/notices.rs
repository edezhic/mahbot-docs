// The licence notices that sit beside the crate's captured parts and derived data, by the asset
// directory they belong to: the identity reads them, and the harness's comparisons read them, so
// the identity's exclusion and the archive comparison cannot disagree about which files are
// notices. Every directory under `assets/` must be mapped here; a new one fails the checks.

use std::path::{Path, PathBuf};

/// The notice beside the captured decks.
pub const PPTX_NOTICES: &[&str] = &["pptxgenjs-LICENSE.txt"];
/// The notice beside the captured Word parts.
pub const DOCX_NOTICES: &[&str] = &["NOTICE"];
/// The notice beside the line-break prohibitions, which are composed in this project.
pub const LINEBREAK_NOTICES: &[&str] = &["NOTICE"];
/// The notices, documentation and records that sit beside the layout data, which are not data the
/// crate's layout reads and so are not bytes the comparison's identity covers: the package's
/// `LICENSE` beside the three files still derived from it, the `README.md` that states what the data
/// is, and the records that state where its numbers come from and what moved.
pub const LAYOUT_NOTICES: &[&str] = &["LICENSE", "README.md", "sources.json", "moves.json"];
/// The notice, licence, provenance and documentation beside the standard's preset shape definitions.
pub const SHAPE_NOTICES: &[&str] = &[
    "ECMA-text-copyright-notice.txt",
    "NOTICE",
    "README.md",
    "sources.json",
];
/// The notice beside the legacy symbol faces' mapping table.
pub const SYMBOL_NOTICES: &[&str] = &["NOTICE"];
/// The licence that sits beside the font programs the character data is drawn with, under
/// `assets/fonts` and `assets`: a notice rather than data a shaper reads, so it stays out of the
/// identity however the face beside it is spelled.
pub const FONT_NOTICES: &[&str] = &[
    "NotoSans-LICENSE.txt",
    "NotoSansMath-LICENSE.txt",
    "NotoSansSymbols-LICENSE.txt",
    "DejaVu-LICENSE.txt",
    "Liberation-LICENSE.txt",
    "Carlito-LICENSE.txt",
    "Caladea-LICENSE.txt",
];

/// The notices beside the files of one asset directory, by the directory's path under `assets`;
/// `None` for a directory with no mapping, so a newly added directory fails the checks until it is
/// classified here rather than shipping uncovered.
#[must_use]
pub fn notices(directory: &str) -> Option<&'static [&'static str]> {
    match directory {
        "pptx-create" => Some(PPTX_NOTICES),
        "docx-create" => Some(DOCX_NOTICES),
        "docx-layout" => Some(LAYOUT_NOTICES),
        "linebreak" => Some(LINEBREAK_NOTICES),
        "fonts" => Some(FONT_NOTICES),
        "shape-definitions" => Some(SHAPE_NOTICES),
        "symbols" => Some(SYMBOL_NOTICES),
        _ => None,
    }
}

/// What one entry directly under `assets/` is.
pub enum Entry {
    /// A directory, with the notices its files carry.
    #[allow(dead_code, reason = "the oracle target does not run the notice tests")]
    Directory(&'static [&'static str]),
    /// A licence notice beside a top-level font program.
    Notice,
    /// A data file the crate's identity covers.
    Data,
}

/// Classify an entry directly under `assets/`; an unclassified directory panics rather than
/// shipping uncovered.
#[must_use]
pub fn classify(name: &str, is_directory: bool) -> Entry {
    if is_directory {
        Entry::Directory(notices(name).unwrap_or_else(|| {
            panic!(
                "asset directory `assets/{name}` has no notice list; classify it in dev/notices.rs"
            )
        }))
    } else if FONT_NOTICES.contains(&name) {
        Entry::Notice
    } else {
        Entry::Data
    }
}

/// Every entry directly under `assets/`, sorted.
#[must_use]
pub fn entries(assets: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(assets)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", assets.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    entries.sort();
    entries
}

/// Every file under `directory`, recursively, sorted.
#[must_use]
pub fn files(directory: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()))
        {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                collect(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    collect(directory, &mut out);
    out.sort();
    out
}

/// An asset entry's or file's name.
#[must_use]
pub fn entry_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_else(|| panic!("{} has no name", path.display()))
        .to_string_lossy()
        .into_owned()
}

/// A file's path relative to its directory, with forward slashes.
#[must_use]
pub fn relative(directory: &Path, file: &Path) -> String {
    file.strip_prefix(directory)
        .unwrap_or_else(|_| panic!("{} is not under {}", file.display(), directory.display()))
        .to_string_lossy()
        .replace('\\', "/")
}

/// Whether a file in a directory is documentation rather than data the identity covers: one of
/// the directory's notices, or a probe script beside the layout data.
#[must_use]
pub fn is_documentation(directory: &str, file: &str) -> bool {
    let listed = notices(directory)
        .unwrap_or_else(|| panic!("asset directory `assets/{directory}` has no notice list"));
    listed.contains(&file) || (directory == "docx-layout" && file.starts_with("probes/"))
}

/// Every font program the crate carries, by its path under the asset directory, with the licence
/// notice beside it. A program added without an entry here ships unlicensed, which
/// `dev/tests/engine_contract.rs` fails on rather than leaving to review.
#[allow(
    dead_code,
    reason = "the gate's contract test reads it; the oracle target compiles the notices without that test"
)]
pub const FONT_PROGRAMS: &[(&str, &str)] = &[
    ("NotoSans-Regular.ttf", "NotoSans-LICENSE.txt"),
    ("fonts/DejaVuSans.ttf", "DejaVu-LICENSE.txt"),
    ("fonts/NotoSansArabic-Regular.ttf", "NotoSans-LICENSE.txt"),
    ("fonts/NotoSansArmenian-Regular.ttf", "NotoSans-LICENSE.txt"),
    (
        "fonts/NotoSansDevanagari-Regular.ttf",
        "NotoSans-LICENSE.txt",
    ),
    ("fonts/NotoSansEthiopic-Regular.ttf", "NotoSans-LICENSE.txt"),
    ("fonts/NotoSansGeorgian-Regular.ttf", "NotoSans-LICENSE.txt"),
    ("fonts/NotoSansHebrew-Regular.ttf", "NotoSans-LICENSE.txt"),
    ("fonts/NotoSansMath-Regular.ttf", "NotoSansMath-LICENSE.txt"),
    (
        "fonts/NotoSansSymbols-Regular.ttf",
        "NotoSansSymbols-LICENSE.txt",
    ),
    (
        "fonts/NotoSansSymbols2-Regular.ttf",
        "NotoSansSymbols-LICENSE.txt",
    ),
    ("fonts/NotoSansThai-Regular.ttf", "NotoSans-LICENSE.txt"),
    (
        "fonts/LiberationSerif-Regular.ttf",
        "Liberation-LICENSE.txt",
    ),
    ("fonts/LiberationSerif-Bold.ttf", "Liberation-LICENSE.txt"),
    ("fonts/LiberationSerif-Italic.ttf", "Liberation-LICENSE.txt"),
    (
        "fonts/LiberationSerif-BoldItalic.ttf",
        "Liberation-LICENSE.txt",
    ),
    ("fonts/LiberationSans-Regular.ttf", "Liberation-LICENSE.txt"),
    ("fonts/LiberationSans-Bold.ttf", "Liberation-LICENSE.txt"),
    ("fonts/LiberationSans-Italic.ttf", "Liberation-LICENSE.txt"),
    (
        "fonts/LiberationSans-BoldItalic.ttf",
        "Liberation-LICENSE.txt",
    ),
    ("fonts/LiberationMono-Regular.ttf", "Liberation-LICENSE.txt"),
    ("fonts/LiberationMono-Bold.ttf", "Liberation-LICENSE.txt"),
    ("fonts/LiberationMono-Italic.ttf", "Liberation-LICENSE.txt"),
    (
        "fonts/LiberationMono-BoldItalic.ttf",
        "Liberation-LICENSE.txt",
    ),
    ("fonts/Carlito-Regular.ttf", "Carlito-LICENSE.txt"),
    ("fonts/Carlito-Bold.ttf", "Carlito-LICENSE.txt"),
    ("fonts/Carlito-Italic.ttf", "Carlito-LICENSE.txt"),
    ("fonts/Carlito-BoldItalic.ttf", "Carlito-LICENSE.txt"),
    ("fonts/Caladea-Regular.ttf", "Caladea-LICENSE.txt"),
    ("fonts/Caladea-Bold.ttf", "Caladea-LICENSE.txt"),
    ("fonts/Caladea-Italic.ttf", "Caladea-LICENSE.txt"),
    ("fonts/Caladea-BoldItalic.ttf", "Caladea-LICENSE.txt"),
];
