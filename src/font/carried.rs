//! The faces the crate carries: the font programs embedded in the binary, and the tables that decide
//! which of a set's faces draws a family and a script.
//!
//! # The counterparts
//!
//! [`COUNTERPARTS`] names the free face that is metric-compatible with each family a document names
//! most often, and [`CARRIED`] holds all four members of each: Liberation Serif for Times New Roman,
//! Liberation Sans for Arial, Liberation Mono for Courier New, Carlito for Calibri and Caladea for
//! Cambria. A document naming one of those families breaks its lines where the editor does
//! ([`StandIn::Counterpart`]). The Latin repertoire is drawn at identical advances; the monospace
//! counterpart's Greek and Cyrillic are not identical, and a page whose text runs in Greek or
//! Cyrillic names the face that drew it.
//!
//! # The set
//!
//! [`CARRIED`] also states one face per script group a document is most likely to need: Noto Sans
//! for Latin, Greek and Cyrillic — the face the writer's own PDFs embed — one Noto face each for
//! Arabic, Hebrew, Armenian, Georgian, Devanagari, Thai and Ethiopic, DejaVu Sans for the symbols,
//! the arrows and check marks and a broad Latin, Greek and Cyrillic repertoire, and Noto Sans Math
//! for an equation's own symbols. The math face ranks after every family the preferences name, so it
//! draws only a character no other face can — a math alphanumeric in prose, say — and an equation's
//! run states it by name ([`MATH_FAMILY`]) so its symbols are drawn in it. Two Unicode symbol faces,
//! Noto Sans Symbols 2 and Noto Sans Symbols, come last: they are never a class stand-in or
//! counterpart, and they are reached only after every ordinary face. Each program is embedded at
//! build time and its licence sits beside it, so the crate's build identity covers the programs and
//! not the notices.
//!
//! # What the set does not carry
//!
//! CJK is not in it. One CJK program alone is ten to sixteen megabytes, and no single program covers
//! Chinese, Japanese and Korean well enough to stand in for the three. CJK therefore comes from the
//! machine, as every other script the set does not carry does; a character no face the set holds has
//! a glyph for is named in the answer and drawn as the missing-glyph box of the face it fell to, so
//! the page has the ink an editor shows. The counterpart families cost about
//! seven megabytes together, which the package accepts: they are what keeps a document's line breaks
//! where its editor put them, which no face of another shape can, and a document whose lines break
//! elsewhere is a document whose page count and whose every later page move.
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
//! # The stand-ins
//!
//! [`CLASSES`] states the class — serif, sans or monospace — of the families documents name most
//! often, and [`stand_in`] answers the carried family of each class. A named family the set does not
//! hold is looked for under its counterpart first ([`COUNTERPARTS`]), and then under the carried face
//! of its class, before the ranked pool is consulted: a document that names a face nobody installs is
//! a document whose shape is still known, and a serif stays a serif and a monospace stays fixed-pitch
//! rather than falling to whatever the machine's preference list happens to name first.

use std::sync::{Arc, LazyLock};

use super::system::FontFile;

/// The family an equation's own text is drawn in: the math face the crate carries beside the text
/// face, which states the symbols a technical page is mostly made of. A run states it by name, so an
/// equation is drawn in it; it draws only a character no other face can — a math alphanumeric in
/// prose, say — and never displaces the text face for prose.
pub(crate) const MATH_FAMILY: &str = "Noto Sans Math";

/// The faces the crate carries: the family each states, and the program embedded at build time.
///
/// The five counterpart families come first, in the order of the families they stand in for, each
/// with its four members; a family's members are held under one family name, so the choice takes the
/// member the run states and never synthesises a weight for one of them. The two Unicode symbol
/// faces come last, reached after every ordinary face.
pub(super) const CARRIED: &[(&str, &[u8])] = &[
    (
        "Liberation Serif",
        include_bytes!("../../assets/fonts/LiberationSerif-Regular.ttf"),
    ),
    (
        "Liberation Serif",
        include_bytes!("../../assets/fonts/LiberationSerif-Bold.ttf"),
    ),
    (
        "Liberation Serif",
        include_bytes!("../../assets/fonts/LiberationSerif-Italic.ttf"),
    ),
    (
        "Liberation Serif",
        include_bytes!("../../assets/fonts/LiberationSerif-BoldItalic.ttf"),
    ),
    (
        "Liberation Sans",
        include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf"),
    ),
    (
        "Liberation Sans",
        include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf"),
    ),
    (
        "Liberation Sans",
        include_bytes!("../../assets/fonts/LiberationSans-Italic.ttf"),
    ),
    (
        "Liberation Sans",
        include_bytes!("../../assets/fonts/LiberationSans-BoldItalic.ttf"),
    ),
    (
        "Liberation Mono",
        include_bytes!("../../assets/fonts/LiberationMono-Regular.ttf"),
    ),
    (
        "Liberation Mono",
        include_bytes!("../../assets/fonts/LiberationMono-Bold.ttf"),
    ),
    (
        "Liberation Mono",
        include_bytes!("../../assets/fonts/LiberationMono-Italic.ttf"),
    ),
    (
        "Liberation Mono",
        include_bytes!("../../assets/fonts/LiberationMono-BoldItalic.ttf"),
    ),
    (
        "Carlito",
        include_bytes!("../../assets/fonts/Carlito-Regular.ttf"),
    ),
    (
        "Carlito",
        include_bytes!("../../assets/fonts/Carlito-Bold.ttf"),
    ),
    (
        "Carlito",
        include_bytes!("../../assets/fonts/Carlito-Italic.ttf"),
    ),
    (
        "Carlito",
        include_bytes!("../../assets/fonts/Carlito-BoldItalic.ttf"),
    ),
    (
        "Caladea",
        include_bytes!("../../assets/fonts/Caladea-Regular.ttf"),
    ),
    (
        "Caladea",
        include_bytes!("../../assets/fonts/Caladea-Bold.ttf"),
    ),
    (
        "Caladea",
        include_bytes!("../../assets/fonts/Caladea-Italic.ttf"),
    ),
    (
        "Caladea",
        include_bytes!("../../assets/fonts/Caladea-BoldItalic.ttf"),
    ),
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
    (
        "Noto Sans Symbols 2",
        include_bytes!("../../assets/fonts/NotoSansSymbols2-Regular.ttf"),
    ),
    (
        "Noto Sans Symbols",
        include_bytes!("../../assets/fonts/NotoSansSymbols-Regular.ttf"),
    ),
];

/// The carried Unicode symbol faces, in the order they are reached: Symbols 2 first, then Symbols.
pub(super) const SYMBOLS: &[&str] = &["Noto Sans Symbols 2", "Noto Sans Symbols"];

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

/// The metric-compatible counterpart an office suite applies: the proprietary face a document names,
/// and the free face a suite ships for it, whose advances and shape are the family's own.
pub(super) const COUNTERPARTS: &[(&str, &str)] = &[
    ("Times New Roman", "Liberation Serif"),
    ("Arial", "Liberation Sans"),
    ("Courier New", "Liberation Mono"),
    ("Calibri", "Carlito"),
    ("Calibri Light", "Carlito"),
    ("Cambria", "Caladea"),
];

/// The class a family belongs to: the shape a family with no counterpart keeps as far as a carried
/// face of its own class allows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Class {
    /// A face with serifs.
    Serif,
    /// A face without them.
    Sans,
    /// A face whose every advance is the same.
    Mono,
}

/// The families documents name most often, by class.
///
/// The five counterpart families are here as well, so a set that holds none of them still draws a
/// document naming one in a face of the family's own class rather than in a generic fallback. A
/// family the table does not name is a sans face, which is what most documents that name an unknown
/// family mean.
pub(super) const CLASSES: &[(&str, Class)] = &[
    ("Arial", Class::Sans),
    ("Arial Black", Class::Sans),
    ("Arial Narrow", Class::Sans),
    ("Arial Unicode MS", Class::Sans),
    ("Baskerville", Class::Serif),
    ("Book Antiqua", Class::Serif),
    ("Bookman Old Style", Class::Serif),
    ("Caladea", Class::Serif),
    ("Calibri", Class::Sans),
    ("Calibri Light", Class::Sans),
    ("Cambria", Class::Serif),
    ("Candara", Class::Sans),
    ("Carlito", Class::Sans),
    ("Century", Class::Serif),
    ("Century Schoolbook", Class::Serif),
    ("Charter", Class::Serif),
    ("Comic Sans MS", Class::Sans),
    ("Constantia", Class::Serif),
    ("Corbel", Class::Sans),
    ("Courier", Class::Mono),
    ("Courier New", Class::Mono),
    ("DejaVu Sans", Class::Sans),
    ("DejaVu Sans Mono", Class::Mono),
    ("DejaVu Serif", Class::Serif),
    ("Fira Sans", Class::Sans),
    ("Franklin Gothic Book", Class::Sans),
    ("Futura", Class::Sans),
    ("Garamond", Class::Serif),
    ("Geneva", Class::Sans),
    ("Georgia", Class::Serif),
    ("Gill Sans", Class::Sans),
    ("Helvetica", Class::Sans),
    ("Helvetica Neue", Class::Sans),
    ("Hoefler Text", Class::Serif),
    ("Iowan Old Style", Class::Serif),
    ("Liberation Mono", Class::Mono),
    ("Liberation Sans", Class::Sans),
    ("Liberation Serif", Class::Serif),
    ("Lucida Console", Class::Mono),
    ("Lucida Grande", Class::Sans),
    ("Lucida Sans Unicode", Class::Sans),
    ("Menlo", Class::Mono),
    ("Monaco", Class::Mono),
    ("Myriad Pro", Class::Sans),
    ("Noto Sans", Class::Sans),
    ("Noto Sans Mono", Class::Mono),
    ("Noto Serif", Class::Serif),
    ("Optima", Class::Sans),
    ("Palatino", Class::Serif),
    ("Palatino Linotype", Class::Serif),
    ("Roboto", Class::Sans),
    ("Roboto Mono", Class::Mono),
    ("Segoe UI", Class::Sans),
    ("Source Code Pro", Class::Mono),
    ("Source Sans Pro", Class::Sans),
    ("Source Serif Pro", Class::Serif),
    ("Tahoma", Class::Sans),
    ("Times", Class::Serif),
    ("Times New Roman", Class::Serif),
    ("Trebuchet MS", Class::Sans),
    ("Verdana", Class::Sans),
];

/// The face a family a document names is drawn in when the set holds no face of the family itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StandIn {
    /// The family's metric-compatible counterpart: the same advances and the same shape, so it is not
    /// a substitution and a page drawn in it says nothing.
    Counterpart(&'static str),
    /// A carried face of the family's class: the shape is kept as far as that face allows, and the
    /// page says which face drew.
    Class(&'static str),
}

/// The metric-compatible counterpart family `name` maps to, if the table names one.
#[must_use]
pub(crate) fn counterpart(name: &str) -> Option<&'static str> {
    COUNTERPARTS
        .iter()
        .find(|(named, _)| named.eq_ignore_ascii_case(name))
        .map(|(_, face)| *face)
}

/// The face that stands in for `family`: the counterpart first, and the carried face of the family's
/// class otherwise. A family no table names is a sans face.
///
/// Each class falls back to the counterpart of the family that states it: Times New Roman's for a
/// serif, Arial's for a sans, Courier New's for a monospace. Carlito is Calibri's clone, narrower
/// than a neutral sans, and a fallback that reads as Calibri would be chosen for the wrong reason.
#[must_use]
pub(super) fn stand_in(family: &str) -> StandIn {
    if let Some(face) = counterpart(family) {
        return StandIn::Counterpart(face);
    }
    StandIn::Class(match class_of(family) {
        Class::Serif => "Liberation Serif",
        Class::Sans => "Liberation Sans",
        Class::Mono => "Liberation Mono",
    })
}

/// The name a PDF subset of the face whose PostScript name is `postscript` is embedded under: a
/// subset is a modified program, and the licences of Liberation and Carlito reserve their names, so
/// a subset of either carries a neutral name instead — one with no reserved name in it.
#[must_use]
pub(crate) fn subset_name(postscript: &str) -> String {
    for (reserved, neutral) in [
        ("LiberationSerif", "DocEngineSerif"),
        ("LiberationSans", "DocEngineGrotesque"),
        ("LiberationMono", "DocEngineMono"),
        ("Carlito", "DocEngineHumanist"),
    ] {
        if let Some(rest) = postscript.strip_prefix(reserved) {
            return format!("{neutral}{rest}");
        }
    }
    postscript.to_owned()
}

/// The class of `family`: what [`CLASSES`] states for it, and sans for a family it does not name.
fn class_of(family: &str) -> Class {
    CLASSES
        .iter()
        .find(|(named, _)| named.eq_ignore_ascii_case(family))
        .map_or(Class::Sans, |(_, class)| *class)
}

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
