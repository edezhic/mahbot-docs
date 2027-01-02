//! The vocabulary has one home, and this is the check that keeps it one.
//!
//! Every numeric bound in the `reading`, `limits`, `engine` and `render` sections and every printed
//! mark in `vocabulary.json` is read here. A printed mark or sentence is caught by a test when it is
//! restated in code; a bound is held by the identifier-path tests in both directions — a half the
//! map names reads the entry, and a half that reads an entry the map names. What each check sees and
//! what it cannot see are recorded once, in `VOCABULARY.md`.
//!
//! A word that the reader needs as *format knowledge* — a PDF field kind, an Info dictionary key, a
//! Word part name, a BIFF format code, Excel's last column — is not a restatement of a mark. Those
//! are named one by one in [`FORMAT_NAMES`], each tied to the file it applies to with its reason; a
//! test proves every entry still collides with a vocabulary mark and covers exactly what its file
//! states, so the list cannot rot into silence and cannot mask a mark restated beside it.

#[expect(
    dead_code,
    reason = "the shared helper module is larger than this target's use of it"
)]
mod common;

use document_engine::vocabulary::{Producer, vocabulary};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The crate's own root.
fn root() -> &'static Path {
    common::root()
}

/// The files the vocabulary checks read: every source in the crate except the generated corpus and
/// the formula library's function files.
///
/// `src/test_support/` is generated test data, not the engine's statement of a bound. `tests/` is
/// not read either: a test necessarily spells a mark to exercise it, and a test that needs a bound
/// reads it from the vocabulary.
fn sources() -> Vec<PathBuf> {
    let corpus = root().join("src").join("test_support");
    // The function library states Excel's own function semantics: an argument position, a radix,
    // the year `YEARFRAC` counts from. Its literals are format knowledge, not the engine's printed
    // marks, so it is not read here.
    let functions = root().join("src").join("formula").join("functions");
    common::rust_files(&root().join("src"))
        .into_iter()
        .filter(|path| !path.starts_with(&corpus) && !path.starts_with(&functions))
        .collect()
}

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
        "src/writing/pdf/serialise.rs",
        &[(
            "null",
            "the keyword the format states for a null object, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/render/xlsx.rs",
        &[
            (
                "row",
                "the `<row>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the `ST_PatternType` value that states no fill, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "the `<comment>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "ink",
                "the folder an ink part is kept in, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/render/chart/draw.rs",
        &[
            (
                "line",
                "the `ST_ScatterStyle` value that joins points, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the `ST_ScatterStyle` and `ST_MarkerStyle` value that draws no marker, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/render/chart/read.rs",
        &[
            (
                "none",
                "the `ST_MarkerStyle` value that draws no marker, format knowledge rather than a printed word",
            ),
            (
                "square",
                "the `ST_MarkerStyle` value that draws a square marker, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/mod.rs",
        &[(
            "text",
            "the `text` key a table cell object names, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/xlsx_rule.rs",
        &[(
            "text",
            "the `<cfRule>` element's `text` attribute, format knowledge rather than a printed word",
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
        "src/reading/ooxml/xlsx_drawing.rs",
        &[
            (
                "row",
                "the `<xdr:row>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "text",
                "the shape line template's placeholder name, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/reading/vector.rs",
        &[
            (
                "text",
                "the SVG `<text>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "title",
                "the SVG `<title>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the SVG `display` value that hides an element, format knowledge rather than a printed word",
            ),
        ],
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
        "src/numbering.rs",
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
                "text",
                "a VML `mso-position-horizontal-relative` value, format knowledge rather than a \
                 printed word",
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
                "body",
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
                "none",
                "the `cstate` attribute a created picture's `a:blip` states",
            ),
            ("page", "the `w:type` a `w:br` states for a page break"),
        ],
    ),
    (
        "src/writing/docx/anchor.rs",
        &[
            (
                "title",
                "the `title` attribute a drawing's `wp:docPr` states, format knowledge rather than a printed word",
            ),
            (
                "none",
                "the `cstate` value a created picture's `a:blip` states and a wrap kind word, format knowledge rather than a printed word",
            ),
            (
                "column",
                "an anchor axis reference word, format knowledge rather than a printed word",
            ),
            (
                "line",
                "an anchor axis reference word, format knowledge rather than a printed word",
            ),
            (
                "page",
                "an anchor axis reference word, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/blocks.rs",
        &[
            (
                "none",
                "the `cstate` value a created picture's `a:blip` states, format knowledge rather than a printed word",
            ),
            (
                "body",
                "the WordprocessingML `<w:body>` element's local name, format knowledge rather than a printed word",
            ),
            (
                "text",
                "the `text` key an added paragraph names, and the `w:t` element an edit addresses",
            ),
        ],
    ),
    (
        "src/writing/docx/page.rs",
        &[(
            "body",
            "the WordprocessingML `<w:body>` element's local name, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/docx/target.rs",
        &[
            (
                "column",
                "a table geometry word and a cell selector field, format knowledge rather than a printed word",
            ),
            (
                "row",
                "a table geometry word and a cell selector field, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/create/body.rs",
        &[
            ("text", "the `text` field a content block states"),
            ("footnote", "the `footnote` field a paragraph block states"),
            ("page", "the `page` value a document's page setup names"),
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
            (
                "body",
                "a `p:ph` placeholder type, format knowledge rather than a printed word",
            ),
            (
                "author",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "row",
                "a table row field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "underline",
                "the `underline` property a format names, the format's own key rather than a printed word",
            ),
            (
                "series",
                "the `series` field a chart edit reads, format knowledge rather than a printed word",
            ),
            (
                "title",
                "the `title` field a chart edit reads, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/pptx/layout.rs",
        &[
            (
                "title",
                "the `p:ph` placeholder type, format knowledge rather than a printed word",
            ),
            (
                "body",
                "a `p:ph` placeholder type, format knowledge rather than a printed word",
            ),
        ],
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
        &[
            ("title", "a chart title element the reader matches"),
            ("series", "the extended chart's series element name"),
            (
                "line",
                "the `ST_LayoutId` value naming a line chart, format knowledge rather than a printed word",
            ),
            (
                "column",
                "the `ST_LayoutId` value naming a column chart, format knowledge rather than a printed word",
            ),
        ],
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
            (
                "page",
                "the `w:type` value a `w:br` states for a page break, not the mark's word",
            ),
        ],
    ),
    (
        "src/package/threaded.rs",
        &[(
            "comment",
            "the `Comment:` lead a workbook's legacy comment stub carries",
        )],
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
            ("none", "a generic embedded-object identifier"),
        ],
    ),
    (
        "src/writing/docx/mod.rs",
        &[
            (
                "underline",
                "the `underline` property a format names, the format's own key rather than a printed word",
            ),
            (
                "author",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "column",
                "a table column field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "row",
                "a table row field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "text",
                "a text field name an edit reads, format knowledge rather than a printed word",
            ),
        ],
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
            (
                "line",
                "the `<w:spacing w:line>` attribute local name, format knowledge rather than a printed word",
            ),
            (
                "default",
                "the `<w:style w:default>` attribute local name, format knowledge rather than a printed word",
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
        "src/writing/chart/edit.rs",
        &[(
            "title",
            "the `c:title` element's own name, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/chart/mod.rs",
        &[
            (
                "series",
                "the `series` request key, format knowledge rather than a printed noun",
            ),
            (
                "title",
                "the `title` request key, format knowledge rather than a printed word",
            ),
        ],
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
            (
                "author",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "a comment field name the edit reads, format knowledge rather than a printed word",
            ),
            (
                "text",
                "a text field name an edit reads, format knowledge rather than a printed word",
            ),
            (
                "series",
                "the `series` field a chart edit reads, format knowledge rather than a printed word",
            ),
            (
                "title",
                "the `title` field a chart edit reads, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/xlsx/rules.rs",
        &[(
            "text",
            "the conditional format rule's own `text` attribute, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/xlsx/conditional.rs",
        &[
            (
                "text",
                "the `text` request field and `containsText` rule attribute, format knowledge rather than a printed word",
            ),
            (
                "thresholds",
                "the `thresholds` request field and threshold list, format knowledge rather than a printed word",
            ),
            (
                "duplicates",
                "the conditional-format kind name a workbook's `duplicateValues` rule states, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/reading/ooxml/xlsx_features.rs",
        &[
            (
                "text",
                "the `<cfRule>` `text` attribute name, format knowledge rather than a printed word",
            ),
            (
                "thresholds",
                "the conditional-format threshold list, format knowledge rather than a printed word",
            ),
            (
                "blank",
                "the `<filters>` `blank` attribute name, format knowledge rather than a printed word",
            ),
            (
                "column",
                "the `{column}` placeholder name the filter notes fill, format knowledge rather than a printed noun",
            ),
        ],
    ),
    (
        "src/writing/xlsx/validation.rs",
        &[
            (
                "text",
                "the `text` field of an input message or alert, format knowledge rather than a printed word",
            ),
            (
                "title",
                "the `title` field of an input message or alert, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/xlsx/view.rs",
        &[(
            "column",
            "the `column` field a filter criterion names, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/xlsx/shift.rs",
        &[(
            "selection",
            "the `<selection>` element's own name a pane shift matches, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/comments.rs",
        &[
            (
                "text",
                "the `text` request field name a refusal calls by its own key",
            ),
            (
                "author",
                "the `author` request field name a refusal calls by its own key",
            ),
        ],
    ),
    (
        "src/writing/docx/comments.rs",
        &[
            (
                "author",
                "the WordprocessingML `<w:comment>` `author` attribute's own local name, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "the WordprocessingML `<w:comment>` element's own name and the `comment` request field, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/pptx/comments.rs",
        &[
            (
                "author",
                "the PresentationML `<p188:author>` element's own name, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "the PresentationML `<p:cm>`/`<p188:cm>` element's own name and the `comment` request field, format knowledge rather than a printed word",
            ),
            (
                "text",
                "the PresentationML `<p:text>`/`<a:t>` element's own name, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/xlsx/comments.rs",
        &[
            (
                "author",
                "the SpreadsheetML `<author>` element's own name, format knowledge rather than a printed word",
            ),
            (
                "comment",
                "the SpreadsheetML `<comment>` element's own name and the `comment` request field, format knowledge rather than a printed word",
            ),
            (
                "text",
                "the SpreadsheetML `<text>` element's own name, format knowledge rather than a printed word",
            ),
            (
                "Comment",
                "the `Comment:` lead a legacy threaded-comment stub carries, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/xlsx/refs.rs",
        &[
            (
                "comment",
                "the SpreadsheetML `<comment>` element's own name a shift checks, format knowledge rather than a printed word",
            ),
            (
                "row",
                "the `row` axis a shift names, the format's own word rather than a printed noun",
            ),
            (
                "column",
                "the `column` axis a shift names, the format's own word rather than a printed noun",
            ),
        ],
    ),
    (
        "src/writing/xlsx/names.rs",
        &[
            (
                "TRUE",
                "the logical literal a defined name cannot be, format knowledge rather than a printed word",
            ),
            (
                "FALSE",
                "the logical literal a defined name cannot be, format knowledge rather than a printed word",
            ),
        ],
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
    (
        "src/support.rs",
        &[(
            "none",
            "the `w:tblLook` attribute value that states off, format knowledge rather than a printed word",
        )],
    ),
    (
        "src/writing/docx/table_ops.rs",
        &[
            (
                "a bookmark",
                "a dangling-content noun, format knowledge rather than a printed word",
            ),
            (
                "a comment",
                "a dangling-content noun, format knowledge rather than a printed word",
            ),
            (
                "column",
                "a table geometry word and a cell selector field, format knowledge rather than a printed word",
            ),
            (
                "row",
                "a table geometry word and a cell selector field, format knowledge rather than a printed word",
            ),
        ],
    ),
    (
        "src/writing/docx/create/mod.rs",
        &[
            ("page", "the `page` value a document's page setup names"),
            (
                "created",
                "the base name a test helper's destination states",
            ),
        ],
    ),
    (
        "src/writing/xlsx/styles.rs",
        &[
            (
                "column",
                "a table column field name an edit reads, format knowledge rather than a printed word",
            ),
            (
                "row",
                "a table row field name an edit reads, format knowledge rather than a printed word",
            ),
            (
                "underline",
                "the `underline` property a format names, the format's own key rather than a printed word",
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

/// One string or char literal and the line it starts on.
struct Literal {
    line: usize,
    value: String,
}

/// `source` split into the code it runs and the string literals it holds.
///
/// Comments are removed, and every string, byte-string, raw-string and char literal is blanked out
/// of the code with its newlines kept, so line numbers still line up. A mention of a bound in prose
/// or in any literal therefore cannot satisfy a check that the code reads it, while a mark inside a
/// literal is found from the returned values. Char literals are lexed because `'"'` would otherwise
/// open a string and invert the lexer; raw strings because `//` inside one is not a comment.
fn lex(source: &str) -> (String, Vec<Literal>) {
    let bytes = source.as_bytes();
    let mut code = String::with_capacity(source.len());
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
            index = end;
            continue;
        }
        if bytes[index] == b'\''
            && let Some((end, value)) = char_literal(source, index)
        {
            literals.push(Literal { line, value });
            mask_span(&mut code, &mut line, source, index, end);
            index = end;
            continue;
        }
        let c = char_at(source, index);
        code.push(c);
        if c == '\n' {
            line += 1;
        }
        index += c.len_utf8();
    }
    (code, literals)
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

#[test]
fn no_mark_is_restated_outside_the_vocabulary() {
    assert!(!all_marks().is_empty(), "the vocabulary states marks");

    let mut found = Vec::new();
    for path in sources() {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        for finding in scan(&text, &marks_for(&path)) {
            found.push(format!("{}:{finding}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "a mark is restated outside vocabulary.json:\n{}",
        found.join("\n")
    );
}

/// The restatements in one source text, as `line: mark` findings: a string or char literal whose
/// value equals a mark.
fn scan(text: &str, marks: &[String]) -> Vec<String> {
    // Test code exercises the data rather than shipping a second copy of it; it is also where a
    // mark is spelled to assert the formatter, so the scan stops at the test module.
    let clipped = &text[..test_module_start(text)];
    let (_, literals) = lex(clipped);
    literals
        .iter()
        .filter(|literal| marks.contains(&literal.value))
        .map(|literal| format!("{}: mark {:?}", literal.line, literal.value))
        .collect()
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
fn the_scan_catches_a_planted_mark() {
    let source = r#"
fn restated() -> String {
    let page = "Page {n}:";
    let header = "Header";
    let metadata = "title";
    let note = "the workbook declares no sheets";
    let kind = "footnote";
    let prose = "a line the vocabulary does not state";
    format!("{page}{header}{metadata}{note}{kind}{prose}")
}
"#;
    // The planted mark, one-word mark, fixed note and peripheral kind are in the production set.
    // The metadata key is format knowledge in the production set, so the raw set proves it is
    // still caught before the reviewed list is applied.
    let found = scan(source, &all_marks());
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
}

#[test]
fn the_mark_check_leaves_format_knowledge_alone() {
    // A format name is exempt only in the file that states it; the same word elsewhere is a
    // hard-coded printed mark and fails.
    for (file, names) in FORMAT_NAMES {
        for (name, _) in *names {
            let source = format!("fn format() {{ let value = \"{name}\"; }}\n");
            let found = scan(&source, &marks_for(Path::new(file)));
            assert!(
                found.is_empty(),
                "`{name}` in `{file}` must not be flagged: {found:?}"
            );
            let elsewhere = scan(&source, &all_marks());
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
                scan(&text, &marks)
                    .iter()
                    .any(|finding| finding.ends_with(&format!(": mark {name:?}"))),
                "`{file}` no longer states `{name}`; remove it from FORMAT_NAMES"
            );
        }
    }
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
        }
    }
}

#[test]
fn every_mark_names_a_producer() {
    let vocabulary = vocabulary();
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
        let (_, found) = lex(&text[..test_module_start(&text)]);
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
        // The formula engine and the modules all three halves share — number formats, numbering,
        // sheet rules, equation layout and the presentation model — count as each half's own, so
        // a bound or printed mark read there is checked for the half that reads it. `support` and
        // `names` are every half's too: a helper or scope there reads a bound for all three. The
        // shared `package` module owns the archive bounds and family metadata.
        (
            Producer::Reading,
            &[
                "reading",
                "formula",
                "numfmt",
                "number",
                "numbering",
                "math",
                "deck",
                "package",
                "picture",
                "support",
                "names",
                "pivot",
                "xlsx_rule",
            ][..],
        ),
        (
            Producer::Writing,
            &[
                "writing",
                "formula",
                "package",
                "support",
                "names",
                "pivot",
                "numfmt",
                "number",
                "numbering",
                "math",
                "deck",
                "xlsx_rule",
            ][..],
        ),
        // The rendering half draws with the font layer, and the layer states the bounds a face is
        // parsed under, so its sources are the rendering half's own.
        (
            Producer::Rendering,
            &[
                "render",
                "font",
                "formula",
                "numfmt",
                "number",
                "numbering",
                "math",
                "deck",
                "package",
                "picture",
                "support",
                "names",
                "xlsx_rule",
            ][..],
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
    // The scan reads the data files: a value in them that repeats a vocabulary bound in the same
    // unit *and* the same quantity is a restatement, and fails here.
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
