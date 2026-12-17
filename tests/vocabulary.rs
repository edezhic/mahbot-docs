//! The vocabulary has one home, and this is the check that keeps it one.
//!
//! Every numeric bound in the `reading`, `limits`, `engine` and `render` sections and every printed
//! mark in `vocabulary.json` is read here, and the crate's own sources are scanned for a literal that
//! repeats one. A match fails the test: a bound or a mark belongs in the data file, and the code
//! reads it from there. What the scan sees and what it cannot see are recorded once, in
//! `VOCABULARY.md`.
//!
//! The formula library's function files (`src/formula/functions/`) state Excel's own function
//! semantics — an argument position, a radix, a calendar constant — not a bound this engine
//! enforces, so the whole vocabulary's numbers are not scanned there. The engine's own `formula_*`
//! bounds are still scanned in that directory, so a bound hard-coded in the largest part of the
//! formula half is not invisible to the invariant; the evaluator and parser that read the `engine`
//! section are scanned like any other source.
//!
//! A word or a number that the reader needs as *format knowledge* — a PDF field kind, an Info
//! dictionary key, a Word part name, a BIFF format code, Excel's last column — is not a
//! restatement of a mark or a bound. Those are named one by one in [`FORMAT_NAMES`] and
//! [`EXEMPTIONS`], each tied to the file it applies to with its reason and, for a number, how many
//! occurrences of it the file states; a test proves every entry still collides with a vocabulary
//! value and covers exactly what its file states, so the list cannot rot into silence and cannot mask
//! a bound restated beside it. A number under `src/writing/docx/` states in the same entry what it
//! counts, and the restatement rule reads that field rather than the exemption's prose: a number
//! whose quantity is the bound's is the bound restated. That rule matches words rather than
//! meanings, so it has a blind spot of its own, stated beside [`names_the_same_quantity`].

#[expect(
    dead_code,
    reason = "the shared helper module is larger than this target's use of it"
)]
mod common;

use document_engine::vocabulary::{Producer, vocabulary};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The crate's own root.
fn root() -> &'static Path {
    common::root()
}

/// The files the restatement scan reads: every source in the crate except the generated corpus.
///
/// `src/test_support/` is generated test data, not the engine's statement of a bound, so the
/// document names and round numbers in it are not scanned. `tests/` is not scanned either: a test
/// necessarily spells a mark to exercise it, and a test that needs a bound reads it from the
/// vocabulary.
fn sources() -> Vec<PathBuf> {
    let corpus = root().join("src").join("test_support");
    // The function library states Excel's own function semantics: an argument position, a radix,
    // the year `YEARFRAC` counts from. Those numbers are the format's knowledge, not a bound this
    // engine enforces, so the whole vocabulary is not scanned there; the engine's own `formula_*`
    // bounds are scanned by their own check, and the evaluator and parser that read the `engine`
    // section are scanned like any other source.
    let functions = root().join("src").join("formula").join("functions");
    common::rust_files(&root().join("src"))
        .into_iter()
        .filter(|path| !path.starts_with(&corpus) && !path.starts_with(&functions))
        .collect()
}

/// Every number in `value`, recursively, as its `f64` bit pattern.
fn numbers(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Number(number) => {
            if let Some(float) = number.as_f64() {
                out.insert(float.to_bits());
            }
        }
        Value::Array(values) => values.iter().for_each(|value| numbers(value, out)),
        Value::Object(values) => values.values().for_each(|value| numbers(value, out)),
        _ => {}
    }
}

/// The numeric bounds the crate states: every value the `reading` section (`read`/`render_page`'s
/// own numbers and the caller policy stated beside them), the `limits` section (the reader and
/// producer caps) and the `engine` section (the caps the engine states for itself)
/// holds.
///
/// A literal repeating one is a second statement of it. The crate reads every entry its own halves
/// enforce from the vocabulary; a caller-enforced entry (the prefix it peeks, the size it refuses,
/// the pictures it delivers, the text it spills) has no crate-side consumer, so only the scan, not
/// the bound-read test, holds it.
///
/// The `render` section's one-point thresholds are not bounds: they are the smallest gap or box
/// that counts, and a literal repeating one of those is not a second statement of a limit. They are
/// named in [`NOT_A_BOUND`] with their reason. The section's other entries are bounds and are
/// scanned ([`all_bounds`]). The canvas a document stating none is drawn on is not in `render` at
/// all: it is the `page` section, the rendering half's own. `reading_order` is not scanned, for the
/// reason `VOCABULARY.md` states.
fn all_bounds() -> Vec<f64> {
    let mut bits = BTreeSet::new();
    let json = document_engine::vocabulary::json();
    for section in ["reading", "limits", "engine"] {
        numbers(&json[section], &mut bits);
    }
    let mut render = json["render"].clone();
    if let Some(entries) = render.as_object_mut() {
        for (name, _) in NOT_A_BOUND {
            entries.remove(*name);
        }
    }
    numbers(&render, &mut bits);
    bits.into_iter().map(f64::from_bits).collect()
}

/// The `render` entries the restatement scan leaves out, with why: the three thresholds a line or a
/// picture is grouped by. `enforced` answers who applies a value; this list answers what the scan
/// treats as a cap an input must stay under, and a threshold is not one — a literal repeating a
/// threshold is a second statement of it, not of a limit. The page a document stating none is drawn
/// on is not here because it is not in `render` at all: it is the `page` section, the rendering
/// half's own, and it states no bound.
const NOT_A_BOUND: &[(&str, &str)] = &[
    (
        "line_band_pt",
        "how far apart two baselines still belong to one line",
    ),
    (
        "line_gap_pt",
        "the smallest gap between two runs that counts as a space",
    ),
    (
        "min_picture_pt",
        "the smallest box that counts as a picture",
    ),
];

/// The values one `derived_marks` section prints: the entry's own example, kind or key, located
/// by its own field so a reordering of the rules does not move a mark.
fn derived_marks(section: &str, value: &Value) -> Vec<String> {
    match section {
        "docx_marks" => value
            .as_array()
            .unwrap_or_else(|| panic!("the rules state `{section}` as a list of marks"))
            .iter()
            .map(|mark| {
                mark["example"]
                    .as_str()
                    .expect("a docx mark's example")
                    .to_string()
            })
            .collect(),
        "docx_peripheral_parts" => value
            .as_array()
            .unwrap_or_else(|| panic!("the rules state `{section}` as a list of parts"))
            .iter()
            .filter(|part| part.get("part").is_some())
            .map(|part| {
                part["kind"]
                    .as_str()
                    .expect("a peripheral part's kind")
                    .to_string()
            })
            .collect(),
        "pdf_metadata_fields" => value
            .as_array()
            .unwrap_or_else(|| panic!("the rules state `{section}` as a list of fields"))
            .iter()
            .map(|field| {
                field["key"]
                    .as_str()
                    .expect("a metadata field's key")
                    .to_string()
            })
            .collect(),
        _ => match value {
            Value::Object(table) => table
                .values()
                .map(|mark| mark.as_str().expect("a rule mark is a string").to_string())
                .collect(),
            Value::Array(items) => items
                .iter()
                .map(|mark| mark.as_str().expect("a rule mark is a string").to_string())
                .collect(),
            _ => panic!("the rules state `{section}` as a table of marks"),
        },
    }
}

/// Every mark the crate's sources could print, before any format knowledge is set aside.
fn all_marks() -> Vec<String> {
    let json = document_engine::vocabulary::json();
    let mut marks = Vec::new();
    for mark in json["marks"]
        .as_object()
        .expect("the vocabulary states its marks")
        .values()
    {
        let printed_by = mark["printed_by"]
            .as_array()
            .expect("a mark states who prints it");
        if printed_by
            .iter()
            .any(|producer| matches!(producer.as_str(), Some("reading" | "writing" | "rendering")))
        {
            marks.push(
                mark["text"]
                    .as_str()
                    .expect("a mark is a string")
                    .to_string(),
            );
        }
    }
    for (section, _) in json["derived_marks"]
        .as_object()
        .expect("the vocabulary states its derived marks")
    {
        marks.extend(derived_marks(section, &json["rules"][section]));
    }
    // The fragments a created document's Word-only refusal is composed from are not marks of their
    // own, but a fragment spelled in code is a second statement of it, so they are scanned as one.
    for fragment in json["create"]["word_only_features"]
        .as_object()
        .expect("the vocabulary states the Word-only features")
        .values()
    {
        marks.push(
            fragment
                .as_str()
                .expect("a Word-only feature is a fragment")
                .to_string(),
        );
    }
    marks.sort();
    marks.dedup();
    marks
}

/// Names that are format knowledge rather than a printed mark, each tied to the file that states
/// it and the reason it is not a restatement. Every entry must still occur in [`all_marks`].
///
/// The file is part of the entry: a name is exempt only where the reader matches the format, so a
/// hard-coded printed word anywhere else still fails the scan. The mark the reader prints, where it
/// prints one, is read from the vocabulary (`pdf_field_kinds`, `pdf_metadata_fields`,
/// `docx_peripheral_parts`); the literal in the source is the reader matching the format, not a
/// second copy of the printed word.
const FORMAT_NAMES: &[(&str, &[(&str, &str)])] = &[
    (
        "src/writing/docx/create/parts.rs",
        &[(
            "default",
            "the `w:type` a section's header and footer reference states",
        )],
    ),
    (
        "src/writing/pdf/serialise.rs",
        &[(
            "null",
            "the keyword the format states for a null object, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/render/xlsx.rs",
        &[(
            "row",
            "the `<row>` element's local name, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/formula/book.rs",
        &[(
            "row",
            "the `<row>` element's local name, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/formula/lexer.rs",
        &[
            (
                "TRUE",
                "the formula grammar's logical literal, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the formula grammar's logical literal, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/formula/eval.rs",
        &[
            (
                "TRUE",
                "the word a text is read as a logical value with, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the word a text is read as a logical value with, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/formula/criteria.rs",
        &[
            (
                "TRUE",
                "the word a criterion states a logical value with, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the word a criterion states a logical value with, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/formula/functions/mod.rs",
        &[
            (
                "TRUE",
                "the `TRUE()` function's name, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the `FALSE()` function's name, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/formula/manifest.rs",
        &[
            (
                "TRUE",
                "the `TRUE()` function's name, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the `FALSE()` function's name, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/render/docx/numbering.rs",
        &[(
            "none",
            "the numbering and page-number format value for no marker, format knowledge rather \
             than a printed word",
        )],
    ),
    (
        "src/render/docx.rs",
        &[
            (
                "page",
                "a `wp:positionH`/`wp:positionV` reference, format knowledge rather than a printed word",
            ),
            (
                "column",
                "a `wp:positionH` reference, format knowledge rather than a printed word",
            ),
            (
                "line",
                "a `wp:positionV` reference, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the `w:val` a run's `w:ligatures` states for no ligatures, format knowledge rather \
                 than a printed word",
            ),
            (
                "square",
                "the VML `endcap` value, format knowledge rather than a printed annotation word",
            ),
        ],
    ),
    (
        "src/render/pptx.rs",
        &[
            (
                "title",
                "a `p:ph` placeholder type, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the `u` and `strike` values a run states for no decoration, format knowledge \
                 rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/layout/read.rs",
        &[
            ("page", "the `w:type` a `w:br` states for a page break"),
            (
                "none",
                "the `w:val` a table border states for no border, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/create/serialise.rs",
        &[
            (
                "title",
                "the empty `title` attribute a created drawing's `wp:docPr` states",
            ),
            (
                "none",
                "the `cstate` attribute a created picture's `a:blip` states",
            ),
            ("page", "the `w:type` a `w:br` states for a page break"),
        ],
    ),
    (
        "src/writing/docx/create/body.rs",
        &[
            ("text", "the `text` field a content block states"),
            ("footnote", "the `footnote` field a paragraph block states"),
        ],
    ),
    (
        "src/writing/docx/create/fields.rs",
        &[
            ("page", "the `{page}` token a header or a footer states"),
            ("pages", "the `{pages}` token a header or a footer states"),
        ],
    ),
    (
        "src/writing/pptx/mod.rs",
        &[
            ("title", "the `title` value an `add_slide` names"),
            ("text", "the `text` value an edit names"),
        ],
    ),
    (
        "src/writing/pptx/layout.rs",
        &[(
            "title",
            "the `p:ph` placeholder type, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/deck.rs",
        &[(
            "title",
            "the `p:ph` placeholder type, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/pptx/create/complete.rs",
        &[(
            "title",
            "the `<p:ph type=\"title\">` value a slide's title placeholder is matched by",
        )],
    ),
    (
        "src/writing/pptx/text.rs",
        &[
            ("text", "the `text` value an edit names"),
            ("row", "the `row` key a cell address names"),
            (
                "underline",
                "the `<a:rPr>` attribute a `format_text` toggle writes",
            ),
            (
                "highlight",
                "DrawingML's `CT_TextCharacterProperties` child name the fill order lists",
            ),
            (
                "none",
                "the `u` attribute value DrawingML writes for no underline",
            ),
        ],
    ),
    (
        "src/detect.rs",
        &[("text", "a plain-text extension the name is classified by")],
    ),
    (
        "src/reading/marks.rs",
        &[
            (
                "created",
                "the Info dictionary's `/CreationDate` key the description matches",
            ),
            (
                "modified",
                "the Info dictionary's `/ModDate` key the description matches",
            ),
            (
                "title",
                "the Info dictionary's `/Title` key the description matches",
            ),
            (
                "author",
                "the Info dictionary's `/Author` key the description matches",
            ),
            (
                "subject",
                "the Info dictionary's `/Subject` key the description matches",
            ),
            (
                "keywords",
                "the Info dictionary's `/Keywords` key the description matches",
            ),
            (
                "creator",
                "the Info dictionary's `/Creator` key the description matches",
            ),
            (
                "producer",
                "the Info dictionary's `/Producer` key the description matches",
            ),
            (
                "line",
                "the PDF annotation subtype `/Line` the reader matches and the annotation template's `line` placeholder",
            ),
        ],
    ),
    (
        "src/reading/mod.rs",
        &[(
            "pages",
            "the `pages` placeholder name the page-list description takes",
        )],
    ),
    (
        "src/writing/pdf/mod.rs",
        &[
            (
                "page",
                "the `page` placeholder name the page-number sentences take",
            ),
            (
                "pages",
                "the `pages` placeholder name the resize note's page list takes",
            ),
        ],
    ),
    (
        "src/writing/pdf/text.rs",
        &[
            (
                "pages",
                "the request's page-selection key, not the note's page noun",
            ),
            (
                "text",
                "the request's text key and the note's own subject word",
            ),
            (
                "stamp",
                "the request's stamp key and the note's own subject word",
            ),
        ],
    ),
    (
        "src/operation.rs",
        &[(
            "text",
            "the `pdf_text` request's own key, not the field-kind word the catalogue prints",
        )],
    ),
    (
        "src/writing/pdf/picture.rs",
        &[(
            "pages",
            "the request's page-selection key, not the note's page noun",
        )],
    ),
    (
        "src/writing/pdf/scan.rs",
        &[(
            "null",
            "the PDF keyword that states a null object, which the body walk matches rather than prints",
        )],
    ),
    (
        "src/writing/pdf/create.rs",
        &[(
            "text",
            "the `text` key a content block names, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/create.rs",
        &[(
            "footnote",
            "the `footnote` key a block carries, which the shared rules name as a peripheral part kind",
        )],
    ),
    (
        "src/writing/pptx/create/mod.rs",
        &[(
            "text",
            "the `text` key a content block names, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/pdf/page.rs",
        &[
            (
                "producer",
                "the `pdf_metadata_fields` key a fresh document's description names",
            ),
            (
                "created",
                "the `pdf_metadata_fields` key a fresh document's description names",
            ),
            (
                "modified",
                "the `pdf_metadata_fields` key an edited document's description advances",
            ),
        ],
    ),
    (
        "src/reading/ooxml/chart.rs",
        &[("title", "a chart title element the reader matches")],
    ),
    (
        "src/reading/ooxml/docx.rs",
        &[
            (
                "footnote",
                "a Word package part (`word/footnotes.xml`) and the word the note label prints through `docx_peripheral_parts`",
            ),
            (
                "endnote",
                "a Word package part (`word/endnotes.xml`) and the word the note label prints through `docx_peripheral_parts`",
            ),
            (
                "comment",
                "a Word package part (`word/comments.xml`) and the word the note label prints through `docx_peripheral_parts`",
            ),
        ],
    ),
    (
        "src/reading/ooxml/xlsx.rs",
        &[
            ("author", "the `author` element a comment part carries"),
            (
                "text",
                "the `text` element a comment or shared string carries",
            ),
            ("comment", "the `comment` element a comments part carries"),
            ("row", "a spreadsheet `<row>` element the reader matches"),
        ],
    ),
    (
        "src/writing/fill/workbook.rs",
        &[(
            "row",
            "a spreadsheet `<row>` element the workbook fill walks",
        )],
    ),
    (
        "src/reading/ooxml.rs",
        &[
            ("title", "a presentation title element the reader matches"),
            (
                "author",
                "the `author` name a presentation comment resolves",
            ),
            ("text", "the `text` name a presentation comment resolves"),
        ],
    ),
    (
        "src/writing/docx/mod.rs",
        &[(
            "underline",
            "the `underline` property a format names, the format's own key rather than a printed word",
        )],
    ),
    (
        "src/writing/docx/blocks.rs",
        &[(
            "text",
            "the `text` key an added paragraph names, and the `w:t` element an edit addresses",
        )],
    ),
    (
        "src/writing/docx/format.rs",
        &[
            (
                "highlight",
                "a run property in ECMA-376's `EG_RPrBase` sequence",
            ),
            (
                "none",
                "the `ST_Underline` value that draws no underline, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/marks.rs",
        &[(
            "page",
            "the `w:type=\"page\"` value a page break is told apart by",
        )],
    ),
    (
        "src/writing/docx/text.rs",
        &[(
            "page",
            "the `w:type=\"page\"` value a page break is told apart by",
        )],
    ),
    (
        "src/writing/xlsx/mod.rs",
        &[
            (
                "row",
                "the SpreadsheetML `<row>` element's own name, format knowledge rather than the printed noun",
            ),
            (
                "column",
                "the `column` axis a shift and a `format_cells` target name, the format's own word rather than a printed noun",
            ),
            (
                "underline",
                "the `underline` property a format names, the format's own key rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/xlsx/shift.rs",
        &[(
            "selection",
            "the `<selection>` element's own name a pane shift matches, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/render/shape/definitions.rs",
        &[(
            "none",
            "the `fill` attribute value a preset path states for no fill, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/render/shape/paint.rs",
        &[(
            "none",
            "the `a:headEnd`/`a:tailEnd` type value for no arrowhead, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/render/shape/geometry.rs",
        &[
            (
                "line",
                "the VML `<v:line>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "polyline",
                "the VML `<v:polyline>` element's local name, format knowledge rather than a printed word",
            ),
        ],
    ),
];

/// The marks the scan looks for in `path`: every mark the crate could print, less the format names
/// this file states.
fn marks_for(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    let format: BTreeSet<&str> = FORMAT_NAMES
        .iter()
        .filter(|(file, _)| text.ends_with(file))
        .flat_map(|(_, names)| names.iter().map(|(name, _)| *name))
        .collect();
    all_marks()
        .into_iter()
        .filter(|mark| !format.contains(mark.as_str()))
        .collect()
}

/// A number a source states that the restatement scan accepts: the one file that states it, the
/// value, how many occurrences of it the file states, what the number counts, and why it is not a
/// vocabulary bound restated.
struct Exemption {
    file: &'static str,
    value: f64,
    /// How many occurrences of `value` the file states.
    count: usize,
    /// What the number counts, where it coincides with a vocabulary bound: the restatement rule
    /// compares it with the bound's own key. The layout's numbers state one, because the data they
    /// are read from states a quantity for each; an exemption whose reason already tells it from the
    /// bound it coincides with states none.
    quantity: &'static str,
    /// A source token the literal stands beside: an entry with a site accounts only for the
    /// occurrences on lines containing it, so one file can state the value for several purposes
    /// with one entry each; empty when the entry accounts for every occurrence in its file.
    site: &'static str,
    /// Why the exemption is legitimate: format knowledge or a loop bound the vocabulary does not
    /// state.
    reason: &'static str,
}

/// Specification constants and implementation loop bounds the reader needs, each tied to the one
/// file that states it, the value, how many occurrences of it the file states, what the number
/// counts and the reason it is not a restatement of a reading or `limits` bound.
///
/// The file, the value, the count and an optional site are the scope: a further occurrence of the
/// same number in the same file is a finding until it is reviewed into an entry, and the same number
/// in another file is a finding already. An entry with a site accounts only for occurrences on lines
/// containing that token, so one file can state the same value for several purposes with one entry
/// each; a site-less entry is the only entry for its file and value. The number scan is a cheap
/// heuristic;
/// the guarantee that a bound the crate's own halves enforce is read from the vocabulary is
/// [`every_bound_the_crate_enforces_is_read_from_the_vocabulary`].
const EXEMPTIONS: &[Exemption] = &[
    // ── a format's own encoding range ───────────────────────────────────────────────────────────
    Exemption {
        file: "src/font/cff.rs",
        value: 32767.0,
        count: 1,
        quantity: "the largest integer a CFF DICT operand states as a 16-bit value",
        site: "",
        reason: "the encoding bound of the format's own operand type, not a bound this engine \
                 enforces; it collides with the longest text a cell may hold only as a number",
    },
    // ── a function's own argument limit ─────────────────────────────────────────────────────────
    Exemption {
        file: "src/formula/functions/maths.rs",
        value: 255.0,
        count: 1,
        quantity: "the zeroes `BASE` pads its answer to, which Excel caps at 255",
        site: "",
        reason: "Excel's own limit on `BASE`'s third argument, not a bound this engine enforces: a \
                 longer one is `#NUM!` there and here, and the text a cell may hold is \
                 `formula_text_output_max`, which every text path reads",
    },
    // ── Excel's own iteration defaults ──────────────────────────────────────────────────────────
    Exemption {
        file: "src/formula/book.rs",
        value: 100.0,
        count: 1,
        quantity: "the passes a workbook that states no iteration count asks for",
        site: "",
        reason: "Excel's own default for a workbook that turns iteration on and states no count, \
                 not a bound this engine enforces: the engine's own pass cap is \
                 `formula_iterations_max`, which the same file reads",
    },
    // ── the engine's own placement for a placeholder no part frames ─────────────────────────────
    Exemption {
        file: "src/deck.rs",
        value: 10.0,
        count: 1,
        quantity: "the 16:9 deck's width in inches",
        site: "",
        reason: "the 16:9 deck every self-placed measurement is drawn on: the engine's own geometry, \
                 not a bound this engine enforces",
    },
    // ── the created Word document's own numbers ──────────────────────────────────────────────────
    Exemption {
        file: "src/writing/docx/create/link.rs",
        value: 255.0,
        count: 1,
        quantity: "a hyperlink fragment's bytes, which Word caps",
        site: "",
        reason: "the longest fragment Word writes as a hyperlink's own anchor: Word's own limit, \
         not a bound this engine enforces",
    },
    Exemption {
        file: "src/writing/docx/layout/read.rs",
        value: 100.0,
        count: 1,
        quantity: "a character scale in percent",
        site: "",
        reason: "a character scale of a hundred percent, the unit a run's `w:w` states",
    },
    Exemption {
        file: "src/writing/docx/layout/read.rs",
        value: 16.0,
        count: 1,
        quantity: "the links of a style chain a lookup follows",
        site: "",
        reason: "the most style links a chain is followed through, an implementation's own loop bound",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 10.0,
        count: 2,
        quantity: "the points a run that states no size is measured at",
        site: "",
        reason: "the size in points a Word layout measures a run that states none at, and the tenth of a \
         thousandth the supplementary tables count a width in",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 3.0,
        count: 4,
        quantity: "the digits a width token is written in",
        site: "",
        reason: "the three base-64 digits a supplementary or Arabic width token is written in, and the \
         three bytes `*` and its two digits take",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 4.0,
        count: 2,
        quantity: "the forms an Arabic letter is joined in",
        site: "",
        reason: "the four forms an Arabic letter is joined in, and the four lam-alef ligature slots",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 1000.0,
        count: 1,
        quantity: "the thousandths of an em a width is stated in",
        site: "",
        reason: "the thousandths of an em a width is stated in",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 64.0,
        count: 1,
        quantity: "the base of the width digits' encoding",
        site: "",
        reason: "the base of the width tables' own base-64 digit encoding, not a bound",
    },
    Exemption {
        file: "src/writing/docx/layout/text.rs",
        value: 100.0,
        count: 1,
        quantity: "a character scale in percent",
        site: "",
        reason: "a character scale of a hundred percent, the unit `w:w` states a scale in",
    },
    // ── the presentation edit's geometry ────────────────────────────────────────────────────────
    Exemption {
        file: "src/writing/pptx/mod.rs",
        value: 100.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "DrawingML states a text size in hundredths of a point, not a bound the vocabulary names: \
         the edit path's title and table and the created deck's runs each convert with it",
    },
    Exemption {
        file: "src/writing/pptx/mod.rs",
        value: 256.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the lowest `<p:sldId>` id a real deck uses, which a created deck's first slide takes and \
         an entry the edit path adds steps past; not a bound",
    },
    Exemption {
        file: "src/writing/pptx/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the shape id the body placeholder of a generated slide takes, after the group's own id 1",
    },
    Exemption {
        file: "src/writing/pptx/text.rs",
        value: 100.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "DrawingML states a text size in hundredths of a point, not a bound the vocabulary names",
    },
    Exemption {
        file: "src/writing/pptx/text.rs",
        value: 6.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the six members of DrawingML's `EG_FillProperties` choice group",
    },
    // ── pdf-lib's LZW decoder ─────────────────────────────────────────────────────────────
    // The filter's own code space: the literals it starts with and the codes one block of its
    // decoder holds. Both are format knowledge, and neither is a bound this engine enforces.
    Exemption {
        file: "src/writing/pdf/lzw.rs",
        value: 256.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the literal codes an LZW table starts with, past which a code names a sequence",
    },
    Exemption {
        file: "src/writing/pdf/lzw.rs",
        value: 512.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the codes one block of pdf-lib's decoder holds, which is how many zero codes a \
         stream that ends inside a block is padded with",
    },
    // ── the subset a produced PDF embeds ────────────────────────────────────────────────────────
    // An sfnt's own record sizes and field offsets: none is a bound the vocabulary states.
    Exemption {
        file: "src/writing/pdf/font.rs",
        value: 6.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the six letters a subset tag is",
    },
    Exemption {
        file: "src/writing/pdf/font.rs",
        value: 1000.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "PDF glyph space: a width is stated in thousandths of an em, and a face that states \
         no em is read in that space's own",
    },
    // ── the engine's font layer ─────────────────────────────────────────────────────────────────
    // A page's passes are one picture, and a pixel is the four channels a picture is written in.
    Exemption {
        file: "src/font/pdf/draw.rs",
        value: 4.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the four channels of one RGBA pixel: a pass's picture read against the page's own, \
         and the pass's own pixels written over it",
    },
    // A font file's own record sizes, field offsets, format numbers and operand encodings: none is
    // a bound the vocabulary states, and each is the format's rather than this engine's.
    Exemption {
        file: "src/font/tables.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the sixteen bytes of one sfnt table record",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 6.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the six bytes of the `name` table's header before its records, the name id of the \
         PostScript name, and the byte a `name` record's id sits at",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 4.0,
        count: 11,
        quantity: "",
        site: "",
        reason: "the four bytes of a 32-bit word and of a table tag, and the byte offsets a `name`, \
         `OS/2` and `post` record states at byte 4",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 8.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "a table record's offset, a `name` record's length at byte 8, and the byte `OS/2` \
         states its embedding permission at",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 3.0,
        count: 7,
        quantity: "",
        site: "",
        reason: "the Microsoft platform id a `name` record is read from, the score its Unicode \
         record earns, the three name ids the reader keeps, and the three bytes a 24-bit number \
         states a code point in",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 10.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a `name` record's string offset at byte 10, and the UCS-4 encoding id whose \
         records are read",
    },
    Exemption {
        file: "src/font/tables.rs",
        value: 128.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the 128 characters a MacRoman name record states above ASCII",
    },
    // The scan reads the same records at the same offsets, from a file rather than from bytes in
    // hand: an sfnt table record, a layout table's header and its script records. Each is the
    // format's own arithmetic, not a bound the vocabulary states.
    Exemption {
        file: "src/font/system.rs",
        value: 16.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the sixteen bytes of one sfnt table record, and the stride between two of them",
    },
    Exemption {
        file: "src/font/system.rs",
        value: 10.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the ten bytes of a `GSUB` or `GPOS` header before its script list, and the length \
         that header must have",
    },
    Exemption {
        file: "src/font/system.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the byte a table record states its offset at",
    },
    Exemption {
        file: "src/font/system.rs",
        value: 6.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the six bytes of a script record, the stride between two of them, and how many fit \
         in a table",
    },
    Exemption {
        file: "src/font/system.rs",
        value: 4.0,
        count: 8,
        quantity: "",
        site: "",
        reason: "the four bytes of a tag and of a 32-bit word, and the byte a layout table states its \
         script list offset at",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 3.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "the Microsoft platform id whose subtables are read, and the bytes a variation \
         selector record, a default range and a variation mapping state their second field at",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 4.0,
        count: 10,
        quantity: "",
        site: "",
        reason: "the format of the basic plane's segmented map — in the order the formats are tried \
         and as the name the subtable is read by — the byte a subtable's offset sits at, and the \
         four bytes of a variation default table's count, of its first record and of one mapping",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 6.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the format of the trimmed list map, the byte a format 6 subtable's first code and a \
         format 4 subtable's segment count sit at, and the byte a format 14 subtable states its \
         selector count at",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 8.0,
        count: 5,
        quantity: "",
        site: "",
        reason: "the eight bytes of one encoding record, the byte a format 6 subtable's entry count \
         sits at, and the format-8 name in a refusal",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 10.0,
        count: 5,
        quantity: "",
        site: "",
        reason: "the UCS-4 encoding id, the byte a format 6 subtable's glyph ids start at, the \
         format-10 name in a refusal, and the ten bytes a format 14 subtable states its header and \
         its first selector record in",
    },
    Exemption {
        file: "src/font/cmap.rs",
        value: 16.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the sixteen bytes of a format-12 subtable's header, and where its first group \
         starts",
    },
    Exemption {
        file: "src/font/glyf.rs",
        value: 4.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the four bytes of a 32-bit word, the four-byte step between component records, the \
         four bytes two word-sized arguments take, and the four `i16`s a glyph's stated box holds",
    },
    Exemption {
        file: "src/font/glyf.rs",
        value: 6.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the byte a glyph's stated box reaches its `xMax` at",
    },
    Exemption {
        file: "src/font/glyf.rs",
        value: 8.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the eight bytes four `F2Dot14` scales take, and the byte a glyph's stated box reaches \
         its `yMax` at",
    },
    Exemption {
        file: "src/font/glyf.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a glyph record's ten-byte header, which a composite states before its components",
    },
    Exemption {
        file: "src/font/mod.rs",
        value: 4.0,
        count: 12,
        quantity: "the four edges of the engine's missing-glyph box",
        site: "",
        reason: "the four fields of a font bounding box or of a glyph's stated box, the four bytes of \
         a table tag (five reads of one), the byte `hhea`'s ascent and `maxp`'s glyph count sit at, \
         and the four edges the engine's box for a character no face holds is drawn between",
    },
    Exemption {
        file: "src/font/mod.rs",
        value: 10.0,
        count: 1,
        quantity: "seven tenths of the em: the height of the engine's missing-glyph box",
        site: "",
        reason: "the proportions the engine draws its box for a character no face holds at, not a \
         bound this engine enforces; it collides with a style chain's length only as a number",
    },
    Exemption {
        file: "src/font/mod.rs",
        value: 25.0,
        count: 1,
        quantity: "a twentieth of the em: the border of the engine's missing-glyph box",
        site: "",
        reason: "the proportions the engine draws its box for a character no face holds at, not a \
         bound this engine enforces; it collides with a chart's points only as a number",
    },
    Exemption {
        file: "src/font/mod.rs",
        value: 6.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the byte `hhea`'s descent sits at",
    },
    Exemption {
        file: "src/font/mod.rs",
        value: 50.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "`head`'s `indexToLocFormat` at byte 50",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 32.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the 32 bytes a Word-embedded font has obfuscated, and the `maxp` table's 32 bytes",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 16.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the sixteen bytes of a font key, and of one sfnt table record, and the byte a \
         program's em sits at in `head`",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 4.0,
        count: 16,
        quantity: "",
        site: "",
        reason: "the byte a collection's version sits at, the four-byte offsets a collection states, \
         the four bytes of a word and of the alignment tables take, the four bytes of a table's tag, \
         the four bytes a little-endian field is read in and the width it advances by, the byte an \
         EOT header states its program's length at, and the four-byte fields `maxp` states its \
         version and its glyph count in, in both the program a blank page draws and the one a CFF \
         face's is",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 8.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "the byte a collection's face count sits at, `head`'s checksum adjustment at byte 8 \
         in both the writer and the assembler, and the byte a blank program's descent ends at",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 6.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the byte `maxp`'s glyph count field ends at, the bytes a blank program's ascender, \
         descent and glyph count end at, and the six bytes a version 0.5 `maxp` states",
    },
    Exemption {
        file: "src/font/sfnt.rs",
        value: 50.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "`head`'s `indexToLocFormat` at byte 50, copied from a face and written for a blank \
         program",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 16.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the Top DICT operator that states the encoding, and the passes the subset's layout \
         is solved in",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 3.0,
        count: 13,
        quantity: "",
        site: "",
        reason: "the format-3 FDSelect and the three bytes each of its ranges takes, the three-byte \
         stride of a format 1 charset range and of an encoding supplement, the three bytes an \
         INDEX's offsets begin at, and the three-byte operand and the fourth byte of the two longer \
         ones a DICT states",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 4.0,
        count: 5,
        quantity: "",
        site: "",
        reason: "the four-byte offset size an INDEX states at most, the format-4 name in a refusal, \
         and the four bits a nibble holds",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 8.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the eight bits an offset is shifted by, one byte at a time",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 30.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the DICT byte that states a real operand",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 32.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the first of the one-byte DICT integer encodings",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 255.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the DICT byte that states a fixed-point operand",
    },
    Exemption {
        file: "src/font/cff.rs",
        value: 256.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the base of the two-byte DICT integer encoding, read and written in both of its \
         forms",
    },
    // The layout tables and the shaper: a lookup's type numbers, the offsets the format states its
    // fields at, and the sizes of its records. None is a bound the vocabulary states; each is the
    // OpenType format's own arithmetic.
    Exemption {
        file: "src/font/layout.rs",
        value: 3.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the lookup type of an alternate substitution, of a cursive attachment and of a \
         positioning context, the last of the anchor formats, and the glyph class a mark is",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 4.0,
        count: 53,
        quantity: "",
        site: "",
        reason: "the four bytes of a tag — including the tag set the head keeps — and the byte \
         offsets the format states a coverage's glyph count, a lookup's subtable count, a feature's \
         lookup count, a rule's record count and a value format at",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 6.0,
        count: 29,
        quantity: "",
        site: "",
        reason: "the six bytes of a script, language system or feature record and of a coverage or \
         class range, and the byte offsets a subtable count, a coverage's glyphs and a rule's \
         lookup records are stated at",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 8.0,
        count: 13,
        quantity: "",
        site: "",
        reason: "the eight bytes of an extension subtable's header, and the byte offsets a script's \
         language systems, a mark array's anchor and a pair's class definition are stated at",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 9.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the lookup type of a positioning extension",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 10.0,
        count: 7,
        quantity: "",
        site: "",
        reason: "the byte offsets a chained rule's lookahead count, a pair adjustment's pair sets, a \
         mark attachment's base array and a glyph definition's mark attachment class are stated at",
    },
    Exemption {
        file: "src/font/layout.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the sixteen bytes of a pair adjustment's header, which its value records follow",
    },
    Exemption {
        file: "src/font/shape.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the three features a final form may be drawn by: `fina`, `fin2` and `fin3`",
    },
    Exemption {
        file: "src/font/shape.rs",
        value: 4.0,
        count: 10,
        quantity: "",
        site: "",
        reason: "the four bytes of an OpenType tag, which is how a script, a feature and a lookup's \
         type are named, and the tag set the head's answer reads",
    },
    Exemption {
        file: "src/font/shape.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the lookup type of a reverse chaining substitution, which runs from the end of the \
         segment",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "MARGIN.min",
        reason: "the two halves of a quarter inset",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "Object::Integer",
        reason: "a font descriptor's symbolic flag",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "Option<[f64;",
        reason: "the four corners of a rectangle the page states",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "codes.len()",
        reason: "the bytes one glyph code takes in a string's own capacity, which is four",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the three colour channels a hex colour is split into",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the base a hex colour's digits are read in",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 255.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the top of one colour channel, which a hex byte is divided by",
    },
    Exemption {
        file: "src/writing/pdf/draw.rs",
        value: 1000.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "PDF glyph space: a font descriptor's metrics are stated in thousandths of an em, \
         and a face that states no em is read in that space's own",
    },
    Exemption {
        file: "src/writing/pdf/text.rs",
        value: 8.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "the stamp box's inset on each side, in its mark and in the drawn path",
    },
    Exemption {
        file: "src/writing/pdf/text.rs",
        value: 16.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "the stamp box's padding on each side, in its mark and in the drawn path",
    },
    Exemption {
        file: "src/writing/pdf/picture.rs",
        value: 3.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "the third quarter turn, the three RGB channels, the alpha channel's index and the JPEG \
         component defaults and offsets",
    },
    Exemption {
        file: "src/writing/pdf/picture.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "Object::Integer",
        reason: "the bits per component a written image sample states",
    },
    Exemption {
        file: "src/writing/pdf/picture.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the four CMYK components and the four bytes of a JPEG marker's length field",
    },
    Exemption {
        file: "src/writing/pdf/picture.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "bytes.get(offset",
        reason: "the offset of a JPEG frame header's component count, past the length, precision, height \
         and width fields",
    },
    Exemption {
        file: "src/writing/pdf/form.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the button-flag bit that marks a push button",
    },
    Exemption {
        file: "src/writing/pdf/form.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "draw::number",
        reason: "the quarter of a button's box the on-state's mark is inset by",
    },
    Exemption {
        file: "src/writing/pdf/form.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "const MIN_FONT_SIZE",
        reason: "the smallest font size pdf-lib's own fitter tries",
    },
    Exemption {
        file: "src/writing/pdf/create.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a table cell's point size, not a bound the vocabulary names",
    },
    Exemption {
        file: "src/writing/pdf/create.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the gap under a table row, in points",
    },
    Exemption {
        file: "src/writing/pdf/create.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a table cell's text indent, in points",
    },
    Exemption {
        file: "src/writing/pdf/create.rs",
        value: 0.5,
        count: 1,
        quantity: "",
        site: "",
        reason: "a table rule's thickness, in points",
    },
    // ── the created deck's own geometry ─────────────────────────────────────────────────────────
    Exemption {
        file: "src/writing/pptx/create/mod.rs",
        value: 0.5,
        count: 4,
        quantity: "",
        site: "",
        reason: "the half-inch a list item and a mid-deck heading each take of the flow, in inches on the \
         created deck: the deck's own layout, not a bound the vocabulary states",
    },
    Exemption {
        file: "src/writing/pptx/create/mod.rs",
        value: 16.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a paragraph's and a list's point size, which `pptxgenjs` states; not the reading's \
         shortest page text",
    },
    Exemption {
        file: "src/writing/pptx/create/mod.rs",
        value: 100.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the length at which `pptxgenjs` takes a measurement to be EMU already, in inches: \
         pptxgenjs's own threshold, not a bound the vocabulary states",
    },
    Exemption {
        file: "src/writing/pptx/create/complete.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the third capture of the heading-variant pattern, which is the close tag's kind",
    },
    Exemption {
        file: "src/writing/pptx/create/parts.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the nine levels of a presentation's default text style, counted one past the last",
    },
    Exemption {
        file: "src/writing/pptx/create/parts.rs",
        value: 3.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the presentation relationships' first free id after the master and the slides, and the \
         three fixed parts its vector's size counts above the titles",
    },
    Exemption {
        file: "src/writing/pptx/create/parts.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the presentation relationships' first free id after the master, the slides and the notes \
         master",
    },
    Exemption {
        file: "src/writing/pdf/mod.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a crop area's four sides — x, y, width and height",
    },
    Exemption {
        file: "src/writing/pdf/page.rs",
        value: 3.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the quarter turns a page's turn is counted in — one, two or three — and the fourth index \
         of a page box's four corners; not a scale",
    },
    Exemption {
        file: "src/writing/date.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the three months the algorithm adds to a March-based month to reach the civil month from \
         March on",
    },
    Exemption {
        file: "src/writing/date.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the leap year every fourth year in the algorithm's day-of-year correction",
    },
    Exemption {
        file: "src/writing/date.rs",
        value: 9.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the nine months the algorithm subtracts for January and February, which belong to the year \
         before its March-based one",
    },
    Exemption {
        file: "src/writing/date.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the ten March-based months from March to December, after which the month is January or \
         February",
    },
    Exemption {
        file: "src/writing/date.rs",
        value: 100.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the century correction in the algorithm's day-of-year count, a century not being a leap year",
    },
    Exemption {
        file: "src/writing/pdf/page.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a page box's four numbers and the four entries a page inherits",
    },
    Exemption {
        file: "src/writing/pdf/scan.rs",
        value: 3.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "the most octal digits an escape sequence in a literal string states, the bits each one \
         shifts into the byte, the three characters a `#xx` escape in a name states, and the step \
         over them",
    },
    Exemption {
        file: "src/writing/pdf/scan.rs",
        value: 4.0,
        count: 5,
        quantity: "",
        site: "",
        reason: "the four bits one hexadecimal digit stands for, and the shift that places a nibble: once in \
         a hex string, once in a name's `#xx` escape, and twice in ASCIIHexDecode, whose odd final \
         digit is padded with a zero; and the bytes a decoded object stream needs to hold one entry \
         of two numbers, which is what bounds the entries a container can state",
    },
    Exemption {
        file: "src/writing/pdf/scan.rs",
        value: 10.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "the value the hexadecimal digits `a` to `f` stand for, ten through fifteen, and the radix \
         the walk accumulates a number in",
    },
    Exemption {
        file: "src/writing/pdf/scan.rs",
        value: 8.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the compression method a zlib header states, and the bits a zlib header's first byte is \
         shifted by before its check byte is computed",
    },
    Exemption {
        file: "src/writing/mod.rs",
        value: 0.5,
        count: 1,
        quantity: "",
        site: "",
        reason: "the half JavaScript's `Math.round` adds before flooring, the rounding a negative half-tie \
         needs",
    },
    Exemption {
        file: "src/writing/xml.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the radix of a hexadecimal character reference in XML text",
    },
    Exemption {
        file: "src/reading/marks.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the eight accents PDFDocEncoding places at `0x18..=0x1F`",
    },
    Exemption {
        file: "src/reading/marks.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the `/Ff` bit 16 pushbutton flag (`1 << 16`)",
    },
    Exemption {
        file: "src/reading/marks.rs",
        value: 32.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the `/F` bit 5 value 32, the annotation's not-shown flag",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 0.5,
        count: 1,
        quantity: "",
        site: "",
        reason: "the half-unit added before truncating a normalised PDF channel to a byte",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 3.0,
        count: 12,
        quantity: "",
        site: "",
        reason: "RGB's three samples per pixel, the PDF colour-space number 3 and its palette entries",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 4.0,
        count: 7,
        quantity: "",
        site: "",
        reason: "CMYK's four samples per pixel, the PDF colour-space number 4 and a 4-bit sample width",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 8.0,
        count: 12,
        quantity: "",
        site: "",
        reason: "a byte's bits, the default and declared 8-bit sample width and the byte stride of a row",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 16.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "a PDF image's 16-bit sample width",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 1000.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the most suffixes the input-avoiding name tries, a loop bound rather than a reading limit",
    },
    Exemption {
        file: "src/reading/mod.rs",
        value: 255.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "a byte's maximum, the range a channel is clamped to and the alpha blend's divisor",
    },
    Exemption {
        file: "src/reading/page_order.rs",
        value: 0.5,
        count: 1,
        quantity: "",
        site: "",
        reason: "half an em: the text pass's own threshold for a character that moves back to the \
         left, which the reconstruction restates beside the pass it replays rather than reading \
         from the vocabulary",
    },
    Exemption {
        file: "src/reading/ooxml/docx.rs",
        value: 9.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "Word's nine outline and heading levels",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 3.0,
        count: 12,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 3, the third section of a three-part format, the civil-date \
         month shift, and the run of three a stated date's year or month name is written at",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 4.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 4, the condition arm it shares with code 3 and the leap-year divisor",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 6.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 6 and the six comparison operators (`CONDITIONS`)",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 8.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 8",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 9.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 9 and the civil-date month shift",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 10.0,
        count: 4,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 10, the decimal base in `checked_mul(10)` and the month phase",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "BIFF built-in format code 16 (`d-mmm`)",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 30.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the decimal digits before a display is declined (`MAX_SCALED`)",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 100.0,
        count: 5,
        quantity: "",
        site: "",
        reason: "a percentage's scale factor, the civil-date century divisor and the two-digit year a \
         stated date's `yy` run names",
    },
    Exemption {
        file: "src/numfmt.rs",
        value: 1000.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a number format's thousands scaling",
    },
    Exemption {
        file: "src/support.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the buffer `decode_html_entities` encodes a character into, and the four hex digits \
         of an `_xHHHH_` escape",
    },
    Exemption {
        file: "src/support.rs",
        value: 16.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the radix an `_xHHHH_` escape's four digits are read in",
    },
    Exemption {
        file: "src/vocabulary.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "Self::Reading",
        reason: "the four producers in `Producer::ALL`",
    },
    Exemption {
        file: "src/vocabulary.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "Self::Docx",
        reason: "the four families in `Family::ALL`",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 3.0,
        count: 1,
        quantity: "the channels a colour states",
        site: "",
        reason: "red, green and blue, the channels a colour is stated in",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 16.0,
        count: 1,
        quantity: "the base a colour's digits are counted in",
        site: "",
        reason: "hexadecimal, the base a colour is written in",
    },
    Exemption {
        file: "src/writing/xlsx/mod.rs",
        value: 3.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "a regular-expression capture-group index (the third group), not a bound",
    },
    Exemption {
        file: "src/writing/xlsx/shift.rs",
        value: 3.0,
        count: 6,
        quantity: "",
        site: "",
        reason: "a regular-expression capture-group index (the third group), not a bound",
    },
    Exemption {
        file: "src/writing/xlsx/shift.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "a regular-expression capture-group index (the fourth group), not a bound",
    },
    Exemption {
        file: "src/writing/xlsx/shift.rs",
        value: 6.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a regular-expression capture-group index (the sixth group), not a bound",
    },
    Exemption {
        file: "src/writing/image.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a big-endian word's four bytes, the unit an image format's offsets are counted in",
    },
    Exemption {
        file: "src/writing/image.rs",
        value: 8.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the eight bytes of two big-endian words, the unit an image format's offsets are counted in",
    },
    Exemption {
        file: "src/writing/image.rs",
        value: 256.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the CRC-32 lookup table's one entry per byte value",
    },
    Exemption {
        file: "src/writing/image.rs",
        value: 3.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "an image format's own arithmetic: a VP8 key frame's three-byte frame tag and the three \
         bytes of start code the sides follow, and the three four-byte words a RIFF header holds",
    },
    Exemption {
        file: "src/writing/xlsx/sheets.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a regular-expression capture-group index (the third group) in a merge rewrite",
    },
    // ── the template fill's port of `docxtemplater` ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
    Exemption {
        file: "src/writing/fill/errors.rs",
        value: 30.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "`docxtemplater`'s `substr(0, 30)` quotes the first thirty UTF-16 units of the text around a \
         malformed tag",
    },
    Exemption {
        file: "src/writing/fill/errors.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "`docxtemplater` lists an unidentified archive's first ten entries in its message",
    },
    Exemption {
        file: "src/writing/fill/lexer.rs",
        value: 4.0,
        count: 3,
        quantity: "",
        site: "",
        reason: "`docxtemplater` widens the text it quotes around a doubled opening tag by four units, starts \
         a doubled closing tag's context four units back, and widens that context by the same four",
    },
    Exemption {
        file: "src/writing/fill/postparse.rs",
        value: 50.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "`docxtemplater` searches at most fifty neighbouring section tags for the one a closing tag \
         matches",
    },
    Exemption {
        file: "src/render/finish.rs",
        value: 3.0,
        count: 1,
        quantity: "the copies of a PNG's samples a page holds at its peak",
        site: "",
        reason: "the image's own samples, the stream's copy of them and the built document's bytes: \
         what `held`'s doc counts",
    },
    Exemption {
        file: "src/render/finish.rs",
        value: 4.0,
        count: 2,
        quantity: "",
        site: "",
        reason: "the four bytes of an RGBA pixel, in a page's own raster and in each picture it embeds",
    },
    Exemption {
        file: "src/support.rs",
        value: 16_384.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "Excel's last column (XFD), the grid every address the engine reads is held inside",
    },
    Exemption {
        file: "src/support.rs",
        value: 1_048_576.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "Excel's last row, the grid every address the engine reads is held inside",
    },
    Exemption {
        file: "src/render/xlsx.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the smallest percentage a `pageSetup` scale may state: the format's own range, not a \
         bound this engine enforces",
    },
    // ── the faces a package embeds ───────────────────────────────────────────────────────────────
    Exemption {
        file: "src/render/docx.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "a `w:font` states four members — regular, bold, italic and bold-italic — format \
         knowledge rather than a bound this engine enforces",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 4.0,
        count: 1,
        quantity: "the members a font entry states",
        site: "const MEMBERS",
        reason: "a `p:embeddedFont` states four members — regular, bold, italic and bold-italic — which \
         is the format's own shape, not a bound this engine enforces",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 4.0,
        count: 1,
        quantity: "the sector of the colour wheel a hue passes into blue",
        site: "sector <",
        reason: "the format's own colour model, not a bound this engine enforces",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 4.0,
        count: 1,
        quantity: "the offset the blue sector is counted from",
        site: "(red - green) / span",
        reason: "the format's own colour model, not a bound this engine enforces",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 6.0,
        count: 1,
        quantity: "the sectors a full turn of the colour wheel is divided into",
        site: "",
        reason: "a colour modifier states a luminance, so the hue is read as the sector it stands \
                 in: the format's own colour model, not a bound this engine enforces",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "sector <",
        reason: "the colour model's sector, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "layout.height - scaled",
        reason: "the index of the third inset in a vertical frame's four measurements, format \
         knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/package.rs",
        value: 4.0,
        count: 1,
        quantity: "the high nibble a GUID's second hexadecimal digit is shifted by",
        site: "",
        reason: "a GUID's byte is two hexadecimal digits, the high one shifted by four: the key an \
         obfuscated font is stored under, not a bound this engine enforces",
    },
    Exemption {
        file: "src/render/package.rs",
        value: 16.0,
        count: 4,
        quantity: "the bytes of a package's font-key GUID",
        site: "[u8;",
        reason: "a GUID is sixteen bytes: the key an obfuscated font is stored under, not a bound this \
         engine enforces",
    },
    Exemption {
        file: "src/render/package.rs",
        value: 16.0,
        count: 1,
        quantity: "the base a GUID's hexadecimal digits are read in",
        site: "to_digit",
        reason: "hexadecimal is the base the key's digits are read in, not a bound this engine enforces",
    },
    // ── the names a PDF's own dictionaries state ─────────────────────────────────────────────────
    Exemption {
        file: "src/number.rs",
        value: 4.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the exponent below which the General format prints a value positionally, which is \
         the display's own rule and not a bound this engine enforces",
    },
    Exemption {
        file: "src/writing/pdf/scan.rs",
        value: 8192.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the bytes one pass of a stream's inflation reads at a time, a buffer size and not a \
         bound this engine enforces",
    },
    Exemption {
        file: "src/font/pdf/names.rs",
        value: 3.0,
        count: 2,
        quantity: "the bytes of a PDF name's `#`-escape",
        site: "",
        reason: "a name's escaped byte is written `#` and two hexadecimal digits, which is the \
         format's own spelling and not a bound this engine enforces",
    },
    Exemption {
        file: "src/font/pdf/names.rs",
        value: 16.0,
        count: 1,
        quantity: "the base an escaped name's digits are read in",
        site: "",
        reason: "hexadecimal is the base a `#`-escape states, not a bound this engine enforces",
    },
    // ── the formula engine's own calendar, codes and argument positions ─────────────────────────
    Exemption {
        file: "src/formula/eval.rs",
        value: 30.0,
        count: 1,
        quantity: "the bits splitmix64's first mixer shifts by",
        site: "",
        reason: "a generator's own mixing constant, not a bound this engine enforces",
    },
    Exemption {
        file: "src/formula/functions/engineering.rs",
        value: 8.0,
        count: 6,
        quantity: "the radix of an octal numeral",
        site: "",
        reason: "`OCT2*` and `*2OCT` read and write base 8, which is the function's own semantics, \
                 not a bound this engine enforces",
    },
    Exemption {
        file: "src/formula/functions/logic.rs",
        value: 8.0,
        count: 1,
        quantity: "the code `ERROR.TYPE` answers `#GETTING_DATA` with",
        site: "",
        reason: "Excel's own error code, not a bound this engine enforces",
    },
    Exemption {
        file: "src/formula/functions/maths.rs",
        value: 8.0,
        count: 1,
        quantity: "the index `AGGREGATE` reads as `STDEV.P`",
        site: "",
        reason: "a function's own argument value, not a bound this engine enforces",
    },
    Exemption {
        file: "src/formula/functions/dates.rs",
        value: 8.0,
        count: 1,
        quantity: "the month August, which has thirty-one days",
        site: "",
        reason: "a month's number and its length, not a bound this engine enforces",
    },
    // ── shape-rendering format and arithmetic constants ─────────────────────────────────────────
    Exemption {
        file: "src/render/docx.rs",
        value: 3.0,
        count: 2,
        quantity: "",
        site: "let mut previous",
        reason: "the three header and footer slots, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "for slot in",
        reason: "the three header and footer slots a section's furniture carries, format \
         knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 3.0,
        count: 1,
        quantity: "",
        site: "hex.len() ==",
        reason: "a three-digit colour expansion, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 0.5,
        count: 1,
        quantity: "the footnote separator rule's half-point thickness",
        site: "const NOTE_RULE",
        reason: "the footnote separator rule's thickness, not a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 0.5,
        count: 1,
        quantity: "the share of a line's height allowed past a balanced column bottom",
        site: "const BALANCE_SLACK",
        reason: "the balance overhang allowance, not a bound",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 0.5,
        count: 1,
        quantity: "the half-width shift of a centered line when a page count grows",
        site: "",
        reason: "the centered-line restatement shift, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 0.5,
        count: 1,
        quantity: "the radial gradient's half side",
        site: "width.max(height)",
        reason: "gradient sampling arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 0.5,
        count: 1,
        quantity: "a reflection strip's midpoint",
        site: "strip as f64",
        reason: "reflection sampling arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "the PDF stitching function's type code",
        site: "PDF_STITCHING_FUNCTION",
        reason: "a PDF format type code, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "the PDF radial shading's type code",
        site: "PDF_RADIAL_SHADING",
        reason: "a PDF format type code, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "the cubic Bézier control coefficient",
        site: "const BEZIER",
        reason: "curve geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "the divisor of a line width into thirds",
        site: "const THIRDS",
        reason: "compound-line geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 3.0,
        count: 1,
        quantity: "the medium arrowhead's length multiplier",
        site: "ArrowSize::Medium",
        reason: "arrowhead geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 4.0,
        count: 1,
        quantity: "a picture crop's four edges",
        site: "crop.unwrap_or",
        reason: "crop arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 4.0,
        count: 1,
        quantity: "a full turn's four quarters",
        site: "for quarter in",
        reason: "circular arrow geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/draw.rs",
        value: 6.0,
        count: 1,
        quantity: "the divisor of a line width into sixths",
        site: "",
        reason: "compound-line width shares, format geometry rather than a bound",
    },
    Exemption {
        file: "src/render/colour.rs",
        value: 3.0,
        count: 1,
        quantity: "the HSL sector boundary at three",
        site: "",
        reason: "colour-space arithmetic, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/colour.rs",
        value: 4.0,
        count: 1,
        quantity: "the HSL sector boundary at four",
        site: "sector <",
        reason: "colour-space arithmetic, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/colour.rs",
        value: 4.0,
        count: 1,
        quantity: "the red–green hue offset",
        site: "(red - green) / span",
        reason: "colour-space arithmetic, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/colour.rs",
        value: 6.0,
        count: 1,
        quantity: "the hue circle's sector count",
        site: "",
        reason: "hue arithmetic, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/colour.rs",
        value: 100.0,
        count: 1,
        quantity: "the percent denominator",
        site: "",
        reason: "DrawingML percentages are stated in hundredths, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 3.0,
        count: 1,
        quantity: "the minimum arity of a variable-arity operator",
        site: "args.len()",
        reason: "formula arity, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 3.0,
        count: 1,
        quantity: "the fixed arity of the operators taking three operands",
        site: "Operator::Mod",
        reason: "formula arity, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 3.0,
        count: 1,
        quantity: "the `wd3` guide divisor",
        site: "wd3",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 3.0,
        count: 1,
        quantity: "the `hd3` guide divisor",
        site: "hd3",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 4.0,
        count: 1,
        quantity: "the `wd4` guide divisor",
        site: "wd4",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 4.0,
        count: 1,
        quantity: "the `hd4` guide divisor",
        site: "hd4",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 4.0,
        count: 1,
        quantity: "the `ssd4` guide divisor",
        site: "ssd4",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 6.0,
        count: 1,
        quantity: "the `wd6` guide divisor",
        site: "wd6",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 6.0,
        count: 1,
        quantity: "the `hd6` guide divisor",
        site: "hd6",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 6.0,
        count: 1,
        quantity: "the `ssd6` guide divisor",
        site: "ssd6",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 8.0,
        count: 1,
        quantity: "the `wd8` guide divisor",
        site: "wd8",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 8.0,
        count: 1,
        quantity: "the `hd8` guide divisor",
        site: "hd8",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 8.0,
        count: 1,
        quantity: "the `ssd8` guide divisor",
        site: "ssd8",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 10.0,
        count: 1,
        quantity: "the `wd10` guide divisor",
        site: "wd10",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 10.0,
        count: 1,
        quantity: "the `hd10` guide divisor",
        site: "hd10",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 16.0,
        count: 1,
        quantity: "the `ssd16` guide divisor",
        site: "",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 32.0,
        count: 1,
        quantity: "the `wd32` guide divisor",
        site: "wd32",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 32.0,
        count: 1,
        quantity: "the `hd32` guide divisor",
        site: "hd32",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/definitions.rs",
        value: 32.0,
        count: 1,
        quantity: "the `ssd32` guide divisor",
        site: "ssd32",
        reason: "the standard's guide-name divisor, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 0.5,
        count: 1,
        quantity: "the round-rectangle corner half",
        site: "min(shortest",
        reason: "corner geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 0.5,
        count: 1,
        quantity: "the maximum arc-size fraction",
        site: "clamp",
        reason: "arc geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 3.0,
        count: 1,
        quantity: "the quadratic Bézier's two-thirds control factor",
        site: "",
        reason: "curve geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 4.0,
        count: 1,
        quantity: "the quarter-turn divisor of an arc step",
        site: "FOUR_THIRDS",
        reason: "arc geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 4.0,
        count: 1,
        quantity: "the ellipse's four quadrants",
        site: "for _ in",
        reason: "ellipse geometry arithmetic, not a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 4.0,
        count: 1,
        quantity: "the coordinates of one VML path point",
        site: "cx, cy",
        reason: "the VML path grammar's coordinate count, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 6.0,
        count: 2,
        quantity: "the VML cubic's six coordinates per segment",
        site: "",
        reason: "the VML path grammar's coordinate count, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 90.0,
        count: 1,
        quantity: "the VML arc's default end angle",
        site: "None =>",
        reason: "the VML arc grammar's angle convention, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/geometry.rs",
        value: 90.0,
        count: 1,
        quantity: "the quarter-turn origin of a VML arc",
        site: "theta",
        reason: "the VML arc grammar's angle convention, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 4.0,
        count: 1,
        quantity: "the crop tuple length",
        site: "type Crop",
        reason: "an array size, not a bound",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 4.0,
        count: 1,
        quantity: "the 2x2 matrix length",
        site: "type Matrix",
        reason: "an array size, not a bound",
    },
    Exemption {
        file: "src/render/page.rs",
        value: 8.0,
        count: 1,
        quantity: "DrawingML's default miter limit",
        site: "",
        reason: "the format's default line join limit, not a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 0.5,
        count: 1,
        quantity: "the reflection's default start alpha",
        site: "REFLECTION_START",
        reason: "DrawingML effect default, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 0.5,
        count: 2,
        quantity: "the gradient path's default centre",
        site: "map_or",
        reason: "DrawingML gradient defaults, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 0.5,
        count: 4,
        quantity: "the gradient fillToRect side defaults",
        site: "value(",
        reason: "DrawingML gradient defaults, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 0.5,
        count: 1,
        quantity: "the lightening fill shade's strength",
        site: "FillShade::Lighten",
        reason: "DrawingML shade defaults, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 0.5,
        count: 1,
        quantity: "the darkening fill shade's strength",
        site: "FillShade::Darken",
        reason: "DrawingML shade defaults, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 3.0,
        count: 1,
        quantity: "the DrawingML dash patterns' gap length",
        site: "",
        reason: "the format's dash patterns, not a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 4.0,
        count: 1,
        quantity: "the standard dash length",
        site: "",
        reason: "the format's dash patterns, not a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 8.0,
        count: 1,
        quantity: "DrawingML's default miter limit",
        site: "DEFAULT_MITER",
        reason: "the format's default line join limit, not a bound",
    },
    Exemption {
        file: "src/render/shape/paint.rs",
        value: 8.0,
        count: 1,
        quantity: "the long dash length",
        site: "const LONG",
        reason: "the format's dash patterns, not a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 16.0,
        count: 1,
        quantity: "the Hebrew numeral spelling's special sixteen",
        site: "const SIXTEEN",
        reason: "the format's own Hebrew numeral spelling, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 10.0,
        count: 1,
        quantity: "the decimal radix a placeholder digit is read in",
        site: "to_digit",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 10.0,
        count: 1,
        quantity: "the value the Roman numeral X states",
        site: "\"X\"",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 10.0,
        count: 1,
        quantity: "the ordinal units modulus",
        site: "_ =>",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 4.0,
        count: 1,
        quantity: "the four Chicago footnote marks",
        site: "const MARKS",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 4.0,
        count: 1,
        quantity: "the Chicago marks' cycle modulus",
        site: "index =",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 4.0,
        count: 1,
        quantity: "the Chicago marks' cycle of four",
        site: "repeats(value",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 4.0,
        count: 1,
        quantity: "the value the Roman numeral IV states",
        site: "\"IV\"",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 1000.0,
        count: 1,
        quantity: "the Roman numeral M's value",
        site: "",
        reason: "the Roman numeral M, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 100.0,
        count: 1,
        quantity: "the value the Roman numeral C states",
        site: "\"C\"",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 100.0,
        count: 1,
        quantity: "the ordinal teen modulus",
        site: "let suffix = match",
        reason: "format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 90.0,
        count: 1,
        quantity: "the Roman numeral XC's value",
        site: "",
        reason: "the Roman numeral XC, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 50.0,
        count: 1,
        quantity: "the Roman numeral L's value",
        site: "",
        reason: "the Roman numeral L, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 9.0,
        count: 1,
        quantity: "the Roman numeral IX's value",
        site: "",
        reason: "the Roman numeral IX, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/numbering.rs",
        value: 3.0,
        count: 1,
        quantity: "the ordinal suffix rd",
        site: "",
        reason: "the ordinal suffix rd, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx/sections.rs",
        value: 3.0,
        count: 1,
        quantity: "the three header and footer slots",
        site: ") -> [Option<String>;",
        reason: "the three header/footer kinds — default, first and even — format knowledge rather \
         than a bound",
    },
    Exemption {
        file: "src/render/docx/sections.rs",
        value: 3.0,
        count: 1,
        quantity: "the three header and footer slots",
        site: "let mut parts",
        reason: "the three header/footer kinds — default, first and even — format knowledge rather \
         than a bound",
    },
    Exemption {
        file: "src/render/pptx.rs",
        value: 90.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the quarter turn of a vertical writing mode, format knowledge rather than a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 10.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the decimal radix a list placeholder digit is read in, format knowledge rather \
         than a bound",
    },
    Exemption {
        file: "src/render/docx.rs",
        value: 9.0,
        count: 1,
        quantity: "",
        site: "",
        reason: "the highest list placeholder digit, format knowledge rather than a bound",
    },
];

/// The exemptions one file gets: each entry whose file the path names.
fn exemptions_for(path: &Path) -> Vec<&'static Exemption> {
    let text = path.to_string_lossy().replace('\\', "/");
    EXEMPTIONS
        .iter()
        .filter(|exemption| text.ends_with(exemption.file))
        .collect()
}

/// The occurrences the entries without a site account for, one per file and value: entries for one
/// file and value are summed, as [`scan`] sums them. An entry with a site is checked against that
/// site instead.
fn reviewed() -> BTreeMap<(&'static str, u64), usize> {
    let mut counts = BTreeMap::new();
    for exemption in EXEMPTIONS
        .iter()
        .filter(|exemption| exemption.site.is_empty())
    {
        *counts
            .entry((exemption.file, exemption.value.to_bits()))
            .or_default() += exemption.count;
    }
    counts
}

/// One string or char literal and the line it starts on.
struct Literal {
    line: usize,
    value: String,
}

/// `source` split into the code it runs, a comment-free view that keeps literal text, and the
/// literals it holds.
///
/// Comments are removed, and every string, byte-string, raw-string and char literal is blanked out
/// of the code with its newlines kept, so line numbers still line up. A mention of a bound in prose
/// or in any literal therefore cannot satisfy a check that the code reads it, while a mark inside a
/// literal is found from the returned values. The comment-free view keeps literal contents so an
/// exemption's site may name a guide, but a prose mention still names nothing. Char literals are
/// lexed because `'"'` would otherwise open a string and invert the lexer; raw strings because `//`
/// inside one is not a comment.
fn lex(source: &str) -> (String, String, Vec<Literal>) {
    let bytes = source.as_bytes();
    let mut code = String::with_capacity(source.len());
    let mut shown = String::with_capacity(source.len());
    let mut literals = Vec::new();
    let mut line = 1;
    let mut index = 0;
    while index < bytes.len() {
        // A block comment is prose, nested like Rust's own.
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            let mut depth = 1;
            index += 2;
            while index < bytes.len() && depth > 0 {
                if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
                    depth += 1;
                    index += 2;
                } else if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    depth -= 1;
                    index += 2;
                } else {
                    let c = char_at(source, index);
                    mask(&mut code, &mut line, c);
                    shown.push(if c == '\n' { '\n' } else { ' ' });
                    index += c.len_utf8();
                }
            }
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'/') {
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if let Some((content_start, content_end, end)) = raw_string(bytes, index) {
            literals.push(Literal {
                line,
                value: source[content_start..content_end].to_string(),
            });
            mask_span(&mut code, &mut line, source, index, end);
            shown.push_str(&source[index..end]);
            index = end;
            continue;
        }
        if bytes[index] == b'"' {
            let start_line = line;
            let mut end = index + 1;
            let mut value = String::new();
            while end < bytes.len() {
                let c = char_at(source, end);
                if c == '\\' {
                    let escape_start = end;
                    end += 1;
                    if end < bytes.len() {
                        end += char_at(source, end).len_utf8();
                    }
                    value.push_str(&source[escape_start..end]);
                } else if c == '"' {
                    end += 1;
                    break;
                } else {
                    value.push(c);
                    end += c.len_utf8();
                }
            }
            literals.push(Literal {
                line: start_line,
                value: unescape(&value),
            });
            mask_span(&mut code, &mut line, source, index, end);
            shown.push_str(&source[index..end]);
            index = end;
            continue;
        }
        if bytes[index] == b'\''
            && let Some((end, value)) = char_literal(source, index)
        {
            literals.push(Literal { line, value });
            mask_span(&mut code, &mut line, source, index, end);
            shown.push_str(&source[index..end]);
            index = end;
            continue;
        }
        let c = char_at(source, index);
        code.push(c);
        shown.push(c);
        if c == '\n' {
            line += 1;
        }
        index += c.len_utf8();
    }
    (code, shown, literals)
}

fn char_at(source: &str, index: usize) -> char {
    source[index..]
        .chars()
        .next()
        .expect("a byte offset inside the source is a char boundary")
}

/// Blank one character out of the code, keeping a newline so line numbers still line up.
fn mask(code: &mut String, line: &mut usize, c: char) {
    if c == '\n' {
        code.push('\n');
        *line += 1;
    } else {
        code.push(' ');
    }
}

fn mask_span(code: &mut String, line: &mut usize, source: &str, start: usize, end: usize) {
    for c in source[start..end].chars() {
        mask(code, line, c);
    }
}

/// The `(content start, content end, end)` of a raw string starting at `start`, or `None`.
fn raw_string(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let mut index = start;
    if bytes.get(index) == Some(&b'b') {
        index += 1;
    }
    if bytes.get(index) != Some(&b'r') {
        return None;
    }
    index += 1;
    if bytes.get(index) == Some(&b'b') {
        index += 1;
    }
    let mut hashes = 0;
    while bytes.get(index) == Some(&b'#') {
        hashes += 1;
        index += 1;
    }
    if bytes.get(index) != Some(&b'"') {
        return None;
    }
    let content_start = index + 1;
    index = content_start;
    loop {
        if index >= bytes.len() {
            return Some((content_start, bytes.len(), bytes.len()));
        }
        if bytes[index] == b'"' {
            let mut closed = 0;
            while closed < hashes && bytes.get(index + 1 + closed) == Some(&b'#') {
                closed += 1;
            }
            if closed == hashes {
                return Some((content_start, index, index + 1 + hashes));
            }
        }
        index += 1;
    }
}

/// The `(end, value)` of a char literal starting at `start`, or `None` for a lifetime.
fn char_literal(source: &str, start: usize) -> Option<(usize, String)> {
    let bytes = source.as_bytes();
    let mut index = start + 1;
    if index >= bytes.len() {
        return None;
    }
    if bytes[index] == b'\\' {
        index += 1;
        match bytes.get(index)? {
            b'u' => {
                index += 1;
                if bytes.get(index) != Some(&b'{') {
                    return None;
                }
                while index < bytes.len() && bytes[index] != b'}' {
                    index += 1;
                }
                index += 1;
            }
            b'x' => index += 3,
            _ => index += 1,
        }
    } else {
        let c = source[index..].chars().next()?;
        index += c.len_utf8();
    }
    if bytes.get(index) != Some(&b'\'') {
        return None;
    }
    Some((index + 1, unescape(&source[start + 1..index])))
}

/// A Rust string literal's contents, with the escapes this crate's sources use decoded.
fn unescape(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('u') => {
                let mut hex = String::new();
                if chars.next() == Some('{') {
                    for c in chars.by_ref() {
                        if c == '}' {
                            break;
                        }
                        hex.push(c);
                    }
                }
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => {}
        }
    }
    out
}

/// The byte offset where a source's test module begins, or its length when it has none.
///
/// Only a `#[cfg(test)]` that precedes a module starts test code; the same attribute on a
/// test-only helper (such as the crate's hex formatter) leaves the source below it in production.
fn test_module_start(text: &str) -> usize {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut offset = 0;
    for (index, line) in lines.iter().enumerate() {
        if line.trim() == "#[cfg(test)]" {
            // An attribute block may sit between `#[cfg(test)]` and the item it applies to.
            for next in lines[index + 1..].iter().take(20) {
                let next = next.trim_start();
                if next.starts_with("mod ")
                    || next.starts_with("pub mod ")
                    || next.starts_with("pub(crate) mod ")
                {
                    return offset;
                }
                if next.starts_with("fn ")
                    || next.starts_with("pub fn ")
                    || next.starts_with("pub(crate) fn ")
                    || next.starts_with("struct ")
                    || next.starts_with("enum ")
                    || next.starts_with("const ")
                    || next.starts_with("impl ")
                {
                    break;
                }
            }
        }
        offset += line.len();
    }
    text.len()
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b").expect("the number pattern")
});

/// The restatements in one source text, as `line: what` findings. `exemptions` names the reviewed
/// entries that apply in this file; each entry accounts for its own count, and one with a site only
/// for occurrences on lines naming that site. A further occurrence is a restatement, as is any
/// literal that repeats a bound.
fn scan(text: &str, limits: &[f64], exemptions: &[&Exemption], marks: &[String]) -> Vec<String> {
    // Test code exercises the data rather than shipping a second copy of it; it is also where a
    // mark is spelled to assert the formatter, so the scan stops at the test module.
    let clipped = &text[..test_module_start(text)];
    let (code, shown, literals) = lex(clipped);
    let mut found = Vec::new();
    for literal in &literals {
        if marks.contains(&literal.value) {
            found.push(format!("{}: mark {:?}", literal.line, literal.value));
        }
    }
    let mut remaining: Vec<usize> = exemptions.iter().map(|entry| entry.count).collect();
    for (index, (line, shown_line)) in code.lines().zip(shown.lines()).enumerate() {
        for literal in NUMBER.find_iter(line) {
            let Ok(value) = literal.as_str().replace('_', "").parse::<f64>() else {
                continue;
            };
            if !limits.contains(&value) {
                continue;
            }
            let mut matched = None;
            for (at, entry) in exemptions.iter().enumerate() {
                if remaining[at] == 0 || entry.value.to_bits() != value.to_bits() {
                    continue;
                }
                if entry.site.is_empty() {
                    if matched.is_none() {
                        matched = Some(at);
                    }
                } else if shown_line.contains(entry.site) {
                    matched = Some(at);
                    break;
                }
            }
            if let Some(at) = matched {
                remaining[at] -= 1;
            } else {
                found.push(format!("{}: limit {value}", index + 1));
            }
        }
    }
    found
}

/// How many occurrences of `value` the code of `text` states on lines containing `site`.
fn stated_in(text: &str, value: f64, site: &str) -> usize {
    let clipped = &text[..test_module_start(text)];
    let (code, shown, _) = lex(clipped);
    code.lines()
        .zip(shown.lines())
        .filter(|(_, shown)| shown.contains(site))
        .flat_map(|(line, _)| NUMBER.find_iter(line))
        .filter_map(|literal| literal.as_str().replace('_', "").parse::<f64>().ok())
        .filter(|stated| stated.to_bits() == value.to_bits())
        .count()
}

#[test]
fn no_limit_or_mark_is_restated_outside_the_vocabulary() {
    assert!(!all_bounds().is_empty(), "the vocabulary states limits");
    assert!(!all_marks().is_empty(), "the vocabulary states marks");

    let mut found = Vec::new();
    for path in sources() {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        for finding in scan(
            &text,
            &all_bounds(),
            &exemptions_for(&path),
            &marks_for(&path),
        ) {
            found.push(format!("{}:{finding}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "a limit or a mark is restated outside vocabulary.json:\n{}",
        found.join("\n")
    );
}

#[test]
fn no_formula_bound_is_restated_in_the_function_library() {
    // The function library states Excel's own semantics — an argument position, a radix, a calendar
    // constant — so the whole vocabulary's numbers are not scanned there. The engine's own formula
    // bounds are, because a bound hard-coded in the largest part of the formula half would
    // otherwise be invisible to this check.
    let json = document_engine::vocabulary::json();
    let bounds: Vec<f64> = entries("engine")
        .into_iter()
        .filter(|name| name.starts_with("formula_"))
        .filter_map(|name| json["engine"][&name].as_f64())
        .collect();
    assert!(!bounds.is_empty(), "the engine states its formula bounds");
    let mut found = Vec::new();
    for path in common::rust_files(&root().join("src").join("formula").join("functions")) {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        for finding in scan(&text, &bounds, &exemptions_for(&path), &[]) {
            found.push(format!("{}:{finding}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "a formula bound is restated in the function library:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_code_lexer_removes_char_and_raw_string_literals() {
    // A char literal holding a quote must not invert the lexer, a raw string is not code, and a
    // block comment is prose like a line comment.
    let source = r##"
fn f() {
    let quote = '"';
    let raw = r#"reading.text_spill_bytes // not code"#;
    let text = "reading.file_max_bytes";
    // reading.raster_max_scale
    /* reading.raster_max_scale */
    let real = reading.raster_decode_max_alloc_bytes;
}
"##;
    let code = lex(source).0;
    assert!(
        code.contains("reading.raster_decode_max_alloc_bytes"),
        "the real field access must survive: {code:?}"
    );
    for hidden in [
        "reading.text_spill_bytes",
        "reading.file_max_bytes",
        "reading.raster_max_scale",
    ] {
        assert!(
            !code.contains(hidden),
            "`{hidden}` must be removed from the code: {code:?}"
        );
    }
}

#[test]
fn the_scan_catches_a_planted_restatement() {
    let source = r#"
fn restated() -> String {
    let page = "Page {n}:";
    let header = "Header";
    let metadata = "title";
    let note = "the workbook declares no sheets";
    let kind = "footnote";
    let pixels = 1600;
    let prose = "a line the vocabulary does not state";
    format!("{page}{header}{metadata}{note}{kind}{pixels}{prose}")
}
"#;
    // The planted mark, one-word mark, fixed note and limit are in the production set. The
    // metadata key and peripheral kind are format knowledge in the production set, so the raw set
    // proves they are still caught before the reviewed list is applied.
    let found = scan(source, &all_bounds(), &[], &all_marks());
    assert!(
        found.iter().any(|finding| finding.contains("mark")),
        "the planted mark must be caught: {found:?}"
    );
    assert!(
        found.iter().any(|finding| finding.contains("\"Header\"")),
        "a planted one-word mark must be caught: {found:?}"
    );
    assert!(
        found.iter().any(|finding| finding.contains("\"title\"")),
        "a planted metadata key must be caught: {found:?}"
    );
    assert!(
        found
            .iter()
            .any(|finding| finding.contains("\"the workbook declares no sheets\"")),
        "a planted fixed note must be caught: {found:?}"
    );
    assert!(
        found.iter().any(|finding| finding.contains("\"footnote\"")),
        "a planted peripheral kind must be caught: {found:?}"
    );
    assert!(
        found.iter().any(|finding| finding.contains("1600")),
        "the planted limit must be caught: {found:?}"
    );
    // The production scan, with the reviewed lists applied, still catches a restated reading
    // bound.
    let production = scan(
        source,
        &all_bounds(),
        &exemptions_for(Path::new("src/reading/mod.rs")),
        &marks_for(Path::new("src/reading/mod.rs")),
    );
    assert!(
        production.iter().any(|finding| finding.contains("1600")),
        "the production scan catches a restated reading bound: {production:?}"
    );
}

#[test]
fn the_mark_check_leaves_format_knowledge_alone() {
    // A format name is exempt only in the file that states it; the same word elsewhere is a
    // hard-coded printed mark and fails.
    for (file, names) in FORMAT_NAMES {
        for (name, _) in *names {
            let source = format!("fn format() {{ let value = \"{name}\"; }}\n");
            let found = scan(&source, &[], &[], &marks_for(Path::new(file)));
            assert!(
                found.is_empty(),
                "`{name}` in `{file}` must not be flagged: {found:?}"
            );
            let elsewhere = scan(&source, &[], &[], &all_marks());
            assert!(
                elsewhere
                    .iter()
                    .any(|finding| finding.contains(&format!("mark {name:?}"))),
                "`{name}` outside `{file}` must be flagged: {elsewhere:?}"
            );
        }
    }
}

#[test]
fn the_number_check_leaves_specification_constants_alone() {
    // The exemption is scoped to the file and, where one is named, the site stating the literal: the
    // same number in a file with no entry, or beside another site, is a restatement.
    for exemption in EXEMPTIONS {
        let (file, value, site) = (exemption.file, exemption.value, exemption.site);
        let source = format!("fn specification() -> f64 {{ {value} }} {site}\n");
        let exempt = scan(
            &source,
            &all_bounds(),
            &exemptions_for(Path::new(file)),
            &[],
        );
        assert!(
            exempt.is_empty(),
            "`{value}` in `{file}` must not be flagged: {exempt:?}"
        );
        let elsewhere = scan(&source, &all_bounds(), &[], &[]);
        assert!(
            elsewhere
                .iter()
                .any(|finding| finding.contains(&value.to_string())),
            "`{value}` outside `{file}` must be flagged: {elsewhere:?}"
        );
    }
}

#[test]
fn the_exemption_covers_exactly_the_reviewed_occurrences() {
    // A file's exemption is as wide as its entries say: the reviewed number of occurrences passes and
    // one more is a restatement, so a bound restated beside a specification constant fails the scan
    // rather than disappearing into the entry that already exempts the value. Entries for one file and
    // value are summed, as the scan sums them; an entry with a site covers only its own line.
    for ((file, value), count) in reviewed() {
        let value = f64::from_bits(value);
        let source = |occurrences: usize| {
            let uses = vec![value.to_string(); occurrences].join(" + ");
            format!("fn specification() -> f64 {{ {uses} }}\n")
        };
        let exemptions = exemptions_for(Path::new(file));
        assert!(
            scan(&source(count), &all_bounds(), &exemptions, &[]).is_empty(),
            "`{file}` must exempt {count} occurrence(s) of {value}"
        );
        assert_eq!(
            scan(&source(count + 1), &all_bounds(), &exemptions, &[]).len(),
            1,
            "`{file}` must flag occurrence {} of {value}",
            count + 1
        );
    }
    for exemption in EXEMPTIONS
        .iter()
        .filter(|exemption| !exemption.site.is_empty())
    {
        let (file, value, count, site) = (
            exemption.file,
            exemption.value,
            exemption.count,
            exemption.site,
        );
        let source = |occurrences: usize| {
            let uses = vec![value.to_string(); occurrences].join(" + ");
            format!("fn specification() -> f64 {{ {uses} }} {site}\n")
        };
        let exemptions = exemptions_for(Path::new(file));
        assert!(
            scan(&source(count), &all_bounds(), &exemptions, &[]).is_empty(),
            "`{file}` must exempt {count} occurrence(s) of {value} beside `{site}`"
        );
        assert_eq!(
            scan(&source(count + 1), &all_bounds(), &exemptions, &[]).len(),
            1,
            "`{file}` must flag occurrence {} of {value} beside `{site}`",
            count + 1
        );
    }
}

#[test]
fn every_format_name_still_collides_with_a_vocabulary_mark() {
    let marks = all_marks();
    for (file, names) in FORMAT_NAMES {
        for (name, reason) in *names {
            assert!(
                !reason.is_empty(),
                "`{file}` `{name}` must state its reason"
            );
            assert!(
                marks.iter().any(|mark| mark == name),
                "`{file}` `{name}` no longer collides with a vocabulary mark; remove it from \
                 FORMAT_NAMES"
            );
            // The file must still state the name; the exemption is proved in effect by
            // `the_mark_check_leaves_format_knowledge_alone`.
            let text = std::fs::read_to_string(root().join(file))
                .unwrap_or_else(|e| panic!("cannot read `{file}`: {e}"));
            assert!(
                scan(&text, &[], &[], &marks)
                    .iter()
                    .any(|finding| finding.ends_with(&format!(": mark {name:?}"))),
                "`{file}` no longer states `{name}`; remove it from FORMAT_NAMES"
            );
        }
    }
}

#[test]
fn every_specification_constant_still_collides_with_a_vocabulary_bound() {
    let bounds = all_bounds();
    for exemption in EXEMPTIONS {
        let (file, value, reason) = (exemption.file, exemption.value, exemption.reason);
        assert!(
            !reason.is_empty(),
            "`{file}` `{value}` must state its reason"
        );
        assert!(
            bounds
                .iter()
                .any(|bound| bound.to_bits() == value.to_bits()),
            "`{file}` `{value}` no longer collides with a reading bound; remove it from EXEMPTIONS"
        );
        // The file must still state the literal; the exemption is proved in effect by
        // `the_number_check_leaves_specification_constants_alone`.
        let text = std::fs::read_to_string(root().join(file))
            .unwrap_or_else(|e| panic!("cannot read `{file}`: {e}"));
        assert!(
            !scan(&text, &[value], &[], &[]).is_empty(),
            "`{file}` no longer states {value}; remove it from EXEMPTIONS"
        );
    }
}

#[test]
fn every_value_stated_for_several_purposes_names_each_site() {
    let mut groups: BTreeMap<(&'static str, u64), Vec<&'static Exemption>> = BTreeMap::new();
    for exemption in EXEMPTIONS {
        groups
            .entry((exemption.file, exemption.value.to_bits()))
            .or_default()
            .push(exemption);
    }
    for ((file, value), entries) in groups {
        let value = f64::from_bits(value);
        if entries.len() == 1 {
            // A lone entry needs no site to tell its occurrences from another entry's.
            continue;
        }
        let mut sites = BTreeSet::new();
        for entry in entries {
            assert!(
                !entry.site.is_empty(),
                "`{file}` must name a site for its {value} entry: {}",
                entry.quantity
            );
            assert!(
                sites.insert(entry.site),
                "`{file}` must name a distinct site for its {value} entry `{}`",
                entry.site
            );
        }
    }
}

#[test]
fn every_specification_constant_accounts_for_every_occurrence() {
    // The count is the scope: an occurrence the entries do not account for is a restatement until it
    // is reviewed, so a count that no longer matches the file is a finding in either direction. This is
    // what keeps the list from masking a bound restated anywhere in a file it already exempts.
    let mut findings = Vec::new();
    let mut totals: BTreeMap<(&'static str, u64), usize> = BTreeMap::new();
    for exemption in EXEMPTIONS {
        *totals
            .entry((exemption.file, exemption.value.to_bits()))
            .or_default() += exemption.count;
    }
    for ((file, value), count) in totals {
        let value = f64::from_bits(value);
        let text = std::fs::read_to_string(root().join(file))
            .unwrap_or_else(|e| panic!("cannot read `{file}`: {e}"));
        let stated = scan(&text, &[value], &[], &[]).len();
        if stated != count {
            findings.push(format!(
                "`{file}` states {value} {stated} time(s); its entries say {count}"
            ));
        }
    }
    for exemption in EXEMPTIONS
        .iter()
        .filter(|exemption| !exemption.site.is_empty())
    {
        let (file, value, count, site) = (
            exemption.file,
            exemption.value,
            exemption.count,
            exemption.site,
        );
        let text = std::fs::read_to_string(root().join(file))
            .unwrap_or_else(|e| panic!("cannot read `{file}`: {e}"));
        let stated = stated_in(&text, value, site);
        if stated != count {
            findings.push(format!(
                "`{file}` states {value} {stated} time(s) beside `{site}`; its entry says {count}"
            ));
        }
    }
    assert!(
        findings.is_empty(),
        "a reviewed count does not match its file:\n{}",
        findings.join("\n")
    );
}

#[test]
fn every_bound_is_classified_by_a_known_producer() {
    let json = document_engine::vocabulary::json();
    let enforced = &vocabulary().enforced;
    let classified: std::collections::BTreeMap<String, Vec<Producer>> = enforced
        .entries()
        .map(|(entry, producers)| (entry.to_string(), producers.to_vec()))
        .collect();

    let mut expected = BTreeSet::new();
    for section in ["reading", "reading_order", "limits", "engine", "render"] {
        for key in json[section]
            .as_object()
            .unwrap_or_else(|| panic!("the vocabulary states `{section}`"))
            .keys()
        {
            expected.insert(key.clone());
        }
    }
    // `rules` stands for the whole rules section, which is request vocabulary rather than a bound.
    expected.insert("rules".to_string());

    let classified_keys: BTreeSet<String> = classified.keys().cloned().collect();
    assert_eq!(
        classified_keys, expected,
        "every bound, and only a bound, is classified in `enforced`"
    );
    for (entry, producers) in &classified {
        assert!(!producers.is_empty(), "`{entry}` names no producer");
        for producer in producers {
            assert!(
                Producer::ALL.contains(producer),
                "`{entry}` names an unknown producer"
            );
            assert!(
                enforced.enforces(entry, *producer),
                "`{entry}` is not enforced by the producer it names"
            );
        }
    }
}

#[test]
fn every_mark_names_a_producer() {
    let vocabulary = vocabulary();
    for producer in Producer::ALL {
        for (key, _) in vocabulary.marks.printed(producer) {
            assert!(
                !vocabulary.marks.printed_by(key).is_empty(),
                "`{key}` has no producer"
            );
        }
    }
    for (section, producers) in &vocabulary.derived_marks {
        assert!(!producers.is_empty(), "`{section}` names no producer");
        for producer in producers {
            assert!(
                Producer::ALL.contains(producer),
                "`{section}` names an unknown producer"
            );
        }
    }
    let json = document_engine::vocabulary::json();
    for key in json["marks"]
        .as_object()
        .expect("the vocabulary states its marks")
        .keys()
    {
        assert!(
            !vocabulary.marks.printed_by(key).is_empty(),
            "`{key}` has no producer"
        );
    }
}

#[test]
fn every_mark_the_renderer_prints_is_declared_as_rendered() {
    // A mark the rendering half names is a mark it prints, so its `printed_by` must say so. The rule
    // is mechanical rather than per-mark: the arm's sources are read for every vocabulary key, and a
    // key a renderer names but the vocabulary declares for another half is the defect this catches —
    // it would escape the render ledger and the sentence review.
    let vocabulary = vocabulary();
    let render = root().join("src").join("render");
    let mut source = String::new();
    for path in common::rust_files(&render) {
        let text = std::fs::read_to_string(&path).expect("a source");
        source.push_str(&text[..test_module_start(&text)]);
    }
    let json = document_engine::vocabulary::json();
    let mut findings = Vec::new();
    for key in json["marks"]
        .as_object()
        .expect("the vocabulary states its marks")
        .keys()
    {
        if source.contains(&format!("\"{key}\""))
            && !vocabulary
                .marks
                .printed_by(key)
                .contains(&Producer::Rendering)
        {
            findings.push(format!(
                "the rendering half names `{key}` but `printed_by` does not state `rendering`"
            ));
        }
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn every_bound_the_crate_enforces_is_read_from_the_vocabulary() {
    // The map's forward direction: a half the map names is a half whose own sources read the entry.
    // A bound read anywhere but the vocabulary is a second statement of it, and a map entry naming a
    // half that never reads it is a false claim about who enforces it.
    let enforced = &vocabulary().enforced;
    let mut findings = Vec::new();
    for (half, source) in half_sources() {
        for section in BOUND_SECTIONS {
            for entry in entries(section) {
                if enforced.enforces(&entry, half)
                    && !source.contains(&format!("{section}.{entry}"))
                {
                    findings.push(format!(
                        "the {half:?} half enforces `{entry}` but never reads `{section}.{entry}` \
                         from the vocabulary"
                    ));
                }
            }
        }
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn no_half_enforces_a_bound_the_map_does_not_name_it_for() {
    // The other direction: a half whose own sources read `section.entry` is an enforcer of it, and
    // the map must say so. `support` counts as every half's (see `half_sources`), so a bound read
    // only there is one all three halves apply; `vocabulary` itself reads nothing.
    let enforced = &vocabulary().enforced;
    let mut findings = Vec::new();
    for (half, source) in half_sources() {
        for section in BOUND_SECTIONS {
            for entry in entries(section) {
                if source.contains(&format!("{section}.{entry}"))
                    && !enforced.enforces(&entry, half)
                {
                    findings.push(format!(
                        "{half:?} reads `{section}.{entry}` but `enforced` does not name it"
                    ));
                }
            }
        }
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// The sections a bound is read from by section and name. `rules` is read through the `rule_view!`
/// accessors instead, and `page` and `create` are stated data rather than bounds. `reading_order`
/// holds thresholds rather than bounds, but each is still read through an accessor that names it,
/// so `enforced`'s claim about who applies it is checked in both directions like a bound's.
const BOUND_SECTIONS: [&str; 5] = ["reading", "reading_order", "limits", "engine", "render"];

#[test]
fn every_namespace_the_vocabulary_states_is_stated_once() {
    // The table is the one home of what a name means, so an entry with no URI names nothing, and a
    // name or a URI stated twice leaves the engine's answer for that name undecided. Several
    // namespaces share the default declaration's empty prefix, which is why the engine addresses
    // them by name: the prefix says how a name is spelled, the name says which namespace it is.
    let namespaces = &vocabulary().namespaces;
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let mut uris: BTreeMap<&str, &str> = BTreeMap::new();
    let mut counted = 0_usize;
    for namespace in namespaces.iter() {
        assert!(
            !namespace.uris.is_empty(),
            "the namespace `{}` states no URI",
            namespace.name
        );
        assert!(
            names.insert(namespace.name.as_str()),
            "the namespace `{}` is stated twice",
            namespace.name
        );
        for uri in &namespace.uris {
            counted += 1;
            if let Some(other) = uris.insert(uri.as_str(), namespace.name.as_str()) {
                panic!("`{uri}` means both `{other}` and `{}`", namespace.name);
            }
        }
    }
    assert!(counted > 0, "the vocabulary states at least one namespace");
}

#[test]
fn a_namespace_the_strict_schema_respells_states_both_spellings() {
    // The strict variant keeps the vocabulary and changes the namespace URIs, so an entry that has a
    // strict spelling states the transitional one first and the strict one second — the order
    // `Namespaces::uri` is read by index through. The strict URI is the transitional one under the
    // schema's own host, with the edition segment dropped, which is the only thing that tells the two
    // apart: a table whose second URI was anything else would be asked for a spelling it does not
    // have.
    for namespace in vocabulary().namespaces.iter() {
        match namespace.uris.as_slice() {
            [transitional] => assert!(
                !transitional.contains("purl.oclc.org"),
                "`{}` states only the strict spelling, so the transitional one is missing",
                namespace.name
            ),
            [transitional, strict] => assert_eq!(
                *strict,
                strict_spelling(transitional),
                "`{}` states a strict spelling that is not the strict schema's",
                namespace.name
            ),
            uris => panic!(
                "`{}` states {} URIs; a namespace has a transitional spelling and at most a strict one",
                namespace.name,
                uris.len()
            ),
        }
    }
}

/// The strict schema's spelling of a transitional namespace URI: the same path under its own host,
/// with the edition segment the strict schema does not carry.
fn strict_spelling(transitional: &str) -> String {
    let path = transitional
        .strip_prefix("http://schemas.openxmlformats.org/")
        .expect("a transitional namespace URI");
    let (vocabulary, rest) = path.split_once("/2006/").expect("an edition segment");
    format!("http://purl.oclc.org/ooxml/{vocabulary}/{rest}")
}

#[test]
fn a_namespace_constant_in_the_writing_half_is_read_from_the_vocabulary() {
    // The other half of `every_bound_the_crate_enforces_is_read_from_the_vocabulary`: a URI the
    // table states is read through `namespaces.uri`, so a literal that spells it is a second home
    // of it, whatever shape the literal has — a constant, an attribute value, a whole part's text.
    // An occurrence the literal extends into a longer URI is a relationship type rather than the
    // namespace, and a namespace the table does not state (a cover page's, a drawing's own element
    // URI) is the writing half's own knowledge and may stand beside the code that writes it.
    let stated: BTreeSet<&str> = vocabulary()
        .namespaces
        .iter()
        .flat_map(|namespace| namespace.uris.iter().map(String::as_str))
        .collect();
    let mut findings = Vec::new();
    let mut literals = 0_usize;
    for path in common::rust_files(&root().join("src").join("writing")) {
        let text = std::fs::read_to_string(&path).expect("a source");
        let (_, _, found) = lex(&text[..test_module_start(&text)]);
        literals += found.len();
        for literal in &found {
            for uri in &stated {
                for (at, _) in literal.value.match_indices(uri) {
                    let before = literal.value[..at].chars().next_back();
                    let after = literal.value[at + uri.len()..].chars().next();
                    if before.is_some_and(uri_continues) || after.is_some_and(uri_continues) {
                        continue;
                    }
                    findings.push(format!(
                        "{}:{} spells `{uri}`, which the vocabulary states",
                        path.display(),
                        literal.line
                    ));
                }
            }
        }
    }
    assert!(literals > 0, "the scan reads the writing half's literals");
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// Whether `c` would extend the URI it sits beside rather than end it. A relationship type extends
/// a namespace's URI with a path segment, so only an occurrence nothing extends is the namespace.
fn uri_continues(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c)
}

/// One bound section's entry names.
fn entries(section: &str) -> Vec<String> {
    document_engine::vocabulary::json()[section]
        .as_object()
        .unwrap_or_else(|| panic!("the vocabulary states `{section}`"))
        .keys()
        .cloned()
        .collect()
}

/// The crate's own sources per half, comments and test modules removed and whitespace stripped, so a
/// typed field access can be searched for across a line break.
fn half_sources() -> Vec<(Producer, String)> {
    let mut halves = Vec::new();
    for (half, directories) in [
        // The formula engine is shared by all three halves — reading, writing and rendering each
        // run it — so its sources count as each half's own, and a formula bound's `enforced`
        // entry naming all three is checked against the module that reads it. The number-format
        // module is shared the same way, by the two halves that show a cell's number: the reading
        // that prints it and the rendering that draws it. `support` and `names` are every half's: a
        // helper there reads a bound for whoever calls it, so a bound read only there is one all
        // three halves apply — `engine.part_fault_chars_max` is read by the one helper that states a
        // malformed part's fault, and every half prints that sentence, and
        // `limits.xml_element_depth_max` is read by the one scope every half's walk holds.
        (
            Producer::Reading,
            &["reading", "formula", "numfmt", "support", "names"][..],
        ),
        (
            Producer::Writing,
            &["writing", "formula", "support", "names"][..],
        ),
        // The rendering half draws with the font layer, and the layer states the bounds a face is
        // parsed under, so its sources are the rendering half's own.
        (
            Producer::Rendering,
            &["render", "font", "formula", "numfmt", "support", "names"][..],
        ),
    ] {
        let mut own: Vec<PathBuf> = sources()
            .into_iter()
            .filter(|path| {
                let own: Vec<String> = directories
                    .iter()
                    .flat_map(|directory| [directory.to_string(), format!("{directory}.rs")])
                    .collect();
                path.strip_prefix(root().join("src")).is_ok_and(|rest| {
                    rest.components().next().is_some_and(|first| {
                        own.iter().any(|name| first.as_os_str() == name.as_str())
                    })
                })
            })
            .collect();
        assert!(!own.is_empty(), "the {half:?} half has sources");
        // The producing half's dispatch is `operation`, which states the request caps a caller can
        // fix; it is the writing half's own entry point, so it counts as the writing half's sources.
        if half == Producer::Writing {
            own.push(root().join("src").join("operation.rs"));
        }
        let mut source = String::new();
        for path in &own {
            let text = std::fs::read_to_string(path).expect("a source");
            source.push_str(&lex(&text[..test_module_start(&text)]).0);
        }
        halves.push((
            half,
            source.chars().filter(|c| !c.is_whitespace()).collect(),
        ));
    }
    halves
}

#[test]
fn the_reading_prints_marks() {
    let marks = &vocabulary().marks;
    let mut count = 0;
    for (key, text) in marks.printed(Producer::Reading) {
        assert!(!text.is_empty(), "`{key}` prints an empty mark");
        assert_eq!(marks.get(key), text, "`{key}` is readable");
        count += 1;
    }
    assert!(count > 0, "the reading prints at least one mark");
}

#[test]
fn the_stand_alone_scan_catches_a_planted_reference() {
    for forbidden in common::FORBIDDEN_REFERENCES {
        let source = format!("fn product() {{ let _ = {forbidden}; }}\n");
        let found = common::forbidden_references(&source, common::Scan::Source);
        assert!(
            found.iter().any(|finding| finding.contains(forbidden)),
            "{forbidden:?} must be caught: {found:?}"
        );
    }
    // A bare token is a path; a sentence with a space in it is prose, not a reference.
    let planted = common::forbidden_references(r#"let path = "dev/";"#, common::Scan::Source);
    assert!(
        planted.iter().any(|finding| finding.contains("dev/")),
        "a planted path must be caught: {planted:?}"
    );
    let prose = common::forbidden_references(
        r#"let message = "vocabulary.json states the bound";"#,
        common::Scan::Source,
    );
    assert!(
        prose.is_empty(),
        "a sentence is prose, not a reference: {prose:?}"
    );
}

// ── the layout's data and the bounds it must not restate ────────────────────────────────────────

/// The meaningful words of a vocabulary bound's key: its leaf name split at underscores, without the
/// words every key carries.
fn key_words(key: &str) -> Vec<String> {
    let leaf = key.rsplit('.').next().unwrap_or(key);
    leaf.split('_')
        .filter(|word| word.len() >= 4)
        .filter(|word| {
            !matches!(
                *word,
                "max"
                    | "min"
                    | "chars"
                    | "bytes"
                    | "code"
                    | "size"
                    | "stated"
                    | "number"
                    | "value"
                    | "values"
                    | "limit"
                    | "count"
                    | "points"
            )
        })
        .map(str::to_string)
        .collect()
}

/// Whether a stated quantity names the same thing a bound's key does: at least one meaningful word
/// of the key stands in the quantity. A numeral whose quantity shares no word with the bound it
/// coincides with is another quantity in the same unit, not a restatement of it.
///
/// It compares words rather than meanings, and that is its blind spot in both directions: a synonym
/// passes a restatement the rule means to catch — a quantity that says "extent" where the bound's key
/// says `length` — and a phrase that happens to share one word with an unrelated bound fails
/// spuriously. A quantity has to be written in the words the rule reads.
fn names_the_same_quantity(quantity: &str, key: &str) -> bool {
    let quantity = quantity.to_lowercase();
    key_words(key)
        .iter()
        .any(|word| quantity.contains(word.as_str()))
}

/// Every bound with its key, walked section by section.
fn bounds_with_keys() -> Vec<(String, f64)> {
    fn walk(prefix: &str, value: &Value, out: &mut Vec<(String, f64)>) {
        match value {
            Value::Number(number) => {
                if let Some(float) = number.as_f64() {
                    out.push((prefix.to_string(), float));
                }
            }
            Value::Object(map) => {
                for (key, value) in map {
                    walk(&format!("{prefix}.{key}"), value, out);
                }
            }
            Value::Array(items) => {
                for (index, value) in items.iter().enumerate() {
                    walk(&format!("{prefix}[{index}]"), value, out);
                }
            }
            _ => {}
        }
    }
    let json = document_engine::vocabulary::json();
    let mut out = Vec::new();
    for section in ["reading", "limits", "engine", "render"] {
        walk(section, &json[section], &mut out);
    }
    out
}

/// Every number the layout's data files state, with the quantity and unit the file says it counts in.
fn data_numbers() -> Vec<(f64, String, String)> {
    fn walk(value: &Value, unit: &str, quantity: &str, out: &mut Vec<(f64, String, String)>) {
        match value {
            Value::Object(map) => {
                if let (Some(Value::Number(number)), Some(quantity), Some(unit)) = (
                    map.get("value"),
                    map.get("quantity").and_then(Value::as_str),
                    map.get("unit").and_then(Value::as_str),
                ) && let Some(float) = number.as_f64()
                {
                    out.push((float, quantity.to_string(), unit.to_string()));
                    return;
                }
                for (key, value) in map {
                    // A range's endpoints are code points, whatever the file's other numbers are.
                    if key == "ranges" {
                        walk(value, "code points", "a code point of the width table", out);
                    } else {
                        walk(value, unit, quantity, out);
                    }
                }
            }
            Value::Array(items) => {
                for value in items {
                    walk(value, unit, quantity, out);
                }
            }
            Value::Number(number) => {
                if let Some(float) = number.as_f64() {
                    out.push((float, quantity.to_string(), unit.to_string()));
                }
            }
            _ => {}
        }
    }
    // Each data file states numbers in one unit and of one quantity, except the constants file,
    // whose entries state their own. The records beside the data state counts — of programs, of code
    // points, of numbers — and `moves.json` the widths and line metrics that moved too, so a number in
    // a record is a restatement only of a bound of that quantity.
    let files: &[(&str, &str, &str)] = &[
        ("constants.json", "", ""),
        (
            "unicode.json",
            "code points",
            "a code point of a character class",
        ),
        (
            "east_asian.json",
            "thousandths of an em",
            "a line metric of an East Asian face",
        ),
        (
            "widths.json",
            "thousandths of an em",
            "a width in thousandths of an em",
        ),
        (
            "more_widths.json",
            "thousandths of an em",
            "a width in thousandths of an em",
        ),
        (
            "arabic_widths.json",
            "thousandths of an em",
            "a width in thousandths of an em",
        ),
        ("modules.json", "", ""),
        ("sources.json", "counts", "a count the data's record states"),
        (
            "moves.json",
            "thousandths of an em",
            "a width or a line metric the data's record states",
        ),
    ];
    let directory = root().join("assets").join("docx-layout");
    let mut out = Vec::new();
    for (name, unit, quantity) in files {
        let text = std::fs::read_to_string(directory.join(name))
            .unwrap_or_else(|e| panic!("cannot read {name}: {e}"));
        let data: Value = serde_json::from_str(&text).expect("the data is JSON");
        walk(&data, unit, quantity, &mut out);
    }
    out
}

#[test]
fn the_layout_data_states_no_bound_of_the_same_quantity() {
    // The scan reads the data files as well as the sources: a value in them that repeats a
    // vocabulary bound in the same unit *and* the same quantity is a restatement, and fails here.
    let bounds = bounds_with_keys();
    let mut found = Vec::new();
    for (value, quantity, unit) in data_numbers() {
        for (key, bound) in &bounds {
            if *bound != value {
                continue;
            }
            // A data entry whose quantity names the bound's is a restatement; one that names
            // something else, in whatever unit, is not.
            if quantity.is_empty() || names_the_same_quantity(&quantity, key) {
                found.push(format!("{value} is {key} restated ({quantity:?}, {unit})"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the layout data restates a vocabulary bound:\n{}",
        found.join("\n")
    );
}

#[test]
fn every_layout_constant_is_read_by_the_port() {
    // The data is what the port reads: a constant nothing reads has no place in it, and a name the
    // port reads the data does not state is a defect in the derivation.
    let text = std::fs::read_to_string(root().join("assets/docx-layout/constants.json"))
        .expect("the constants data");
    let data: Value = serde_json::from_str(&text).expect("the constants are JSON");
    let names: Vec<String> = data
        .as_object()
        .expect("the constants are an object")
        .keys()
        .cloned()
        .collect();
    let mut code = String::new();
    for path in sources() {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        code.push_str(&text[..test_module_start(&text)]);
    }
    // The port reads a constant by name: at the call site, or through one of the helpers that take
    // the name as an argument. Every spelling is a read of the data.
    const READERS: &[&str] = &["constants::value(\"", "constant(\"", "mode(\""];
    for name in &names {
        assert!(
            READERS
                .iter()
                .any(|reader| code.contains(&format!("{reader}{name}\""))),
            "the data states {name}, which no source reads"
        );
    }
    for reader in READERS {
        for (quoted, _) in code.match_indices(reader) {
            let rest = &code[quoted + reader.len()..];
            let name = rest.split('"').next().unwrap_or_default();
            assert!(
                names.iter().any(|known| known == name),
                "a source reads {name}, which the data does not state"
            );
        }
    }
}

#[test]
fn every_layout_number_is_another_quantity_than_the_bound_it_coincides_with() {
    // A number the source scan exempts coincides with a vocabulary bound. [`Exemption::quantity`]
    // states what the number counts, as a structured field rather than as prose, and that quantity
    // must not name the bound's: if it did, the number would be the same quantity in the same unit,
    // and would have to be read from the vocabulary instead. An exemption that states no quantity has
    // nothing to compare, and the test below proves that this is never so under `src/writing/docx/`.
    let bounds = bounds_with_keys();
    let mut found = Vec::new();
    for exemption in EXEMPTIONS {
        if exemption.quantity.is_empty() {
            assert!(
                !exemption.file.starts_with("src/writing/docx/"),
                "`{}` `{}` is exempted under the layout without a stated quantity",
                exemption.file,
                exemption.value
            );
            continue;
        }
        for (key, bound) in &bounds {
            if *bound == exemption.value && names_the_same_quantity(exemption.quantity, key) {
                found.push(format!(
                    "{} states {}, which coincides with {key} and names the same quantity",
                    exemption.file, exemption.value
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "a layout number is the same quantity as a vocabulary bound:\n{}",
        found.join("\n")
    );
}

#[test]
fn every_layout_exemption_states_its_quantity_and_every_quantity_coincides_with_a_bound() {
    // The quantity is what the rule above reads, so the layout's numbers must state one: a number
    // exempted under `src/writing/docx/` with an empty quantity would escape that rule. In the other
    // direction, a stated quantity is a claim about a collision — the number is one of a bound's
    // values and counts something else — so a quantity whose value no bound states any more would be a
    // claim about a number that has stopped coinciding.
    let bounds = bounds_with_keys();
    for exemption in EXEMPTIONS {
        if exemption.file.starts_with("src/writing/docx/") {
            assert!(
                !exemption.quantity.is_empty(),
                "`{}` `{}` is exempted without a stated quantity",
                exemption.file,
                exemption.value
            );
        }
        if !exemption.quantity.is_empty() {
            assert!(
                bounds.iter().any(|(_, bound)| *bound == exemption.value),
                "`{}` `{}` states a quantity but coincides with no vocabulary bound",
                exemption.file,
                exemption.value
            );
        }
    }
}
