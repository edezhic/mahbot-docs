//! The faces the crate carries: the font programs embedded in the binary, and the two tables that
//! decide which of a set's faces draws a script.
//!
//! # The set
//!
//! [`CARRIED`] states one face per script group a document is most likely to need: Noto Sans for
//! Latin, Greek and Cyrillic — the face the writer's own PDFs embed — one Noto face each for Arabic,
//! Hebrew, Armenian, Georgian, Devanagari, Thai and Ethiopic, DejaVu Sans for the symbols, the
//! arrows and check marks and a broad Latin, Greek and Cyrillic repertoire, and Noto Sans Math for
//! an equation's own symbols. The math face ranks after every family the preferences name, so it
//! draws only a character no other face can — a math alphanumeric in prose, say — and an equation's
//! run states it by name ([`MATH_FAMILY`]) so its symbols are drawn in it. Each program is embedded
//! at build time and its licence sits beside it, so the crate's build identity covers the programs
//! and not the notices.
//!
//! # What the set does not carry
//!
//! CJK is not in it. One CJK program alone is ten to sixteen megabytes, which the package's size
//! budget does not afford, and no single program covers Chinese, Japanese and Korean well enough to
//! stand in for the three. CJK therefore comes from the machine, as every other script the set does
//! not carry does, and a script neither carried nor installed is named in the answer rather than
//! drawn as boxes.
//!
//! # The preferences, and why a table of names is data
//!
//! [`PREFERENCES`] is, per script, the family names in the order a person on this platform would
//! expect them: the carried family first, then the faces the platform itself installs, then anything
//! else — a family the list does not name ranks after every family it does. It is the tie-break that
//! makes "the same set of faces draws the same picture" true: a directory's order is not data — two
//! machines list the same files differently, and a directory read is not stable even on one machine —
//! so the choice of a face cannot depend on it. Two sets holding the same faces therefore draw the
//! same picture whatever order the scan met them in, and a face whose family is on the list wins over
//! one whose family is not, whatever the two are called.
//!
//! # The substitutes
//!
//! [`SUBSTITUTES`] is the metric-compatible substitution an office suite applies: the free faces a
//! suite ships for the proprietary ones, so a document naming Calibri is drawn at Calibri's advances
//! in Carlito, and one naming Times New Roman in Liberation Serif. A named face the set does not have
//! is looked for under its substitute before the ranked pool is consulted, because a document that
//! names a face nobody installs is a document whose metrics are still known.

use std::sync::{Arc, LazyLock};

use super::system::FontFile;

/// The family an equation's own text is drawn in: the math face the crate carries beside the text
/// face, which states the symbols a technical page is mostly made of. A run states it by name, so an
/// equation is drawn in it; it draws only a character no other face can — a math alphanumeric in
/// prose, say — and never displaces the text face for prose.
pub(crate) const MATH_FAMILY: &str = "Noto Sans Math";

/// The faces the crate carries: the family each states, and the program embedded at build time.
pub(super) const CARRIED: &[(&str, &[u8])] = &[
    (
        "Noto Sans",
        include_bytes!("../../assets/NotoSans-Regular.ttf"),
    ),
    (
        MATH_FAMILY,
        include_bytes!("../../assets/fonts/NotoSansMath-Regular.ttf"),
    ),
    (
        "Noto Sans Arabic",
        include_bytes!("../../assets/fonts/NotoSansArabic-Regular.ttf"),
    ),
    (
        "Noto Sans Hebrew",
        include_bytes!("../../assets/fonts/NotoSansHebrew-Regular.ttf"),
    ),
    (
        "Noto Sans Armenian",
        include_bytes!("../../assets/fonts/NotoSansArmenian-Regular.ttf"),
    ),
    (
        "Noto Sans Georgian",
        include_bytes!("../../assets/fonts/NotoSansGeorgian-Regular.ttf"),
    ),
    (
        "Noto Sans Devanagari",
        include_bytes!("../../assets/fonts/NotoSansDevanagari-Regular.ttf"),
    ),
    (
        "Noto Sans Thai",
        include_bytes!("../../assets/fonts/NotoSansThai-Regular.ttf"),
    ),
    (
        "Noto Sans Ethiopic",
        include_bytes!("../../assets/fonts/NotoSansEthiopic-Regular.ttf"),
    ),
    (
        "DejaVu Sans",
        include_bytes!("../../assets/fonts/DejaVuSans.ttf"),
    ),
];

/// Per script, the family names in the order a person on this platform would expect them: the carried
/// family first, then the platform's own faces, then anything else.
///
/// The platform named is macOS's, whose own faces are the ones a page rendered here draws with; the
/// faces the other two platforms install are named beside them, so a set scanned on either ranks the
/// same way. A script the table does not name has no preference, and its faces are ordered by the
/// family name and the rest of the choice's key.
pub(super) const PREFERENCES: &[(&str, &[&str])] = &[
    (
        "Arabic",
        &[
            "Noto Sans Arabic",
            "Geeza Pro",
            "Al Nile",
            "Baghdad",
            "Damascus",
            "Nadeem",
            "KufiStandardGK",
            "DecoType Naskh",
            "Tahoma",
            "Arial",
            "Arial Unicode MS",
            "DejaVu Sans",
        ],
    ),
    (
        "Hebrew",
        &[
            "Noto Sans Hebrew",
            "Arial Hebrew",
            "Arial Hebrew Scholar",
            "Raanana",
            "Lucida Grande",
            "Arial",
            "Tahoma",
            "Arial Unicode MS",
            "DejaVu Sans",
        ],
    ),
    (
        "Devanagari",
        &[
            "Noto Sans Devanagari",
            "Devanagari Sangam MN",
            "Kohinoor Devanagari",
            "ITF Devanagari",
            "Devanagari MT",
            "Nirmala UI",
            "Mangal",
            "Arial Unicode MS",
        ],
    ),
    (
        "Thai",
        &[
            "Noto Sans Thai",
            "Thonburi",
            "Ayuthaya",
            "Sathu",
            "Krungthep",
            "Silom",
            "Leelawadee UI",
            "Tahoma",
            "Arial Unicode MS",
        ],
    ),
    (
        "Han",
        &[
            "PingFang SC",
            "PingFang TC",
            "PingFang HK",
            "Hiragino Sans GB",
            "Hiragino Sans GB W3",
            "Hiragino Sans GB W6",
            "STHeiti",
            "Heiti SC",
            "Heiti TC",
            "Songti SC",
            "Songti TC",
            "Microsoft YaHei",
            "SimSun",
            "Noto Sans CJK SC",
            "Arial Unicode MS",
        ],
    ),
    (
        "Hiragana",
        &[
            "Hiragino Sans",
            "Hiragino Sans W3",
            "Hiragino Kaku Gothic ProN",
            "Hiragino Kaku Gothic ProN W3",
            "Hiragino Kaku Gothic Pro W3",
            "Hiragino Mincho ProN",
            "Hiragino Mincho ProN W3",
            "Hiragino Maru Gothic ProN W4",
            "Yu Gothic",
            "YuMincho",
            "MS Gothic",
            "MS Mincho",
            "Noto Sans CJK JP",
            "Arial Unicode MS",
        ],
    ),
    (
        "Katakana",
        &[
            "Hiragino Sans",
            "Hiragino Sans W3",
            "Hiragino Kaku Gothic ProN",
            "Hiragino Kaku Gothic ProN W3",
            "Hiragino Kaku Gothic Pro W3",
            "Hiragino Mincho ProN",
            "Hiragino Mincho ProN W3",
            "Hiragino Maru Gothic ProN W4",
            "Yu Gothic",
            "YuMincho",
            "MS Gothic",
            "MS Mincho",
            "Noto Sans CJK JP",
            "Arial Unicode MS",
        ],
    ),
    (
        "Hangul",
        &[
            "Apple SD Gothic Neo",
            "AppleGothic",
            "AppleMyungjo",
            "Malgun Gothic",
            "Gulim",
            "Noto Sans CJK KR",
            "Arial Unicode MS",
        ],
    ),
    (
        "Armenian",
        &["Noto Sans Armenian", "Mshtakan", "Arial Unicode MS"],
    ),
    (
        "Georgian",
        &[
            "Noto Sans Georgian",
            "Mshtakan",
            "DejaVu Sans",
            "Arial Unicode MS",
        ],
    ),
    (
        "Ethiopic",
        &[
            "Noto Sans Ethiopic",
            "Kefa III",
            "Kefa",
            "Abyssinica SIL",
            "Nyala",
            "Arial Unicode MS",
        ],
    ),
    (
        "Latin",
        &[
            "Noto Sans",
            "Helvetica",
            "Helvetica Neue",
            "Arial",
            "Liberation Sans",
            "Times New Roman",
            "Segoe UI",
            "DejaVu Sans",
            "Arial Unicode MS",
        ],
    ),
    (
        "Greek",
        &[
            "Noto Sans",
            "Helvetica",
            "Arial",
            "Liberation Sans",
            "DejaVu Sans",
            "Arial Unicode MS",
        ],
    ),
    (
        "Cyrillic",
        &[
            "Noto Sans",
            "Helvetica",
            "Arial",
            "Liberation Sans",
            "DejaVu Sans",
            "Arial Unicode MS",
        ],
    ),
];

/// The metric-compatible substitutes an office suite applies: the proprietary face a document names,
/// and the free face a suite ships for it.
pub(super) const SUBSTITUTES: &[(&str, &str)] = &[
    ("Times New Roman", "Liberation Serif"),
    ("Arial", "Liberation Sans"),
    ("Courier New", "Liberation Mono"),
    ("Calibri", "Carlito"),
    ("Cambria", "Caladea"),
];

/// The carried faces, one file each, opened once.
///
/// # Panics
///
/// A carried program that does not parse is a defect in this crate, never caller input; the crate's
/// own tests parse every one of them before any caller can.
pub(super) fn files() -> &'static [Arc<FontFile>] {
    static FILES: LazyLock<Vec<Arc<FontFile>>> = LazyLock::new(|| {
        CARRIED
            .iter()
            .map(|(family, bytes)| {
                Arc::new(
                    FontFile::open(Arc::from(*bytes), (*family).to_owned())
                        .unwrap_or_else(|reason| panic!("the carried face {family}: {reason}")),
                )
            })
            .collect()
    });
    &FILES
}

/// The families `script` prefers, in order, or an empty list when the table names no preference for
/// it.
#[must_use]
pub(super) fn preferred(script: &str) -> &'static [&'static str] {
    PREFERENCES
        .iter()
        .find(|(named, _)| *named == script)
        .map_or(&[], |(_, families)| *families)
}

/// The metric-compatible substitute for `family`, or `None` when a suite substitutes nothing for it.
#[must_use]
pub(super) fn substitute(family: &str) -> Option<&'static str> {
    SUBSTITUTES
        .iter()
        .find(|(named, _)| named.eq_ignore_ascii_case(family))
        .map(|(_, substitute)| *substitute)
}
