//! The instrument: what each table of the Word layout data states, measured from the programs
//! [`SOURCES`] names.
//!
//! Every program is opened through the crate's own parser
//! (`document_engine::test_support::measure`), so the data is reproducible with nothing but `cargo`
//! and the repository. The ordinary test at the bottom recomputes the tables it can measure and
//! compares them with what is committed, so the data cannot drift from the programs it names. The
//! fetched East Asian program is the one input the repository does not carry: `run` refuses without it,
//! and the ordinary test skips `east_asian.json` and `sources.json` and says so.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use document_engine::test_support::measure::{Program, measurable};
use document_engine::test_support::{DEFAULT_FAMILY, FALLBACK_EAST_ASIAN_FAMILY};
use serde::Serialize;

// ── the programs ────────────────────────────────────────────────────────────────────────────────

const LIBERATION_REGULAR: &str = "assets/fonts/LiberationSerif-Regular.ttf";
const LIBERATION_BOLD: &str = "assets/fonts/LiberationSerif-Bold.ttf";
const ARABIC: &str = "assets/fonts/NotoSansArabic-Regular.ttf";
const HEBREW: &str = "assets/fonts/NotoSansHebrew-Regular.ttf";
const THAI: &str = "assets/fonts/NotoSansThai-Regular.ttf";
const DEVANAGARI: &str = "assets/fonts/NotoSansDevanagari-Regular.ttf";
const ARMENIAN: &str = "assets/fonts/NotoSansArmenian-Regular.ttf";
const GEORGIAN: &str = "assets/fonts/NotoSansGeorgian-Regular.ttf";
const ETHIOPIC: &str = "assets/fonts/NotoSansEthiopic-Regular.ttf";
const MATH: &str = "assets/fonts/NotoSansMath-Regular.ttf";
const DEJAVU: &str = "assets/fonts/DejaVuSans.ttf";
const NOTO_SANS: &str = "assets/NotoSans-Regular.ttf";

/// The fetched program as the record states it: a digest and a size checked before it is measured,
/// because a newer release of a face would silently move every line break.
struct Fetch {
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
    version: &'static str,
}

/// What a program is measured for, which is how the tables find it: no table refers to a program by
/// its place in [`SOURCES`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The core table's face, in the weight the program states.
    Core,
    /// The Arabic table's face, which the supplementary chain also draws Arabic in.
    Arabic,
    /// A face the supplementary chain measures in.
    Fallback,
    /// The East Asian fallback's line metrics.
    EastAsian,
}

/// The weight a program states.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Weight {
    Regular,
    Bold,
}

impl Weight {
    /// The word the record states.
    fn stated(self) -> &'static str {
        match self {
            Weight::Regular => "regular",
            Weight::Bold => "bold",
        }
    }
}

/// One measuring program as the record states it.
struct Source {
    path: &'static str,
    role: &'static str,
    kind: Kind,
    weight: Weight,
    /// Whether the core table's fallback index also measures in this program.
    core_fallback: bool,
    licence: &'static str,
    /// The notice file the crate ships beside the program, or `None` for a program the package does
    /// not carry: the record ships in the crate, so a path it names must be one that travels with it.
    licence_file: Option<&'static str>,
    origin: &'static str,
    metric_compatible_with: Option<&'static str>,
    fetch: Option<Fetch>,
}

const OFL: &str = "SIL Open Font License 1.1";
/// DejaVu Sans's own licence: the Bitstream Vera Fonts Copyright, with the Arev glyphs it imports
/// in the public domain.
const BITSTREAM_VERA: &str = "Bitstream Vera Fonts Copyright, the Arev glyphs in the public domain";
const CORE_ROLE: &str =
    "the face a created document is measured in — the core table's widths and the line metrics";
const FALLBACK_ROLE: &str = "the fallback table's symbols and scripts";

/// Every measuring program, in the order the record lists them and the order their indices count
/// in: the core table's two weights, the fallback chain, the Arabic table's face and the East Asian
/// fallback's.
const SOURCES: [Source; 13] = [
    Source {
        path: LIBERATION_REGULAR,
        role: CORE_ROLE,
        kind: Kind::Core,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/Liberation-LICENSE.txt"),
        origin: "liberation-fonts 2.1.5, the release the LibreOffice bundle ships byte for byte",
        metric_compatible_with: Some(DEFAULT_FAMILY),
        fetch: None,
    },
    Source {
        path: LIBERATION_BOLD,
        role: CORE_ROLE,
        kind: Kind::Core,
        weight: Weight::Bold,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/Liberation-LICENSE.txt"),
        origin: "liberation-fonts 2.1.5, the release the LibreOffice bundle ships byte for byte",
        metric_compatible_with: Some(DEFAULT_FAMILY),
        fetch: None,
    },
    Source {
        path: ARABIC,
        role: "the Arabic table's joined forms, and the fallback table's Arabic",
        kind: Kind::Arabic,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: HEBREW,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: THAI,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: DEVANAGARI,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: ARMENIAN,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: GEORGIAN,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: ETHIOPIC,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSans-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: MATH,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: true,
        licence: OFL,
        licence_file: Some("assets/fonts/NotoSansMath-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: DEJAVU,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: true,
        licence: BITSTREAM_VERA,
        licence_file: Some("assets/fonts/DejaVu-LICENSE.txt"),
        origin: "the crate's own face asset",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: NOTO_SANS,
        role: FALLBACK_ROLE,
        kind: Kind::Fallback,
        weight: Weight::Regular,
        core_fallback: true,
        licence: OFL,
        licence_file: Some("assets/NotoSans-LICENSE.txt"),
        origin: "the crate's own writer face",
        metric_compatible_with: None,
        fetch: None,
    },
    Source {
        path: "~/.cache/document-engine/measure/NotoSansMonoCJKjp-Regular.otf",
        role: "the East Asian fallback's line metrics",
        kind: Kind::EastAsian,
        weight: Weight::Regular,
        core_fallback: false,
        licence: OFL,
        licence_file: None,
        origin: "noto-cjk Sans2.004, fetched and never shipped",
        metric_compatible_with: None,
        fetch: Some(Fetch {
            url: "https://github.com/notofonts/noto-cjk/raw/Sans2.004/Sans/Mono/NotoSansMonoCJKjp-Regular.otf",
            bytes: 16_424_156,
            sha256: "4d01725be822d144cf9a56ade981e6fb920cd7a610b8fc24cc601a920beea5b9",
            version: "Version 2.004",
        }),
    },
];

/// The family the fetched program states, which its record states rather than reading it: the
/// record is checkable before the program is fetched.
const CJK_FAMILY: &str = "Noto Sans Mono CJK JP";

/// The crate's own root, which every path above is relative to.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Where the fetched East Asian program is, when the machine holds it: the path the record states for
/// it, which is relative to `$HOME`.
fn cjk_path() -> Option<PathBuf> {
    let recorded = &east_asian_source().path;
    let path = PathBuf::from(std::env::var_os("HOME")?).join(recorded.strip_prefix("~/")?);
    path.is_file().then_some(path)
}

/// The digest and size each program's record states, by path.
struct Recorded {
    path: String,
    sha256: String,
    bytes: Option<u64>,
}

/// The digests the committed record states, or none when there is no record yet.
fn recorded() -> Vec<Recorded> {
    let Ok(text) = std::fs::read_to_string(root().join("assets/docx-layout/sources.json")) else {
        return Vec::new();
    };
    let data: serde_json::Value = serde_json::from_str(&text).expect("the record is JSON");
    data["programs"]
        .as_array()
        .map(|programs| {
            programs
                .iter()
                .filter_map(|program| {
                    Some(Recorded {
                        path: program["path"].as_str()?.to_string(),
                        sha256: program["sha256"].as_str()?.to_string(),
                        bytes: program["bytes"].as_u64(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The program at `file`, refused when its bytes digest differently from, or are another size than,
/// the record entry for `key`.
fn open(file: &Path, key: &str, recorded: &[Recorded]) -> Program {
    let program = Program::open(file);
    if let Some(entry) = recorded.iter().find(|entry| entry.path == key) {
        assert!(
            program.sha256() == entry.sha256,
            "{key}: the program digests {}, not the recorded {} — a newer release of a face would silently move every line break",
            program.sha256(),
            entry.sha256
        );
        if let Some(bytes) = entry.bytes {
            let size = std::fs::metadata(file)
                .map(|data| data.len())
                .unwrap_or_default();
            assert!(
                size == bytes,
                "{key}: the program is {size} bytes, not the recorded {bytes}"
            );
        }
    }
    program
}

/// The positions of the programs a table measures, found by what they are measured for.
fn positions(wanted: impl Fn(&Source) -> bool) -> Vec<usize> {
    SOURCES
        .iter()
        .enumerate()
        .filter(|(_, source)| wanted(source))
        .map(|(at, _)| at)
        .collect()
}

/// The position of the one program of `kind` in `weight`.
fn position(kind: Kind, weight: Weight) -> usize {
    SOURCES
        .iter()
        .position(|source| source.kind == kind && source.weight == weight)
        .expect("the record names the program")
}

/// The position of the East Asian fallback, which is the one program the repository does not carry.
fn east_asian_at() -> usize {
    position(Kind::EastAsian, Weight::Regular)
}

/// The fetched East Asian program's record, which is the one [`SOURCES`] entry with a fetch.
fn east_asian_source() -> &'static Source {
    &SOURCES[east_asian_at()]
}

/// The programs the tables are measured from, opened once, in [`SOURCES`] order.
struct Programs {
    programs: Vec<Option<Program>>,
}

impl Programs {
    fn open(recorded: &[Recorded]) -> Self {
        let programs = SOURCES
            .iter()
            .map(|source| match source.fetch {
                Some(_) => cjk_path().map(|path| open(&path, source.path, recorded)),
                None => Some(open(&root().join(source.path), source.path, recorded)),
            })
            .collect();
        Programs { programs }
    }

    /// The program at `index`, which every table measures.
    fn at(&self, index: usize) -> &Program {
        self.programs[index]
            .as_ref()
            .expect("a program a table measures is present")
    }

    /// The programs at `positions`, in [`SOURCES`] order.
    fn chain(&self, positions: &[usize]) -> Vec<&Program> {
        positions.iter().map(|at| self.at(*at)).collect()
    }

    /// The fetched East Asian program, when the machine holds it.
    fn fetched(&self) -> Option<&Program> {
        self.programs[east_asian_at()].as_ref()
    }
}

// ── measurement ─────────────────────────────────────────────────────────────────────────────────

/// The code points the core table ranges over.
const CORE_RANGES: [[u32; 2]; 5] = [
    [32, 126],
    [160, 767],
    [880, 1279],
    [7680, 7935],
    [8192, 8959],
];

/// The digits a width string is written in.
const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ+/";

/// The Arabic letters the table states, in the order the program joins them.
const ARABIC_LETTERS: &str = "ءآأؤإئابةتثجحخدذرزسشصضطظعغفقكلمنهوىيپچژکگی";

/// The alefs a lam joins with into a ligature, in the order of their widths.
const LAM_ALEFS: &str = "آأإا";

/// One code point's token: its width, or none when no program of the chain draws it.
enum Token {
    Width(u32),
    None,
}

/// `value` in `count` base-64 digits, most significant first.
fn digits(value: u32, count: usize) -> String {
    assert!(
        (32 - value.leading_zeros()) as usize <= 6 * count,
        "{value} does not fit {count} base-64 digits"
    );
    (0..count)
        .rev()
        .map(|place| DIGITS[((value >> (6 * place)) & 63) as usize] as char)
        .collect()
}

/// The token string of `tokens`: each token once, and `*` with two digits for a run that repeats it.
fn encode(tokens: &[Token], width: usize) -> String {
    let encoded: Vec<String> = tokens
        .iter()
        .map(|token| match token {
            Token::Width(value) => digits(*value, width),
            Token::None => "!".to_string(),
        })
        .collect();
    let mut out = String::new();
    let mut at = 0;
    while at < encoded.len() {
        let mut run = 1;
        while at + run < encoded.len() && encoded[at + run] == encoded[at] {
            run += 1;
        }
        out.push_str(&encoded[at]);
        let mut more = run - 1;
        while more > 0 {
            let chunk = more.min(4095);
            out.push('*');
            out.push_str(&digits(chunk as u32, 2));
            more -= chunk;
        }
        at += run;
    }
    out
}

/// The width of `character` in `program`, in `per_em`ths of an em, or `None` when the program states
/// no glyph for it.
fn measured_at(program: &Program, character: char, per_em: f64) -> Option<u32> {
    program.advance(character).map(|advance| {
        (f64::from(advance) * per_em / f64::from(program.units_per_em())).round() as u32
    })
}

/// The measurement of every character of a table through `chain`, in order: the position in the
/// chain that measured the character, and the width it states.
fn weighed(chain: &[&Program], characters: &[char], per_em: f64) -> Vec<Option<(usize, u32)>> {
    characters
        .iter()
        .map(|character| {
            chain.iter().copied().enumerate().find_map(|(at, program)| {
                measured_at(program, *character, per_em).map(|width| (at, width))
            })
        })
        .collect()
}

/// The family names of a measurement chain, by position.
fn families<'a>(chain: &[&'a Program]) -> Vec<&'a str> {
    chain.iter().map(|program| program.family()).collect()
}

/// A line's height in thousandths of an em: ascender − descender + line gap, over the units per em.
fn line_height(program: &Program) -> f64 {
    f64::from(program.ascender()) * 1000.0 / f64::from(program.units_per_em())
        - f64::from(program.descender()) * 1000.0 / f64::from(program.units_per_em())
        + f64::from(program.line_gap()) * 1000.0 / f64::from(program.units_per_em())
}

/// A descent in thousandths of an em: −descender, over the units per em.
fn descent(program: &Program) -> f64 {
    -f64::from(program.descender()) * 1000.0 / f64::from(program.units_per_em())
}

// ── the tables ──────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Widths {
    ranges: Vec<[u32; 2]>,
    faces: Vec<CoreFace>,
    fallback_fonts: Vec<FallbackFont>,
}

#[derive(Serialize)]
struct CoreFace {
    name: &'static str,
    line_height: f64,
    descent: f64,
    regular: String,
    bold: String,
    fonts: String,
}

#[derive(Serialize)]
struct MoreWidths {
    ranges: Vec<[u32; 2]>,
    faces: Vec<MoreFace>,
    fallback_fonts: Vec<FallbackFont>,
}

#[derive(Serialize)]
struct MoreFace {
    name: &'static str,
    classes: Classes,
}

#[derive(Serialize)]
struct Classes {
    regular: Class,
    bold: Class,
}

#[derive(Serialize)]
struct Class {
    widths: String,
    fonts: String,
}

#[derive(Serialize)]
struct FallbackFont {
    name: String,
    ascent: i32,
    descent: i32,
    gap: i32,
}

#[derive(Serialize)]
struct Arabic {
    letters: String,
    lam_alefs: String,
    faces: Vec<ArabicFace>,
}

#[derive(Serialize)]
struct ArabicFace {
    name: &'static str,
    regular: String,
    bold: String,
}

#[derive(Serialize)]
struct EastAsian {
    faces: Vec<EastAsianFace>,
}

#[derive(Serialize)]
struct EastAsianFace {
    name: &'static str,
    #[serde(rename = "lineHeight")]
    line_height: f64,
    descent: f64,
    monospaced: bool,
}

/// What the record states about one table: how many code points it ranges over, how many widths one
/// string of it states as a number, and which program measured how many of them — each number once,
/// because a bold class states the regular's numbers.
struct Facts {
    code_points: u32,
    numbers: u32,
    measured: BTreeMap<String, u32>,
}

impl Facts {
    fn new(code_points: usize, numbers: usize) -> Self {
        Facts {
            code_points: code_points as u32,
            numbers: numbers as u32,
            measured: BTreeMap::new(),
        }
    }

    /// One more of the table's numbers a program measured.
    fn state(&mut self, family: &str) {
        *self.measured.entry(family.to_string()).or_default() += 1;
    }
}

/// The core table: the widths of the five ranges in both weights, and the line metrics of the face a
/// created document is measured in.
fn core(programs: &Programs) -> (Widths, Facts) {
    let characters: Vec<char> = CORE_RANGES
        .iter()
        .flat_map(|[first, last]| *first..=*last)
        .filter_map(char::from_u32)
        .collect();
    let face = programs.at(position(Kind::Core, Weight::Regular));
    let bold_face = programs.at(position(Kind::Core, Weight::Bold));
    let fallbacks = positions(|source| source.core_fallback);
    let regular_chain: Vec<&Program> = std::iter::once(face)
        .chain(fallbacks.iter().map(|at| programs.at(*at)))
        .collect();
    let bold_chain: Vec<&Program> = std::iter::once(bold_face)
        .chain(fallbacks.iter().map(|at| programs.at(*at)))
        .collect();
    let regular = weighed(&regular_chain, &characters, 1000.0);
    let bold = weighed(&bold_chain, &characters, 1000.0);
    // A mark, a default ignorable and a code point that is not a character take no room by rule, so
    // the table states no width for one: a number there would be a number nothing reads.
    let quiet = |measurements: Vec<Option<(usize, u32)>>| -> Vec<Option<(usize, u32)>> {
        measurements
            .into_iter()
            .zip(&characters)
            .map(|(measurement, character)| {
                if measurable(*character) {
                    measurement
                } else {
                    None
                }
            })
            .collect()
    };
    let regular = quiet(regular);
    let bold = quiet(bold);
    // The record states how many widths one string holds, so the two strings must state the same
    // ones: a character a face draws in bold alone would make that count ambiguous.
    assert!(
        regular
            .iter()
            .map(Option::is_some)
            .eq(bold.iter().map(Option::is_some)),
        "the two weights state widths for different code points, and the record counts one string"
    );
    let families = families(&regular_chain);
    let mut facts = Facts::new(characters.len(), regular.iter().flatten().count());
    for (at, _) in regular.iter().flatten() {
        facts.state(families[*at]);
    }
    // Index 0 of the chain is the face itself; every other face is one a character it cannot draw is
    // measured in, and a line holding that character is as tall as that face's line.
    let used = measured_faces(&regular, &bold, |at| at != 0);
    let fallback_fonts = fallback_faces(&regular_chain, &used);
    // The table states one fallback face per code point, so the two weights must measure each
    // character in the same one: a face that drew a character in bold alone would be listed and
    // referenced by nothing, and a bold line's height would come from the core face instead.
    let fonts = encode(&faces(&regular, &used), 1);
    assert!(
        fonts == encode(&faces(&bold, &used), 1),
        "a character is measured in another fallback face in bold, and the table states one"
    );
    (
        Widths {
            ranges: CORE_RANGES.to_vec(),
            faces: vec![CoreFace {
                name: DEFAULT_FAMILY,
                line_height: line_height(face),
                descent: descent(face),
                regular: encode(&widths(&regular), 2),
                bold: encode(&widths(&bold), 2),
                fonts,
            }],
            fallback_fonts,
        },
        facts,
    )
}

/// The width tokens of a chain's measurements.
fn widths(measurements: &[Option<(usize, u32)>]) -> Vec<Token> {
    measurements
        .iter()
        .map(|measurement| match measurement {
            Some((_, width)) => Token::Width(*width),
            None => Token::None,
        })
        .collect()
}

/// The face tokens of a chain's measurements: the index of the fallback face that measured the code
/// point, and no token for a character the chain's own face draws.
fn faces(measurements: &[Option<(usize, u32)>], used: &[usize]) -> Vec<Token> {
    measurements
        .iter()
        .map(|measurement| match measurement {
            Some((at, _)) => match used.iter().position(|used| used == at) {
                Some(index) => Token::Width(index as u32),
                None => Token::None,
            },
            None => Token::None,
        })
        .collect()
}

/// The chain indices that measured at least one of a table's numbers, in chain order.
fn measured_faces(
    regular: &[Option<(usize, u32)>],
    bold: &[Option<(usize, u32)>],
    wanted: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut used: Vec<usize> = regular
        .iter()
        .chain(bold)
        .flatten()
        .map(|(at, _)| *at)
        .filter(|at| wanted(*at))
        .collect();
    used.sort_unstable();
    used.dedup();
    used
}

/// The faces a table's classes draw in, with the metrics a line holding one of their characters is
/// measured by.
fn fallback_faces(chain: &[&Program], used: &[usize]) -> Vec<FallbackFont> {
    assert!(used.len() <= 16, "the fonts token is one base-64 digit");
    used.iter()
        .map(|at| {
            let program = chain[*at];
            FallbackFont {
                name: program.family().to_string(),
                ascent: (f64::from(program.ascender()) * 1000.0 / f64::from(program.units_per_em()))
                    .round() as i32,
                descent: (-f64::from(program.descender()) * 1000.0
                    / f64::from(program.units_per_em()))
                .round() as i32,
                gap: (f64::from(program.line_gap()) * 1000.0 / f64::from(program.units_per_em()))
                    .round() as i32,
            }
        })
        .collect()
}

/// Whether `character` is one the core table states.
fn in_core(character: char) -> bool {
    let code = character as u32;
    CORE_RANGES
        .iter()
        .any(|[first, last]| (*first..=*last).contains(&code))
}

/// The supplementary table: every character the core table does not state and at least one face of
/// the measurement chain draws, with the face each class draws it in.
fn more(programs: &Programs) -> (MoreWidths, Facts) {
    let fallbacks = programs.chain(&positions(|source| {
        matches!(source.kind, Kind::Arabic | Kind::Fallback)
    }));
    let characters: Vec<char> = (0..=0x10FFFF)
        .filter_map(char::from_u32)
        .filter(|character| measurable(*character) && !in_core(*character))
        .filter(|character| fallbacks.iter().any(|program| program.draws(*character)))
        .collect();
    let regular = weighed(&fallbacks, &characters, 10000.0);
    // The renderer draws bold from the regular member with unchanged advances, as `arabic` does, so
    // the bold class states the regular's numbers.
    let bold = regular.clone();
    let families = families(&fallbacks);
    let mut facts = Facts::new(characters.len(), regular.iter().flatten().count());
    for (at, _) in regular.iter().flatten() {
        facts.state(families[*at]);
    }
    // The faces the classes draw in, in measurement order: the first program of the chain that
    // measured a code point is a fallback face of the table, whatever its weight.
    let used = measured_faces(&regular, &bold, |_| true);
    let fallback_fonts = fallback_faces(&fallbacks, &used);
    let class = |measurements: &[Option<(usize, u32)>]| Class {
        widths: encode(&widths(measurements), 3),
        fonts: encode(&faces(measurements, &used), 1),
    };
    (
        MoreWidths {
            ranges: ranges(&characters),
            faces: vec![MoreFace {
                name: DEFAULT_FAMILY,
                classes: Classes {
                    regular: class(&regular),
                    bold: class(&bold),
                },
            }],
            fallback_fonts,
        },
        facts,
    )
}

/// `characters`, merged into ascending disjoint ranges.
fn ranges(characters: &[char]) -> Vec<[u32; 2]> {
    let mut ranges: Vec<[u32; 2]> = Vec::new();
    for character in characters {
        let code = *character as u32;
        match ranges.last_mut() {
            Some([_, last]) if *last + 1 == code => *last = code,
            _ => ranges.push([code, code]),
        }
    }
    ranges
}

/// The advance of the glyphs a context shapes the character at `cluster` as: the sum of the glyphs
/// that cluster holds, because a letter may be drawn as more than one, and `otherwise` when the
/// context states none.
fn advance_at(glyphs: &[(usize, f64)], cluster: usize, otherwise: f64) -> f64 {
    let mut found = false;
    let mut total = 0.0;
    for (at, advance) in glyphs {
        if *at == cluster {
            found = true;
            total += advance;
        }
    }
    if found { total } else { otherwise }
}

/// The Arabic table: the joined forms of the letters the program joins, measured by shaping.
fn arabic(programs: &Programs) -> (Arabic, Facts) {
    let letters: Vec<char> = ARABIC_LETTERS.chars().collect();
    let lam_alefs: Vec<char> = LAM_ALEFS.chars().collect();
    let arabic = programs.at(position(Kind::Arabic, Weight::Regular));
    let per_em = f64::from(arabic.units_per_em());
    let shaped = |text: &[char]| {
        let text: String = text.iter().collect();
        arabic.shaped(&text)
    };
    let tenths = |advance: f64| (advance * 10000.0 / per_em).round() as u32;
    let mut tokens: Vec<Token> = Vec::new();
    for letter in &letters {
        let isolated = advance_at(&shaped(&[*letter]), 0, 0.0);
        let final_form = advance_at(&shaped(&['\u{0628}', *letter]), 1, isolated);
        let initial = advance_at(&shaped(&[*letter, '\u{0628}']), 0, isolated);
        let medial = advance_at(&shaped(&['\u{0628}', *letter, '\u{0628}']), 1, isolated);
        for advance in [isolated, final_form, initial, medial] {
            tokens.push(Token::Width(tenths(advance)));
        }
    }
    for alef in &lam_alefs {
        let two = shaped(&['\u{0644}', *alef]);
        let first = advance_at(&two, 0, 0.0);
        let three = shaped(&['\u{0628}', '\u{0644}', *alef]);
        let second = advance_at(&three, 1, first);
        for advance in [first, second] {
            tokens.push(Token::Width(tenths(advance)));
        }
    }
    let tatweel = advance_at(&shaped(&['\u{0640}']), 0, 0.0);
    tokens.push(Token::Width(tenths(tatweel)));
    let encoded = encode(&tokens, 3);
    let facts = Facts {
        code_points: 0,
        numbers: tokens.len() as u32,
        measured: BTreeMap::from([(arabic.family().to_string(), tokens.len() as u32)]),
    };
    (
        Arabic {
            letters: ARABIC_LETTERS.to_string(),
            lam_alefs: LAM_ALEFS.to_string(),
            faces: vec![ArabicFace {
                name: DEFAULT_FAMILY,
                regular: encoded.clone(),
                bold: encoded,
            }],
        },
        facts,
    )
}

/// The East Asian fallback's line metrics, and the record's facts about them: the table ranges over no
/// code points, and the fetched program measured each metric the face states.
fn east_asian(program: &Program) -> (EastAsian, Facts) {
    let metrics = [line_height(program), descent(program)];
    let [line_height, descent] = metrics;
    let table = EastAsian {
        faces: vec![EastAsianFace {
            name: FALLBACK_EAST_ASIAN_FAMILY,
            line_height,
            descent,
            monospaced: true,
        }],
    };
    let numbers = u32::try_from(metrics.len()).expect("a face states a handful of metrics");
    (
        table,
        Facts {
            code_points: 0,
            numbers,
            measured: BTreeMap::from([(CJK_FAMILY.to_string(), numbers)]),
        },
    )
}

// ── the record ─────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Record {
    data: String,
    command: String,
    programs: Vec<ProgramRecord>,
    tables: Vec<TableRecord>,
    vertical: String,
    package: PackageRecord,
}

#[derive(Serialize)]
struct ProgramRecord {
    role: &'static str,
    family: String,
    weight: &'static str,
    version: String,
    sha256: String,
    licence: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    licence_file: Option<&'static str>,
    path: &'static str,
    origin: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    metric_compatible_with: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fetch: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<u64>,
}

#[derive(Serialize)]
struct TableRecord {
    file: &'static str,
    convention: &'static str,
    code_points: u32,
    numbers: u32,
    measured: BTreeMap<String, u32>,
}

#[derive(Serialize)]
struct PackageRecord {
    version: &'static str,
    parts: Vec<&'static str>,
    licence: &'static str,
}

/// The record that ships beside the data.
fn record(
    programs: &Programs,
    widths: Facts,
    more: Facts,
    arabic: Facts,
    east_asian: Facts,
) -> Record {
    let programs = SOURCES
        .iter()
        .zip(&programs.programs)
        .map(|(source, program)| {
            // The fetched program's version and digest are the ones the fetch pins, so a cache hit is
            // the file the record states rather than whatever release is lying there.
            let (family, version, sha256) = match &source.fetch {
                Some(fetch) => (
                    CJK_FAMILY.to_string(),
                    fetch.version.to_string(),
                    fetch.sha256.to_string(),
                ),
                None => {
                    let program = program.as_ref().expect("a program the instrument measured");
                    (
                        program.family().to_string(),
                        program.version().to_string(),
                        program.sha256().to_string(),
                    )
                }
            };
            ProgramRecord {
                role: source.role,
                family,
                weight: source.weight.stated(),
                version,
                sha256,
                licence: source.licence,
                licence_file: source.licence_file,
                path: source.path,
                origin: source.origin,
                metric_compatible_with: source.metric_compatible_with,
                fetch: source.fetch.as_ref().map(|fetch| fetch.url),
                bytes: source.fetch.as_ref().map(|fetch| fetch.bytes),
            }
        })
        .collect();
    let table = |file: &'static str, convention: &'static str, facts: Facts| TableRecord {
        file,
        convention,
        code_points: facts.code_points,
        numbers: facts.numbers,
        measured: facts.measured,
    };
    Record {
        data: "The Word layout data is this project's own measurement of the font programs below, cut to what a created Word document can reach: it is not the pinned `docx` package's tables. A path is relative to the crate root, except the one program the crate does not ship, which is relative to `$HOME` and fetched there.".to_string(),
        command: PROVENANCE.to_string(),
        programs,
        tables: vec![
            table(
                "widths.json",
                "two base-64 digits, whole thousandths of an em: round(advance × 1000 ÷ units per em); one token per code point of the ranges, one string per weight; `!` is no width and `*` with two base-64 digits repeats the token before it that many more times; a fonts token is one digit, the index of the fallback face that measured the code point in both weights, or `!` for one the face draws itself",
                widths,
            ),
            table(
                "more_widths.json",
                "three base-64 digits, tenths of a thousandth of an em: round(advance × 10000 ÷ units per em); `!` is no width; a fonts token is one digit, the index of the fallback face that measured the code point, and every code point states one",
                more,
            ),
            table(
                "arabic_widths.json",
                "three base-64 digits, tenths of a thousandth of an em: round(advance × 10000 ÷ units per em); the bold string repeats the regular's numbers, because Noto Sans Arabic has no bold member and the renderer draws bold from the regular with unchanged advances",
                arabic,
            ),
            table(
                "east_asian.json",
                "two metrics in thousandths of an em, unrounded as the program states them: (ascender − descender + line gap) × 1000 ÷ units per em and −descender × 1000 ÷ units per em",
                east_asian,
            ),
        ],
        vertical: "A line's height is (ascender − descender + line gap) over the units per em, and a descent is −descender over them; both come from `hhea`. The engine's Word line height is the same rule. A face's `line_height` and `descent` are unrounded as the program states them; a `fallback_fonts` entry's `ascent`, `descent` and `gap` are whole thousandths of an em, rounded.".to_string(),
        package: PackageRecord {
            version: "docx 9.12.0",
            parts: vec!["constants.json", "modules.json", "unicode.json"],
            licence: "assets/docx-layout/LICENSE",
        },
    }
}

// ── the files ──────────────────────────────────────────────────────────────────────────────────

/// The provenance the record states, which the ordinary test holds the committed record to.
const PROVENANCE: &str = "The project's layout measurement pass writes this record and the four tables beside it; it is not part of the published crate.";

/// The five files the instrument writes, in the order the record lists them.
const FILES: [&str; 5] = [
    "widths.json",
    "more_widths.json",
    "arabic_widths.json",
    "east_asian.json",
    "sources.json",
];

fn json<T: Serialize>(value: &T) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("the data serialises");
    text.push('\n');
    text
}

/// Every table as it is written, by the name [`FILES`] lists it under, and the record beside it: a
/// file the machine cannot measure is `None`.
fn tables() -> Vec<(&'static str, Option<String>)> {
    let recorded = recorded();
    let programs = Programs::open(&recorded);
    let (widths, widths_facts) = core(&programs);
    let (more, more_facts) = more(&programs);
    let (arabic, arabic_facts) = arabic(&programs);
    let (east_asian, east_asian_facts) = programs.fetched().map(east_asian).unzip();
    // Without the fetched program the record cannot state its table either: the four files are all
    // the instrument can produce, and the record is not one of them.
    let sources = east_asian_facts.map(|facts| {
        json(&record(
            &programs,
            widths_facts,
            more_facts,
            arabic_facts,
            facts,
        ))
    });
    let texts = [
        Some(json(&widths)),
        Some(json(&more)),
        Some(json(&arabic)),
        east_asian.as_ref().map(json),
        sources,
    ];
    FILES.iter().copied().zip(texts).collect()
}

/// Write every table. It refuses unless `DOCUMENT_ENGINE_RECORD=1` is set, and without the fetched
/// East Asian program, which is the one table it cannot measure.
pub(crate) fn run() -> i32 {
    if !crate::modes::recording_permitted() {
        crate::modes::err("measure: set DOCUMENT_ENGINE_RECORD=1 to rewrite the layout data");
        return 2;
    }
    let mut files: Vec<(&'static str, String)> = Vec::new();
    for (name, text) in tables() {
        // The one table the instrument cannot measure without the fetched program: the whole set is
        // refused rather than half written.
        let Some(text) = text else {
            crate::modes::err(&format!(
                "measure: the East Asian program is absent; fetch it to {}",
                east_asian_source().path
            ));
            return 2;
        };
        files.push((name, text));
    }
    let directory = root().join("assets/docx-layout");
    let partial = |name: &str| directory.join(format!("{name}.tmp"));
    // Every table is written beside its own name and only renamed once all five exist, so a failed
    // write leaves the committed set as it was. The renames themselves are sequential: one that fails
    // leaves the tables before it new and the rest as they were, which running the command again
    // finishes.
    for (name, text) in &files {
        if let Err(error) = std::fs::write(partial(name), text) {
            for (written, _) in &files {
                let _ = std::fs::remove_file(partial(written));
            }
            crate::modes::err(&format!("measure: {name}: {error}"));
            return 1;
        }
    }
    for (name, _) in &files {
        if let Err(error) = std::fs::rename(partial(name), directory.join(name)) {
            crate::modes::err(&format!("measure: {name}: {error}"));
            return 1;
        }
        crate::modes::out(&format!("measure: wrote assets/docx-layout/{name}"));
    }
    0
}

#[test]
fn the_committed_tables_are_what_the_programs_measure() {
    let directory = root().join("assets/docx-layout");
    for (name, text) in &tables() {
        let Some(measured) = text else {
            crate::modes::out(&format!(
                "measure: the East Asian program is absent; {name} was not checked"
            ));
            continue;
        };
        let committed = std::fs::read_to_string(directory.join(name))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(
            committed == *measured,
            "{name} is not what the programs measure; rewrite it with the layout measurement pass"
        );
    }
}

#[test]
fn the_record_counts_what_each_table_states() {
    // `sources.json`'s counts are a restatement of each table. `the_committed_tables_are_what_the
    // _programs_measure` holds both to the programs where the machine can measure them; this holds
    // them to each other, which is what is left to check without the fetched East Asian program.
    let directory = root().join("assets/docx-layout");
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(directory.join(name))
                .unwrap_or_else(|error| panic!("{name}: {error}")),
        )
        .expect("a table is JSON")
    };
    for table in read("sources.json")["tables"]
        .as_array()
        .expect("the record states its tables")
    {
        let file = table["file"].as_str().expect("a file");
        let data = read(file);
        let code_points: u64 = data["ranges"]
            .as_array()
            .map(|ranges| {
                ranges
                    .iter()
                    .map(|range| {
                        let pair = range.as_array().expect("a range is a pair");
                        pair[1].as_u64().expect("a last") - pair[0].as_u64().expect("a first") + 1
                    })
                    .sum()
            })
            .unwrap_or(0);
        assert_eq!(
            table["code_points"].as_u64(),
            Some(code_points),
            "{file}: the code points are not its ranges'"
        );
        let measured: u64 = table["measured"]
            .as_object()
            .expect("measurements")
            .values()
            .map(|count| count.as_u64().expect("a count"))
            .sum();
        assert_eq!(
            table["numbers"].as_u64(),
            Some(measured),
            "{file}: the numbers are not the measurements' sum"
        );
        if file == "east_asian.json" {
            // The table states no widths: its numbers are the metrics of the faces it names.
            let metrics: u64 = data["faces"]
                .as_array()
                .expect("faces")
                .iter()
                .map(|face| {
                    face.as_object()
                        .expect("a face")
                        .values()
                        .filter(|value| value.is_number())
                        .count() as u64
                })
                .sum();
            assert_eq!(
                table["numbers"].as_u64(),
                Some(metrics),
                "{file}: the numbers are not the metrics it states"
            );
        }
    }
}
