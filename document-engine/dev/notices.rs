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
/// The licence that sits beside the font programs the character data is drawn with, under
/// `assets/fonts` and `assets`: a notice rather than data a shaper reads, so it stays out of the
/// identity however the face beside it is spelled.
pub const FONT_NOTICES: &[&str] = &[
    "NotoSans-LICENSE.txt",
    "NotoSansMath-LICENSE.txt",
    "DejaVu-LICENSE.txt",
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
    ("fonts/NotoSansThai-Regular.ttf", "NotoSans-LICENSE.txt"),
];
