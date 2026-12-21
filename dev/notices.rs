// The licence notices that sit beside the crate's captured parts and derived data, by the asset
// directory they belong to: the identity reads them, and the harness's comparisons read them, so
// the identity's exclusion and the archive comparison cannot disagree about which files are
// notices.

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

/// The notices beside the files of one asset directory, by the directory's path under `assets`.
#[must_use]
pub fn notices(directory: &str) -> &'static [&'static str] {
    match directory {
        "pptx-create" => PPTX_NOTICES,
        "docx-create" => DOCX_NOTICES,
        "docx-layout" => LAYOUT_NOTICES,
        "linebreak" => LINEBREAK_NOTICES,
        "fonts" => FONT_NOTICES,
        "shape-definitions" => SHAPE_NOTICES,
        "symbols" => SYMBOL_NOTICES,
        _ => &[],
    }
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
