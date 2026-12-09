// The licence notices that sit beside the crate's captured parts, and the one home of their names:
// the identity reads them, and the harness's comparison reads them, so the identity's exclusion and
// the archive comparison cannot disagree about which files are notices.
/// The notices by their path relative to the asset directory. A notice is not a part a deck holds,
/// so it is skipped wherever the directory is compared with an archive and left out of the
/// identity.
pub const NOTICES: &[&str] = &["pptxgenjs-LICENSE.txt"];

/// The notices and documentation that sit beside the layout's derived data, which are not data the
/// crate's layout reads and so are not bytes the comparison's identity covers.
pub const LAYOUT_NOTICES: &[&str] = &["LICENSE", "README.md"];

/// The licence that sits beside the font programs the character data is drawn with, under
/// `assets/fonts` and `assets`: a notice rather than data a shaper reads, so it stays out of the
/// identity however the face beside it is spelled.
pub const FONT_NOTICES: &[&str] = &[
    "NotoSans-LICENSE.txt",
    "NotoSansMath-LICENSE.txt",
    "DejaVu-LICENSE.txt",
];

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
