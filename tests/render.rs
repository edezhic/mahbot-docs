//! The rendering surface, exercised through its public entry point: every family turns into its
//! pages, a page carries a picture and a size, a refusal is classed, the bounds are the vocabulary's,
//! and the answer is deterministic.
//!
//! The per-family layout is exercised in each arm's own tests; this file proves the surface and the
//! promises that cross the families.

use std::path::{Path, PathBuf};

#[expect(
    dead_code,
    reason = "the shared helper module is larger than this target's use of it"
)]
mod common;

use common::zip_parts;
use document_engine::operation::{Destination, Request, execute};
use document_engine::reading::{self, Reading};
use document_engine::render::{Rendered, RenderedPage, render, render_with};
use document_engine::test_support::font::Builder;
use document_engine::test_support::marks::sentence;
use document_engine::test_support::{
    Faces, build, coverage, documents, equation_forms, equation_words, is_date_display,
};
use document_engine::vocabulary::{Producer, vocabulary};
use document_engine::{FormulaInput, Moment};

/// The set every test draws with: the faces the crate carries, so a test's picture is the same on
/// every machine. A document that names a face the crate does not carry draws in a face it does, and
/// the document's notes say which; a test that needs another face builds one and hands in a set of
/// its own.
fn faces() -> &'static Faces {
    Faces::carried()
}

/// A temporary directory the test owns.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// Write `bytes` under `name` in `directory`, answering the path.
fn write(directory: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("a temporary document");
    path
}

/// Render one document, requiring its pages.
fn pages(path: &Path, name: &str) -> (document_engine::vocabulary::Family, Vec<RenderedPage>) {
    match render(path, name, faces()) {
        Rendered::Pages { family, pages, .. } => (family, pages),
        Rendered::Refused(failure) => {
            panic!(
                "{}: refused {}: {}",
                path.display(),
                failure.class,
                failure.reason
            );
        }
    }
}

/// The text a reading of the same document states: the render's words are compared with it rather
/// than with a second copy of them written here.
fn reading_text(path: &Path, name: &str, out_dir: &Path) -> String {
    match document_engine::reading::read(path, name, out_dir) {
        document_engine::reading::Reading::Text { text, .. } => text,
        document_engine::reading::Reading::Unreadable { reason } => {
            panic!("{}: the reading refused it: {reason}", path.display())
        }
        document_engine::reading::Reading::Unsupported => {
            panic!("{}: the reading does not read it", path.display())
        }
    }
}

/// The notes a reading of the same document states.
fn reading_notes(path: &Path, name: &str, out_dir: &Path) -> Vec<String> {
    match document_engine::reading::read(path, name, out_dir) {
        Reading::Text { notes, .. } => notes,
        Reading::Unreadable { reason } => {
            panic!("{}: the reading refused it: {reason}", path.display())
        }
        Reading::Unsupported => panic!("{}: the reading does not read it", path.display()),
    }
}

/// Every word a page draws is one the reading of the same document states.
///
/// Only the words are compared: a list marker, a footnote's number and a field's result are the
/// layout's own additions, and the reading does not state them. A word glued to its neighbour —
/// "paragraphone" for "paragraph one" — is a word the reading does not state, which is the failure
/// this catches.
fn assert_words_are_read(drawn: &[&str], reading: &str) {
    for word in drawn.iter().flat_map(|line| words(line)) {
        assert!(
            reading.contains(&word),
            "the page draws {word:?}, which the reading does not state: {drawn:?}"
        );
    }
}

/// The runs of letters in a line: its words, without the digits and punctuation a layout adds.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for character in line.chars() {
        if character.is_alphabetic() {
            word.push(character);
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// The refusal of one document, requiring one.
fn refusal(path: &Path, name: &str) -> (String, String) {
    match render(path, name, faces()) {
        Rendered::Refused(failure) => (failure.class, failure.reason),
        Rendered::Pages { pages, .. } => {
            panic!(
                "{}: rendered {} page(s), expected a refusal",
                path.display(),
                pages.len()
            );
        }
    }
}

#[test]
fn every_family_turns_into_its_pages() {
    let directory = scratch();
    for (document, family) in [
        (documents::BASIC_DOCX, "docx"),
        (documents::BASIC_XLSX, "xlsx"),
        (documents::BASIC_PPTX, "pptx"),
        (documents::BASIC_PDF, "pdf"),
    ] {
        let path = write(directory.path(), document.name, &(document.build)());
        let (rendered, pages) = pages(&path, document.name);
        assert_eq!(rendered.as_str(), family, "{}", document.name);
        assert!(
            !pages.is_empty(),
            "{} renders at least one page",
            document.name
        );
        for (index, page) in pages.iter().enumerate() {
            assert_eq!(
                page.number,
                index + 1,
                "{}: pages are numbered",
                document.name
            );
            assert!(page.width_pt > 0.0 && page.height_pt > 0.0);
            let picture = page
                .picture
                .as_ref()
                .unwrap_or_else(|| panic!("{}: page {} has a picture", document.name, page.number));
            assert!(picture.width > 0 && picture.height > 0);
            assert_eq!(
                picture.rgba.len(),
                picture.width as usize * picture.height as usize * 4,
                "{}: page {} is RGBA",
                document.name,
                page.number
            );
        }
    }
}

#[test]
fn a_document_the_engine_wrote_renders_as_it_reads() {
    let directory = scratch();
    let request = Request {
        operation: "create".to_string(),
        values: serde_json::json!({
            "format": "docx",
            "content": [
                {"type": "heading", "text": "Quarterly report", "level": 1},
                {"type": "paragraph", "text": "A paragraph long enough that the column must break it across more than one line, which is what makes a page worth drawing at all."},
                {"type": "table", "headers": ["Region", "Revenue"], "rows": [["North", "1 200"], ["South", "980"]]},
                {"type": "page_break"},
                {"type": "paragraph", "text": "After the break."}
            ],
            "header": "Quarterly report",
            "footer": "Page {page} of {pages}"
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "report".to_string(),
        },
    };
    let outcome = execute(&request);
    let path = outcome.outputs.first().expect("one file").clone();
    let (_, pages) = pages(&path, "report.docx");
    assert_eq!(pages.len(), 2);
    let first: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(first.contains(&"Quarterly report"));
    assert!(first.contains(&"Region Revenue"), "{first:?}");
    assert!(first.contains(&"North 1 200"), "{first:?}");
    assert!(first.contains(&"Page 1 of 2"));
    let second: Vec<&str> = pages[1]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(second.contains(&"After the break."));
    assert!(second.contains(&"Page 2 of 2"));
    assert!(first.len() > 4, "the paragraph broke across lines");
}

#[test]
fn an_engine_written_presentation_renders_as_it_reads() {
    let directory = scratch();
    let template = write(directory.path(), "template.pptx", &build::pptx_template());
    let request = Request {
        operation: "fill_template".to_string(),
        values: serde_json::json!({
            "template": template.to_string_lossy(),
            "format": "pptx",
            "values": {"name": "Ada"}
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "filled".to_string(),
        },
    };
    let outcome = execute(&request);
    assert_eq!(outcome.failure, None, "{outcome:?}");
    let path = outcome.outputs.first().expect("one file").clone();
    let (_, pages) = pages(&path, "filled.pptx");
    assert_eq!(pages.len(), 1);
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(lines.contains(&"Greeting"), "{lines:?}");
    assert!(lines.contains(&"Hello Ada"), "{lines:?}");
    assert!(
        pages[0]
            .unshown
            .iter()
            .all(|line| line.contains("whose frame no part states")),
        "the filled slide draws its text; only the frame it inherits is stated: {:?}",
        pages[0].unshown
    );
}

#[test]
fn a_word_document_renders_the_words_its_reading_gives() {
    // The render's words are the reading's words: every word the page draws is one the reading of
    // the same document states, and the space a document states between two words survives the run
    // joining.
    let directory = scratch();
    let path = write(directory.path(), "basic.docx", &build::docx_basic());
    let (_, pages) = pages(&path, "basic.docx");
    let lines: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    let reading = reading_text(&path, "basic.docx", directory.path());
    assert_words_are_read(&lines, &reading);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Alpha paragraph one")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("Beta paragraph two")),
        "{lines:?}"
    );
}

#[test]
fn a_workbook_page_draws_the_cells_its_reading_gives() {
    // The render draws the values the reading reads, in the columns the workbook puts them in: the
    // merged range is drawn once, across its whole box, and the cell after it is not moved left.
    let directory = scratch();
    let path = write(directory.path(), "basic.xlsx", &build::xlsx_basic());
    let (_, pages) = pages(&path, "basic.xlsx");
    let reading = reading_text(&path, "basic.xlsx", directory.path());
    let text: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert_words_are_read(&text, &reading);
    for word in ["Name", "Value", "Alpha", "Beta", "Merged", "Other"] {
        assert!(
            text.iter().any(|line| line.contains(word)),
            "the page draws {word:?}: {text:?}"
        );
    }
    let merged = text.iter().filter(|line| line.contains("Merged")).count();
    assert_eq!(merged, 1, "a merged range is drawn once: {text:?}");
}

#[test]
fn a_legacy_arrays_rectangle_is_drawn_as_the_values_it_computed() {
    // A legacy array formula's rectangle states the formula on its anchor and only a value on the
    // cells below: the page draws the value the anchor computed into each of them, never the formula
    // text. A stale cache is not drawn either, which its own test proves.
    let directory = scratch();
    let path = write(
        directory.path(),
        "derived.xlsx",
        &build::xlsx_formulas_derived(),
    );
    let (_, pages) = pages(&path, "derived.xlsx");
    let reading = reading_text(&path, "derived.xlsx", directory.path());
    let text: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert_words_are_read(&text, &reading);
    assert!(
        !text.iter().any(|line| line.contains("A1:A2*2+1")),
        "a page draws values, never formula text: {text:?}"
    );
    let words: Vec<&str> = text
        .iter()
        .flat_map(|line| line.split_whitespace())
        .collect();
    for drawn in ["5", "8", "#N/A", "#CALC!"] {
        assert!(
            words.contains(&drawn),
            "the value the array computed is drawn: {drawn} is missing from {text:?}"
        );
    }
}

#[test]
fn a_value_the_file_states_below_an_errored_array_is_drawn() {
    // A dynamic array whose formula answers an error fills nothing, so the cell below it keeps the
    // value the file states — a zero — and the page draws it: what the file states is drawn where
    // the engine has no value of its own. The page holds those two lines and no others, so the line
    // that draws the zero is the cell's own.
    let directory = scratch();
    let path = write(
        directory.path(),
        "errored.xlsx",
        &build::xlsx_errored_dynamic_array(),
    );
    let (_, pages) = pages(&path, "errored.xlsx");
    let mut text: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    text.sort_unstable();
    assert_eq!(
        text,
        ["#CALC!", "0"],
        "the errored anchor and the value the file states are the page"
    );
}

#[test]
fn a_legacy_arrays_stale_cache_is_not_drawn() {
    // The cell below a legacy array's anchor states the zero it last held, which is not what the
    // array computes: the page draws the array's own answer in both cells, and the file's stale
    // cache nowhere — the page's one cell that could draw a zero draws 6.
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>2</v></c><c r="B1"><f t="array" ref="B1:B2">A1*3</f></c></row>"#,
        r#"<row r="2"><c r="B2"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let path = write(
        directory.path(),
        "stale.xlsx",
        &common::xlsx_package(sheet, None),
    );
    let (_, pages) = pages(&path, "stale.xlsx");
    let text: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    let words: Vec<&str> = text
        .iter()
        .flat_map(|line| line.split_whitespace())
        .collect();
    assert_eq!(
        words.iter().filter(|word| **word == "6").count(),
        2,
        "both cells of the rectangle draw the array's answer: {text:?}"
    );
    assert!(
        !words.contains(&"0"),
        "the stale cache the file states is not drawn: {text:?}"
    );
}

#[test]
fn a_legacy_arrays_anchor_draws_its_own_element() {
    // The rectangle a legacy array owns may start before the cell that states its formula: every
    // cell of it, the anchor included, draws the element at its own position in it, so the page
    // shows each of the four once and none of the zeros the file states.
    let directory = scratch();
    let path = write(
        directory.path(),
        "own-element.xlsx",
        &build::xlsx_array_anchored_inside_its_rectangle(),
    );
    let (_, pages) = pages(&path, "own-element.xlsx");
    let mut words: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .flat_map(|line| line.text.split_whitespace())
        .collect();
    words.sort_unstable();
    assert_eq!(
        words,
        ["1", "10", "2", "3", "4"],
        "each cell of the rectangle draws its own element, and the formula reading it draws their sum"
    );
}

#[test]
fn a_column_range_past_the_sheet_s_last_column_states_nothing_about_it() {
    // The workbook states a hidden range over columns past its only cell, a range whose end cannot be
    // read, and a range past the grid: the reading applies none of them to column A, so the render
    // draws A's cell and names the columns the sheet really hides — not a column that holds data.
    let directory = scratch();
    let path = write(
        directory.path(),
        "column-definitions.xlsx",
        &build::xlsx_column_definitions(),
    );
    let (_, pages) = pages(&path, "column-definitions.xlsx");
    let text: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    let reading = reading_text(&path, "column-definitions.xlsx", directory.path());
    assert!(reading.contains("A1: 1"), "{reading}");
    assert!(
        text.iter().any(|line| line.contains('1')),
        "the sheet's only cell is drawn: {text:?}"
    );
    let named: Vec<&String> = pages.iter().flat_map(|page| page.unshown.iter()).collect();
    assert_eq!(
        named,
        ["the sheet hides 1 column; C is not drawn"],
        "only the column the sheet really hides is named"
    );
}

#[test]
fn a_stated_page_scale_no_page_could_hold_is_drawn_at_the_nearest_one_it_could() {
    // A finite but absurd `pageSetup` scale would put every position past any page and write an
    // exponent into the content stream; the format's own range bounds it, so the page is drawn.
    let directory = scratch();
    let sheet = format!(
        concat!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<pageSetup paperSize="9" scale="{}"/>"#,
            r#"<sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData></worksheet>"#,
        ),
        "1e300",
    );
    let bytes = common::xlsx_package(&sheet, None);
    let path = write(directory.path(), "scale.xlsx", &bytes);
    let (_, pages) = pages(&path, "scale.xlsx");
    assert_eq!(pages.len(), 1);
    assert!(pages[0].picture.is_some(), "the page is drawn");
    assert!(
        pages[0]
            .lines
            .iter()
            .all(|line| line.x_pt.is_finite() && line.x_pt < pages[0].width_pt),
        "{:?}",
        pages[0].lines
    );
}

#[test]
fn a_table_border_is_drawn_in_the_colour_it_states() {
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r#"<w:tbl><w:tblPr><w:tblBorders>"#,
        r#"<w:top w:val="single" w:sz="24" w:color="FF0000"/>"#,
        r#"<w:left w:val="single" w:sz="24" w:color="0000FF"/>"#,
        r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
        r"</w:body></w:document>",
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "border.docx", &bytes);
    let (_, pages) = pages(&path, "border.docx");
    let picture = pages[0].picture.as_ref().expect("the page is drawn");
    // Both axes are checked: a horizontal border and a vertical one are drawn by different code,
    // and a colour stated for one is the colour of the other.
    assert!(
        picture
            .rgba
            .chunks(4)
            .any(|pixel| pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60),
        "the top border is drawn in the red the document states"
    );
    assert!(
        picture
            .rgba
            .chunks(4)
            .any(|pixel| pixel[2] > 200 && pixel[0] < 60 && pixel[1] < 60),
        "the left border is drawn in the blue the document states"
    );
}

#[test]
fn every_document_the_engine_wrote_renders_without_a_blank_box() {
    // The corpus documents whose render is a refusal rather than pages. The list is reviewed here
    // rather than read from the corpus: no corpus document declares that its own render is a
    // refusal, so this test states each one and why the list is exact — a refusal that is not one of
    // these fails it. One document has no page at all, some are its deliberately malformed parts,
    // and some are inputs that are not a package of the family their name claims.
    const STATED_REFUSALS: [&str; 8] = [
        "bodyless.docx",
        "broken.docx",
        "fill-archive.docx",
        "fill-invalid-xml.docx",
        "fill-unreadable.docx",
        "fill-unreadable.xlsx",
        "no-family.xlsx",
        "run-properties-broken.docx",
    ];
    // The face the crate carries covers everything the writer can emit — its bullets included — so a
    // page of the engine's own output shows no placeholder: the answer names no undrawable character.
    let directory = scratch();
    let mut checked = 0_usize;
    let mut refused: Vec<&str> = Vec::new();
    for document in documents::writer_documents() {
        let Some(extension) = extension(document.name) else {
            continue;
        };
        if !matches!(
            extension,
            "docx" | "docm" | "pptx" | "pptm" | "xlsx" | "xlsm"
        ) {
            continue;
        }
        let path = write(directory.path(), document.name, &(document.build)());
        let unsupported = match render(&path, document.name, faces()) {
            Rendered::Pages { unsupported, .. } => unsupported,
            // A refusal is collected and compared with the stated list below, so a document the
            // renderer refuses is never skipped in silence.
            Rendered::Refused(_) => {
                refused.push(document.name);
                continue;
            }
        };
        checked += 1;
        assert!(
            unsupported.is_empty(),
            "{}: the engine's own output names {unsupported:?}, which its face cannot draw",
            document.name,
        );
    }
    refused.sort_unstable();
    assert_eq!(
        refused, STATED_REFUSALS,
        "the generated corpus's own documents are refused only for the reasons it states"
    );
    assert!(
        checked > 20,
        "the promise is checked over the generated corpus's own documents ({checked})"
    );
}

#[test]
fn a_paragraph_of_tabs_is_bounded_and_the_rest_is_named() {
    // A right-aligned tab measures what follows it, so a paragraph of tabs is work a few kilobytes
    // of input could otherwise ask for without limit. The bound is the vocabulary's, and the tabs
    // past it are named rather than drawn as text shifted by an unnamed loss.
    let directory = scratch();
    let held = vocabulary().render.tabs_max;
    let mut tabs = String::new();
    for _ in 0..(held + 2) {
        tabs.push_str(r#"<w:r><w:tab/></w:r>"#);
    }
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r"<w:p>{}</w:p>",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        tabs,
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "tabs.docx", &bytes);
    let (_, pages) = pages(&path, "tabs.docx");
    let named = vocabulary()
        .marks
        .format("render_tabs_truncated", &[("max", &held.to_string())]);
    assert!(
        pages.iter().any(|page| page.unshown.contains(&named)),
        "the tabs past the bound are named: {pages:?}"
    );
}

#[test]
fn a_picture_inside_a_document_is_drawn_on_its_page() {
    // The document's own picture is drawn where the document anchors it, so the page describes a
    // picture as well as its text.
    let directory = scratch();
    let path = write(
        directory.path(),
        "picture.docx",
        &(documents::PICTURE_DOCX.build)(),
    );
    let (_, pages) = pages(&path, "picture.docx");
    assert!(
        pages.iter().any(|page| !page.pictures.is_empty()),
        "the page draws the document's picture"
    );
}

/// A Word package with one inline 4×2 picture carrying `treatment` on its blip.
fn treated_picture_document(treatment: &str, image: &[u8]) -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#,
            r#" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#,
            r#" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#,
            r#" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#,
            r#" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<w:body><w:p><w:r><w:drawing><wp:inline>"#,
            r#"<wp:extent cx="914400" cy="457200"/><wp:docPr id="1" name="Picture"/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="rId1">{treatment}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r#"</w:body></w:document>"#,
        ),
        treatment = treatment
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;
    zip_parts(&[
        ("word/document.xml", body.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", image),
    ])
}

/// The colour at the centre of a source cell of a 4×2 picture drawn on `page`.
fn picture_cell_pixel(
    page: &RenderedPage,
    picture: &document_engine::reading::Picture,
    column: u32,
    row: u32,
) -> [u8; 4] {
    let placed = &page.pictures[0];
    let x = ((placed.x_pt + (f64::from(column) + 0.5) * placed.width_pt / 4.0)
        * f64::from(picture.width)
        / page.width_pt) as u32;
    let y = ((placed.y_pt + (f64::from(row) + 0.5) * placed.height_pt / 2.0)
        * f64::from(picture.height)
        / page.height_pt) as u32;
    let at = usize::try_from((y * picture.width + x) * 4).expect("a pixel index");
    [
        picture.rgba[at],
        picture.rgba[at + 1],
        picture.rgba[at + 2],
        picture.rgba[at + 3],
    ]
}

fn assert_pixel(actual: [u8; 4], expected: [u8; 4], what: &str) {
    for (channel, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            actual.abs_diff(expected) <= 8,
            "{what}: channel {channel} is {actual}, expected {expected} in {actual:?}"
        );
    }
}

fn treated_picture_page(
    directory: &Path,
    name: &str,
    treatment: &str,
    image: &[u8],
) -> (RenderedPage, document_engine::reading::Picture) {
    let path = write(directory, name, &treated_picture_document(treatment, image));
    let (_, pages) = pages(&path, name);
    let page = pages.into_iter().next().expect("one page");
    let picture = page.picture.clone().expect("the page is drawn");
    (page, picture)
}

#[test]
fn picture_colour_treatments_are_drawn_as_the_document_states() {
    let directory = scratch();
    let image = build::png();
    let cases = [
        (
            "greyscale",
            r"<a:grayscl/>",
            [[54, 54, 54, 255], [182, 182, 182, 255], [18, 18, 18, 255]],
        ),
        (
            "bilevel",
            r#"<a:biLevel thresh="50000"/>"#,
            [[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 255]],
        ),
        (
            "duotone",
            r#"<a:duotone><a:srgbClr val="000000"/><a:srgbClr val="FF0000"/></a:duotone>"#,
            [[54, 0, 0, 255], [182, 0, 0, 255], [18, 0, 0, 255]],
        ),
        (
            "clrchange",
            r#"<a:clrChange><a:clrFrom><a:srgbClr val="FF0000"/></a:clrFrom><a:clrTo><a:srgbClr val="0000FF"/></a:clrTo></a:clrChange>"#,
            [[0, 0, 255, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
        ),
        (
            "lum",
            r#"<a:lum bright="50000" contrast="0"/>"#,
            [
                [255, 128, 128, 255],
                [128, 255, 128, 255],
                [128, 128, 255, 255],
            ],
        ),
    ];
    for (name, treatment, expected) in cases {
        let (page, picture) =
            treated_picture_page(directory.path(), &format!("{name}.docx"), treatment, &image);
        for (column, expected) in expected.into_iter().enumerate() {
            let actual = picture_cell_pixel(&page, &picture, column as u32, 0);
            assert_pixel(actual, expected, name);
        }
    }
}

#[test]
fn picture_alpha_treatments_are_drawn_as_the_document_states() {
    let directory = scratch();
    let image = build::png();
    let cases = [
        (
            "alpha-mod",
            r#"<a:alphaModFix amt="50000"/>"#,
            [255, 128, 128, 255],
        ),
        (
            "alpha-off",
            r#"<a:alphaOff amt="-50000"/>"#,
            [255, 128, 128, 255],
        ),
        (
            "alpha-replace",
            r#"<a:alphaRepl amt="25000"/>"#,
            [255, 191, 191, 255],
        ),
        ("alpha-invert", r"<a:alphaInv/>", [255, 255, 255, 255]),
    ];
    for (name, treatment, expected) in cases {
        let (page, picture) =
            treated_picture_page(directory.path(), &format!("{name}.docx"), treatment, &image);
        let actual = picture_cell_pixel(&page, &picture, 0, 0);
        assert_pixel(actual, expected, name);
    }

    let alpha = rgba_png(
        4,
        2,
        &[
            255, 0, 0, 64, 255, 0, 0, 200, 0, 255, 0, 64, 0, 255, 0, 200, 0, 0, 255, 64, 0, 0, 255,
            200, 255, 255, 255, 64, 255, 255, 255, 200,
        ],
    );
    let (page, picture) = treated_picture_page(
        directory.path(),
        "alpha-bi-level.docx",
        r#"<a:alphaBiLevel thresh="50000"/>"#,
        &alpha,
    );
    assert_pixel(
        picture_cell_pixel(&page, &picture, 0, 0),
        [255, 255, 255, 255],
        "alphaBiLevel low",
    );
    assert_pixel(
        picture_cell_pixel(&page, &picture, 1, 0),
        [255, 0, 0, 255],
        "alphaBiLevel high",
    );
    let (page, picture) = treated_picture_page(
        directory.path(),
        "alpha-ceiling.docx",
        r"<a:alphaCeiling/>",
        &alpha,
    );
    assert_pixel(
        picture_cell_pixel(&page, &picture, 0, 0),
        [255, 0, 0, 255],
        "alphaCeiling",
    );
    let (page, picture) = treated_picture_page(
        directory.path(),
        "alpha-floor.docx",
        r"<a:alphaFloor/>",
        &alpha,
    );
    assert_pixel(
        picture_cell_pixel(&page, &picture, 1, 0),
        [255, 255, 255, 255],
        "alphaFloor",
    );
}

fn rgba_png(width: u32, height: u32, samples: &[u8]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(samples, width, height, image::ExtendedColorType::Rgba8)
        .expect("a small RGBA picture is a PNG the encoder accepts");
    bytes
}

#[test]
fn a_picture_past_the_bound_is_a_page_s_gap_and_the_document_still_renders() {
    // A PNG whose header states a side no decoder could allocate is a header bomb, not a picture:
    // the page still draws its text, and the picture is counted as not drawn rather than the whole
    // document being refused over it.
    let directory = scratch();
    let bomb = header_bomb_png();
    let body = "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"                 xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"                 xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"                 xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"                 xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">                <w:body><w:p><w:r><w:t>Beside the picture</w:t></w:r></w:p>                <w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"914400\" cy=\"914400\"/>                <a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed=\"rId1\"/>                </pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>                </w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>                <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/>                </w:sectPr></w:body></w:document>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">                <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\"                 Target=\"media/bomb.png\"/></Relationships>";
    let bytes = zip_parts(&[
        ("word/document.xml", body.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/bomb.png", &bomb),
    ]);
    let path = write(directory.path(), "bomb.docx", &bytes);
    let (_, pages) = pages(&path, "bomb.docx");
    let drawn = pages.iter().flat_map(|page| page.pictures.iter()).count();
    assert_eq!(drawn, 0, "no picture is drawn");
    assert!(
        pages
            .iter()
            .flat_map(|page| page.unshown.iter())
            .any(|line| line.contains("picture") && line.contains("not drawn")),
        "{:?}",
        pages.iter().map(|page| &page.unshown).collect::<Vec<_>>()
    );
    assert!(
        pages.iter().any(|page| !page.lines.is_empty()),
        "the page still draws its text"
    );
}

#[test]
fn a_word_header_is_drawn_on_the_pages_it_belongs_to() {
    // A section stating a different first page draws that page's header, and a document stating that
    // its even pages are drawn differently draws theirs: the header a page belongs to is the header
    // it gets, and a substitution is never silent.
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<w:body><w:p><w:r><w:t>First page</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>Second page</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>Third page</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:titlePg/>"#,
        r#"<w:headerReference w:type="default" r:id="rId4"/>"#,
        r#"<w:headerReference w:type="first" r:id="rId5"/>"#,
        r#"<w:headerReference w:type="even" r:id="rId6"/>"#,
        r#"<w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
        r#"</w:sectPr></w:body></w:document>"#,
    );
    let header = |text: &str| {
        format!(
            "<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
             <w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:hdr>"
        )
    };
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/>"#,
        r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header3.xml"/>"#,
        r#"</Relationships>"#,
    );
    let settings = concat!(
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:evenAndOddHeaders/></w:settings>"#,
    );
    let bytes = zip_parts(&[
        ("word/document.xml", body.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/header1.xml", header("Body header").as_bytes()),
        ("word/header2.xml", header("First header").as_bytes()),
        ("word/header3.xml", header("Even header").as_bytes()),
    ]);
    let path = write(directory.path(), "headers.docx", &bytes);
    let (_, pages) = pages(&path, "headers.docx");
    assert_eq!(pages.len(), 3, "{:?}", pages.len());
    let texts = |page: &RenderedPage| -> Vec<String> {
        page.lines.iter().map(|line| line.text.clone()).collect()
    };
    let has = |page: &RenderedPage, text: &str| texts(page).iter().any(|line| line.contains(text));
    assert!(has(&pages[0], "First header"), "{:?}", texts(&pages[0]));
    assert!(!has(&pages[0], "Body header"), "{:?}", texts(&pages[0]));
    assert!(has(&pages[1], "Even header"), "{:?}", texts(&pages[1]));
    assert!(!has(&pages[1], "Body header"), "{:?}", texts(&pages[1]));
    assert!(has(&pages[2], "Body header"), "{:?}", texts(&pages[2]));
}

/// A PNG whose header states a side past any bound, with no image data at all: what a decoder would
/// allocate from it is the reason the render refuses to draw it.
fn header_bomb_png() -> Vec<u8> {
    /// The side the header claims, in pixels.
    const SIDE: u32 = 200_000;
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        bytes.extend_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(data);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
    };
    let mut header = SIDE.to_be_bytes().to_vec();
    header.extend_from_slice(&SIDE.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    bytes
}

#[test]
fn a_page_picture_has_ink_where_the_document_draws_some() {
    let directory = scratch();
    let path = write(directory.path(), "basic.docx", &build::docx_basic());
    let (_, pages) = pages(&path, "basic.docx");
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        picture.rgba.chunks(4).any(|pixel| pixel[0] < 128),
        "the page draws its text, not blank paper"
    );
}

#[test]
fn a_page_picture_is_deterministic() {
    let directory = scratch();
    let path = write(directory.path(), "basic.docx", &build::docx_basic());
    let (_, one) = pages(&path, "basic.docx");
    let (_, other) = pages(&path, "basic.docx");
    assert_same_pages(&one, &other, "the same document draws the same page");
}

#[test]
fn a_legacy_document_is_a_stated_exception() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "old.doc",
        &(documents::LEGACY_DOC.build)(),
    );
    let (class, reason) = refusal(&path, "old.doc");
    assert_eq!(class, "usage");
    assert!(reason.contains("legacy"), "{reason}");
}

#[test]
fn a_file_the_engine_cannot_read_is_refused_with_a_class() {
    let directory = scratch();
    let path = write(directory.path(), "broken.docx", b"not a package");
    let (class, reason) = refusal(&path, "broken.docx");
    assert_eq!(class, "usage");
    assert!(!reason.is_empty());
    // An encrypted package is refused by name.
    let encrypted = write(directory.path(), "secret.docx", &build::encrypted_package());
    let (class, reason) = refusal(&encrypted, "secret.docx");
    assert_eq!(class, "usage");
    assert!(reason.contains("password"), "{reason}");
    // A kind the engine does not render.
    let plain = write(directory.path(), "notes.txt", b"just words");
    let (class, reason) = refusal(&plain, "notes.txt");
    assert_eq!(class, "usage");
    assert!(reason.contains("renderer"), "{reason}");
}

#[test]
fn a_document_with_a_chart_draws_its_chart() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "chart.docx",
        &(documents::CHART_DOCX.build)(),
    );
    let Rendered::Pages { pages, unshown, .. } = render(&path, "chart.docx", faces()) else {
        panic!("chart.docx renders");
    };
    assert!(
        unshown.is_empty(),
        "the drawn chart is no loss: {unshown:?}"
    );
    let page = pages.first().expect("one page");
    assert!(
        page.lines
            .iter()
            .any(|line| line.text.contains("Quarterly sales")),
        "the chart's title is drawn: {:?}",
        page.lines
    );
    assert!(
        page.unshown.is_empty(),
        "the chart names nothing not drawn: {:?}",
        page.unshown
    );
}

#[test]
fn a_chart_diagram_model_or_still_is_named_on_its_page_not_also_at_document_level() {
    let directory = scratch();
    let cases = [
        ("chart-frame.docx", None),
        ("chart-sheet.xlsx", None),
        ("diagram-cached.pptx", None),
        ("object-preview.pptx", None),
        ("chart-workbook.docx", Some("1 chart not drawn")),
        ("chart-unreadable.docx", Some("1 chart not drawn")),
        ("chart-extended.docx", Some("1 chart not drawn")),
        ("diagram-no-cache.pptx", Some("1 diagram not drawn")),
        ("model.pptx", Some("1 3-D model not drawn")),
        ("ink.pptx", Some("1 ink drawing not drawn")),
        ("media-frame.pptx", Some("1 embedded media frame not drawn")),
    ];
    for (name, expected) in cases {
        let document = documents::document(name)
            .unwrap_or_else(|| panic!("`{name}` is not a corpus document"));
        let path = write(directory.path(), name, &(document.build)());
        let Rendered::Pages {
            pages,
            unshown,
            notes,
            ..
        } = render(&path, name, faces())
        else {
            panic!("{name} renders");
        };
        for mark in PLACED_KINDS {
            let pattern = sentence(vocabulary().marks.get(mark)).expect("a kind's own sentence");
            for line in unshown.iter().chain(notes.iter()) {
                assert!(
                    !pattern.is_match(line),
                    "{name}: `{mark}` is a page's loss, but the document names {line:?}"
                );
            }
        }
        let page_unshown: Vec<&str> = pages
            .iter()
            .flat_map(|page| page.unshown.iter().map(String::as_str))
            .collect();
        match expected {
            Some(line) => assert!(
                page_unshown.contains(&line),
                "{name}: the page names {line:?}: {page_unshown:?}"
            ),
            None => {
                assert!(
                    page_unshown.is_empty(),
                    "{name}: a drawn part is no page loss: {page_unshown:?}"
                );
                assert!(
                    unshown.is_empty(),
                    "{name}: a drawn part leaves no document loss: {unshown:?}"
                );
            }
        }
    }
}

#[test]
fn a_workbook_names_its_embedded_object_once_and_its_frames_on_their_page() {
    // One anchored embedded object in a workbook is one loss, of kind object: not also an embedded
    // drawing, and not also the object's preview image as a separate drawing. A vector drawing part
    // a page places is named on that page as a picture the page cannot draw; the rasters the
    // workbook cannot embed are the page's too.
    let directory = scratch();
    let path = write(
        directory.path(),
        "media.xlsx",
        &(documents::MEDIA_XLSX.build)(),
    );
    let Rendered::Pages { pages, unshown, .. } = render(&path, "media.xlsx", faces()) else {
        panic!("media.xlsx renders");
    };
    let document: Vec<&str> = unshown.iter().map(String::as_str).collect();
    assert_eq!(
        document,
        vec!["1 chart not drawn"],
        "the chart part no drawing names is the document's own loss"
    );
    let page: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.unshown.iter().map(String::as_str))
        .collect();
    for line in [
        "1 chart not drawn",
        "1 diagram not drawn",
        "1 embedded object part not drawn",
        "1 frame whose part is not drawn",
        "3 pictures not drawn",
    ] {
        assert!(page.contains(&line), "the page names {line:?}: {page:?}");
    }
    let notes: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.notes.iter().map(String::as_str))
        .collect();
    assert!(
        notes
            .iter()
            .any(|line| line.contains("the embedded object is Package and is not drawn")),
        "the object is named by the kind the document states: {notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|line| line.contains("the chart part gone.xml is missing or unreadable")),
        "the chart frame naming a missing part is named on the page: {notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|line| line.contains("the diagram part data1.xml is missing or unreadable")),
        "the diagram frame naming a missing part is named on the page: {notes:?}"
    );
}

#[test]
fn a_workbook_of_empty_sheets_still_draws_its_pages_and_names_what_it_left_out() {
    // A worksheet stating no cell is still a page: the reading states the sheet, so the render must
    // not refuse the workbook as having no pages. The sheets past the bound are named, as many as one
    // report line lists and a count of the rest.
    let directory = scratch();
    let path = write(
        directory.path(),
        "many-sheets.xlsx",
        &(documents::MANY_SHEETS_XLSX.build)(),
    );
    let Rendered::Pages { pages, unshown, .. } = render(&path, "many-sheets.xlsx", faces()) else {
        panic!("many-sheets.xlsx renders");
    };
    assert_eq!(
        pages.len(),
        vocabulary().render.pages_max,
        "one page per empty sheet, up to the bound"
    );
    let line = unshown
        .iter()
        .find(|line| line.contains("were not drawn"))
        .expect("the truncation is named");
    let max = vocabulary().render.pages_max;
    assert!(line.contains(&format!("the first {max}")), "{line}");
    assert!(line.contains("S1000"), "{line}");
    assert!(line.ends_with("and 3 more"), "{line}");
    assert!(
        !line.contains("S1008"),
        "the line names no more sheets than it may list: {line}"
    );
}

#[test]
fn a_word_header_kind_with_no_part_draws_none() {
    // The section states a different first page and the settings draw even pages differently, while
    // only the body's header and footer are referenced: the first and the even page draw neither,
    // and the third page draws both.
    let directory = scratch();
    let path = write(
        directory.path(),
        "header-kinds.docx",
        &(documents::HEADER_KINDS_DOCX.build)(),
    );
    let (_, pages) = pages(&path, "header-kinds.docx");
    assert_eq!(pages.len(), 3, "three pages");
    let drawn =
        |page: &RenderedPage, text: &str| page.lines.iter().any(|line| line.text.contains(text));
    for (index, text) in [
        (0, "First page body"),
        (1, "Second page body"),
        (2, "Third page body"),
    ] {
        assert!(
            drawn(&pages[index], text),
            "page {} draws {text}",
            index + 1
        );
    }
    for page in &pages[..2] {
        assert!(
            !drawn(page, "Body header") && !drawn(page, "Body footer"),
            "a stated kind of page with no part for it draws none: {:?}",
            page.lines.iter().map(|line| &line.text).collect::<Vec<_>>()
        );
    }
    assert!(
        drawn(&pages[2], "Body header"),
        "the third page draws the body's header"
    );
    assert!(
        drawn(&pages[2], "Body footer"),
        "the third page draws the body's footer"
    );
}

#[test]
fn a_volatile_formula_without_a_moment_is_named_not_drawn() {
    let directory = scratch();
    let request = Request {
        operation: "create".to_string(),
        values: serde_json::json!({
            "format": "xlsx",
            "sheets": [{"name": "Sheet1", "rows": [["A", "B"], ["one", 1], ["two", 2]]}]
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "book".to_string(),
        },
    };
    let created = execute(&request).outputs.first().expect("one file").clone();
    let edit = Request {
        operation: "xlsx_edit".to_string(),
        values: serde_json::json!({
            "input": created,
            "edits": [{"op": "set_cell", "sheet": "Sheet1", "cell": "B4", "value": {"formula": "=TODAY()"}}]
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "book-2".to_string(),
        },
    };
    let path = execute(&edit).outputs.first().expect("one file").clone();
    // No `formula` value states a moment, so `TODAY` is volatile and uncomputed: the page has no
    // value to draw, and names the formula instead.
    match render(&path, "book-2.xlsx", faces()) {
        Rendered::Pages { pages, notes, .. } => {
            let named: Vec<&str> = pages
                .iter()
                .flat_map(|page| page.unshown.iter().map(String::as_str))
                .collect();
            assert!(
                named.iter().any(|line| line.contains("formula")),
                "the formula value is named: {named:?}"
            );
            // The sheet states Calibri, and the set holds its counterpart: the page is drawn in
            // Carlito at Calibri's advances and says nothing, because that is no substitution.
            assert!(
                notes.is_empty(),
                "a counterpart is not a substitution: {notes:?}"
            );
            assert_eq!(
                pages[0].faces,
                ["Carlito"],
                "the counterpart draws the sheet"
            );
        }
        Rendered::Refused(failure) => panic!("refused {}: {}", failure.class, failure.reason),
    }
}

#[test]
fn a_page_past_the_bound_is_refused() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "huge.pdf",
        &pdf_with_pages(1, 20_000.0, 20_000.0),
    );
    let (class, reason) = refusal(&path, "huge.pdf");
    assert_eq!(class, "usage");
    assert!(reason.contains("points"), "{reason}");
}

#[test]
fn a_page_of_no_size_is_refused_with_its_own_sentence() {
    // A page of nothing is a page the document does not state, not one it states too large: the two
    // are refused with different sentences, so a reader knows which fault to fix.
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:body><w:p><w:r><w:t>No page</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="0" w:h="0"/></w:sectPr></w:body></w:document>"#
    );
    let path = write(
        directory.path(),
        "empty.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let (class, reason) = refusal(&path, "empty.docx");
    assert_eq!(class, "usage");
    assert!(reason.contains("no page at all"), "{reason}");
}

#[test]
fn a_stated_page_count_past_the_bound_is_refused() {
    let directory = scratch();
    let bound = vocabulary().render.pages_max;
    let path = write(
        directory.path(),
        "many.pdf",
        &pdf_with_pages(bound + 1, 200.0, 200.0),
    );
    let (class, reason) = refusal(&path, "many.pdf");
    assert_eq!(class, "usage");
    assert!(reason.contains(&(bound + 1).to_string()), "{reason}");
}

#[test]
fn a_document_with_no_page_is_refused() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "empty.pdf",
        &pdf_with_pages(0, 200.0, 200.0),
    );
    let (class, reason) = refusal(&path, "empty.pdf");
    assert_eq!(class, "usage");
    assert!(reason.contains("no page"), "{reason}");
}

#[test]
fn a_computed_page_count_is_stopped_at_the_bound() {
    let directory = scratch();
    let bound = vocabulary().render.pages_max;
    let mut breaks = String::new();
    for _ in 0..=bound {
        breaks.push_str("<w:br w:type=\"page\"/>");
    }
    let body = format!(
        "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r>{breaks}</w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr></w:body></w:document>"
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "breaks.docx", &bytes);
    match render(&path, "breaks.docx", faces()) {
        Rendered::Pages { pages, unshown, .. } => {
            assert_eq!(pages.len(), bound);
            assert!(
                unshown.iter().any(|line| line.contains("past the first")),
                "{unshown:?}"
            );
            let undrawn = pages.iter().filter(|page| page.picture.is_none()).count();
            assert!(undrawn > 0, "the picture budget leaves later pages undrawn");
            assert!(
                pages
                    .iter()
                    .flat_map(|page| page.unshown.iter())
                    .any(|line| line.contains("bytes its pictures may hold")),
                "the budget is named"
            );
        }
        Rendered::Refused(failure) => panic!("refused {}: {}", failure.class, failure.reason),
    }
}

#[test]
fn a_page_past_the_picture_budget_is_still_named() {
    // The picture budget is the document's, not the answer's: a page it leaves undrawn still has its
    // characters named, because a character nothing can draw is a fact about the document. The last
    // page of this file draws a Han character the carried set cannot draw, and the budget has been
    // spent by the blank pages before it — the naming must reach it all the same, and the programs a
    // picture would need are not built for a page that will not have one.
    let side = vocabulary().reading.raster_long_side_px;
    // A square page as wide as the raster's long side renders one pixel per point, so one page's
    // raster is that whole square and this many of them spend the document's picture budget.
    let raster = u64::from(side).pow(2) * 4;
    let fit = usize::try_from(vocabulary().render.picture_bytes_max / raster)
        .expect("a page count this machine can hold");
    assert!(
        fit > 1,
        "the budget affords more than one page of {raster} bytes"
    );
    let directory = scratch();
    let path = write(
        directory.path(),
        "later.pdf",
        &pdf_pages_then_a_composite_font(fit, side),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "later.pdf", faces())
    else {
        panic!("the file renders");
    };
    assert_eq!(pages.len(), fit + 1, "every page the file states");
    assert!(
        pages[0].picture.is_some(),
        "the budget affords the pages before it"
    );
    assert!(
        pages[fit].picture.is_none(),
        "and leaves the last one undrawn"
    );
    assert!(
        unsupported.iter().any(|character| character == "\u{4E2D}"),
        "the undrawn page's character is named all the same: {unsupported:?}"
    );
    let fallback = vocabulary().marks.get("render_pdf_font_fallback");
    let group = vocabulary().marks.get("render_pdf_group_uncomposited");
    assert!(
        !pages[fit].notes.iter().any(|line| line == fallback),
        "an undrawn page carries no note about how its text was drawn: {:?}",
        pages[fit].notes
    );
    assert!(
        !pages[fit].notes.iter().any(|line| line == group),
        "an undrawn page carries no note about a group it did not draw: {:?}",
        pages[fit].notes
    );
}

#[test]
fn every_rendering_mark_is_readable() {
    let marks = &vocabulary().marks;
    let mut count = 0;
    for (key, text) in marks.printed(Producer::Rendering) {
        assert!(!text.is_empty(), "`{key}` prints an empty mark");
        count += 1;
    }
    assert!(count > 0, "the renderer prints at least one mark");
}

#[test]
fn every_rendering_mark_is_witnessed_or_recorded_unexercised() {
    // The marks a render call can print. Each is either witnessed by a corpus document — this test
    // renders that document and finds the rendering in its answer — or recorded with why no corpus
    // document raises it, like the reading's and the writing's own ledgers.
    let all: std::collections::BTreeSet<&str> = vocabulary()
        .marks
        .printed(Producer::Rendering)
        .map(|(key, _)| key)
        .collect();
    let mut covered: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    let mut answers: std::collections::BTreeMap<&str, Vec<String>> =
        std::collections::BTreeMap::new();
    let directory = scratch();
    for entry in coverage::RENDER_WITNESSES {
        assert!(
            all.contains(entry.mark),
            "`{}` is not a mark the renderer prints",
            entry.mark
        );
        assert!(
            covered.insert(entry.mark),
            "`{}` is listed twice",
            entry.mark
        );
        let strings = answers
            .entry(entry.document)
            .or_insert_with(|| render_strings(&directory, entry.document));
        assert!(
            strings.iter().any(|line| line.contains(entry.witness)),
            "`{}`: {} does not print {:?} in {strings:?}",
            entry.mark,
            entry.document,
            entry.witness
        );
    }
    for entry in coverage::UNRENDERED {
        for mark in entry.marks {
            assert!(
                all.contains(mark),
                "`{mark}` is not a mark the renderer prints"
            );
            assert!(covered.insert(mark), "`{mark}` is listed twice");
        }
    }
    let missing: Vec<&&str> = all.iter().filter(|mark| !covered.contains(*mark)).collect();
    assert!(
        missing.is_empty(),
        "these marks are neither witnessed nor recorded: {missing:?}"
    );
}

#[test]
fn a_mark_recorded_unrendered_is_not_printed_by_a_corpus_render() {
    // The ledger's other direction: a mark recorded as one no corpus document raises must not be
    // raised by one. Without this, a document added to the generated corpus could start exercising a mark the
    // ledger still calls unexercised.
    let directory = scratch();
    let marks = &vocabulary().marks;
    let mut unrecognisable: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for document in documents::reader_documents()
        .into_iter()
        .chain(documents::writer_documents())
        .chain(documents::render_documents())
    {
        if extension(document.name).is_none() {
            continue;
        }
        let strings = render_strings(&directory, document.name);
        for entry in coverage::UNRENDERED {
            for mark in entry.marks {
                let Some(pattern) = sentence(marks.get(mark)) else {
                    unrecognisable.insert(mark);
                    continue;
                };
                for line in &strings {
                    assert!(
                        !pattern.is_match(line),
                        "`{mark}` is recorded unrendered, but `{}` prints {line:?}",
                        document.name
                    );
                }
            }
        }
    }
    assert_eq!(
        unrecognisable,
        UNRECOGNISABLE.iter().copied().collect(),
        "the marks this check cannot recognise changed: say so in `UNRECOGNISABLE` rather than \
         skipping them"
    );
}

/// The marks [`sentence`] cannot recognise among those recorded unrendered: each names a value rather
/// than a sentence. Listing them keeps the blind spot stated instead of silent — a short mark added to
/// the ledger must be added here.
const UNRECOGNISABLE: [&str; 3] = [
    "render_chart_series_name",
    "xlsx_boolean_false",
    "xlsx_boolean_true",
];

/// Every line one corpus document's render prints: its report, its notes, each page's report, or
/// the reason it was refused.
fn render_strings(directory: &tempfile::TempDir, name: &str) -> Vec<String> {
    let (mut reports, notes, sources) = render_parts(directory, name);
    reports.extend(notes);
    reports.extend(sources);
    reports
}

/// The same, kept apart: the lines a report of what was not drawn holds — the document's and every
/// page's — the notes a render states, the document's and every page's, and what each page is a
/// picture of.
fn render_parts(
    directory: &tempfile::TempDir,
    name: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let document =
        documents::document(name).unwrap_or_else(|| panic!("`{name}` is not a corpus document"));
    let path = write(directory.path(), name, &(document.build)());
    let (mut reports, mut notes, mut sources) = (Vec::new(), Vec::new(), Vec::new());
    match render(&path, name, faces()) {
        Rendered::Pages {
            pages,
            unshown,
            notes: document_notes,
            ..
        } => {
            reports.extend(unshown);
            notes.extend(document_notes);
            for page in pages {
                reports.extend(page.unshown);
                notes.extend(page.notes);
                // What the picture is a picture of, and every line it drew, is a printed sentence too.
                sources.extend(page.source);
                sources.extend(page.lines.into_iter().map(|line| line.text));
            }
        }
        Rendered::Refused(failure) => reports.push(failure.reason),
    }
    (reports, notes, sources)
}

/// The marks a render states about the document rather than about one thing it did not draw: what the
/// document stated differently from the way it was drawn — a run at a smaller size, a page's own
/// margins, a placeholder drawn where its kind puts it, an anchor resolved to the text's own place, a
/// slide size stated partially — and what the formula pass as a whole came to. They are
/// notes, never losses (`document_engine::render`'s module doc states the rule). The list is kept by
/// hand, so the test below also checks the other direction — every line a corpus render puts in its
/// notes is one of these — and a new mark of this kind therefore cannot slip in unlisted.
const NOTES: [&str; 63] = [
    "formula_not_computed",
    "formula_seed_derived",
    "render_anchor_unresolved",
    "render_autofit_unscaled",
    "render_chart_3d_flat",
    "render_chart_extended",
    "render_chart_feature",
    "render_chart_unreadable",
    "render_chart_workbook",
    "render_comment_document",
    "render_comment_note",
    "render_comment_text",
    "render_diagram_no_cache",
    "render_diagram_unreadable",
    "render_face_absent",
    "render_face_boxes",
    "render_face_no_outline",
    "render_face_script",
    "render_face_substituted",
    "render_face_synthetic_bold",
    "render_face_synthetic_italic",
    "render_face_unshaped",
    "render_face_untrusted",
    "render_faces_cut_short",
    "render_formula_cached",
    "render_line_face",
    "render_math_unlaid",
    "render_margins_refused",
    "render_note_no_room",
    "render_note_numbering_unsettled",
    "render_note_separator_custom",
    "render_note_undefined",
    "render_numbering_fallback",
    "render_object_kind",
    "render_object_plain",
    "render_object_preview_undecodable",
    "render_page_count_unsettled",
    "render_page_number_fallback",
    "render_page_size_ignored",
    "render_paper_unknown",
    "render_pdf_font_fallback",
    "render_pdf_group_uncomposited",
    "render_picture_alt",
    "render_picture_frames",
    "render_picture_preview",
    "render_picture_wrap_outline",
    "render_placeholder_default",
    "render_revision_note",
    "render_revision_note_authors",
    "render_size_clamped",
    "render_slide_size_absent",
    "render_slide_size_axis_absent",
    "render_slide_size_ignored",
    "render_slide_size_partial",
    "render_symbol_more",
    "render_symbol_unknown",
    "render_table_border_form",
    "render_table_merge_split",
    "render_table_merged_overlap",
    "render_table_row_split",
    "render_table_style_missing",
    "render_underline_style",
    "render_vertical_stacked",
];

#[test]
fn a_line_that_states_what_was_drawn_is_a_note_not_a_loss() {
    // Every mark that says something was drawn is a note, and no report of what was not drawn holds
    // one. Checked over the whole corpus, so a mark moved into a report again is caught here rather
    // than by a reader who trusted the report's name. The other direction is checked in the same
    // pass: every line a corpus render puts in its notes is one of these marks, so a note mark added
    // to an arm cannot stay unlisted.
    let directory = scratch();
    let marks = &vocabulary().marks;
    let patterns: Vec<(&str, regex::Regex)> = NOTES
        .iter()
        .map(|mark| {
            (
                *mark,
                sentence(marks.get(mark)).expect("a note's own sentence"),
            )
        })
        .collect();
    let mut stated = 0_usize;
    for document in documents::reader_documents()
        .into_iter()
        .chain(documents::writer_documents())
        .chain(documents::render_documents())
    {
        if extension(document.name).is_none() {
            continue;
        }
        let (reports, notes, _) = render_parts(&directory, document.name);
        for line in &reports {
            for (mark, pattern) in &patterns {
                assert!(
                    !pattern.is_match(line),
                    "`{mark}` states what was drawn, but `{}` names it as a loss: {line:?}",
                    document.name
                );
            }
        }
        for line in &notes {
            assert!(
                patterns.iter().any(|(_, pattern)| pattern.is_match(line)),
                "`{}` states {line:?} in its notes, which is not one of the note marks above",
                document.name
            );
            stated += 1;
        }
    }
    assert!(stated > 0, "a corpus document states a note at all");
}

#[test]
fn every_witnessed_note_is_printed_in_the_notes() {
    // The ledger's own direction: a note mark a corpus document witnesses is printed in that
    // document's notes, so the list above is not a list of marks nothing raises.
    let directory = scratch();
    let mut witnessed = 0_usize;
    for entry in coverage::RENDER_WITNESSES {
        if !NOTES.contains(&entry.mark) {
            continue;
        }
        let (_, notes, _) = render_parts(&directory, entry.document);
        assert!(
            notes.iter().any(|line| line.contains(entry.witness)),
            "`{}`: {} does not print {:?} in its notes {notes:?}",
            entry.mark,
            entry.document,
            entry.witness
        );
        witnessed += 1;
    }
    assert!(witnessed > 0, "the notes are witnessed at all");
}

// ── PDF fixtures ──────────────────────────────────────────────────────────────────────────────

/// A minimal PDF with `count` pages of the stated size in points.
fn pdf_with_pages(count: usize, width: f32, height: f32) -> Vec<u8> {
    use lopdf::{Dictionary, Document, Object};

    let mut document = Document::with_version("1.7");
    let pages = document.new_object_id();
    let mut kids = Vec::with_capacity(count);
    for _ in 0..count {
        let page = document.add_object(Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Page".to_vec())),
            ("Parent", Object::Reference(pages)),
            (
                "MediaBox",
                Object::Array(vec![
                    Object::Real(0.0),
                    Object::Real(0.0),
                    Object::Real(width),
                    Object::Real(height),
                ]),
            ),
        ])));
        kids.push(Object::Reference(page));
    }
    document.objects.insert(
        pages,
        Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Pages".to_vec())),
            ("Kids", Object::Array(kids)),
            (
                "Count",
                Object::Integer(i64::try_from(count).expect("a page count")),
            ),
        ])),
    );
    let catalog = document.add_object(Object::Dictionary(Dictionary::from_iter([
        ("Type", Object::Name(b"Catalog".to_vec())),
        ("Pages", Object::Reference(pages)),
    ])));
    document.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("a written PDF");
    bytes
}

/// A PDF of `count` blank square pages of `side` points and one more drawing an unusable font and a
/// composite font the file does not embed, whose one code states a character no face the crate
/// carries draws.
///
/// The blank pages are the picture budget's own: enough of them spend the document's budget before
/// the page that draws text.
fn pdf_pages_then_a_composite_font(count: usize, side: u32) -> Vec<u8> {
    let mut pdf = build::PdfObjects::default();
    let unusable = pdf.push("<< /Type /Font /Subtype /Bogus /BaseFont /Unusable >>");
    let group = pdf.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 10 10] \
         /Group << /S /Transparency /I false >>",
        b"0 0 1 rg 0 0 10 10 re f",
    );
    let content = pdf.stream(
        "",
        b"q /G Do Q BT /Bad 12 Tf 72 760 Td (x) Tj ET BT /F1 24 Tf 1 0 0 1 72 700 Tm <0001> Tj ET",
    );
    let map = pdf.stream(
        "",
        b"begincmap\n\
          1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
          1 beginbfchar <0001> <4E2D> endbfchar\n\
          endcmap",
    );
    let descriptor = pdf.reserve();
    let descendant = pdf.push(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /FixtureLater /CIDSystemInfo \
         << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} \
         /DW 1000 >>"
    ));
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /FixtureLater /Encoding /Identity-H \
         /DescendantFonts [{descendant}] /ToUnicode {map} >>"
    ));
    pdf.set(
        &descriptor,
        "<< /Type /FontDescriptor /FontName /FixtureLater /Flags 4 /FontBBox [0 0 1000 1000] \
         /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>",
    );
    let pages = pdf.reserve();
    let media = format!("[0 0 {side} {side}]");
    let mut kids: Vec<String> = (0..count)
        .map(|_| {
            pdf.push(format!(
                "<< /Type /Page /Parent {pages} /MediaBox {media} >>"
            ))
        })
        .collect();
    kids.push(pdf.push(format!(
        "<< /Type /Page /Parent {pages} /MediaBox {media} \
         /Resources << /Font << /F1 {font} /Bad {unusable} >> \
         /XObject << /G {group} >> >> /Contents {content} >>"
    )));
    pdf.set(
        &pages,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

// ── the honesty of the report ────────────────────────────────────────────────────────────────

/// The marks a package part owns: the document's report names each once, from the parts themselves,
/// and no page ever names one.
///
/// Only the three Office families are listed: this test skips every other file, and a PDF's own
/// losses — an attached file, a media annotation — are witnessed where a PDF is rendered, by
/// `every_rendering_mark_is_witnessed_or_recorded_unexercised` over the corpus.
const DOCUMENT_KINDS: [&str; 4] = [
    "render_unshown_drawing",
    "render_unshown_media",
    "render_unshown_video",
    "render_unshown_audio",
];

/// The kinds a placed part names on its page; a part no page places stays the document's own loss.
const PLACED_KINDS: [&str; 6] = [
    "render_unshown_chart",
    "render_unshown_diagram",
    "render_unshown_object",
    "render_unshown_model",
    "render_unshown_ink",
    "render_unshown_media_frame",
];

/// The marks content on a page owns: a page names each, and the document's report never does.
const PAGE_KINDS: [&str; 22] = [
    "render_background_form_unshown",
    "render_unshown_picture",
    "render_unshown_annotation",
    "render_unshown_missing_part",
    "render_unshown_equation",
    "render_unshown_shape",
    "render_unshown_shape_geometry",
    "render_unshown_shape_fill",
    "render_unshown_shape_outline",
    "render_unshown_shape_effect",
    "render_unshown_shape_property",
    "render_unshown_shape_text",
    "render_unshown_link",
    "render_unshown_picture_effect",
    "render_unshown_formula",
    "render_unshown_rendered_page",
    "render_unshown_background",
    "render_unshown_print_option",
    "render_print_code_unhonoured",
    "render_print_field_unknown",
    "render_print_picture",
    "render_print_moment_missing",
];

// ── equations ────────────────────────────────────────────────────────────────────────────────

/// The pages one corpus document renders to.
fn rendered(directory: &tempfile::TempDir, name: &str) -> Vec<RenderedPage> {
    let document =
        documents::document(name).unwrap_or_else(|| panic!("`{name}` is not a corpus document"));
    let path = write(directory.path(), name, &(document.build)());
    match render(&path, name, faces()) {
        Rendered::Pages { pages, .. } => pages,
        Rendered::Refused(failure) => panic!("{name} was refused: {}", failure.reason),
    }
}

/// Assert two renders drew the same pages: the same text at the same places, in the same faces, and
/// the same pixels.
///
/// Two packages that spell one document differently are held to one page by this, so the comparison
/// is the whole claim — a line moved, a line lost or a pixel changed is the difference a namespace
/// must not make. What was *not* drawn is not part of it: a document carrying content in a namespace
/// the engine does not know draws the same page and names the loss, and that witness states its own
/// line.
fn assert_same_pages(left: &[RenderedPage], right: &[RenderedPage], why: &str) {
    assert_eq!(left.len(), right.len(), "{why}: page count");
    for (left, right) in left.iter().zip(right) {
        assert_eq!(left.number, right.number, "{why}: page number");
        assert_eq!(left.source, right.source, "{why}: page source");
        assert_eq!(left.width_pt, right.width_pt, "{why}: page width");
        assert_eq!(left.height_pt, right.height_pt, "{why}: page height");
        assert_eq!(left.lines, right.lines, "{why}: placed lines");
        assert_eq!(left.pictures, right.pictures, "{why}: placed pictures");
        assert_eq!(left.faces, right.faces, "{why}: page faces");
        assert_eq!(left.notes, right.notes, "{why}: page notes");
        assert_eq!(
            left.picture
                .as_ref()
                .map(|picture| (picture.width, picture.height, &picture.rgba)),
            right
                .picture
                .as_ref()
                .map(|picture| (picture.width, picture.height, &picture.rgba)),
            "{why}: page picture"
        );
    }
}

/// Every line of every page, as one list.
fn lines_of(pages: &[RenderedPage]) -> Vec<&document_engine::render::PlacedLine> {
    pages.iter().flat_map(|page| page.lines.iter()).collect()
}

/// No construct of a corpus equation is left unlaid: every document whose content is an equation is
/// laid out whole, so the page never states that a construct of it was past the depth the engine
/// walks.
///
/// What each equation's words are, and that the page draws them, is `every_word_a_document_holds_is_drawn_or_named`'s
/// check over the whole corpus; the geometry of each construct is proved where the layout is
/// (`render::math`). What these documents add here is that the markup reaches the page without a
/// construct being cut off on the way.
#[test]
fn a_corpus_equation_is_laid_out_whole() {
    let directory = scratch();
    for name in [
        "math-fraction.docx",
        "math-sum.docx",
        "math-matrix.docx",
        "math-scripts.docx",
        "math-accents.docx",
        "math-constructs.docx",
        "math-display.docx",
        "math-radical.docx",
    ] {
        let pages = rendered(&directory, name);
        assert!(!pages.is_empty(), "{name} draws a page");
        let (_, notes, _) = render_parts(&directory, name);
        let unlaid = vocabulary().marks.get("render_math_unlaid");
        assert!(
            !notes.iter().any(|note| note.contains(unlaid)),
            "{name}: nothing in the equation is past the depth the engine walks: {notes:?}"
        );
    }
}

#[test]
fn a_radical_is_drawn_over_what_it_covers() {
    let directory = scratch();
    let radical = rendered(&directory, "math-radical.docx");
    let plain = rendered(&directory, "math-fraction.docx");
    let radicand = radical[0]
        .lines
        .iter()
        .find(|line| line.text.contains("x+1"))
        .expect("the radicand is drawn");
    // The same page's plain text starts at the column's edge: the radicand starts a check mark to
    // the right of it, so the sign is drawn and the radicand sits over what it covers.
    let text = plain[0]
        .lines
        .iter()
        .find(|line| line.text.contains("Value"))
        .expect("the plain text is drawn");
    assert!(
        radicand.x_pt > text.x_pt + 2.0,
        "the check mark stands before the radicand: {radicand:?} against {text:?}"
    );
    // A degree the markup states is drawn above the check mark and before what it covers, where the
    // form states it: `\sqrt[3]{y}`.
    let lines = lines_of(&radical);
    let degree = lines
        .iter()
        .find(|line| line.text.trim() == "3")
        .expect("the degree is drawn");
    let covered = lines
        .iter()
        .find(|line| line.text.trim() == "y")
        .expect("the radicand under the degree is drawn");
    assert!(
        degree.y_pt < covered.y_pt,
        "the degree stands above what the radical covers: {degree:?} against {covered:?}"
    );
    assert!(
        degree.x_pt < covered.x_pt,
        "the degree stands before the radicand, over the check mark: {degree:?} against {covered:?}"
    );
}

#[test]
fn a_deck_display_equation_stands_on_its_own_line_where_its_markup_puts_it() {
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let lines = &pages[0].lines;
    let text = lines
        .iter()
        .find(|line| line.text.contains("Before"))
        .expect("the paragraph's text is drawn");
    assert!(
        !text.text.contains('q'),
        "the display equation does not stand on the text's line: {text:?}"
    );
    let line = |character: char| {
        lines
            .iter()
            .find(|line| line.text.trim() == character.to_string())
            .unwrap_or_else(|| panic!("the equation over `{character}` is drawn"))
    };
    let (first, second, right) = (line('q'), line('r'), line('w'));
    assert!(
        first.y_pt > text.y_pt,
        "the display equation stands below the text's line"
    );
    assert!(
        second.y_pt > first.y_pt,
        "each equation of a display paragraph stands on its own line: {first:?} against {second:?}"
    );
    assert!(
        right.x_pt > first.x_pt + 50.0,
        "the equation the markup justifies right stands at the column's right edge: {right:?} \
         against {first:?}"
    );
}

#[test]
fn a_deck_keeps_the_space_around_an_equation_between_text() {
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let lines = lines_of(&pages);
    assert!(
        lines.iter().any(|line| line.text.contains("j and k")),
        "the space before the text and the one before the second equation are drawn: {lines:?}"
    );
}

#[test]
fn a_deck_counts_an_equation_that_draws_nothing_and_gives_it_no_line() {
    // A phantom is drawn as the space it takes and as nothing else: the deck counts the equation as
    // one it did not draw, exactly as the Word arm counts it, and gives it no line.
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let named = vocabulary()
        .marks
        .format("render_unshown_equation", &[("count", "1"), ("s", "")]);
    assert!(
        pages.iter().any(|page| page.unshown.contains(&named)),
        "the deck says an equation was not drawn: {:?}",
        pages.iter().map(|page| &page.unshown).collect::<Vec<_>>()
    );
    assert!(
        !lines_of(&pages)
            .iter()
            .any(|line| line.text.contains("hidden")),
        "the equation that draws nothing draws no line: {:?}",
        lines_of(&pages)
    );
}

#[test]
fn a_deck_draws_the_first_choice_it_understands_once() {
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let drawn: Vec<&str> = lines_of(&pages)
        .iter()
        .map(|line| line.text.as_str())
        .filter(|line| {
            line.contains("choice") || line.contains("fallback") || line.contains("branch")
        })
        .collect();
    assert_eq!(
        drawn,
        ["later choice", "first branch"],
        "the first branch the engine understands is drawn once, and the fallback is not"
    );
}

#[test]
fn a_deck_moves_an_equation_that_does_not_fit_to_the_next_line() {
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let lines = lines_of(&pages);
    let text = lines
        .iter()
        .find(|line| line.text.contains("already carrying words"))
        .expect("the words before the equation are drawn");
    let equation = lines
        .iter()
        .find(|line| line.text.contains("cannot stand beside them"))
        .expect("the equation after the words is drawn");
    assert!(
        !text.text.contains("cannot stand beside them"),
        "the equation does not stand beside the words: {text:?}"
    );
    assert!(
        equation.y_pt > text.y_pt,
        "the equation that cannot fit beside the words moves to a line of its own: {equation:?} \
         against {text:?}"
    );
    assert!(
        pages
            .iter()
            .flat_map(|page| &page.unshown)
            .all(|line| !line.contains("past the page's edge")),
        "the line it moved to holds it: {:?}",
        pages.iter().map(|page| &page.unshown).collect::<Vec<_>>()
    );
}

#[test]
fn a_display_equation_starts_at_the_line_it_stands_on() {
    let directory = scratch();
    // The same fraction, once inline in the page's first line and once as a display paragraph at
    // the top of the page: both are the page's first line, so the display equation stands where the
    // first line does rather than one empty line below it.
    let display = rendered(&directory, "math-display.docx");
    let inline = rendered(&directory, "math-fraction.docx");
    let display_denominator = display[0]
        .lines
        .iter()
        .find(|line| line.text.trim() == "b")
        .expect("the display fraction's denominator");
    let inline_denominator = inline[0]
        .lines
        .iter()
        .find(|line| line.text.trim() == "2")
        .expect("the inline fraction's denominator");
    // A line's baseline is the page's top margin plus the tallest ascent it carries: the display
    // line carries the equation alone, the inline line the fraction's taller numerator beside the
    // words. The two denominators therefore differ by the difference between those two reaches,
    // which is a fraction of a line — a line's worth is what an empty line below would add.
    assert!(
        display_denominator.y_pt < inline_denominator.y_pt,
        "the display equation stands at the top of its page, above the inline fraction's line: \
         {display_denominator:?} against {inline_denominator:?}"
    );
}

#[test]
fn an_equation_draws_the_same_picture_twice() {
    let directory = scratch();
    for name in [
        "math-fraction.docx",
        "math-sum.docx",
        "math-radical.docx",
        "math-matrix.docx",
        "math-constructs.docx",
        "math-display.docx",
        "math-accents.docx",
        "math-scripts.docx",
        "math-deep.docx",
        "math-long.docx",
        "math-story.docx",
        "math-style.docx",
        "math.pptx",
    ] {
        let first = rendered(&directory, name);
        let second = rendered(&directory, name);
        assert_eq!(first.len(), second.len(), "{name}");
        for (one, other) in first.iter().zip(&second) {
            assert_eq!(one.lines, other.lines, "{name}");
            let (Some(one), Some(other)) = (&one.picture, &other.picture) else {
                panic!("{name} draws a picture");
            };
            assert_eq!(one.rgba, other.rgba, "{name}");
        }
    }
}

#[test]
fn an_equation_is_drawn_wherever_the_document_puts_it() {
    // A header, a footnote and a table cell are carriers of their own: the same construct the body
    // holds is drawn where the document states it, not only in the body.
    let directory = scratch();
    let story = rendered(&directory, "math-story.docx");
    let lines = lines_of(&story);
    let line = |wanted: &str| {
        lines
            .iter()
            .find(|line| line.text.trim() == wanted)
            .unwrap_or_else(|| panic!("`{wanted}` is drawn: {lines:?}"))
    };
    // The header's radical is drawn beside the header's own text, and the footnote's fraction with
    // its numerator over its denominator.
    assert!(
        lines.iter().any(|line| line.text.contains("Head h")),
        "the header's radicand is drawn beside its text: {lines:?}"
    );
    assert!(
        line("a").y_pt < line("b").y_pt,
        "the footnote's numerator stands over its denominator"
    );
    // The table's fraction, in the cell the deck puts it in.
    let table = rendered(&directory, "math.pptx");
    let lines = lines_of(&table);
    let numerator = lines
        .iter()
        .find(|line| line.text.trim() == "t")
        .expect("the table cell's numerator is drawn");
    let denominator = lines
        .iter()
        .find(|line| line.text.trim() == "2")
        .expect("the table cell's denominator is drawn");
    assert!(
        numerator.y_pt < denominator.y_pt,
        "the cell's fraction is stacked: {numerator:?} against {denominator:?}"
    );
}

#[test]
fn a_deck_draws_the_first_choice_and_neither_of_the_others() {
    let directory = scratch();
    let pages = rendered(&directory, "math.pptx");
    let drawn: Vec<&str> = lines_of(&pages)
        .iter()
        .map(|line| line.text.as_str())
        .filter(|line| line.contains("branch"))
        .collect();
    assert_eq!(
        drawn,
        ["first branch"],
        "a choice that printed something is the branch drawn, and neither a later choice nor its \
         fallback is"
    );
}

#[test]
fn a_styled_equation_run_reaches_the_page_as_its_markup_states() {
    // The math italic tells a variable from a word, and a run states its own style: a plain run, an
    // italic one, one that states no italic, and one at the size and the weight it states. What
    // reaches the page is what the markup gives the run, not only what the paragraph states. Every
    // property branch is pinned where the layout is (`render::math`'s
    // `a_run_is_drawn_in_the_style_its_markup_states`); what this adds is that the markup reaches
    // the page.
    let directory = scratch();
    let pages = rendered(&directory, "math-style.docx");
    let lines = lines_of(&pages);
    let line = |wanted: &str| {
        lines
            .iter()
            .find(|line| line.text.trim() == wanted)
            .unwrap_or_else(|| panic!("`{wanted}` is drawn: {lines:?}"))
    };
    for word in ["plain", "leaning", "roman"] {
        assert!(
            (line(word).size_pt - 10.0).abs() < 1e-9,
            "`{word}` is drawn at the paragraph's size: {:?}",
            line(word)
        );
    }
    // `w:sz` counts half-points: forty of them are twenty points, and a line states the largest size
    // it holds.
    assert!(
        (line("big").size_pt - 20.0).abs() < 1e-9,
        "the size the run states reaches the page: {:?}",
        line("big")
    );
}

#[test]
fn a_part_that_nests_past_the_bound_is_drawn_down_to_it_and_named() {
    // A part nesting past the bound is one the structure reader cannot open, and it is still a
    // part whose shallow content a page can show: what stands above the bound is drawn, and the
    // document names the part and the bound rather than answering a file it could not read.
    let directory = scratch();
    let pages = rendered(&directory, "deep-part.docx");
    let drawn: Vec<&str> = lines_of(&pages)
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        drawn.iter().any(|line| line.contains("shallow")),
        "the text above the bound is drawn: {drawn:?}"
    );
    let (reports, _, _) = render_parts(&directory, "deep-part.docx");
    let bound = vocabulary().limits.xml_element_depth_max;
    let named = vocabulary().marks.format(
        "part_too_deep",
        &[("name", "word/document.xml"), ("max", &bound.to_string())],
    );
    assert!(
        reports.contains(&named),
        "the part and the bound it reached are named: {reports:?}"
    );
}

#[test]
fn a_construct_the_layout_cannot_reach_is_named_and_the_rest_is_drawn() {
    let directory = scratch();
    let pages = rendered(&directory, "math-deep.docx");
    let notes = render_parts(&directory, "math-deep.docx").1;
    let unlaid = vocabulary().marks.get("render_math_unlaid");
    assert!(
        notes.iter().any(|note| note.contains(unlaid)),
        "the page names the construct it could not reach: {notes:?}"
    );
    assert!(
        pages.iter().any(|page| !page.lines.is_empty()),
        "what the equation can draw is drawn"
    );
}

/// Every word a document's reading gives as page text is drawn on a page or named in the report.
///
/// The words are the reading's own: the reading is the engine's statement of what a document holds,
/// so a construct the renderer drops in silence shows up here as a word no page draws and no line of
/// the report names. A reading also describes what is not page text — a cell's address, a link's
/// target, a sheet's name, the block it opens for a chart's cached numbers or a slide's speaker notes
/// — and [`content_words`] removes each of those descriptions before the words are compared.
///
/// Four cases the rule does not reach are stated where they are skipped: a file whose content is not
/// a document this renderer draws, one whose reading is refused, one whose reading states no text,
/// and one whose pages pass the render's bound (the pages past it are named, and the words on them
/// are that sentence's). The anti-vacuity floor below is counted after those skips, so it cannot pass
/// while nothing was compared.
///
/// The page's report and the document's are read as two lists, and each kind is checked at the level
/// that owns it, so one part named twice — on its page and in the document's report — fails. The
/// document's list also carries the answer's notes, which name no part: they are merged in because a
/// note's words are words the render stated, and the check above is about which level names a loss.
///
/// The limit: a part named twice *within* one report is not caught, because the two lists are
/// compared by the kind each names rather than by the part. The kinds that could repeat inside one
/// report — an object and a drawing at document level — have their own witnesses instead.
#[test]
fn every_word_a_document_holds_is_drawn_or_named() {
    let directory = scratch();
    let mut checked = 0_usize;
    let mut families = std::collections::BTreeSet::new();
    for document in documents::reader_documents()
        .into_iter()
        .chain(documents::writer_documents())
        .chain(documents::render_documents())
    {
        let Some(extension) = extension(document.name) else {
            continue;
        };
        if !matches!(
            extension,
            "docx" | "docm" | "pptx" | "pptm" | "xlsx" | "xlsm"
        ) {
            continue;
        }
        let path = write(directory.path(), document.name, &(document.build)());
        // The rule is stated over the three Office families, whose pages carry the lines this test
        // compares (a PDF's pages are the page-layout comparison's): a file whose content is not one of
        // them — a plain-text file named `.docx` — is not a document that fails to draw its pages.
        if !matches!(
            reading::detect(&path, document.name),
            Ok(reading::Kind::Pdf
                | reading::Kind::Docx
                | reading::Kind::Xlsx
                | reading::Kind::Pptx)
        ) {
            continue;
        }
        let out = directory.path().join(format!("{}-read", document.name));
        std::fs::create_dir_all(&out).expect("an output folder");
        let Reading::Text { text, .. } = reading::read(&path, document.name, &out) else {
            continue;
        };
        let areas = document_engine::test_support::xlsx_print_areas(&path);
        let Rendered::Pages {
            pages,
            unshown,
            notes,
            ..
        } = render(&path, document.name, faces())
        else {
            let held = content_words(&path, &text, &std::collections::BTreeSet::new(), &areas);
            if held.is_empty() {
                continue;
            }
            panic!(
                "{}: the reading gives {held:?} and the render refused the document",
                document.name
            );
        };
        // The two reports are read as two lists: a kind one level owns must never be named by the
        // other, so a part the document report counted cannot also be named on a page.
        let page_report: Vec<String> = pages
            .iter()
            .flat_map(|page| page.unshown.iter().cloned())
            .collect();
        let document_report: Vec<String> = unshown.iter().chain(notes.iter()).cloned().collect();
        let marks = &vocabulary().marks;
        for mark in DOCUMENT_KINDS {
            let pattern = sentence(marks.get(mark)).expect("a kind's own sentence");
            for line in &page_report {
                assert!(
                    !pattern.is_match(line),
                    "{}: `{mark}` is the document's loss, but a page names {line:?}",
                    document.name
                );
            }
        }
        for mark in PAGE_KINDS {
            let pattern = sentence(marks.get(mark)).expect("a kind's own sentence");
            for line in &document_report {
                assert!(
                    !pattern.is_match(line),
                    "{}: `{mark}` is a page's loss, but the document names {line:?}",
                    document.name
                );
            }
        }
        for mark in PLACED_KINDS {
            let pattern = sentence(marks.get(mark)).expect("a kind's own sentence");
            for line in &notes {
                assert!(
                    !pattern.is_match(line),
                    "{}: `{mark}` is a page loss, not a document note: {line:?}",
                    document.name
                );
            }
            for page in &pages {
                for line in &page.notes {
                    assert!(
                        !pattern.is_match(line),
                        "{}: `{mark}` is a loss, not a note: {line:?}",
                        document.name
                    );
                }
            }
            let on_page = page_report.iter().any(|line| pattern.is_match(line));
            let in_document = unshown.iter().any(|line| pattern.is_match(line));
            if on_page && in_document {
                // A kind can be named at both levels when the package holds two distinct sources:
                // media.xlsx has an unreferenced chart part and a chart frame whose part is
                // missing, witnessed by `a_workbook_names_its_embedded_object_once_and_its_frames_on_their_page`.
                assert_eq!(
                    document.name, "media.xlsx",
                    "`{mark}` is named on a page and in the document's report"
                );
            }
        }
        let truncated = vocabulary().marks.format(
            "render_pages_truncated",
            &[("max", &vocabulary().render.pages_max.to_string())],
        );
        let reported: std::collections::BTreeSet<String> = page_report
            .iter()
            .chain(document_report.iter())
            .flat_map(|line| tokens(line))
            .collect();
        let held = content_words(&path, &text, &reported, &areas);
        if held.is_empty() {
            continue;
        }
        if document_report.contains(&truncated) {
            continue;
        }
        checked += held.len();
        families.insert(extension.to_string());
        let drawn: std::collections::BTreeSet<String> = pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .flat_map(|line| tokens(&line.text))
            .chain(reported.iter().cloned())
            .collect();
        // A word may be broken between two lines — a Chinese sentence has no spaces in it, so a
        // line breaks inside a word — and the page then draws it as the two pieces of one run: the
        // line's last characters and the next line's first ones spell it. A word the page dropped
        // is in neither the tokens nor any such pair of halves, and one character cannot be broken.
        let lines: Vec<&str> = pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .map(|line| line.text.as_str())
            .collect();
        let mut missing: Vec<&String> = held
            .iter()
            .filter(|word| !drawn.contains(*word) && !drawn_across(word, &lines))
            .collect();
        // A number too wide for its column is drawn as the hashes an editor shows: the numeric
        // tokens of a hashed cell are excused only when they belong to a numeric cell line of the
        // reading and the count of such lines does not exceed the page's hash runs. A decimal value
        // splits into two tokens, so the missing numeric words are bounded by twice those lines.
        let hash_runs = lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .filter(|token| token.len() >= 2 && token.chars().all(|c| c == '#'))
            .count();
        let numeric = |word: &String| {
            word.chars().any(|c| c.is_ascii_digit())
                && word.chars().all(|c| {
                    c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | '%' | '/' | ':')
                })
        };
        if hash_runs > 0 {
            let reading = cleaned(&text);
            let reading_lines: Vec<&str> = reading.lines().collect();
            let hidden = hidden_cells(&reading_lines);
            let mut hashed_cells = 0_usize;
            let mut hashed_numeric: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for line in &reading_lines {
                let words = line_words(line.trim(), &hidden, None, &areas);
                if words.is_empty()
                    || words
                        .iter()
                        .any(|word| word.chars().any(char::is_alphabetic))
                    || !words.iter().any(&numeric)
                {
                    continue;
                }
                if words.iter().any(|word| missing.contains(&word)) {
                    hashed_cells += 1;
                    hashed_numeric.extend(words.into_iter().filter(|word| numeric(word)));
                }
            }
            let missing_numeric = missing.iter().filter(|word| numeric(word)).count();
            if hashed_cells > 0 && hashed_cells <= hash_runs && missing_numeric <= hashed_cells * 2
            {
                missing.retain(|word| !(numeric(word) && hashed_numeric.contains(word.as_str())));
            }
        }
        // A block where the reading and the renderer may take different branches: the reading takes
        // the fallback when the first choice prints nothing, while the renderer takes the first
        // branch it can draw. Excuse the fallback's own words only where the renderer drew another
        // branch of the same block.
        if !missing.is_empty() {
            let fallback = fallback_words(&path, &drawn);
            missing.retain(|word| !fallback.contains(*word));
        }
        assert!(
            missing.is_empty(),
            "{}: the reading gives {missing:?}, which no page draws and no line of either report \
             names; the page report is {page_report:?} and the document report is \
             {document_report:?}",
            document.name,
        );
    }
    assert!(
        checked > 100,
        "the readings' own text is read ({checked} words)"
    );
    for family in ["docx", "pptx", "xlsx"] {
        assert!(
            families.contains(family),
            "the rule covers every Office family ({families:?})"
        );
    }
}

/// The words a document states inside an `mc:Fallback` for the blocks whose renderer drew another
/// branch: the reading took that fallback while the renderer took a choice. A word a choice branch
/// also states is never excused.
fn fallback_words(
    path: &Path,
    drawn: &std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    #[derive(Default)]
    struct Block {
        choice_words: Vec<std::collections::BTreeSet<String>>,
        fallback: std::collections::BTreeSet<String>,
        branch: Option<(bool, String)>,
    }
    fn flush(block: &mut Block) {
        let Some((choice, text)) = block.branch.take() else {
            return;
        };
        let words = tokens(&text);
        if choice {
            if let Some(last) = block.choice_words.last_mut() {
                last.extend(words);
            }
        } else {
            block.fallback.extend(words);
        }
    }
    fn local(name: &str) -> &str {
        name.rsplit(':').next().unwrap_or(name)
    }
    let mut words = std::collections::BTreeSet::new();
    let Ok(bytes) = std::fs::read(path) else {
        return words;
    };
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return words;
    };
    for index in 0..archive.len() {
        let Ok(mut file) = archive.by_index(index) else {
            continue;
        };
        let Ok(name) = file.name() else {
            continue;
        };
        if !name.ends_with(".xml") {
            continue;
        }
        let mut xml = String::new();
        if std::io::Read::read_to_string(&mut file, &mut xml).is_err() {
            continue;
        }
        let mut reader = quick_xml::Reader::from_reader(xml.as_bytes());
        let mut buffer = Vec::new();
        let mut blocks: Vec<Block> = Vec::new();
        loop {
            match reader.read_event_into(&mut buffer) {
                Ok(quick_xml::events::Event::Start(event))
                | Ok(quick_xml::events::Event::Empty(event)) => {
                    match local(event.name().as_ref()) {
                        "AlternateContent" => blocks.push(Block::default()),
                        "Choice" => {
                            if let Some(block) = blocks.last_mut() {
                                flush(block);
                                block.choice_words.push(std::collections::BTreeSet::new());
                                block.branch = Some((true, String::new()));
                            }
                        }
                        "Fallback" => {
                            if let Some(block) = blocks.last_mut() {
                                flush(block);
                                block.branch = Some((false, String::new()));
                            }
                        }
                        _ => {}
                    }
                }
                Ok(quick_xml::events::Event::Text(text)) => {
                    let text = text.as_ref();
                    for block in &mut blocks {
                        if let Some((_, branch)) = block.branch.as_mut() {
                            branch.push_str(text);
                        }
                    }
                }
                Ok(quick_xml::events::Event::End(event)) => {
                    if local(event.name().as_ref()) == "AlternateContent"
                        && let Some(mut block) = blocks.pop()
                    {
                        flush(&mut block);
                        let drew_choice = block
                            .choice_words
                            .iter()
                            .any(|choice| choice.iter().any(|word| drawn.contains(word)));
                        if drew_choice {
                            let chosen: std::collections::BTreeSet<&String> =
                                block.choice_words.iter().flatten().collect();
                            words.extend(
                                block
                                    .fallback
                                    .into_iter()
                                    .filter(|word| !chosen.contains(word)),
                            );
                        }
                    }
                }
                Ok(quick_xml::events::Event::Eof) | Err(_) => break,
                _ => {}
            }
            buffer.clear();
        }
    }
    words
}

/// Whether the page spells `word` across line breaks: the break falls inside the word, so a line
/// ends with its first characters, the lines between are wholly inside it, and the last begins with
/// the rest. A word of one character cannot be broken, so it is only ever the token a line draws.
fn drawn_across(word: &str, lines: &[&str]) -> bool {
    let letters: Vec<char> = word.chars().collect();
    for (index, line) in lines.iter().enumerate() {
        for split in 1..letters.len() {
            let head: String = letters[..split].iter().collect();
            if !line.ends_with(&head) {
                continue;
            }
            let mut rest: String = letters[split..].iter().collect();
            for next in &lines[index + 1..] {
                if let Some(tail) = rest.strip_prefix(*next) {
                    rest = tail.to_string();
                    if rest.is_empty() {
                        return true;
                    }
                } else if next.starts_with(&rest) {
                    return true;
                } else {
                    break;
                }
            }
        }
    }
    false
}

/// A document's extension, or `None` for a name that states none.
fn extension(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, extension)| extension)
}

/// The words a reading gives as page text, lowercased: its own descriptions removed.
///
/// A reading writes three kinds of line. A **label** is a line one of its marks states — `Sheet
/// "First":`, `Table 1: 2 rows, 2 columns`, `Footnote 1:` — and is dropped, because it names what
/// follows rather than states page text. A **described block** is a label and the indented lines
/// under it, for something no page shows at all: a slide's speaker notes, a document's comments, a
/// chart's cached numbers, a workbook's defined names, a note the text does not reference. The whole
/// block is dropped. Everything else is **content**, and its words are page text.
///
/// A content line carries remarks of the reading's own in brackets and parentheses — a cell's
/// address, a table's coordinates, a link's target and display text, a merged range, a formula, a
/// quoted name — and each is removed with the span that states it.
fn content_words(
    path: &Path,
    text: &str,
    reported: &std::collections::BTreeSet<String>,
    areas: &std::collections::BTreeMap<String, Vec<(u32, u32, u32, u32)>>,
) -> Vec<String> {
    let cleaned = cleaned(text);
    let lines: Vec<&str> = cleaned.lines().collect();
    let mut words = Vec::new();
    // The words this document's own labels state, and only those: a word the reading prints as a
    // label here is not page text here, and a word it prints as content elsewhere in the corpus is
    // still content here.
    let mut excused = std::collections::BTreeSet::new();
    // The cells the workbook hides: the renderer is required not to draw them, so their values are
    // not page text either. A sheet's stated print area excludes its cells from the page the same way.
    let hidden = hidden_cells(&lines);
    let mut sheet: Option<String> = None;
    let mut described: Option<usize> = None;
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let depth = indentation(line);
        let trimmed = line.trim();
        index += 1;
        if let Some(name) = trimmed
            .strip_prefix("Sheet \"")
            .and_then(|rest| rest.split_once("\":"))
            .map(|(name, _)| name.to_string())
        {
            sheet = Some(name);
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some(level) = described {
            // A described block runs until a line stands outside it, and everything in it is the
            // reading's description of something no page shows.
            if depth > level {
                excused.extend(tokens(trimmed));
                continue;
            }
            described = None;
        }
        if describes(trimmed) || named(trimmed, reported) {
            described = Some(depth);
            excused.extend(tokens(trimmed));
            continue;
        }
        let header = lines
            .get(index)
            .is_some_and(|next| indentation(next) > depth && !next.trim().is_empty());
        // A display equation stands on a line of its own and is shaped like a label, but it states
        // page text: its mark is removed with its span, and the words it carries are read from the
        // raw text below.
        if header || label(trimmed) {
            excused.extend(tokens(trimmed));
            continue;
        }
        words.extend(line_words(trimmed, &hidden, sheet.as_deref(), areas));
    }
    // An equation's mark and the form's own command names are syntax, not page text: the words the
    // equation carries are page text wherever the mark sits — a line of its own or inside a
    // paragraph — so they are read from the raw text, which still holds the mark.
    for line in text.lines() {
        words.extend(line_words(&equation_carried(line), &hidden, None, areas));
    }
    if text.contains("[field") {
        excused.extend(field_carried(text, path));
    }
    words.retain(|word| !excused.contains(word));
    words
}

/// The words a field's cached result carries after its mark: the reading delivers them, while the
/// page draws the field itself and is not changed by the reading's field rule. Only the cached
/// result the document states is excused, not the text following the field on the same line.
fn field_carried(text: &str, path: &Path) -> std::collections::BTreeSet<String> {
    let cached = document_engine::test_support::field_results(path);
    let mut words = std::collections::BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find("[field") {
        let after = &rest[start + "[field".len()..];
        let Some(close) = after.find(']') else {
            break;
        };
        let result = &after[close + 1..];
        let line = result.split('\n').next().unwrap_or_default();
        let matched = cached
            .iter()
            .filter_map(|cached| Some((cached_result_end(line, cached)?, cached)))
            .max_by_key(|(end, _)| *end);
        if let Some((end, cached)) = matched {
            words.extend(tokens(cached));
            rest = &result[end..];
        } else {
            rest = result;
        }
    }
    words
}

/// Where `cached`'s words end at the start of `line`, when the reading line begins with the field's
/// cached result.
fn cached_result_end(line: &str, cached: &str) -> Option<usize> {
    let mut rest = line;
    let mut offset = 0;
    for token in cached.split_whitespace() {
        let trimmed = rest.trim_start();
        offset += rest.len() - trimmed.len();
        if !trimmed.starts_with(token) {
            return None;
        }
        rest = &trimmed[token.len()..];
        if rest.chars().next().is_some_and(char::is_alphanumeric) {
            return None;
        }
        offset += token.len();
    }
    Some(offset)
}

/// The words the equations of `line` carry, as the page draws them: the mark's own text and the form's
/// escape are read from the module that writes them, so this check cannot derive either a second time.
///
/// A form the reading cut short is not read: it states the beginning of what the equation says and
/// the page draws the rest, so the words it states are not words the reading failed to deliver.
fn equation_carried(line: &str) -> String {
    let mut out = String::new();
    for (form, cut) in equation_forms(line) {
        if cut {
            continue;
        }
        out.push_str(&equation_words(form));
        out.push(' ');
    }
    out
}

/// Whether a label names a construct the render's report itself names: every word of the label but
/// its number stands in a line of the report, so the block it opens is the one the report excuses —
/// a slide the deck hides or does not list, a sheet it hides, a page it could not produce.
fn named(label: &str, reported: &std::collections::BTreeSet<String>) -> bool {
    let words = tokens(label);
    words.len() > 1
        && words
            .iter()
            .filter(|word| !word.chars().all(|character| character.is_ascii_digit()))
            .all(|word| reported.contains(word))
}

/// How far a line is indented: the reading indents what a label introduces.
fn indentation(line: &str) -> usize {
    line.chars()
        .take_while(|character| character.is_whitespace())
        .count()
}

/// Whether `line` matches the reading mark `key`: a placeholder-free mark equals the line, and a
/// mark with placeholders has the fixed ends they leave; a mark with no fixed end matches nothing.
fn mark_matches(line: &str, key: &str) -> bool {
    let text = vocabulary().marks.get(key);
    if !text.contains('{') {
        return line == text;
    }
    let (prefix, suffix) = shape(text);
    if prefix.is_empty() && suffix.is_empty() {
        return false;
    }
    line.len() >= prefix.len() + suffix.len()
        && line.starts_with(prefix.as_str())
        && line.ends_with(suffix.as_str())
}

/// Whether a label introduces a block that is not page text: a slide's speaker notes, a document's
/// comments, a chart's cached numbers, a slide or sheet the document hides, a note the text does not
/// reference, a deck's layouts, the picture place block, an embedded object's line. Each is
/// something a reading describes and no page shows, and the reading says so in its own words.
fn describes(line: &str) -> bool {
    let starts = |prefix: &str| line.starts_with(prefix);
    let opens = |prefix: &str, ending: &str| starts(prefix) && line.ends_with(ending);
    // A deck's speaker notes and comments, a slide or a sheet the document hides, a chart's cached
    // numbers, a workbook's defined names, a footnote the text does not reference.
    // A cell's comment is the reading's description of something no page draws, and it is led by
    // the cell it stands on: `A2 comment: ...`.
    let commented = body(line).starts_with("comment") || body(line).starts_with("reply to comment");
    commented
        || opens("Slide ", " notes:")
        || opens("Slide ", " comments:")
        || opens("Slide ", "(hidden slide)")
        || opens("Sheet \"", "(hidden):")
        || opens("Sheet \"", "(very hidden):")
        || opens("Sheet \"", "(no values)")
        || starts("Description:")
        || starts("Pictures:")
        || mark_matches(line, "chart_header")
        || mark_matches(line, "chart_header_kind")
        || mark_matches(line, "chart_header_name")
        || mark_matches(line, "chart_header_name_kind")
        || mark_matches(line, "chart_unreadable_line")
        || mark_matches(line, "pivot_header")
        || mark_matches(line, "pivot_unreadable_line")
        || starts("Embedded object (")
        || starts("Defined names:")
        || line == document_engine::vocabulary::diagram_marks().diagram_text
        || line == document_engine::vocabulary::diagram_marks().diagram_text_lost
        || mark_matches(line, "drawing_text")
        || mark_matches(line, "pptx_master_header")
        || mark_matches(line, "pptx_layout_text_header")
        || mark_matches(line, "xlsx_shape_anchored")
        || mark_matches(line, "xlsx_shape_unanchored")
        || (starts("Comment ") && line.ends_with(':'))
        || line.contains("(not referenced in the text):")
        // The deck's layouts: the block that lists them, and the line each slide names its own on.
        || starts("Layouts:")
        || starts("(layout ")
}

/// A line with the cell address that leads it removed: `A2 comment: no` is `comment: no`.
fn body(line: &str) -> &str {
    let line = line.trim();
    let end = line
        .find(|character: char| !character.is_ascii_alphanumeric() && character != '$')
        .unwrap_or(line.len());
    if end == 0 || !address(&line[..end]) {
        return line;
    }
    line[end..].trim_start_matches([':', ' ']).trim_start()
}

/// Whether a line is one of the reading's own labels: a mark's text with its placeholders filled,
/// matched by the words the mark states before its first placeholder and after its last.
fn label(line: &str) -> bool {
    label_shapes().iter().any(|(prefix, suffix)| {
        // A mark that is nothing but placeholders states no fixed words, so it cannot name a line.
        if prefix.len() + suffix.len() < 2 || !line.starts_with(prefix.as_str()) {
            return false;
        }
        let rest = &line[prefix.len()..];
        if suffix.is_empty() {
            rest.is_empty()
        } else {
            rest.contains(suffix.as_str())
        }
    })
}

/// The shape of every mark the reading prints: its text up to its first placeholder, and from its
/// last. A shape with neither is the mark's whole text.
fn label_shapes() -> &'static [(String, String)] {
    static SHAPES: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    SHAPES.get_or_init(|| {
        let marks = &vocabulary().marks;
        let mut shapes: Vec<(String, String)> = marks
            .printed(Producer::Reading)
            .map(|(_, text)| shape(text))
            .collect();
        for label in [
            &document_engine::vocabulary::ppt_slide_labels().slide,
            &document_engine::vocabulary::ppt_slide_labels().notes,
            &document_engine::vocabulary::ppt_slide_labels().comments,
        ] {
            shapes.push(shape(label));
        }
        shapes
    })
}

/// One mark's text as the two ends a line must match, its placeholders standing between them.
fn shape(text: &str) -> (String, String) {
    let prefix = text.split('{').next().unwrap_or_default().to_string();
    let suffix = match text.rsplit_once('}') {
        Some((_, rest)) => rest.to_string(),
        None => text.to_string(),
    };
    (prefix, suffix)
}

/// The reading's text with its bracketed marks and the spans they name removed: a hidden run is
/// text an editor hides by default, and every other bracket is a mark of its own.
fn cleaned(text: &str) -> String {
    let mut text = text.to_string();
    for marker in ["hidden"] {
        let open = format!("[{marker}]");
        let close = format!("[/{marker}]");
        while let Some(start) = text.find(&open) {
            let Some(end) = text[start..].find(&close) else {
                break;
            };
            text.replace_range(start..start + end + close.len(), "");
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut depth = 0_usize;
    // Inside a span the linear form's escape protects the character after it, so a form holding a
    // bracket does not close the span it is printed in.
    let mut escaped = false;
    for character in text.chars() {
        if depth > 0 {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '[' {
                depth += 1;
            } else if character == ']' {
                depth -= 1;
            }
            continue;
        }
        if character == '[' {
            depth += 1;
        } else {
            out.push(character);
        }
    }
    out
}

/// One content line's words: its cell's address, its formula's text and its quoted names removed,
/// and a cell the workbook hides left out — the renderer names it instead of drawing it.
fn line_words(
    line: &str,
    hidden: &(
        std::collections::BTreeSet<u32>,
        std::collections::BTreeSet<u32>,
    ),
    sheet: Option<&str>,
    areas: &std::collections::BTreeMap<String, Vec<(u32, u32, u32, u32)>>,
) -> Vec<String> {
    let mut words = Vec::new();
    for part in line.split('|') {
        // A cell the reading states together with a link is the link's: what it prints beside the
        // address is the link's display text, not a value a page shows. A cell a merged range covers
        // is drawn once, by the range's anchor.
        let lower = part.to_lowercase();
        if lower.contains("link:") || lower.contains("(link ") || lower.contains("in merged range")
        {
            continue;
        }
        // A number-first value states the stored number beside its display; the page draws the
        // display, so the stored number is not page text. A parenthesised span is otherwise the
        // reading's own remark — a merge's range, a formula's text, a cell's state — and a quoted
        // one is a name it states.
        let part = number_first_display(part.trim());
        let part = unquoted(part.as_str());
        let mut part = part.as_str();
        // A cell's address and a table's coordinates stand before the value they name, each ending
        // with a colon: `A1:`, `R2: C3:`.
        let mut hidden_cell = false;
        while let Some((head, rest)) = part.split_once(':') {
            if !address(head.trim()) {
                break;
            }
            let column = column_of(head.trim());
            let row = row_of(head.trim());
            hidden_cell |= hidden.0.contains(&column) || hidden.1.contains(&row);
            if let Some(ranges) = sheet.and_then(|sheet| areas.get(sheet)) {
                hidden_cell |=
                    !ranges
                        .iter()
                        .any(|(first_column, first_row, last_column, last_row)| {
                            (*first_column..=*last_column).contains(&column)
                                && (*first_row..=*last_row).contains(&row)
                        });
            }
            part = rest.trim();
        }
        if hidden_cell {
            continue;
        }
        // A formula-only line states the formula the renderer could not draw, not page text: the
        // report names the value it left undrawn. (A line holding a value keeps its formula in a
        // parenthesised span, which `unquoted` has already removed.)
        if part.starts_with('=') {
            continue;
        }
        words.extend(tokens(part));
    }
    words
}

/// The cells a reading says the workbook hides, by column and by row, from the two marks that name
/// the ranges: `(hidden columns: C:D)` and `(hidden rows: 1-2)`.
fn hidden_cells(
    lines: &[&str],
) -> (
    std::collections::BTreeSet<u32>,
    std::collections::BTreeSet<u32>,
) {
    let mut columns = std::collections::BTreeSet::new();
    let mut rows = std::collections::BTreeSet::new();
    for line in lines {
        let trimmed = line.trim();
        let stated = trimmed
            .strip_prefix("(hidden columns: ")
            .map(|rest| (rest, true))
            .or_else(|| {
                trimmed
                    .strip_prefix("(hidden rows: ")
                    .map(|rest| (rest, false))
            });
        let Some((ranges, is_columns)) = stated else {
            continue;
        };
        for range in ranges.trim_end_matches(')').split(',') {
            let (first, last) = range.split_once([':', '-']).unwrap_or((range, range));
            let (first, last) = if is_columns {
                (column_of(first), column_of(last))
            } else {
                (row_of(first), row_of(last))
            };
            for number in first..=last.max(first) {
                if is_columns {
                    columns.insert(number);
                } else {
                    rows.insert(number);
                }
            }
        }
    }
    (columns, rows)
}

/// The zero-based column an address or a column letter states.
fn column_of(text: &str) -> u32 {
    text.chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .fold(0_u32, |value, character| {
            value * 26 + u32::from(character.to_ascii_uppercase() as u8 - b'A' + 1)
        })
        .saturating_sub(1)
}

/// The row an address or a row number states, or zero for a text that states none.
fn row_of(text: &str) -> u32 {
    text.trim_start_matches(|character: char| character.is_ascii_alphabetic() || character == '$')
        .parse()
        .unwrap_or_default()
}

/// A line with its parenthesised and quoted spans removed.
fn unquoted(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0_usize;
    let mut quoted = false;
    for character in line.chars() {
        match character {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            _ if depth == 0 && !quoted => out.push(character),
            _ => {}
        }
    }
    out
}

/// Replace each `number (display)` a reading states for a stored value with `display`.
fn number_first_display(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find(" (") {
        let before = &rest[..open];
        let start = before
            .rfind(|character: char| {
                character.is_whitespace() || character == ':' || character == ','
            })
            .map_or(0, |index| index + 1);
        let token = &before[start..];
        if !token.is_empty()
            && token.parse::<f64>().is_ok()
            && let Some(close) = close_parenthesis(&rest[open + 2..])
        {
            let display = &rest[open + 2..open + 2 + close];
            // A display is a formatted number: digits with no letters, or a date/time whose
            // letters are month or AM/PM tokens; a reading remark after a number is prose.
            let formatted = display.chars().any(|character| character.is_ascii_digit())
                && !display.starts_with('=')
                && (!display
                    .chars()
                    .any(|character| character.is_ascii_alphabetic())
                    || is_date_display(display));
            if formatted {
                out.push_str(&rest[..start]);
                out.push_str(display);
                rest = &rest[open + 2 + close + 1..];
                continue;
            }
        }
        out.push_str(&rest[..open + 2]);
        rest = &rest[open + 2..];
    }
    out.push_str(rest);
    out
}

#[test]
fn number_first_display_keeps_a_date_display_and_reading_prose() {
    assert_eq!(number_first_display("A1: 45200 (Oct-23)"), "A1: Oct-23");
    assert_eq!(
        number_first_display("A1: 45000 (stored number, format not shown)"),
        "A1: 45000 (stored number, format not shown)"
    );
    assert_eq!(
        number_first_display("Comment 1 (Ivan Petrov, reply to Comment 1)"),
        "Comment 1 (Ivan Petrov, reply to Comment 1)"
    );
}

/// The index of the parenthesis closing the span `text` starts inside.
fn close_parenthesis(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(index),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Whether a line's head is a cell's address or a table's coordinates: letters and digits only.
fn address(head: &str) -> bool {
    !head.is_empty()
        && head.split_whitespace().count() <= 2
        && head.split_whitespace().all(|token| {
            let letters = token.chars().take_while(|c| c.is_alphabetic()).count();
            letters > 0
                && letters <= 3
                && token[letters..]
                    .chars()
                    .all(|character| character.is_ascii_digit())
        })
}

/// The runs of letters and digits in a line, lowercased: a number a cell holds is a word, and so is
/// the value a formula computed. A date the reading spells in its own civil form is compared as the
/// cell it stands for, not as its digits — the renderer draws the format the cell states — so the
/// year of a date or a time on the line is left out, and a number anywhere else is not.
fn tokens(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for character in line.chars() {
        if character.is_alphanumeric() {
            word.extend(character.to_lowercase());
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if date_line(line) {
        return words.into_iter().filter(|word| !year(word)).collect();
    }
    words
}

/// Whether a line states a date or a time: two numbers joined by a separator.
fn date_line(line: &str) -> bool {
    let characters: Vec<char> = line.chars().collect();
    characters.windows(3).any(|window| {
        matches!(window[1], '/' | '-' | ':')
            && window[0].is_ascii_digit()
            && window[2].is_ascii_digit()
    })
}

/// Whether a word is a four-digit year.
fn year(word: &str) -> bool {
    word.len() == 4 && word.chars().all(|character| character.is_ascii_digit())
}

// ── the faces a page draws with ──────────────────────────────────────────────────────────────
//
// The rule these prove is stated in `render`'s module doc. Every fixture below is generated in
// code — a face a document needs is built by `test_support::font::Builder` and embedded in the
// package — so these numbers are the same on every machine.

use document_engine::test_support::font::{SQUARE_OUTLINE, TALL_OUTLINE, composite};

/// Where the ink on a page is: the columns and rows holding a pixel no channel leaves white, as
/// `(left, top, right, bottom)`, right and bottom exclusive. `None` for a page with no ink at all.
///
/// A page's picture is what a person sees, so a test that claims a script was drawn asks this rather
/// than the placed lines: a line the layout states and the page does not draw is exactly the defect
/// the page view exists to rule out.
fn ink(picture: &document_engine::reading::Picture) -> Option<(u32, u32, u32, u32)> {
    let (mut left, mut top) = (u32::MAX, u32::MAX);
    let (mut right, mut bottom) = (0, 0);
    for index in 0..picture.rgba.as_chunks::<4>().0.len() {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a pixel index inside a page picture"
        )]
        let (x, y) = (
            (index as u32) % picture.width,
            (index as u32) / picture.width,
        );
        if !marked(picture, x, y) {
            continue;
        }
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
    }
    (left != u32::MAX).then_some((left, top, right, bottom))
}

/// The columns of a picture whose pixels `carries`, each run of them as `(first, last)`: what a page
/// drawing two characters at two places shows, and what a page drawing one of them does not.
fn columns(
    picture: &document_engine::reading::Picture,
    carries: impl Fn(&[u8]) -> bool,
) -> Vec<(u32, u32)> {
    let mut seen = std::collections::BTreeSet::new();
    for (index, pixel) in picture.rgba.as_chunks::<4>().0.iter().enumerate() {
        if carries(pixel) {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a pixel index inside a page picture"
            )]
            let x = (index as u32) % picture.width;
            seen.insert(x);
        }
    }
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for x in seen {
        match runs.last_mut() {
            Some(last) if last.1 + 1 == x => last.1 = x,
            _ => runs.push((x, x)),
        }
    }
    runs
}

/// The columns of a picture that carry ink: what a page drawing two characters at two places shows.
fn ink_columns(picture: &document_engine::reading::Picture) -> Vec<(u32, u32)> {
    columns(picture, |pixel| {
        pixel[0] < 200 || pixel[1] < 200 || pixel[2] < 200
    })
}

/// How tall the ink one run of columns carries is: what the glyph drawn at one place reaches, so a
/// test can say which glyph a page drew where.
fn ink_height(picture: &document_engine::reading::Picture, (left, right): (u32, u32)) -> u32 {
    let mut top = u32::MAX;
    let mut bottom = 0;
    for y in 0..picture.height {
        for x in left..=right {
            if marked(picture, x, y) {
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    bottom.saturating_sub(top)
}

/// The columns of a picture that carry light pixels: the text of a page drawn white on a black
/// ground, where the ground itself is every column.
fn light_columns(picture: &document_engine::reading::Picture) -> Vec<(u32, u32)> {
    columns(picture, |pixel| {
        pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200
    })
}

/// How many pixels of `picture` between `left` and `right` are light: the text of a page drawn white
/// on a black ground.
fn light_pixels(picture: &document_engine::reading::Picture, (left, right): (u32, u32)) -> usize {
    let mut light = 0;
    for y in 0..picture.height {
        for x in left..=right {
            let at = usize::try_from(y * picture.width + x).expect("a pixel index") * 4;
            let pixel = &picture.rgba[at..at + 4];
            if pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200 {
                light += 1;
            }
        }
    }
    light
}

/// The ink's own height and width, for a test that compares two pictures of the same page rather
/// than naming a pixel.
fn ink_size(picture: &document_engine::reading::Picture) -> (u32, u32) {
    let (left, top, right, bottom) = ink(picture).expect("the page carries ink");
    (right - left, bottom - top)
}

/// The share of its own box the first line's ink fills: a face that draws squares filling an advance
/// fills it, one that draws narrow bars spaced an advance apart does not, so the picture alone says
/// which face drew the page.
fn first_line_share(picture: &document_engine::reading::Picture) -> f64 {
    let (left, top, right, bottom) = ink(picture).expect("the page carries ink");
    let mut line = top;
    while line < bottom && (left..right).any(|x| marked(picture, x, line)) {
        line += 1;
    }
    let filled = (left..right)
        .flat_map(|x| (top..line).map(move |y| (x, y)))
        .filter(|&(x, y)| marked(picture, x, y))
        .count();
    let box_pixels = usize::try_from((right - left) * (line - top)).expect("a pixel count");
    f64::from(u32::try_from(filled).expect("a pixel count")) / box_pixels as f64
}

/// Whether one pixel of a picture is ink rather than the white page.
fn marked(picture: &document_engine::reading::Picture, x: u32, y: u32) -> bool {
    let at = usize::try_from(y * picture.width + x).expect("a pixel index") * 4;
    let pixel = &picture.rgba[at..at + 4];
    pixel[0] < 200 || pixel[1] < 200 || pixel[2] < 200
}

/// The picture of one of the renderer's own documents, written and rendered in `directory`.
fn word_picture(directory: &Path, name: &str) -> document_engine::reading::Picture {
    word_render(directory, name).0
}

/// The same document's first page's picture, beside the families the answer says it was drawn in.
fn word_render(directory: &Path, name: &str) -> (document_engine::reading::Picture, Vec<String>) {
    let document = documents::render_documents()
        .into_iter()
        .find(|document| document.name == name)
        .expect("a named document");
    let path = write(directory, name, &(document.build)());
    match render(&path, name, faces()) {
        Rendered::Pages { pages, .. } => (
            pages[0].picture.clone().expect("a picture"),
            pages[0].faces.clone(),
        ),
        Rendered::Refused(failure) => {
            panic!("{name}: refused {}: {}", failure.class, failure.reason)
        }
    }
}

/// The topmost inked row of the left and of the right half of the ink, for a test that states which
/// glyph stands where: a taller glyph reaches a smaller row.
fn ink_tops(picture: &document_engine::reading::Picture) -> ((u32, u32), (u32, u32)) {
    let (left, top, right, bottom) = ink(picture).expect("the page carries ink");
    let middle = u32::midpoint(left, right);
    let mut halves = [(u32::MAX, u32::MAX), (u32::MAX, u32::MAX)];
    for index in 0..picture.rgba.as_chunks::<4>().0.len() {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a pixel index inside a page picture"
        )]
        let (x, y) = (
            (index as u32) % picture.width,
            (index as u32) / picture.width,
        );
        if x < left || x >= right || y < top || y >= bottom || !marked(picture, x, y) {
            continue;
        }
        let half = usize::from(x >= middle);
        if y < halves[half].0 {
            halves[half] = (y, x);
        }
    }
    (halves[0], halves[1])
}

#[test]
fn a_chinese_paragraph_draws_and_breaks_between_its_characters() {
    // A Chinese sentence has no spaces in it, so a line can break only between its characters: the
    // paragraph is drawn in the face the package embeds, and its second line starts one character
    // after the first ends rather than at the column's right edge.
    let directory = scratch();
    let path = write(
        directory.path(),
        "chinese.docx",
        &(documents::DOCX_CHINESE.build)(),
    );
    let Rendered::Pages {
        pages,
        unsupported,
        notes,
        ..
    } = render(&path, "chinese.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].faces, ["Fixture Han"]);
    let lines = &pages[0].lines;
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0].text,
        "中文段落需要在一行之内断开否则它会跑出页面边缘所以必须逐字断开中文段落需要在一行之内断开否则它会跑出页面边缘所以必须逐字断"
    );
    assert_eq!(
        lines[1].text,
        "开中文段落需要在一行之内断开否则它会跑出页面边缘所以必须逐字断开"
    );
    assert_eq!(lines[0].x_pt, 144.0);
    assert_eq!(lines[1].x_pt, 144.0);
    // A line is as tall as the tallest face drawn on it: the paragraph mark's face reaches 8.911
    // points above its baseline at ten and the East Asian face the package embeds reaches eight, so
    // the mark sets the baseline, and the pitch is the mark's face's own line height.
    assert_eq!(lines[0].y_pt, 80.9111328125);
    assert_eq!(lines[1].y_pt, 92.41015625);
    // And the page carries the ink the lines state: a Chinese page drawn in boxes, or drawn blank,
    // is the defect this whole arm exists to rule out. The ink stands inside the column, and it is
    // taller than one line because the sentence was broken rather than run off the page.
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (left, top, right, bottom) = ink(picture).expect("a Chinese page carries ink");
    let (width, height) = (right - left, bottom - top);
    let page = picture.width;
    assert!(
        left > page / 8 && right < page - page / 8,
        "the ink stands inside the column: {left}..{right} of {page}"
    );
    // One line of ten-point glyphs is about ten pixels of ink; two lines are a line's pitch apart, so
    // ink this tall is the picture's own statement that the sentence was broken between characters.
    assert!(
        height > 25,
        "the ink covers more than one line: {width} wide, {height} tall"
    );
}

#[test]
fn an_arabic_paragraph_is_drawn_from_its_right_edge() {
    // The paragraph states `w:bidi`, so it runs right to left: its one line stands against the
    // column's right edge and its words are the document's own — the first word is the rightmost on
    // the page, and the answer states them in the order the document holds them.
    let directory = scratch();
    let path = write(
        directory.path(),
        "arabic.docx",
        &(documents::DOCX_ARABIC.build)(),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "arabic.docx", faces()) else {
        panic!("the document renders");
    };
    // A document that names no face says nothing: the default family is drawn in its counterpart,
    // and the Arabic text in the script's own ranked face.
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(pages[0].faces, ["Noto Sans Arabic"]);
    assert_eq!(pages[0].lines.len(), 1);
    let line = &pages[0].lines[0];
    assert_eq!(line.text, "مرحبا بالعالم");
    assert!(
        (line.x_pt - 402.82).abs() < 0.01,
        "the line stands against the right edge: {}",
        line.x_pt
    );
    // The line's height is the Arabic face's own: the complex-script slot's face, not the Latin one.
    assert!(
        (line.y_pt - 85.74).abs() < 0.01,
        "the line stands on the Arabic face's height: {}",
        line.y_pt
    );
    // The picture states what the line only claims: the word is joined. The same letters in the same
    // face's glyphs, drawn by a face with no joining table, are the measure — the two documents state
    // the same text and the same advances, so only the shaping can differ.
    let (joined_width, joined_height) =
        ink_size(&word_picture(directory.path(), "arabic-word.docx"));
    let (apart_width, _) = ink_size(&word_picture(directory.path(), "arabic-unjoined.docx"));
    assert!(
        joined_width < apart_width,
        "the joined word is narrower than the same letters drawn apart: {joined_width} against \
         {apart_width}"
    );
    assert!(
        joined_height > joined_width / 4,
        "the word is drawn at a readable size: {joined_width} wide, {joined_height} tall"
    );
}

#[test]
fn a_hebrew_paragraph_is_drawn_from_its_right_edge() {
    // The paragraph states no direction of its own, so its first strong character's decides it: a
    // Hebrew line is drawn from the column's right edge exactly as the stated one is.
    let directory = scratch();
    let path = write(
        directory.path(),
        "hebrew.docx",
        &(documents::DOCX_HEBREW.build)(),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "hebrew.docx", faces()) else {
        panic!("the document renders");
    };
    // A document that names no face says nothing: the default family is drawn in its counterpart,
    // and the Hebrew text in the script's own ranked face.
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(pages[0].faces, ["Noto Sans Hebrew"]);
    let line = &pages[0].lines[0];
    assert_eq!(line.text, "שלום עולם");
    assert!(
        (line.x_pt - 405.43).abs() < 0.01,
        "the line stands against the right edge: {}",
        line.x_pt
    );
    let (width, height) = ink_size(pages[0].picture.as_ref().expect("a picture"));
    assert!(
        width > 20 && height > 4,
        "a Hebrew page carries ink: {width}x{height}"
    );
}

#[test]
fn a_mixed_direction_paragraph_keeps_the_latin_first_and_the_hebrew_after_it() {
    // A left-to-right paragraph holding a Hebrew run: the Latin stands where the document puts it,
    // the Hebrew run follows it, and the line reads the way the document wrote it.
    let directory = scratch();
    let path = write(
        directory.path(),
        "mixed-direction.docx",
        &(documents::DOCX_MIXED_DIRECTION.build)(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "mixed-direction.docx", faces()) else {
        panic!("the document renders");
    };
    assert_eq!(pages[0].faces, ["Liberation Serif", "Noto Sans Hebrew"]);
    let line = &pages[0].lines[0];
    assert_eq!(line.text, "abc \u{05D0}\u{05D1}\u{05D2} def");
    assert_eq!(line.x_pt, 144.0);
}

#[test]
fn a_devanagari_syllable_is_drawn_in_one_face() {
    // A syllable is one unit of the shaper, so the face chosen for it draws all of it: the answer
    // names one face, and the page holds no character nothing could draw.
    let directory = scratch();
    let path = write(
        directory.path(),
        "devanagari.docx",
        &(documents::DOCX_DEVANAGARI.build)(),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "devanagari.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert_eq!(pages[0].faces, ["Fixture Devanagari"]);
    assert_eq!(pages[0].lines.len(), 1);
    assert_eq!(pages[0].lines[0].text, "कि");
    // The picture states the reordering the line cannot: the face draws the consonant twice the
    // sign's height, and the shaper puts the pre-base sign first, so the taller ink stands on the
    // right of the syllable.
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (left_half, right_half) = ink_tops(picture);
    assert!(
        left_half.0 > right_half.0,
        "the sign is drawn before its consonant: the left ink reaches {} and the right {}",
        left_half.0,
        right_half.0
    );
}

#[test]
fn a_thai_run_that_does_not_fit_is_named() {
    // Thai states its word boundaries through a dictionary this engine has not, so a Thai word
    // longer than its column is drawn as it stands and the page says once that it could not find
    // them: the alternative is a line running off the page in silence.
    let directory = scratch();
    let path = write(
        directory.path(),
        "thai.docx",
        &(documents::DOCX_THAI.build)(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "thai.docx", faces()) else {
        panic!("the document renders");
    };
    let named = vocabulary()
        .marks
        .format("render_script_unsegmented", &[("script", "Thai")]);
    assert!(
        pages.iter().any(|page| page.unshown.contains(&named)),
        "the page names the script it could not segment: {:?}",
        pages.iter().map(|page| &page.unshown).collect::<Vec<_>>()
    );
    assert_eq!(pages[0].faces, ["Fixture Thai"]);
    // A Thai page drawn in boxes is the complaint this arm answers, so the ink is the claim.
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (width, height) = ink_size(picture);
    assert!(
        width > 20 && height > 4,
        "a Thai page carries ink: {width}x{height}"
    );
}

#[test]
fn a_combining_mark_is_drawn_in_the_cluster_of_its_base() {
    // The mark belongs to the base it stands over: it is drawn in the base's cluster, at the
    // position the face's own anchor states rather than where the pen has reached.
    let directory = scratch();
    let path = write(
        directory.path(),
        "combining-mark.docx",
        &(documents::DOCX_COMBINING_MARK.build)(),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "combining-mark.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert_eq!(pages[0].faces, ["Fixture Mark"]);
    assert_eq!(pages[0].lines.len(), 1);
    assert_eq!(pages[0].lines[0].text, "e\u{0301}");
    // The same face without a mark table is the measure: a mark drawn at the pen's place stands
    // beside its base and makes the ink wide and short, and one drawn at the face's anchor stands
    // over it and makes the ink narrow and tall.
    let anchored = ink_size(pages[0].picture.as_ref().expect("a picture"));
    let unanchored = ink_size(&word_picture(
        directory.path(),
        "combining-mark-unanchored.docx",
    ));
    assert!(
        anchored.0 < unanchored.0 && anchored.1 > unanchored.1,
        "the anchored mark is drawn over its base: {anchored:?} against {unanchored:?}"
    );
}

#[test]
fn a_face_that_states_no_units_to_the_em_is_named_rather_than_dividing_by_it() {
    // A face a document supplies states its own em, and an em outside the range a face may state is
    // refused when the face is read: the answer says what about the face cannot be read, nothing on
    // the page is drawn in it, and the text falls to a face that can draw it.
    let directory = scratch();
    let path = write(
        directory.path(),
        "zero-em.docx",
        &(documents::DOCX_ZERO_EM.build)(),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "zero-em.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(
        notes.iter().any(|note| note.contains("Fixture Zero Em")
            && note.contains("em outside the range a face may state")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|note| note.contains("engine_failed")),
        "the engine's own sentence is printed, not its failure: {notes:?}"
    );
    // The face draws nothing, so the text falls to a face that can: what the document's own face
    // cannot be read as is named, and the page is not drawn in it.
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert!(
        pages
            .iter()
            .all(|page| !page.faces.iter().any(|face| face == "Fixture Zero Em")),
        "{:?}",
        pages.iter().map(|page| &page.faces).collect::<Vec<_>>()
    );
}

#[test]
fn a_document_carrying_its_own_face_draws_in_it_and_names_it() {
    // The package embeds a face and states the key it obfuscated it with: the page draws in that
    // face, and the answer names it — no substitution, no note, nothing named undrawable.
    let directory = scratch();
    let path = write(
        directory.path(),
        "embedded-face.docx",
        &(documents::DOCX_EMBEDDED_FACE.build)(),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "embedded-face.docx", faces())
    else {
        panic!("the document renders");
    };
    assert_eq!(pages[0].faces, ["Fixture Own"]);
    assert_eq!(pages[0].lines[0].text, "Own face");
    assert!(notes.is_empty(), "{notes:?}");
    assert!(unsupported.is_empty(), "{unsupported:?}");
    // The face the document carries is the face the page draws in, and the page carries its ink.
    let (width, height) = ink_size(pages[0].picture.as_ref().expect("a picture"));
    assert!(
        width > 20 && height > 4,
        "the embedded face draws: {width}x{height}"
    );
}

#[test]
fn a_deck_carrying_its_own_face_draws_in_it() {
    // The package embeds a face inside an EOT container and states the key it scrambled it with:
    // the page draws in that face, and the answer names nothing unreadable.
    let directory = scratch();
    let path = write(
        directory.path(),
        "embedded-face.pptx",
        &(documents::PPTX_EMBEDDED_FACE.build)(),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "embedded-face.pptx", faces())
    else {
        panic!("the deck renders");
    };
    assert_eq!(pages[0].faces, ["Fixture Deck Face"]);
    assert_eq!(pages[0].lines[0].text, "Deck face");
    assert!(notes.is_empty(), "{notes:?}");
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let (width, height) = ink_size(pages[0].picture.as_ref().expect("a picture"));
    assert!(
        width > 20 && height > 4,
        "the embedded face draws: {width}x{height}"
    );
}

#[test]
fn a_cff_face_is_embedded_as_a_cff_program() {
    // A CFF face's glyphs are charstrings: the page embeds them as a bare CFF program under
    // `/FontFile3` rather than as a `glyf` table, and draws the run in the face the document states.
    let directory = scratch();
    let path = write(
        directory.path(),
        "cff-face.docx",
        &(documents::DOCX_CFF_FACE.build)(),
    );
    let Rendered::Pages { pages, unshown, .. } = render(&path, "cff-face.docx", faces()) else {
        panic!("the document renders");
    };
    assert_eq!(pages[0].faces, ["Fixture CFF"]);
    assert_eq!(pages[0].lines[0].text, "Cff face");
    assert!(unshown.is_empty(), "{unshown:?}");
}

#[test]
fn every_character_a_carried_face_draws_is_drawn_by_a_set_that_holds_it() {
    // The carried set is the same on every machine, so this answer is exact: its symbol face draws
    // the bullet as the circle it names, the arrow and the check, its Thai face the Thai letter,
    // its Devanagari face the Devanagari letter and its Ethiopic face the Ethiopic one, and nothing
    // this document holds is left undrawn. The machine's set holds the carried faces after its own,
    // so it draws at least what they draw and names nothing either.
    let directory = scratch();
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r"<w:p><w:r><w:t>{} bullet</w:t></w:r></w:p>",
            r"<w:p><w:r><w:t>an arrow {} and a check {}</w:t></w:r></w:p>",
            r"<w:p><w:r><w:t>and Thai {}</w:t></w:r></w:p>",
            r"<w:p><w:r><w:t>and Devanagari {} and Ethiopic {}</w:t></w:r></w:p>",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        '\u{25CF}', '\u{2192}', '\u{2713}', '\u{0E01}', '\u{0915}', '\u{1200}',
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "characters.docx", &bytes);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "characters.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(
        unsupported.is_empty(),
        "every character is one the carried set draws: {unsupported:?}"
    );
    let lines: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("bullet")),
        "{lines:?}"
    );

    let Rendered::Pages {
        unsupported: on_this_machine,
        ..
    } = render(&path, "characters.docx", Faces::system())
    else {
        panic!("the document renders");
    };
    assert!(
        on_this_machine.is_empty(),
        "the machine's set holds the carried faces, so it draws what they draw: {on_this_machine:?}"
    );
}

#[test]
fn a_character_no_available_face_draws_is_named_and_drawn_as_a_box() {
    // The carried set carries no CJK face, so a Han character is one no face in it can draw: the
    // answer is the same on every machine, which is what makes this exact. It is named through the
    // answer's `unsupported` channel, and the face chosen for it draws its missing glyph at the
    // character's own advance rather than leaving a hole — which the page states beside the picture.
    let directory = scratch();
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r"<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        '\u{6771}',
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "undrawable.docx", &bytes);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "undrawable.docx", faces())
    else {
        panic!("the document renders");
    };
    assert_eq!(
        unsupported,
        ["\u{6771}".to_string()],
        "the one character no face draws is named, and named once"
    );
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        pages[0].notes.contains(&boxed),
        "the page states the box it drew: {:?}",
        pages[0].notes
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_some(),
        "the page draws the face's missing glyph where the character stands"
    );
}

#[test]
fn a_mark_the_face_maps_without_an_outline_is_drawn_as_a_box() {
    // The face holds a glyph for the mark and no outline for it, so the character is one the page
    // cannot draw: it is named, and the page draws the box itself at the mark's own advance, which is
    // the ink an editor shows there.
    let directory = scratch();
    let document = documents::DOCX_NO_OUTLINE;
    let path = write(directory.path(), document.name, &(document.build)());
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, document.name, faces())
    else {
        panic!("the document renders");
    };
    assert_eq!(unsupported, ["\u{0308}".to_string()], "{unsupported:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (left, _, right, _) = ink(picture).expect("the page carries ink");
    // The base character is five points wide at ten, and the box takes the face's missing-glyph
    // advance — five points here — so the ink reaches about twice as far as the base alone would.
    let scale = f64::from(picture.width) / pages[0].width_pt;
    assert!(
        f64::from(right - left) > 7.0 * scale,
        "the box after the base is ink: {} pixels wide at {scale} a point",
        right - left
    );
}

#[test]
fn a_face_that_states_no_outline_for_its_missing_glyph_still_puts_a_box_on_the_page() {
    // The chosen face has no outline for its own missing glyph, and the text is one character no face
    // has: every mark on the page is the box the engine draws itself.
    let directory = scratch();
    let document = documents::DOCX_EMPTY_NOTDEF;
    let path = write(directory.path(), document.name, &(document.build)());
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, document.name, faces())
    else {
        panic!("the document renders");
    };
    assert_eq!(unsupported, ["\u{10FFFD}".to_string()], "{unsupported:?}");
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        pages[0].notes.contains(&boxed),
        "the page states the box it drew: {:?}",
        pages[0].notes
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_some(),
        "the page draws a box where the face states no missing glyph of its own"
    );
}

#[test]
fn a_shape_no_face_holds_is_drawn_as_the_shape_it_names() {
    // A bullet no face in the set holds is drawn as the circle the character names, at the advance
    // the face gives its missing glyph. The ink's own height and its centre tell the shape from the
    // box that would stand there otherwise: the circle is a little over a third of the em across and
    // filled, while the box is seven tenths of the em tall and hollow at its middle.
    let directory = scratch();
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        '\u{25CF}',
    );
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "bullet.docx", &bytes);
    let held = Faces::of(vec![
        Builder::new("Fixture Latin").glyph(0, 600, &[]).build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "bullet.docx", &held)
    else {
        panic!("the document renders");
    };
    assert_eq!(unsupported, ["\u{25CF}".to_string()], "{unsupported:?}");
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        !pages[0].notes.contains(&boxed),
        "the page drew a shape, not a missing-glyph box, and counts no box: {:?}",
        pages[0].notes
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (left, top, right, bottom) =
        ink(picture).expect("the bullet is drawn as the shape it names");
    let scale = f64::from(picture.width) / pages[0].width_pt;
    let height_pt = f64::from(bottom - top) / scale;
    assert!(
        height_pt < 5.0,
        "the ink reaches the circle's own height, not the box's seven tenths of ten points: {height_pt} pt"
    );
    assert!(
        marked(
            picture,
            u32::midpoint(left, right),
            u32::midpoint(top, bottom)
        ),
        "the shape is filled at its centre, where a box is hollow"
    );
}

#[test]
fn a_space_no_face_maps_draws_nothing_never_a_box() {
    // A face that maps no space at all: the space is drawn as nothing on the page — never as the
    // face's box, and never named, a blank not being a character a report names. What the page draws
    // is what it draws for a space the face maps to a blank glyph, pixel for pixel. The same space a
    // PDF's composite font states draws nothing too.
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>x x</t></is></c></row>"#,
        r"</sheetData></worksheet>",
    );
    let path = write(
        directory.path(),
        "spaces.xlsx",
        &common::xlsx_package(sheet, None),
    );
    let latin = || Builder::new("Fixture Latin").glyph(0, 500, &SQUARE_OUTLINE);
    let with_x = |face: Builder| face.glyph(2, 500, &SQUARE_OUTLINE).map('x', 2).build();
    let unmapped = Faces::of(vec![with_x(latin())]);
    let mapped = Faces::of(vec![with_x(latin().glyph(1, 500, &[]).map(' ', 1))]);
    let Rendered::Pages {
        pages: blank,
        unsupported,
        ..
    } = render(&path, "spaces.xlsx", &unmapped)
    else {
        panic!("the workbook renders");
    };
    assert!(
        unsupported.is_empty(),
        "a blank is never named: {unsupported:?}"
    );
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        !blank[0].notes.contains(&boxed),
        "the page drew no box for the space: {:?}",
        blank[0].notes
    );
    let Rendered::Pages { pages: mapped, .. } = render(&path, "spaces.xlsx", &mapped) else {
        panic!("the workbook renders");
    };
    assert_same_pages(
        &blank,
        &mapped,
        "a space no face maps draws what a mapped blank draws: nothing",
    );

    let path = write(
        directory.path(),
        "spaces.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1], &[Some(" ")]),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "spaces.pdf", &unmapped)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "a blank is never named: {unsupported:?}"
    );
    assert!(
        !pages[0].notes.contains(&boxed),
        "the page drew no box for the space: {:?}",
        pages[0].notes
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_none(),
        "the page drew nothing for a code stating only a space"
    );
}

#[test]
fn a_note_about_one_page_is_the_pages_and_a_fact_about_the_document_is_not() {
    // A line standing on a face the run does not name is what one page drew: its note is on that
    // page and not in the document's. A face that could not be read is the document's statement: its
    // note is in the document's notes and on no page.
    let directory = scratch();
    let line_face = documents::DOCX_LINE_FACE;
    let path = write(directory.path(), line_face.name, &(line_face.build)());
    let Rendered::Pages { pages, notes, .. } = render(&path, line_face.name, faces()) else {
        panic!("the document renders");
    };
    let line = vocabulary()
        .marks
        .format("render_line_face", &[("face", "Noto Sans Arabic")]);
    assert!(
        pages[0].notes.contains(&line),
        "the page states the line's height: {:?}",
        pages[0].notes
    );
    assert!(
        !notes.contains(&line),
        "and the document does not repeat it: {notes:?}"
    );

    let zero_em = documents::DOCX_ZERO_EM;
    let path = write(directory.path(), zero_em.name, &(zero_em.build)());
    let Rendered::Pages { pages, notes, .. } = render(&path, zero_em.name, faces()) else {
        panic!("the document renders");
    };
    assert!(
        notes.iter().any(|note| note.contains("Fixture Zero Em")),
        "the document names the face it could not read: {notes:?}"
    );
    assert!(
        pages[0]
            .notes
            .iter()
            .all(|note| !note.contains("Fixture Zero Em")),
        "and no page repeats it: {:?}",
        pages[0].notes
    );
}

#[test]
fn a_composite_font_inside_an_object_stream_is_named_and_never_passed_over() {
    // The shape Word and Acrobat write: the font dictionary is compressed into an object stream, so
    // its name cannot be replaced in the body. The file names a composite face it embeds no program
    // for, and the answer says so on every machine — a page quietly drawn in a standard face because
    // the name resembles one is the outcome this rules out.
    let directory = scratch();
    let path = write(
        directory.path(),
        "object-stream.pdf",
        &build::pdf_object_stream_composite_font(),
    );
    // The carried set holds no Han face, so this half is the same on every machine: the face the file
    // names is named absent, and the simple face it names and does not embed is named with it.
    let Rendered::Pages { notes, .. } = render(&path, "object-stream.pdf", faces()) else {
        panic!("the file renders");
    };
    assert!(
        notes
            .iter()
            .any(|note| note.contains("NotoSansCJKsc-Regular")),
        "the face the file names is named: {notes:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("Baskerville")),
        "a face the file names beside it is named too: {notes:?}"
    );
    // And no face the file never named: the renderer's own classification of an unknown simple font
    // is its reading, not the file's statement, so the answer must not report a face called Helvetica
    // that the document never mentions.
    assert!(
        !notes.iter().any(|note| note.contains("Helvetica")),
        "no face the file does not name is reported: {notes:?}"
    );
    // The machine's own set holds Helvetica on most machines, and still nothing names it: a standard
    // query is the renderer's classification of a simple font, never the file's statement, so no
    // answer may turn one into a face the document named.
    let Rendered::Pages { notes, .. } = render(&path, "object-stream.pdf", Faces::system()) else {
        panic!("the file renders");
    };
    assert!(
        !notes.iter().any(|note| note.contains("Helvetica")),
        "no face the file does not name is reported: {notes:?}"
    );
    // A set that holds the face the file names draws the character in it: the name reached the
    // resolver through a dictionary the file compressed, which is what the second path is for. A
    // file whose name never reached it is drawn in the standard face its name resembles, and that
    // substitution is named — so a note naming the composite face at all is what would prove it was
    // not drawn in it.
    let mut builder = Builder::new("NotoSansCJKsc-Regular")
        .glyph(1, 250, &[])
        .map(' ', 1);
    builder = builder.glyph(2, 1000, &SQUARE_OUTLINE).map('\u{4E2D}', 2);
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "object-stream.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        !notes
            .iter()
            .any(|note| note.contains("NotoSansCJKsc-Regular")),
        "the face the file names drew it, so nothing is substituted: {notes:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("Baskerville")),
        "the simple face the file names is still named after the file is written again: {notes:?}"
    );
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        picture.rgba.chunks(4).any(|pixel| pixel[0] < 128),
        "the page draws the character"
    );
    // And a character the face draws nothing for is named: the same face with an empty glyph for it
    // draws no ink and says which character it could not draw.
    let mut empty = Builder::new("NotoSansCJKsc-Regular")
        .glyph(1, 250, &[])
        .map(' ', 1);
    empty = empty.glyph(2, 1000, &[]).map('\u{4E2D}', 2);
    let blank = Faces::of(vec![empty.build()]);
    let Rendered::Pages { unsupported, .. } = render(&path, "object-stream.pdf", &blank) else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E2D}".to_string()],
        "the character nothing drew is named, from the file's own map"
    );
}

#[test]
fn a_composite_face_the_file_maps_nothing_for_is_named_with_its_text() {
    // The file states no character map, so its codes are glyph ids of the face it names and of no
    // other: drawing them in any other face puts letters on the page the document never held. The
    // answer names the face absent and says why the text cannot be drawn in its place.
    let directory = scratch();
    let path = write(
        directory.path(),
        "no-map.pdf",
        &build::pdf_composite_font_without_a_map(),
    );
    let Rendered::Pages { notes, .. } = render(&path, "no-map.pdf", faces()) else {
        panic!("the file renders");
    };
    assert!(
        notes
            .iter()
            .any(|note| note.contains("SimSun") && note.contains("character map")),
        "the face and its text are named: {notes:?}"
    );
    // A set that holds the very face the file names draws its own glyphs, so nothing is called
    // unmappable: the codes were written for that face's glyph order.
    let mut builder = Builder::new("SimSun").glyph(1, 1000, &SQUARE_OUTLINE);
    builder = builder.map('\u{4E2D}', 1);
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages { notes, .. } = render(&path, "no-map.pdf", &held) else {
        panic!("the file renders");
    };
    assert!(
        !notes.iter().any(|note| note.contains("character map")),
        "the face the file names drew it, so its text is not called undrawable: {notes:?}"
    );
}

#[test]
fn more_unreadable_faces_than_one_report_names_are_counted_in_a_sentence() {
    // A set whose face files cannot be read is a fact the answer states, and the list of them is
    // capped like every other list of names: the rest is a sentence that states its own plural.
    let directory = scratch();
    let path = write(
        directory.path(),
        "plain.docx",
        &(documents::DOCX_EDIT.build)(),
    );
    let broken = Faces::of(vec![
        vec![0_u8; 64];
        vocabulary().render.report_names_max + 1
    ]);
    let Rendered::Pages { notes, .. } = render(&path, "plain.docx", &broken) else {
        panic!("the document renders");
    };
    assert!(
        notes
            .iter()
            .any(|note| note == "1 more face could not be read"),
        "the list is capped and the rest is counted: {notes:?}"
    );
}

#[test]
fn a_simple_face_the_file_names_and_the_set_holds_is_drawn_in_it() {
    // The file states `/Baskerville` and embeds no program, so the renderer asks about it as a
    // standard face; the flags it states are how that question is traced back to the font that asked
    // it. The set's own Baskerville draws the text, and no sentence about a standard face standing in
    // is printed, because none did.
    let directory = scratch();
    let path = write(
        directory.path(),
        "simple.pdf",
        &build::pdf_simple_font_without_a_program(),
    );
    let mut builder = Builder::new("Baskerville");
    for (number, character) in "Helo".chars().enumerate() {
        let id = u16::try_from(number).expect("a glyph id") + 1;
        builder = builder.glyph(id, 900, &SQUARE_OUTLINE).map(character, id);
    }
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages { pages, notes, .. } = render(&path, "simple.pdf", &held) else {
        panic!("the file renders");
    };
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the page draws the text"
    );
    assert!(
        !notes.iter().any(|note| note.contains("Baskerville")),
        "the face the file names drew it: {notes:?}"
    );
    // A set that holds nothing for it says so, and the picture is the standard face's.
    let Rendered::Pages { notes, .. } = render(&path, "simple.pdf", faces()) else {
        panic!("the file renders");
    };
    assert!(
        notes.iter().any(|note| note.contains("Baskerville")),
        "a face the set holds nothing for is named: {notes:?}"
    );
}

#[test]
fn a_page_whose_codes_fall_back_to_the_last_index_is_bounded_work() {
    // A pass states one glyph per index the renderer falls back to, so a code at the last index a
    // program can state costs the page 65 535 glyphs however short its text is. Four of them are all
    // `render.program_glyphs_max` affords, and the fifth font is named rather than drawn from a
    // program that was cut short: the picture and the answer agree, and a page of such codes is
    // bounded work rather than a program the size of the file.
    let directory = scratch();
    let path = write(
        directory.path(),
        "last.pdf",
        &build::pdf_fonts_reaching_the_last_index(),
    );
    let fonts = build::fonts_at_the_last_index();
    let mut builder = Builder::new("Fixture Last").glyph(1, 250, &[]).map(' ', 1);
    builder = builder.glyph(2, 1000, &SQUARE_OUTLINE);
    for index in 0..fonts {
        builder = builder.map(build::character_at(index), 2);
    }
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages {
        pages,
        unsupported,
        notes,
        ..
    } = render(&path, "last.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        [build::character_at(fonts - 1).to_string()],
        "the font past the page's glyph bound is named: {notes:?}"
    );
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line.contains("program") && line.contains("glyphs")),
        "and the page says its own program bound left that font out: {:?}",
        pages[0].unshown
    );
    // The sentence states the budget the program actually failed against, not the page's total: the
    // fonts that fit spent it, so the last one is left the remainder.
    let left =
        vocabulary().render.program_glyphs_max - (fonts - 1) * (usize::from(build::LAST_INDEX) + 1);
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line.contains(&format!("page has left ({left})"))),
        "the remaining budget is stated, not the page's total: {:?}",
        pages[0].unshown
    );
    assert_eq!(
        ink_columns(pages[0].picture.as_ref().expect("a picture")).len(),
        fonts - 1,
        "and every font within it is drawn"
    );
}

#[test]
fn a_code_drawn_twice_is_drawn_twice() {
    // The same code drawn twice is the same code drawn twice, not two characters reaching one index:
    // the map states one character for it, so the index keeps that statement and the page draws it at
    // every position. `font::pdf::draw`'s own test pins the record's half — the code is charged once
    // and its statement is kept — and this one pins the picture: four positions, four blocks of ink.
    let directory = scratch();
    let path = write(
        directory.path(),
        "repeated.pdf",
        &build::pdf_one_code_drawn_twice(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('A', 2)
            .glyph(3, 1000, &TALL_OUTLINE)
            .map('\u{4E2D}', 3)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "repeated.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "a character drawn twice is drawn, not named: {unsupported:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        4,
        "each code drew at both of its positions: {runs:?}"
    );
    // The first code states the square and the second the bar, so both positions of the first carry
    // the square's ink and both of the second the bar's.
    let (square, other) = (ink_height(picture, runs[0]), ink_height(picture, runs[1]));
    assert_eq!(square, other, "both positions of one code draw one glyph");
    let (bar, also) = (ink_height(picture, runs[2]), ink_height(picture, runs[3]));
    assert_eq!(bar, also, "and so do both positions of the other");
    assert!(
        bar >= square + square / 2,
        "the second code's glyph is the tall one: {bar} against {square}"
    );
}

#[test]
fn a_file_mapping_two_codes_to_one_glyph_draws_that_glyph_at_both() {
    // A font whose own `/CIDToGIDMap` sends two CIDs to one glyph states one glyph for two
    // characters, and a viewer shows it at every position the codes reach. The page draws the
    // statement the chosen face forms at both positions and names nothing; two single characters are
    // ordered by their own text, so the square `A` is the one drawn, not the tall `B`. A reader that
    // named either would say the page lost text it drew.
    let directory = scratch();
    let path = write(
        directory.path(),
        "aliased.pdf",
        &build::pdf_two_codes_one_glyph(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Aliased")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('A', 2)
            .glyph(3, 1000, &TALL_OUTLINE)
            .map('B', 3)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "aliased.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "a glyph the file's map leads to is drawn, not named: {unsupported:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        3,
        "all three codes carry ink, the shared glyph at the first two: {runs:?}"
    );
    let (first, second, own) = (
        ink_height(picture, runs[0]),
        ink_height(picture, runs[1]),
        ink_height(picture, runs[2]),
    );
    assert_eq!(
        first, second,
        "the shared index draws one glyph at both positions"
    );
    assert!(
        own >= second + second / 2,
        "and it is the square the ordered statements put first, not the bar: {own} against {second}"
    );
}

#[test]
fn a_shared_glyph_is_the_same_picture_whatever_order_the_codes_come_in() {
    // Two codes reach one glyph, and a viewer shows that glyph at both positions. The shape is the
    // fullest statement the chosen face forms, decided the same way whatever order the page draws
    // the codes in: the same file with its codes in the other order draws one picture, and nothing at
    // the index is named undrawn.
    let directory = scratch();
    let one = write(
        directory.path(),
        "ab.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1, 2], &[Some("A"), Some("B")]),
    );
    let two = write(
        directory.path(),
        "ba.pdf",
        &build::pdf_codes_sharing_one_glyph(&[2, 1], &[Some("B"), Some("A")]),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Shared")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('A', 2)
            .glyph(3, 1000, &TALL_OUTLINE)
            .map('B', 3)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&one, "ab.pdf", &held)
    else {
        panic!("the file renders");
    };
    let Rendered::Pages {
        pages: other,
        unsupported: also,
        ..
    } = render(&two, "ba.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty() && also.is_empty(),
        "nothing at a shared index is named: {unsupported:?} {also:?}"
    );
    assert_eq!(
        pages[0].picture.as_ref().expect("a picture").rgba,
        other[0].picture.as_ref().expect("a picture").rgba,
        "the order the codes are drawn in does not change the picture"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        2,
        "the glyph is shown at both positions: {runs:?}"
    );
    assert_eq!(
        ink_height(picture, runs[0]),
        ink_height(picture, runs[1]),
        "one glyph at both"
    );
    assert!(
        pages[0].notes.iter().any(|note| note.contains("one glyph")),
        "the page says the one glyph stands for both statements: {:?}",
        pages[0].notes
    );
}

#[test]
fn a_prefix_and_a_sequence_reaching_one_glyph_draw_the_sequence_either_way() {
    // A code stating `f` beside one stating `fi` reaches one glyph. The shape is the ligature a person
    // looking at the file would see — the fullest statement the face forms — in either draw order,
    // not a letter for one order and a ligature for the other.
    let directory = scratch();
    let one = write(
        directory.path(),
        "f-first.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1, 2], &[Some("f"), Some("fi")]),
    );
    let two = write(
        directory.path(),
        "fi-first.pdf",
        &build::pdf_codes_sharing_one_glyph(&[2, 1], &[Some("fi"), Some("f")]),
    );
    let gsub = document_engine::test_support::layout::gsub(
        *b"latn",
        &[(b"liga", &[0])],
        &[document_engine::test_support::layout::Lookup {
            flag: 0,
            subtables: vec![document_engine::test_support::layout::Subtable::Ligature {
                glyphs: vec![2],
                sets: vec![vec![(5, vec![3])]],
            }],
        }],
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Ligature")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('f', 2)
            .glyph(3, 500, &SQUARE_OUTLINE)
            .map('i', 3)
            .glyph(5, 1000, &TALL_OUTLINE)
            .gsub(&gsub)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&one, "f-first.pdf", &held)
    else {
        panic!("the file renders");
    };
    let Rendered::Pages {
        pages: other,
        unsupported: also,
        ..
    } = render(&two, "fi-first.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty() && also.is_empty(),
        "nothing at the index is named: {unsupported:?} {also:?}"
    );
    assert_eq!(
        pages[0].picture.as_ref().expect("a picture").rgba,
        other[0].picture.as_ref().expect("a picture").rgba,
        "the order the codes are drawn in does not change the picture"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        2,
        "the ligature is shown at both positions: {runs:?}"
    );
    // The ligature's glyph is the tall bar: both positions are taller than the letters' squares.
    for run in runs {
        assert!(
            ink_height(picture, run) >= 40,
            "the ligature, not a letter, is drawn"
        );
    }
    assert!(
        pages[0].notes.iter().any(|note| note.contains("f, fi")),
        "the page says one glyph stands for both statements: {:?}",
        pages[0].notes
    );
}

#[test]
fn three_codes_reaching_one_glyph_draw_it_three_times() {
    // Three codes reach one glyph. The page shows that glyph at all three positions and names no
    // character the page shows: a reader that named the second and third would say the page lost text
    // it drew.
    let directory = scratch();
    let path = write(
        directory.path(),
        "three.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1, 2, 3], &[Some("A"), Some("B"), Some("C")]),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Shared")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('A', 2)
            .glyph(3, 1000, &TALL_OUTLINE)
            .map('B', 3)
            .glyph(4, 1000, &SQUARE_OUTLINE)
            .map('C', 4)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "three.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "nothing the page shows is named: {unsupported:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        3,
        "all three positions carry the glyph: {runs:?}"
    );
    let height = ink_height(picture, runs[0]);
    for run in &runs[1..] {
        assert_eq!(ink_height(picture, *run), height, "one glyph at all three");
    }
    assert!(
        pages[0].notes.iter().any(|note| note.contains("A, B, C")),
        "the page states the statements the one glyph stands for: {:?}",
        pages[0].notes
    );
}

#[test]
fn a_code_the_map_states_nothing_for_draws_nothing_at_a_composites_component() {
    // A silent code's index is still one the page reaches, so a program's composite components start
    // past it. A reader that placed them past the last *stated* index would draw a piece of another
    // glyph's outline where the file stated nothing, and the page would show ink at a position with no
    // text.
    let directory = scratch();
    let path = write(
        directory.path(),
        "silent.pdf",
        &build::pdf_silent_code_at_a_composite_glyph(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Silent")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .glyph(3, 500, &SQUARE_OUTLINE)
            .glyph(4, 1000, &composite(&[2, 3]))
            .map('A', 4)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "silent.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "nothing is named: {unsupported:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(
        runs.len(),
        1,
        "the character draws once and the silent code draws nothing: {runs:?}"
    );
    // The stated character is at `x` 72 and the silent code at `x` 172: the ink is the first.
    let scale = f64::from(picture.width) / 595.0;
    assert!(
        f64::from(runs[0].0) <= 72.0 * scale + 4.0,
        "the ink is where the character was stated, not where the silent code stands"
    );
}

#[test]
fn a_map_is_not_lost_because_two_fonts_state_one_name() {
    // A query carries a font's name alone, so two composite fonts stating one name are one font to
    // the renderer unless each is given a name of its own. Each is, so each map is read from its own
    // dictionary and each character is drawn in its own glyph: the square the first map states at
    // `x` 72, the tall bar the second states at `x` 172. A reader that let the name stand would draw
    // the first map's glyph at both positions, and the second run would be as wide and as short as
    // the first.
    let directory = scratch();
    let path = write(
        directory.path(),
        "twins.pdf",
        &build::pdf_two_fonts_one_name(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .glyph(3, 1000, &TALL_OUTLINE)
            .map('\u{6587}', 3)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "twins.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "both maps were read, so both characters are drawn"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(runs.len(), 2, "one glyph at each of the two positions");
    let (first_width, first_height) = (runs[0].1 - runs[0].0 + 1, ink_height(picture, runs[0]));
    let (second_width, second_height) = (runs[1].1 - runs[1].0 + 1, ink_height(picture, runs[1]));
    assert!(
        first_width >= 3 * second_width,
        "the first map's square is the wide one: {first_width} against {second_width}"
    );
    assert!(
        second_height >= first_height + first_height / 2,
        "and the second map's bar is the tall one: {second_height} against {first_height}"
    );
}

#[test]
fn a_map_draws_its_characters_whatever_order_it_states_them_in() {
    // A legal map may state its Han range before its Latin labels or after them. The face is chosen
    // for each character the page draws, so the order the map states its entries in cannot change
    // which face draws what — the two files draw one picture and name nothing undrawn.
    let directory = scratch();
    let labels_first = build::pdf_map_stating_its_latin_before_its_chinese();
    let han_first = build::pdf_map_stating_its_chinese_before_its_latin();
    assert_ne!(
        labels_first, han_first,
        "the two files state different maps"
    );
    let one = write(directory.path(), "labels-first.pdf", &labels_first);
    let two = write(directory.path(), "han-first.pdf", &han_first);
    let held = Faces::of(vec![
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E01}', 2)
            .glyph(3, 1000, &SQUARE_OUTLINE)
            .map('\u{4E02}', 3)
            .build(),
        Builder::new("Fixture Latin")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('!', 2)
            .glyph(3, 600, &SQUARE_OUTLINE)
            .map('"', 3)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&one, "labels-first.pdf", &held)
    else {
        panic!("the file renders");
    };
    let Rendered::Pages {
        pages: other,
        unsupported: also,
        ..
    } = render(&two, "han-first.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty() && also.is_empty());
    assert_eq!(
        pages[0].picture.as_ref().expect("a picture").rgba,
        other[0].picture.as_ref().expect("a picture").rgba,
        "the order a map states its entries in does not change the picture"
    );
}

#[test]
fn a_space_a_composite_font_draws_is_not_a_glyph() {
    // A space is a code like any other and states a character like any other, but the face draws
    // nothing for it: the pass owns the index and states an empty glyph there, so the space leaves no
    // ink. The advance the next glyph lands at is the file's own `/DW` — a CID font's widths are read
    // from the file, not from the program a pass states — so the Han character lands where the file
    // put it rather than at the text's origin.
    let directory = scratch();
    let path = write(
        directory.path(),
        "space.pdf",
        &build::pdf_composite_with_a_space_code(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "space.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "nothing is named: {unsupported:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    let columns = ink_columns(picture);
    assert_eq!(
        columns.len(),
        1,
        "the space draws nothing and the Han character draws once: {columns:?}"
    );
    // The page states no `/W`, so the space's advance is the `/DW` of a thousand units: the Han
    // character starts one em — twenty-four points at this size — past the text's origin.
    let scale = f64::from(picture.height) / 841.89;
    let expected = (72.0 + 24.0) * scale;
    let left = f64::from(columns[0].0);
    assert!(
        (left - expected).abs() <= 2.0,
        "the glyph lands where the file's own advance puts it: {left} against {expected}"
    );
}

#[test]
fn a_code_the_map_states_nothing_for_draws_nothing() {
    // A code the file's map states no character for reaches no character map at all: the renderer
    // draws the glyph at the code's own id. The pass places a blank there, so the picture shows the
    // one letter the file stated rather than a second glyph it never stated — and there is no
    // character to name, because the file stated none.
    let directory = scratch();
    let path = write(
        directory.path(),
        "unmapped-code.pdf",
        &build::pdf_composite_with_a_code_its_map_states_nothing_for(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Latin")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "unmapped-code.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "nothing is named: {unsupported:?}");
    let columns = ink_columns(pages[0].picture.as_ref().expect("a picture"));
    assert_eq!(
        columns.len(),
        1,
        "the letter draws once and the code that states no character draws nothing: {columns:?}"
    );
}

#[test]
fn a_composite_font_drawn_in_a_cff_face_draws_one_character_at_a_time() {
    // The same page and the same two scripts, with the outlines a CFF program keeps instead of a
    // `glyf` one. The index a code falls back to is the renderer's own, not a name the program
    // states, so a CFF face draws exactly the characters it owns: a pass that owns the letter draws
    // the letter and nothing at the Han character's position.
    let directory = scratch();
    let path = write(
        directory.path(),
        "mixed-cff.pdf",
        &build::pdf_mixed_script_composite(),
    );
    let latin = || {
        Builder::new("Fixture Latin")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build_cff()
    };
    let han = || {
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .build_cff()
    };
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "mixed-cff.pdf", &Faces::of(vec![latin(), han()]))
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "both characters are drawn: {unsupported:?}"
    );
    let both = ink_columns(pages[0].picture.as_ref().expect("a picture"));
    assert_eq!(both.len(), 2, "each character is drawn at its own position");
    let Rendered::Pages {
        pages: only_latin,
        unsupported: named,
        ..
    } = render(&path, "mixed-cff.pdf", &Faces::of(vec![latin()]))
    else {
        panic!("the file renders");
    };
    assert_eq!(
        named,
        ["\u{4E2D}".to_string()],
        "the Han character is named"
    );
    assert_eq!(
        ink_columns(only_latin[0].picture.as_ref().expect("a picture")),
        [both[0]],
        "one CFF face draws the letter and nothing at the Han character's position"
    );
}

#[test]
fn a_code_that_states_two_characters_draws_the_glyph_its_face_forms_them_into() {
    // A map entry stating two characters is a ligature or a sequence, not one glyph at the code's own
    // number. The face that draws it is the one whose own layout forms the two into one glyph, and the
    // page states that glyph at the code's index: the ink is the ligature's, and nothing is named.
    let directory = scratch();
    let path = write(
        directory.path(),
        "ligature.pdf",
        &build::pdf_composite_font_stating_two_characters_for_one_code(),
    );
    // `f` and `i` form one glyph of their own, a bar taller than either of them.
    let gsub = document_engine::test_support::layout::gsub(
        *b"latn",
        &[(b"liga", &[0])],
        &[document_engine::test_support::layout::Lookup {
            flag: 0,
            subtables: vec![document_engine::test_support::layout::Subtable::Ligature {
                glyphs: vec![2],
                sets: vec![vec![(5, vec![3])]],
            }],
        }],
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Ligature")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('f', 2)
            .glyph(3, 500, &SQUARE_OUTLINE)
            .map('i', 3)
            .glyph(4, 600, &SQUARE_OUTLINE)
            .map('A', 4)
            .glyph(5, 800, &TALL_OUTLINE)
            .gsub(&gsub)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "ligature.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "the face forms the code's characters into one glyph, so they are drawn"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let runs = ink_columns(picture);
    assert_eq!(runs.len(), 2, "the ligature and the letter beside it");
    let ligature = ink_height(picture, runs[0]);
    let letter = ink_height(picture, runs[1]);
    assert!(
        ligature > letter,
        "the first position carries the ligature's tall bar, not the square of `f`: \
         {ligature} against {letter}"
    );
}

#[test]
fn a_code_that_states_two_characters_a_face_cannot_form_draws_nothing_and_is_named() {
    // A face that draws `f` and `i` as two glyphs draws no glyph for the code: the page states
    // nothing at its index and the answer names the characters, because a glyph the file never
    // stated must not appear.
    let directory = scratch();
    let path = write(
        directory.path(),
        "ligature.pdf",
        &build::pdf_composite_font_stating_two_characters_for_one_code(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Ligature")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('f', 2)
            .glyph(3, 500, &SQUARE_OUTLINE)
            .map('i', 3)
            .glyph(4, 600, &SQUARE_OUTLINE)
            .map('A', 4)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "ligature.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["f".to_string(), "i".to_string()],
        "the characters the code states are named"
    );
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line.contains("one glyph")),
        "the page says one position holds one glyph: {:?}",
        pages[0].unshown
    );
    assert_eq!(
        ink_columns(pages[0].picture.as_ref().expect("a picture")).len(),
        1,
        "the code that states two characters draws nothing, and the one beside it draws its letter"
    );
}

#[test]
fn a_composite_fonts_characters_are_drawn_one_at_a_time() {
    // One page, one composite font, two scripts: a Latin letter at the page's first position and a
    // Han character at its second. The letter is drawn by the face the order reaches for Latin and
    // the Han character by the face it reaches for Han, so a set holding both draws the whole page —
    // and a set holding one of them draws that one's character, names the other, and draws the box
    // the missing glyph of the face it can read gives it, at that glyph's advance.
    let directory = scratch();
    let path = write(
        directory.path(),
        "mixed.pdf",
        &build::pdf_mixed_script_composite(),
    );
    let latin = || {
        Builder::new("Fixture Latin")
            .glyph(0, 600, &[])
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build()
    };
    let han = || {
        Builder::new("Fixture Han")
            .glyph(0, 600, &[])
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .build()
    };
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "mixed.pdf", &Faces::of(vec![latin(), han()]))
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "both characters are drawn: {unsupported:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("Fixture Latin"))
            && notes.iter().any(|note| note.contains("Fixture Han")),
        "each face that drew is named: {notes:?}"
    );
    let both = ink_columns(pages[0].picture.as_ref().expect("a picture"));
    assert_eq!(both.len(), 2, "each character is drawn at its own position");
    // The letter's face alone: the Han character is named, and the box its missing glyph gives
    // stands at the Han character's position.
    let Rendered::Pages {
        pages: only_latin,
        unsupported: named,
        ..
    } = render(&path, "mixed.pdf", &Faces::of(vec![latin()]))
    else {
        panic!("the file renders");
    };
    assert_eq!(
        named,
        ["\u{4E2D}".to_string()],
        "the Han character is named"
    );
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        only_latin[0].notes.contains(&boxed),
        "the page states the box it drew: {:?}",
        only_latin[0].notes
    );
    let columns = ink_columns(only_latin[0].picture.as_ref().expect("a picture"));
    assert_eq!(
        columns.len(),
        2,
        "the letter and the box at the Han character's position: {columns:?}"
    );
    assert_eq!(columns[0], both[0], "the letter stands where it stood");
    // The Han face alone: the letter is named, and the box stands at the letter's position.
    let Rendered::Pages {
        pages: only_han,
        unsupported: named,
        ..
    } = render(&path, "mixed.pdf", &Faces::of(vec![han()]))
    else {
        panic!("the file renders");
    };
    assert_eq!(named, ["A".to_string()], "the letter is named");
    let columns = ink_columns(only_han[0].picture.as_ref().expect("a picture"));
    assert_eq!(
        columns.len(),
        2,
        "the box at the letter's position and the Han character: {columns:?}"
    );
    assert_eq!(
        columns[1], both[1],
        "the Han character stands where it stood"
    );
}

#[test]
fn a_glyph_a_pass_draws_is_not_erased_by_the_ground_another_pass_lays_down() {
    // White text on a black page, drawn in two passes. The pass that draws nothing at a character's
    // position paints the black ground there, so a picture that kept the darker pixel of the two
    // would draw the ground over the text. What a pass contributes is what it changed: its own ink,
    // in the colour it was drawn.
    let directory = scratch();
    let path = write(
        directory.path(),
        "dark.pdf",
        &build::pdf_mixed_script_composite_on_a_dark_page(),
    );
    let held = Faces::of(vec![
        Builder::new("Fixture Latin")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build(),
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "dark.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    let columns = light_columns(picture);
    assert_eq!(columns.len(), 2, "both characters are drawn: {columns:?}");
    for run in columns {
        assert!(
            light_pixels(picture, run) > 0,
            "the text at {run:?} is white, not the ground the other pass laid down"
        );
    }
}

#[test]
fn a_page_draws_the_same_picture_whatever_its_map_states_beyond_it() {
    // A page's picture is a fact about the characters it draws. A map that states a thousand
    // characters the page never shows cannot change which face the page's own characters are drawn
    // in, so the two files draw one picture — the face is chosen per character, never by what the
    // map as a whole states.
    let directory = scratch();
    let plain = build::pdf_mixed_script_composite();
    let wide = build::pdf_mixed_script_composite_with_a_wide_map();
    assert_ne!(plain, wide, "the two files state different maps");
    let page = write(directory.path(), "plain.pdf", &plain);
    let narrow = write(directory.path(), "wide.pdf", &wide);
    let held = Faces::of(vec![
        Builder::new("Fixture Latin")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build(),
        Builder::new("Fixture Han")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 1000, &SQUARE_OUTLINE)
            .map('\u{4E2D}', 2)
            .build(),
    ]);
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&page, "plain.pdf", &held)
    else {
        panic!("the file renders");
    };
    let Rendered::Pages {
        pages: other,
        unsupported: also,
        ..
    } = render(&narrow, "wide.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty() && also.is_empty());
    assert_eq!(
        pages[0].picture.as_ref().expect("a picture").rgba,
        other[0].picture.as_ref().expect("a picture").rgba,
        "the map states what the page does not draw, and the picture does not change"
    );
}

#[test]
fn a_pdf_the_engine_wrote_names_nothing_undrawn_for_the_text_it_drew() {
    // The answer is a fact about the face that drew the glyph, and a PDF this engine writes embeds
    // every face it drew with. So a character of such a file is never named as one nothing drew —
    // under the carried set, under the machine's, and under a set that can draw none of it: the
    // file's own program drew the text, and a set that could not draw a character of it must not make
    // the answer say the file did not. The file's composite fonts are named after the face they
    // carry, and the crate's own face is `NotoSans-Regular`: a name a renderer reads as a standard
    // family's word, which is exactly the case the name rewrite exists for.
    let directory = scratch();
    let input = write(
        directory.path(),
        "input.pdf",
        &(documents::BASIC_PDF.build)(),
    );
    // A face that places nothing the files draw: if the embedded programs were not recognised as the
    // file's own, every character would be resolved in this one and named undrawn.
    let blank = Faces::of(vec![
        Builder::new("Fixture Blank")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .build(),
    ]);
    for (label, text) in [
        ("latin", "Draft report"),
        ("arabic", "مرحبا بالعالم"),
        ("indic", "नमस्ते दुनिया"),
    ] {
        let outcome = execute(&Request {
            operation: "pdf_text".to_string(),
            values: serde_json::json!({ "input": input.to_string_lossy(), "text": text })
                .as_object()
                .expect("an object")
                .clone(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: label.to_string(),
            },
        });
        assert_eq!(outcome.failure, None, "{label}: {outcome:?}");
        let path = outcome.outputs.first().expect("one file").clone();
        for (set, named) in [
            (Faces::carried(), "the carried set"),
            (Faces::system(), "the machine's set"),
            (&blank, "a set that draws none of it"),
        ] {
            let Rendered::Pages { unsupported, .. } = render(&path, &format!("{label}.pdf"), set)
            else {
                panic!("{label}: the written file renders")
            };
            assert!(
                unsupported.is_empty(),
                "{label}: {named} named {unsupported:?} undrawn of text the file drew: {text:?}"
            );
        }
    }
}

#[test]
fn a_composite_face_the_set_does_not_hold_is_drawn_in_the_face_that_covers_its_characters() {
    // The file names a composite face and states no character collection, but its own map says which
    // characters its codes stand for: a face covering them draws the text, and the answer names the
    // substitution. A set holding no such face names the character rather than drawing the renderer's
    // fallback letters in its place.
    let directory = scratch();
    let path = write(
        directory.path(),
        "cjk.pdf",
        &build::pdf_object_stream_composite_font(),
    );
    let mut builder = Builder::new("Fixture Han").glyph(1, 250, &[]);
    builder = builder
        .map(' ', 1)
        .glyph(2, 1000, &SQUARE_OUTLINE)
        .map('\u{4E2D}', 2);
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "cjk.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the character is drawn"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("NotoSansCJKsc-Regular") && note.contains("Fixture Han")),
        "the face the file names and the face that drew it are both stated: {notes:?}"
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "cjk.pdf", faces())
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E2D}".to_string()],
        "a character no face draws is named, from the file's own map"
    );
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "and the page draws the missing-glyph box of the face the choice reached"
    );
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        pages[0].notes.contains(&boxed),
        "the page states the box it drew: {:?}",
        pages[0].notes
    );
}

#[test]
fn a_map_that_states_no_character_for_the_codes_is_named() {
    // A composite font whose `/ToUnicode` map states no character for the code the page draws names
    // nothing per character — there is no character to name — and silence would read as a page that
    // is fine when the page is boxes.
    let directory = scratch();
    let path = write(
        directory.path(),
        "silent-map.pdf",
        &build::pdf_map_that_states_no_character_for_its_codes(),
    );
    let Rendered::Pages {
        notes,
        pages,
        unsupported,
        ..
    } = render(&path, "silent-map.pdf", faces())
    else {
        panic!("the file renders");
    };
    assert!(
        notes
            .iter()
            .any(|note| note.contains("SongtiSC-Regular") && note.contains("character map")),
        "the map that states no character for the codes is named: {notes:?}"
    );
    // The picture the note explains: the file's map states no character, so its code is a glyph id of
    // a face this set does not hold, and the page shows the fallback's box rather than the character.
    // A page that drew nothing at all would make the note the only evidence of the text.
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the page shows the box the map leaves it, which is what the note explains"
    );
    assert!(
        unsupported.is_empty(),
        "the file states no character for the code, so there is none to name: {unsupported:?}"
    );
}

#[test]
fn an_embedded_face_that_drew_its_characters_names_nothing_of_them() {
    // A character is named when the face that was asked to draw it drew nothing, never because
    // another font of the same file could not be drawn: the file's own program drew its glyph, so
    // nothing of its text is named, while the face nothing holds names its own character.
    let directory = scratch();
    let path = write(
        directory.path(),
        "embedded-and-absent.pdf",
        &build::pdf_embedded_face_beside_one_nothing_draws(),
    );
    // A set that holds neither face: the embedded program is the file's own, and the other font's
    // character is one nothing draws.
    let empty = Faces::of(vec![build::drawing_face("Nothing", "e")]);
    let Rendered::Pages {
        unsupported, notes, ..
    } = render(&path, "embedded-and-absent.pdf", &empty)
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E03}".to_string()],
        "the character nothing drew, and not the one the file's own program drew: {notes:?}"
    );
}

#[test]
fn a_composite_font_named_after_a_standard_face_is_drawn_one_character_at_a_time() {
    // A composite font is never one of the fourteen, whatever its name resembles: the file states a
    // font of its own, its own map says what its codes stand for, and each character is resolved on
    // its own. A reader that took the name for a standard face would draw the page in the renderer's
    // own face and name nothing, and the Han character would be drawn as a letter the file never
    // held.
    let directory = scratch();
    let path = write(
        directory.path(),
        "standard-named.pdf",
        &build::pdf_standard_named_composite(),
    );
    let latin = Builder::new("Fixture Latin")
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 600, &SQUARE_OUTLINE)
        .map('A', 2)
        .build();
    let held = Faces::of(vec![latin]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "standard-named.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E2D}".to_string()],
        "the letter is drawn and the Han character is named: {notes:?}"
    );
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the letter is drawn"
    );
}

#[test]
fn a_named_face_that_cannot_draw_a_character_falls_through_to_the_face_that_can() {
    // A composite font's characters are resolved by the one face order, so a face the file names
    // that the set holds but which cannot draw a character does not end the walk: the machine's face
    // for that character draws it, exactly as it would for the same character in an OOXML document.
    // The control is the same set without the Han face: the letter is still drawn and the Han
    // character is named, which is what proves the character was not drawn in the named face.
    let directory = scratch();
    let path = write(
        directory.path(),
        "mixed.pdf",
        &build::pdf_mixed_script_composite(),
    );
    let latin = Builder::new("FixtureMixed")
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 600, &SQUARE_OUTLINE)
        .map('A', 2)
        .build();
    let han = Builder::new("Fixture Han")
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 1000, &SQUARE_OUTLINE)
        .map('\u{4E2D}', 2)
        .build();
    let both = Faces::of(vec![latin, han]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "mixed.pdf", &both)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "both characters are drawn: {notes:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("Fixture Han")),
        "the face that drew the character the named one could not is named: {notes:?}"
    );
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the page draws its text"
    );
    let only_named = Faces::of(vec![
        Builder::new("FixtureMixed")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 600, &SQUARE_OUTLINE)
            .map('A', 2)
            .build(),
    ]);
    let Rendered::Pages { unsupported, .. } = render(&path, "mixed.pdf", &only_named) else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E2D}".to_string()],
        "a character no face in the set draws is named"
    );
}

#[test]
fn a_character_the_files_own_program_drew_as_nothing_is_named() {
    // The file's own program drew one code as its own glyph and had no glyph for the other, so the
    // first character is not named and the second — the one the program drew nothing for — is. A
    // file is not excused by embedding a program: what it drew is a fact about the glyph.
    let directory = scratch();
    let path = write(
        directory.path(),
        "embedded-nothing.pdf",
        &build::pdf_embedded_face_drawing_nothing_for_one_code(),
    );
    let Rendered::Pages {
        pages,
        unsupported,
        notes,
        ..
    } = render(&path, "embedded-nothing.pdf", faces())
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E2D}".to_string()],
        "the character the program drew nothing for, and not the one it drew: {notes:?}"
    );
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the glyph the program drew is drawn"
    );
}

#[test]
fn a_map_of_thousands_of_characters_is_drawn() {
    // A map of nine thousand characters is nine thousand codes the page draws, and every one of them
    // is drawn: the survey's bound is spent on codes, the plan picks a face for each, and the pass
    // states one glyph per index — so a map far larger than a page's text is still one picture.
    let directory = scratch();
    let path = write(
        directory.path(),
        "many.pdf",
        &build::pdf_map_of_many_characters(),
    );
    let mut builder = Builder::new("Fixture Many").glyph(1, 250, &[]).map(' ', 1);
    builder = builder.glyph(2, 500, &SQUARE_OUTLINE);
    for code in build::MANY_CHARACTERS {
        builder = builder.map(char::from_u32(code).expect("a Han character"), 2);
    }
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages {
        pages,
        unsupported,
        notes,
        ..
    } = render(&path, "many.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(
        unsupported.is_empty(),
        "every character is drawn: {notes:?}"
    );
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the page draws its text"
    );
    // A set that draws none of them names them all, and the list is capped like every other: the
    // page is an answer rather than a crash, however many characters its map states.
    let Rendered::Pages {
        unsupported, notes, ..
    } = render(&path, "many.pdf", faces())
    else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported.len(),
        vocabulary().render.report_names_max,
        "the names are capped: {unsupported:?}"
    );
    let beyond = build::MANY_CHARACTERS.clone().count() - vocabulary().render.report_names_max;
    let counted = vocabulary().marks.format(
        "render_unsupported_more",
        &[("count", &beyond.to_string()), ("s", "s")],
    );
    assert!(
        notes.iter().any(|note| note == &counted),
        "the rest are counted in a sentence: {notes:?}"
    );
}

#[test]
fn a_map_stating_its_latin_before_its_chinese_draws_the_chinese() {
    // A real file's map is written in CID order — its Latin labels first, then its Han characters —
    // and a reader that took the first entries for the page's text would draw the labels in a Latin
    // face and name every Han character the page draws undrawable. Each character the page draws is
    // resolved on its own, whatever order the map states them in.
    let directory = scratch();
    let path = write(
        directory.path(),
        "real-cjk.pdf",
        &build::pdf_map_stating_its_latin_before_its_chinese(),
    );
    // A face that draws the map's Han characters and the two labels the page also shows, so the run
    // with a Han face names nothing at all.
    let mut builder = Builder::new("Fixture Han").glyph(1, 250, &[]);
    for (at, character) in ['\u{4E01}', '\u{4E02}', '\u{4E03}', '!', '"']
        .into_iter()
        .enumerate()
    {
        let id = u16::try_from(at).expect("a glyph id") + 2;
        builder = builder.glyph(id, 1000, &SQUARE_OUTLINE).map(character, id);
    }
    let held = Faces::of(vec![builder.build()]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "real-cjk.pdf", &held)
    else {
        panic!("the file renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert!(
        ink(pages[0].picture.as_ref().expect("a picture")).is_some(),
        "the Chinese text is drawn"
    );
    assert!(
        notes.iter().any(|note| note.contains("Fixture Han")),
        "the face that drew it is named: {notes:?}"
    );
    // A set holding no Han face names the characters the page drew of that script, and nothing else:
    // the two labels the page also shows are placed by the carried face that holds them, and the 298
    // Han characters the page never shows are not the document's undrawn text.
    let Rendered::Pages { unsupported, .. } = render(&path, "real-cjk.pdf", faces()) else {
        panic!("the file renders");
    };
    assert_eq!(
        unsupported,
        ["\u{4E01}", "\u{4E02}"],
        "the characters the page drew and no face draws, and no others"
    );
}

#[test]
fn two_sets_draw_two_pictures_and_each_names_the_faces_it_drew() {
    // A document naming no face is asked for the stated default, and the stated default is a family
    // like any other: a set holding it draws the document in it, and a set that does not draws it in
    // the family's counterpart. Two sets, two pictures, and each answer names the faces it used.
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r"<w:p><w:r><w:t>Hello world</w:t></w:r></w:p>",
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
        r"</w:body></w:document>",
    );
    let path = write(
        directory.path(),
        "two-sets.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let mut builder = Builder::new("Times New Roman")
        .glyph(1, 250, &[])
        .map(' ', 1);
    for (number, character) in "Helowrd".chars().enumerate() {
        let id = u16::try_from(number).expect("a glyph id") + 2;
        builder = builder.glyph(id, 900, &SQUARE_OUTLINE).map(character, id);
    }
    let stated = Faces::of(vec![builder.build()]);
    let carried = render(&path, "two-sets.docx", faces());
    let drawn = render(&path, "two-sets.docx", &stated);
    let faces_of = |rendered: &Rendered| match rendered {
        Rendered::Pages { pages, .. } => pages[0].faces.clone(),
        Rendered::Refused(failure) => panic!("refused {}: {}", failure.class, failure.reason),
    };
    assert_eq!(faces_of(&carried), ["Liberation Serif"]);
    assert_eq!(faces_of(&drawn), ["Times New Roman"]);
    let picture = |rendered: &Rendered| match rendered {
        Rendered::Pages { pages, .. } => pages[0]
            .picture
            .as_ref()
            .expect("the page is drawn")
            .rgba
            .clone(),
        Rendered::Refused(_) => panic!("the document renders"),
    };
    assert_ne!(
        picture(&carried),
        picture(&drawn),
        "two sets draw two pictures"
    );
    // Neither picture is blank, so the difference is the faces' own shapes rather than one of them
    // drawing nothing: a blank page would satisfy `assert_ne!` and prove the opposite.
    let ink_of = |rendered: &Rendered| match rendered {
        Rendered::Pages { pages, .. } => {
            ink_size(pages[0].picture.as_ref().expect("the page is drawn"))
        }
        Rendered::Refused(_) => panic!("the document renders"),
    };
    for (label, size) in [("carried", ink_of(&carried)), ("stated", ink_of(&drawn))] {
        assert!(
            size.0 > 20 && size.1 > 4,
            "the {label} set draws ink: {size:?}"
        );
    }
}

#[test]
fn two_scripts_draw_two_pictures_because_each_draws_its_own() {
    // Two pages of the same size, each drawn by the face its own package embeds: the pictures differ
    // in their ink, and the answer says which face drew each one — two different faces drawing two
    // different scripts is the reason the pictures differ, and it is what a reader of either sees.
    let directory = scratch();
    let (chinese, chinese_faces) = word_render(directory.path(), "chinese.docx");
    let (thai, thai_faces) = word_render(directory.path(), "thai.docx");
    assert_eq!(
        chinese_faces,
        ["Fixture Han"],
        "the Chinese page is drawn in the face its package embeds"
    );
    assert_eq!(
        thai_faces,
        ["Fixture Thai"],
        "the Thai page is drawn in the face its package embeds"
    );
    assert_ne!(
        chinese_faces, thai_faces,
        "the two pages are drawn in two faces, not one"
    );
    let (chinese_size, thai_size) = (ink_size(&chinese), ink_size(&thai));
    assert!(
        chinese_size.0 > 20 && thai_size.0 > 20,
        "both pages carry ink: {chinese_size:?} and {thai_size:?}"
    );
    // The faces' own shapes, not the amount of text: the Chinese face draws solid squares that tile
    // a line, the Thai one narrow bars spaced an advance apart, so the ink's share of its box tells
    // which face drew which page even where both pages hold as much text.
    let (chinese_share, thai_share) = (first_line_share(&chinese), first_line_share(&thai));
    assert!(
        chinese_share > 3.0 * thai_share,
        "each page is drawn in its own face's shape: {chinese_share} against {thai_share}"
    );
}

#[test]
fn more_characters_than_one_report_names_are_counted_in_the_notes() {
    // A document holding more characters than a face can draw than the answer names is answered with
    // the first ones and a note stating the rest: a sentence about characters is a note, never an
    // entry in the list of characters, and the sentence states its own plural.
    let directory = scratch();
    let text = "\u{6771}\u{4E2D}\u{897F}\u{5357}\u{5317}\u{4E0A}\u{4E0B}\u{5DE6}\u{53F3}\u{5927}";
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r"<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        text
    );
    let path = write(
        directory.path(),
        "many-undrawable.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let Rendered::Pages {
        unsupported, notes, ..
    } = render(&path, "many-undrawable.docx", faces())
    else {
        panic!("the document renders");
    };
    let max = vocabulary().render.report_names_max;
    assert_eq!(unsupported.len(), max, "the list is the bound's own length");
    assert!(
        unsupported
            .iter()
            .all(|character| character.chars().count() == 1),
        "every entry is a character: {unsupported:?}"
    );
    let rest = text.chars().count() - max;
    let counted = vocabulary().marks.format(
        "render_unsupported_more",
        &[("count", &rest.to_string()), ("s", "s")],
    );
    assert!(
        notes.contains(&counted),
        "the note states the rest, with its plural: {notes:?}"
    );
    assert!(
        !notes.iter().any(|note| note.contains("{s}")),
        "no sentence prints a placeholder: {notes:?}"
    );
}

#[test]
fn more_faces_than_one_report_names_are_counted_in_the_notes() {
    // The same bound on a file's list of faces: a PDF naming ten faces it embeds no program for is
    // answered with the first ones and one line stating the rest.
    let directory = scratch();
    let path = write(
        directory.path(),
        "many-faces.pdf",
        &build::pdf_many_simple_faces(),
    );
    let Rendered::Pages { notes, .. } = render(&path, "many-faces.pdf", faces()) else {
        panic!("the file renders");
    };
    let max = vocabulary().render.report_names_max;
    let named = notes
        .iter()
        .filter(|note| note.contains("embeds no program"))
        .count();
    assert_eq!(named, max, "the list is the bound's own length: {notes:?}");
    let rest = 10 - max;
    let counted = vocabulary().marks.format(
        "render_faces_more",
        &[("count", &rest.to_string()), ("s", "s")],
    );
    assert!(notes.contains(&counted), "{notes:?}");
    assert!(
        !notes.iter().any(|note| note.contains("{s}")),
        "no sentence prints a placeholder: {notes:?}"
    );
}

#[test]
fn a_created_deck_is_drawn_in_the_face_its_theme_names() {
    // A deck states which face its text is drawn in once — in its theme, its master's text styles and
    // its default text style — and its runs name none. The theme's minor Latin face is the deck's
    // body default, so the page is drawn in that family's counterpart and says nothing about it.
    let directory = scratch();
    let request = Request {
        operation: "create".to_string(),
        values: serde_json::json!({
            "format": "pptx",
            "size": "widescreen",
            "content": [
                { "type": "heading", "level": 1, "text": "Deck title" },
                { "type": "paragraph", "text": "Body text" },
            ]
        })
        .as_object()
        .expect("a request object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "deck".to_string(),
        },
    };
    let path = execute(&request).outputs.first().expect("one file").clone();
    let Rendered::Pages { pages, notes, .. } = render(&path, "deck.pptx", faces()) else {
        panic!("the deck renders");
    };
    // The theme's minor Latin face is Calibri, whose counterpart is Carlito: the page is drawn in it
    // at the same advances and the answer names no substitution, because a counterpart is none.
    let substituted =
        sentence(vocabulary().marks.get("render_face_substituted")).expect("a mark's own sentence");
    assert!(
        !notes.iter().any(|note| substituted.is_match(note)),
        "a counterpart is not a substitution: {notes:?}"
    );
    assert_eq!(
        pages[0].faces,
        ["Carlito"],
        "the counterpart draws the page"
    );
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("Body text")),
        "the body is drawn: {lines:?}"
    );
}

#[test]
fn a_held_family_with_no_glyphs_for_a_script_names_the_face_that_drew_it() {
    // The run names a family the set holds, and that family has no Devanagari glyphs: the page says
    // which face drew the script's text.
    let directory = scratch();
    let document = documents::DOCX_SCRIPT_FACE;
    let path = write(directory.path(), document.name, &(document.build)());
    let Rendered::Pages { pages, .. } = render(&path, document.name, faces()) else {
        panic!("the document renders");
    };
    let pattern =
        sentence(vocabulary().marks.get("render_face_script")).expect("a mark's own sentence");
    let notes: Vec<&String> = pages.iter().flat_map(|page| &page.notes).collect();
    assert!(
        notes.iter().any(|note| pattern.is_match(note)),
        "the page says which face drew the script: {notes:?}"
    );
}

#[test]
fn ordinary_latin_text_is_drawn_in_one_family() {
    // The carried set is the same on every machine, so this answer is exact: a line of ordinary Latin
    // is drawn in the crate's own face and nothing on it is left undrawn. It is the machine's set that
    // is asked below, and only for the one thing a machine can change.
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r"<w:p><w:r><w:t>first (a) 42% done</w:t></w:r></w:p>",
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
        r"</w:body></w:document>",
    );
    let path = write(
        directory.path(),
        "latin.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "latin.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert_eq!(
        pages[0].faces,
        ["Liberation Serif"],
        "one family draws the whole line"
    );
}

#[test]
fn the_machine_set_draws_latin_in_no_hidden_face() {
    // The one test here whose answer depends on what this machine installs. The font layer ranks a
    // hidden `.`-named face last and resolves a Common-script unit's script from its neighbours, so
    // where a real face draws the line the answer names no hidden one. A machine holding no face for
    // the line has nothing to say about that, and says nothing — it does not fail, and it does not
    // quietly pass a claim it never checked.
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r"<w:p><w:r><w:t>first (a) 42% done</w:t></w:r></w:p>",
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
        r"</w:body></w:document>",
    );
    let path = write(
        directory.path(),
        "latin-system.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "latin-system.docx", Faces::system())
    else {
        panic!("the document renders");
    };
    let drawn = &pages[0].faces;
    assert!(
        drawn.iter().all(|family| !family.starts_with('.')),
        "every family is a real one, not a hidden face: {drawn:?}"
    );
    if unsupported.is_empty() {
        assert!(
            !drawn.is_empty(),
            "a line no face refused is drawn in some family"
        );
    }
}

/// A slide added to a deck is drawn as the deck's layout says. The title of a layout that styles its
/// title but frames no placeholder takes the engine's frame and the layout's own 30 pt, not the
/// 28 pt the engine states only where neither the layout nor its master states any typography.
#[test]
fn a_slide_added_to_a_deck_is_drawn_at_the_layout_s_own_size() {
    let directory = scratch();
    let input = write(
        directory.path(),
        "layout-deck.pptx",
        &build::pptx_layout_deck(),
    );
    let out = directory.path().join("out");
    std::fs::create_dir(&out).expect("an output directory");
    let values = serde_json::json!({
        "input": input,
        "edits": [{
            "op": "add_slide",
            "after": 1,
            "layout": "Unframed Title",
            "title": "Styled by the layout",
        }],
    });
    let request = Request {
        operation: "pptx_edit".to_owned(),
        values: values.as_object().expect("an object").clone(),
        destination: Destination {
            directory: out.clone(),
            base_name: "layout-deck".to_owned(),
        },
    };
    assert!(execute(&request).failure.is_none(), "the slide is added");
    let (_, rendered) = pages(&out.join("layout-deck.pptx"), "layout-deck.pptx");
    let title = rendered[1]
        .lines
        .iter()
        .find(|line| line.text == "Styled by the layout")
        .expect("the added slide's title is drawn");
    assert!(
        (title.size_pt - 30.0).abs() < 0.01,
        "the title is drawn at the layout's 30 pt, not the engine's 28: {}",
        title.size_pt
    );
}

/// A package is drawn by its namespaces, never by the prefixes that spell them: the body, the deck
/// and the workbook with every prefix renamed each draw their conventional twin's page, and so does
/// the body spelled with no prefix at all or in the strict spelling.
///
/// Each twin is first shown to differ from the document it was built from. The builder answers a
/// part it does not recognise with that part's own bytes, so a twin that stopped being re-prefixed
/// would still be a package this test compares — with itself — and its pages would agree for a
/// reason that proves nothing.
#[test]
fn a_package_draws_the_same_page_whatever_prefix_it_binds() {
    let directory = scratch();
    let mut drawn: std::collections::HashMap<&str, Vec<RenderedPage>> =
        std::collections::HashMap::new();
    for (conventional, twin) in [
        (
            documents::DOCX_PREFIX_CONVENTIONAL,
            documents::DOCX_PREFIX_RENAMED,
        ),
        (
            documents::DOCX_PREFIX_CONVENTIONAL,
            documents::DOCX_PREFIX_DEFAULT,
        ),
        (
            documents::DOCX_PREFIX_CONVENTIONAL,
            documents::DOCX_PREFIX_STRICT,
        ),
        (documents::BASIC_PPTX, documents::PPTX_PREFIX_RENAMED),
        (documents::BASIC_XLSX, documents::XLSX_PREFIX_RENAMED),
    ] {
        assert!(
            (twin.build)() != (conventional.build)(),
            "{} is the bytes of {}: a twin is that document re-prefixed, so a twin spelled the \
             same proves nothing",
            twin.name,
            conventional.name
        );
        let conventional_pages = drawn
            .entry(conventional.name)
            .or_insert_with(|| rendered(&directory, conventional.name));
        assert_same_pages(
            conventional_pages,
            &rendered(&directory, twin.name),
            twin.name,
        );
    }
}

#[test]
fn an_unknown_namespace_does_not_hide_the_page() {
    // Content the engine does not recognise is carried, not a reason to lose the page beside it.
    let directory = scratch();
    let conventional = rendered(&directory, documents::DOCX_PREFIX_CONVENTIONAL.name);
    assert_same_pages(
        &conventional,
        &rendered(&directory, documents::DOCX_FOREIGN_NAMESPACE.name),
        documents::DOCX_FOREIGN_NAMESPACE.name,
    );
}

#[test]
fn an_unknown_namespace_in_a_slide_or_a_sheet_does_not_change_the_page() {
    // The same content in a namespace the engine does not know: the deck draws its conventional
    // twin's pages, and so does the workbook.
    let directory = scratch();
    for (conventional, foreign) in [
        (documents::BASIC_PPTX, documents::PPTX_FOREIGN_NAMESPACE),
        (documents::BASIC_XLSX, documents::XLSX_FOREIGN_NAMESPACE),
    ] {
        assert_same_pages(
            &rendered(&directory, conventional.name),
            &rendered(&directory, foreign.name),
            foreign.name,
        );
    }
}

#[test]
fn a_part_cut_short_is_named_by_the_reading_and_the_page() {
    // The rule stated once in `support::xml_cut_short`, held to both halves on the same bytes: what
    // a cut part states is delivered, and the reading and the page view name the loss with the part.
    let directory = scratch();
    for (name, part) in [
        (documents::DOCX_BODY_UNCLOSED.name, "word/document.xml"),
        (documents::PPTX_CUT_SLIDE.name, "ppt/slides/slide1.xml"),
        (documents::XLSX_CUT_SHEET.name, "xl/worksheets/sheet1.xml"),
        (
            documents::XLSX_CUT_SHEET_ROOT.name,
            "xl/worksheets/sheet1.xml",
        ),
        (documents::XLSX_CUT_STYLES.name, "xl/styles.xml"),
        (
            documents::XLSX_CUT_SHARED_STRINGS.name,
            "xl/sharedStrings.xml",
        ),
        (
            documents::PPTX_CUT_RELS_ROOT.name,
            "ppt/_rels/presentation.xml.rels",
        ),
        (documents::CUT_WORKBOOK_XLSX.name, "xl/workbook.xml"),
        (documents::XLSX_STYLES_ROOT_CUT.name, "xl/styles.xml"),
        (
            documents::XLSX_SHARED_STRINGS_ROOT_CUT.name,
            "xl/sharedStrings.xml",
        ),
        (documents::XLSX_COMMENTS_CUT.name, "xl/comments1.xml"),
        (
            documents::XLSX_THREADED_COMMENTS_CUT.name,
            "xl/threadedComments/threadedComment1.xml",
        ),
        (
            documents::PPTX_COMMENTS_CUT.name,
            "ppt/comments/comment1.xml",
        ),
        (documents::PPTX_DIAGRAM_CUT.name, "ppt/diagrams/data1.xml"),
        (
            documents::PPTX_DIAGRAM_DRAWING_CUT.name,
            "ppt/diagrams/drawing1.xml",
        ),
    ] {
        let document = documents::document(name).expect("a corpus document");
        let path = write(directory.path(), name, &(document.build)());
        let line = vocabulary().marks.format("part_cut", &[("name", part)]);
        let (reports, _, _) = render_parts(&directory, name);
        assert!(reports.contains(&line), "{name}: {reports:?}");
        assert!(
            reading_notes(&path, name, directory.path()).contains(&line),
            "{name}: the reading names the same cut"
        );
    }
}

#[test]
fn a_body_cut_before_its_root_is_named_by_the_reading_and_refused_by_the_page() {
    // The body states nothing, so it has no page: the reading delivers what the document's other
    // parts state and names the cut with the part, and the page view refuses the document with the
    // same sentence.
    let directory = scratch();
    let document = documents::DOCX_CUT_BODY_ROOT;
    let path = write(directory.path(), document.name, &(document.build)());
    let line = vocabulary()
        .marks
        .format("part_cut", &[("name", "word/document.xml")]);
    assert!(
        reading_notes(&path, document.name, directory.path()).contains(&line),
        "the reading names the cut"
    );
    assert_eq!(refusal(&path, document.name), ("usage".to_owned(), line));
}

#[test]
fn a_workbook_part_cut_before_its_root_is_declined_whole_by_both_halves() {
    // Every sheet comes from the element that never opened, so the file is declined whole — and
    // both halves state the loss with the part and the reason rather than a generic sentence.
    let directory = scratch();
    let document = documents::XLSX_CUT_WORKBOOK_ROOT;
    let path = write(directory.path(), document.name, &(document.build)());
    let line = vocabulary()
        .marks
        .format("part_cut", &[("name", "xl/workbook.xml")]);
    let Reading::Unreadable { reason } =
        document_engine::reading::read(&path, document.name, directory.path())
    else {
        panic!("a workbook part that names no sheet is declined whole");
    };
    assert_eq!(reason, line);
    assert_eq!(refusal(&path, document.name), ("usage".to_owned(), line));
}

#[test]
fn a_chart_relationship_fault_is_named_by_both_halves() {
    let directory = scratch();
    let document = documents::DOCX_CHART_RELS_MALFORMED;
    let path = write(directory.path(), document.name, &(document.build)());
    let (reports, _, _) = render_parts(&directory, document.name);
    let notes = reading_notes(&path, document.name, directory.path());
    let line = notes
        .iter()
        .find(|line| {
            line.contains("word/charts/_rels/chart1.xml.rels") && line.contains("not readable XML")
        })
        .unwrap_or_else(|| panic!("the reading names the relationship list: {notes:?}"));
    assert!(
        reports.contains(line),
        "the page view names the same part and fault: {reports:?}"
    );
}

#[test]
fn a_deck_whose_relationship_list_states_no_entry_delivers_its_slides() {
    // The list is cut inside its root start tag, so it names no slide at all: the conventionally
    // numbered slide parts are the order, and both halves deliver the deck whose list is whole
    // rather than one half drawing nothing.
    let directory = scratch();
    let cut = documents::PPTX_CUT_RELS_ROOT;
    let whole = documents::BASIC_PPTX;
    let cut_path = write(directory.path(), cut.name, &(cut.build)());
    let whole_path = write(directory.path(), whole.name, &(whole.build)());
    let (_, cut_pages) = pages(&cut_path, cut.name);
    let (_, whole_pages) = pages(&whole_path, whole.name);
    assert_same_pages(&cut_pages, &whole_pages, cut.name);
    assert_eq!(
        reading_text(&cut_path, cut.name, directory.path()),
        reading_text(&whole_path, whole.name, directory.path()),
    );
}

#[test]
fn a_body_in_no_namespace_draws_no_page_and_the_render_says_so() {
    // The two halves agree that nothing in the part is recognised: the reading states no words, and
    // the render answers the sentence a document with no page answers.
    let directory = scratch();
    let document =
        documents::document(documents::DOCX_NO_NAMESPACE.name).expect("a corpus document");
    let path = write(directory.path(), document.name, &(document.build)());
    assert_eq!(
        reading_text(&path, document.name, directory.path()),
        "",
        "the reading recognises nothing in the part"
    );
    let (class, reason) = refusal(&path, document.name);
    assert_eq!(class, "usage");
    assert_eq!(reason, vocabulary().marks.get("render_no_pages"));
}

#[test]
fn an_undeclared_prefix_is_not_drawn() {
    // The paragraph under a prefix the part never binds and the bare `<p>` beside it are content the
    // page view does not recognise, so only the `w:` paragraph reaches the page.
    let directory = scratch();
    let name = documents::DOCX_NO_NAMESPACE_PARAGRAPH.name;
    let document = documents::document(name).expect("a corpus document");
    let path = write(directory.path(), name, &(document.build)());
    let (_, pages) = pages(&path, name);
    let drawn: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(drawn, ["kept"], "only the recognised paragraph");
}

#[test]
fn a_malformed_shared_string_table_is_named_and_the_page_is_drawn() {
    // A part the page view cannot read is named with its fault rather than passed off as absent, and
    // the sheet is drawn with the values it does have — the answer the reading of the same workbook
    // gives.
    let directory = scratch();
    let name = documents::XLSX_MALFORMED_SHARED_STRINGS.name;
    let (reports, _, _) = render_parts(&directory, name);
    assert!(
        reports
            .iter()
            .any(|line| line.contains("xl/sharedStrings.xml") && line.contains("not readable XML")),
        "{reports:?}"
    );
    let document = documents::document(name).expect("a corpus document");
    let path = write(directory.path(), name, &(document.build)());
    let (_, pages) = pages(&path, name);
    assert!(
        pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .any(|line| line.text.contains("kept")),
        "the sheet's own cell is drawn"
    );
}

#[test]
fn a_cut_relationship_list_draws_the_sheet_it_reached_and_names_the_loss() {
    // The list stops inside its last tag, after the entry naming the sheet at a part no conventional
    // name reaches: the page view resolves that entry and draws the sheet, and names the part with
    // the loss — the same bytes answered the same way by the reading.
    let directory = scratch();
    let name = documents::CUT_RELATIONSHIPS_XLSX.name;
    let (reports, _, _) = render_parts(&directory, name);
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "xl/_rels/workbook.xml.rels")]);
    assert!(reports.contains(&cut), "{reports:?}");
    let document = documents::document(name).expect("a corpus document");
    let path = write(directory.path(), name, &(document.build)());
    let (_, pages) = pages(&path, name);
    assert!(
        pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .any(|line| line.text.contains("Kept")),
        "the sheet the list named before the cut is drawn"
    );
}

#[test]
fn a_cut_relationship_list_in_a_deck_draws_its_slide_and_names_the_loss() {
    // The deck's own list stops inside its last tag, after the entry naming its master: the layout
    // the master lists is resolved from what the list states, the slide draws as the whole deck's
    // does, and the part is named with the loss — the same bytes answered the same way by the
    // reading.
    let directory = scratch();
    let cut = rendered(&directory, documents::PPTX_CUT_RELATIONSHIPS.name);
    assert_same_pages(
        &rendered(&directory, documents::BASIC_PPTX.name),
        &cut,
        documents::PPTX_CUT_RELATIONSHIPS.name,
    );
    let named = vocabulary()
        .marks
        .format("part_cut", &[("name", "ppt/_rels/presentation.xml.rels")]);
    let (reports, _, _) = render_parts(&directory, documents::PPTX_CUT_RELATIONSHIPS.name);
    assert!(reports.contains(&named), "{reports:?}");
}

#[test]
fn a_malformed_part_is_refused_with_its_name_and_fault() {
    let directory = scratch();
    let document =
        documents::document(documents::DOCX_MALFORMED_PART.name).expect("a corpus document");
    let path = write(directory.path(), document.name, &(document.build)());
    let (class, reason) = refusal(&path, document.name);
    assert_eq!(class, "usage");
    assert!(reason.contains("word/document.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

#[test]
fn a_declaration_the_page_view_cannot_decode_is_refused_with_its_name_and_fault() {
    // The same part the reading refuses is refused here with the same name and fault: a scope the
    // page view cannot resolve is no scope to draw a name in.
    let directory = scratch();
    let document = documents::DOCX_UNDECODABLE_DECLARATION;
    let path = write(directory.path(), document.name, &(document.build)());
    let (class, reason) = refusal(&path, document.name);
    assert_eq!(class, "usage");
    assert!(reason.contains("word/document.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

/// Render one corpus document, asserting a report line names `part` and the fault a malformed part
/// states.
fn assert_render_names_part(document: &str, part: &str) {
    let directory = scratch();
    let (reports, _, _) = render_parts(&directory, document);
    assert!(
        reports
            .iter()
            .any(|line| line.contains(part) && line.contains("not readable XML")),
        "{document}: no report line names {part} and its fault: {reports:?}"
    );
}

#[test]
fn a_malformed_slide_is_named_with_its_part_and_fault() {
    assert_render_names_part("malformed-slide.pptx", "ppt/slides/slide1.xml");
}

#[test]
fn a_malformed_sheet_is_named_with_its_part_and_fault() {
    assert_render_names_part("malformed-sheet.xlsx", "xl/worksheets/sheet1.xml");
}

#[test]
fn a_malformed_workbook_is_refused_with_its_name_and_fault() {
    let directory = scratch();
    let document = documents::XLSX_MALFORMED_WORKBOOK;
    let path = write(directory.path(), document.name, &(document.build)());
    let (class, reason) = refusal(&path, document.name);
    assert_eq!(class, "usage");
    assert!(reason.contains("xl/workbook.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

// ── the cost of choosing a face ──────────────────────────────────────────────────────────────

#[test]
fn a_long_paragraph_is_not_drawn_undrawn_by_its_own_measurements() {
    // A Chinese paragraph is one word with a break at every character, and fitting it into the column
    // measures the text: the page chooses each unit's face once, so the measures a line's breaking
    // takes ask nothing. The page's face-choice bound is therefore not spent by the measuring, and a
    // page of Chinese still draws every character it drew before the bound was spent where the face
    // is chosen.
    let text: String = "中华人民共和国成立了这是一个很长的中文段落用于测试断行".repeat(29);
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r#"<w:p><w:r><w:t>{text}</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        text = text
    );
    let directory = scratch();
    let path = write(
        directory.path(),
        "long.docx",
        &zip_parts(&[("word/document.xml", body.as_bytes())]),
    );
    let mut face = Builder::new("SimSun");
    for (number, character) in text
        .chars()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .enumerate()
    {
        let id = u16::try_from(number).expect("a glyph id") + 1;
        face = face.glyph(id, 1000, &SQUARE_OUTLINE).map(character, id);
    }
    let faces = document_engine::test_support::font::document(&Faces::of(vec![face.build()]));
    let Rendered::Pages {
        pages, unsupported, ..
    } = render(&path, "long.docx", &faces)
    else {
        panic!("the document renders");
    };
    assert!(
        unsupported.is_empty(),
        "every character is drawn: {unsupported:?}"
    );
    assert!(
        pages.iter().map(|page| page.lines.len()).sum::<usize>() > 1,
        "the paragraph is broken into more than one line"
    );
}

#[test]
fn a_document_reads_a_face_once_however_many_cells_ask() {
    // Choosing a face used to cost a parse of every candidate for every character, so a page's wait
    // was a property of the machine's font library and of how many runs the page held. The set a
    // document draws with reads a candidate once and passes over the ones that state no character of
    // the block the character falls in, so the same text costs the same however often it is asked.
    const TEXT: &str = "ພາສາລາວເປັນພາສາທີ່ສວຍງາມ";
    let sheet = |cells: usize| {
        let rows: String = (0..cells)
            .map(|row| {
                format!(
                    r#"<row r="{n}"><c r="A{n}" t="inlineStr"><is><t>{TEXT}</t></is></c></row>"#,
                    n = row + 1
                )
            })
            .collect();
        format!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
        )
    };
    let parsed = |installed: usize, cells: usize, drawn: bool| {
        let directory = scratch();
        let path = write(
            directory.path(),
            "text.xlsx",
            &common::xlsx_package(&sheet(cells), None),
        );
        let fonts = scratch();
        for number in 0..installed {
            let face = Builder::new(&format!("Installed {number}"))
                .glyph(1, 500, &SQUARE_OUTLINE)
                .map('a', 1)
                .build();
            write(fonts.path(), &format!("installed{number}.ttf"), &face);
        }
        if drawn {
            let mut face = Builder::new("Lao Face");
            for (number, character) in TEXT.chars().enumerate() {
                let id = u16::try_from(number).expect("a glyph id") + 1;
                face = face.glyph(id, 500, &SQUARE_OUTLINE).map(character, id);
            }
            write(fonts.path(), "lao.ttf", &face.build());
        }
        let faces = document_engine::test_support::font::document(&Faces::from_roots(&[fonts
            .path()
            .to_path_buf()]));
        let Rendered::Pages { pages, .. } = render(&path, "text.xlsx", &faces) else {
            panic!("the document renders");
        };
        if drawn {
            assert!(
                pages[0].faces.iter().any(|face| face == "Lao Face"),
                "the text is drawn in the face that states it: {:?}",
                pages[0].faces
            );
        }
        faces.parsed()
    };
    assert_eq!(
        parsed(4, 40, true),
        parsed(4, 1, true),
        "the cells a document holds do not decide the work its face choice does"
    );
    // No face draws the text, so the walk passes every candidate over: the installed faces state no
    // character of the block, and the same work is done however many cells ask.
    assert_eq!(
        parsed(40, 40, false),
        parsed(40, 1, false),
        "a candidate that states no character of the block is read once, not once per cell"
    );
}

#[test]
fn a_page_of_preset_shapes_names_nothing_undrawn() {
    let directory = scratch();
    for name in [
        "shape.docx",
        "shape.pptx",
        "shape.xlsx",
        "shape-presets.pptx",
        "gradient-fill.pptx",
        "picture-fill.pptx",
        "custom-outline.pptx",
    ] {
        let strings = render_strings(&directory, name);
        for mark in [
            "render_unshown_shape_geometry",
            "render_unshown_shape_fill",
            "render_unshown_shape_outline",
            "render_unshown_shape_effect",
            "render_unshown_shape_property",
            "render_unshown_shape_text",
        ] {
            let pattern = sentence(vocabulary().marks.get(mark)).expect("a sentence");
            for line in &strings {
                assert!(!pattern.is_match(line), "{name} prints {line:?}");
            }
        }
        let document =
            documents::document(name).unwrap_or_else(|| panic!("`{name}` is a corpus document"));
        let path = write(directory.path(), name, &(document.build)());
        let (rendered, marks) =
            document_engine::test_support::drawn::render_with_marks(&path, name, faces());
        let Rendered::Pages { pages, .. } = rendered else {
            panic!("{name} was refused");
        };
        assert_eq!(marks.len(), pages.len(), "{name} draws every page");
        for page in &marks {
            assert!(
                !page.fills.is_empty() || !page.paths.is_empty() || !page.pictures.is_empty(),
                "{name} page {} drew nothing",
                page.number
            );
        }
        if name == "shape-presets.pptx" {
            let curved = marks.iter().any(|page| {
                page.fills.iter().any(|fill| {
                    fill.segments.iter().any(|segment| {
                        matches!(
                            segment,
                            document_engine::test_support::drawn::MarkedSegment::Curve(..)
                        )
                    })
                })
            });
            assert!(curved, "{name} draws its ellipses as curves");
        }
    }
}

#[test]
fn each_shape_property_the_engine_cannot_draw_is_named_as_what_it_is() {
    let strings = render_strings(&scratch(), "shape-unshown.pptx");
    for mark in [
        "render_unshown_shape_geometry",
        "render_unshown_shape_fill",
        "render_unshown_shape_outline",
        "render_unshown_shape_effect",
        "render_unshown_shape_property",
    ] {
        let expected = vocabulary()
            .marks
            .format(mark, &[("count", "1"), ("s", "")]);
        assert!(
            strings.iter().any(|line| line.contains(&expected)),
            "shape-unshown.pptx does not print {expected:?} in {strings:?}"
        );
    }
}

#[test]
fn a_translucent_open_arrowhead_carries_the_stroke_s_alpha() {
    let document = |arrow: bool| {
        let stroke = if arrow {
            r#"<v:stroke endarrow="arrow" opacity="50%"/>"#
        } else {
            r#"<v:stroke opacity="50%"/>"#
        };
        format!(
            concat!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
                r#"xmlns:v="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:pict>"#,
                r##"<v:shape style="width:120pt;height:40pt" path="m 0,20 l 120,20 e" "##,
                r##"filled="f" stroked="t" strokecolor="#000000" strokeweight="4pt">"##,
                "{stroke}</v:shape></w:pict></w:r></w:p>",
                r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#,
            ),
            stroke = stroke
        )
    };
    let picture = |arrow: bool| {
        let directory = scratch();
        let bytes = zip_parts(&[("word/document.xml", document(arrow).as_bytes())]);
        let path = write(directory.path(), "arrow.docx", &bytes);
        let (_, pages) = pages(&path, "arrow.docx");
        pages[0].picture.clone().expect("the page is drawn")
    };
    let plain = picture(false);
    let arrowed = picture(true);
    assert_eq!(
        (plain.width, plain.height),
        (arrowed.width, arrowed.height),
        "the two documents draw the same page"
    );
    let mut arrow_pixels = 0_usize;
    let mut darkest = u8::MAX;
    for (one, other) in plain
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(arrowed.rgba.as_chunks::<4>().0)
    {
        if i32::from(other[0]) + 8 < i32::from(one[0])
            || i32::from(other[1]) + 8 < i32::from(one[1])
            || i32::from(other[2]) + 8 < i32::from(one[2])
        {
            arrow_pixels += 1;
            darkest = darkest.min(other[0].min(other[1]).min(other[2]));
        }
    }
    assert!(arrow_pixels > 0, "the open arrowhead drew pixels");
    // Where the arrowhead overlaps the line its half alpha compounds once more, to a quarter of
    // black; an opaque arrowhead would reach black.
    assert!(
        darkest > 50,
        "the open arrowhead draws at the stroke's half alpha, darkest channel {darkest}"
    );
}

/// One pixel of a rendered page at a point in points.
fn pixel(page: &RenderedPage, x_pt: f64, y_pt: f64) -> [u8; 4] {
    let picture = page.picture.as_ref().expect("the page is drawn");
    let x = ((x_pt / page.width_pt) * f64::from(picture.width)).round() as usize;
    let y = ((y_pt / page.height_pt) * f64::from(picture.height)).round() as usize;
    let x = x.min(picture.width as usize - 1);
    let y = y.min(picture.height as usize - 1);
    let at = (y * picture.width as usize + x) * 4;
    picture.rgba[at..at + 4].try_into().expect("four channels")
}

#[test]
fn a_picture_is_cropped_to_its_frame_and_an_outset_keeps_its_margin() {
    let directory = scratch();
    let pages = rendered(&directory, "cropped-picture.pptx");
    let pictures = &pages[0].pictures;
    assert_eq!(pictures.len(), 1, "{pictures:?}");
    // The left crop shows the right three quarters of the source stretched across the frame: the
    // left edge of the picture is the source's second column (green), not its first (red).
    let cropped = &pictures[0];
    let left = pixel(&pages[0], cropped.x_pt + 8.0, cropped.y_pt + 12.0);
    assert!(
        left[1] > 150 && left[0] < 100,
        "the cropped left edge is green: {left:?}"
    );
    // A negative crop leaves an empty margin inside the stated frame, and the picture stands in the
    // middle of it.
    let pages = rendered(&directory, "outset-picture.pptx");
    let outset = &pages[0].pictures[0];
    let corner = pixel(&pages[0], outset.x_pt + 2.0, outset.y_pt + 2.0);
    assert!(
        corner[0] > 240 && corner[1] > 240 && corner[2] > 240,
        "the outset's margin is empty page: {corner:?}"
    );
    let centre = pixel(
        &pages[0],
        outset.x_pt + outset.width_pt / 2.0,
        outset.y_pt + outset.height_pt / 2.0,
    );
    assert!(
        !(centre[0] > 240 && centre[1] > 240 && centre[2] > 240),
        "the picture is drawn inside its margin: {centre:?}"
    );
}

#[test]
fn a_picture_is_mirrored_and_turned_as_the_document_states() {
    let directory = scratch();
    let pages = rendered(&directory, "flipped-picture.pptx");
    let pictures = &pages[0].pictures;
    assert_eq!(pictures.len(), 2, "{pictures:?}");
    assert!(
        pictures[0].flip_h && !pictures[0].flip_v,
        "{:?}",
        pictures[0]
    );
    assert!(
        !pictures[1].flip_h && pictures[1].flip_v,
        "{:?}",
        pictures[1]
    );
    // The first picture is mirrored horizontally: its left edge shows the source's right column
    // (white on the top row), not its left column (red).
    let mirrored = pixel(&pages[0], pictures[0].x_pt + 12.0, pictures[0].y_pt + 12.0);
    assert!(
        mirrored[0] > 200 && mirrored[1] > 200 && mirrored[2] > 200,
        "the mirrored picture's left edge is its source's right: {mirrored:?}"
    );
    // The second is mirrored vertically: its top edge shows the source's bottom row (black on the
    // left), not its top row (red).
    let flipped = pixel(&pages[0], pictures[1].x_pt + 12.0, pictures[1].y_pt + 12.0);
    assert!(
        flipped[0] < 80 && flipped[1] < 80 && flipped[2] < 80,
        "the vertically mirrored picture's top edge is its source's bottom: {flipped:?}"
    );

    let turned = rendered(&directory, "rotated-picture.pptx");
    let picture = &turned[0].pictures[0];
    assert!((picture.rotation_deg - 30.0).abs() < 0.01, "{picture:?}");
}

#[test]
fn a_translucent_picture_blends_and_a_clipped_one_is_an_ellipse() {
    let directory = scratch();
    let pages = rendered(&directory, "transparent-picture.pptx");
    let picture = &pages[0].pictures[0];
    let blended = pixel(&pages[0], picture.x_pt + 12.0, picture.y_pt + 12.0);
    assert!(
        blended[0] > 200 && blended[1] > 150 && blended[2] > 150,
        "the fifth-opacity red picture blends towards white: {blended:?}"
    );

    let pages = rendered(&directory, "clipped-picture.pptx");
    let picture = &pages[0].pictures[0];
    let corner = pixel(&pages[0], picture.x_pt + 2.0, picture.y_pt + 2.0);
    assert!(
        corner[0] > 240 && corner[1] > 240 && corner[2] > 240,
        "the ellipse leaves the frame's corner empty: {corner:?}"
    );
    let centre = pixel(
        &pages[0],
        picture.x_pt + picture.width_pt / 2.0,
        picture.y_pt + picture.height_pt / 2.0,
    );
    assert!(
        !(centre[0] > 240 && centre[1] > 240 && centre[2] > 240),
        "the ellipse draws its picture in the middle: {centre:?}"
    );
}

#[test]
fn a_metafile_and_a_gif_draw_through_what_they_carry_and_are_named() {
    let directory = scratch();
    let pages = rendered(&directory, "metafile-picture.pptx");
    assert_eq!(pages[0].pictures.len(), 1);
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note.contains("drawn from its raster preview")),
        "{:?}",
        pages[0].notes
    );

    let pages = rendered(&directory, "gif-picture.pptx");
    assert_eq!(pages[0].pictures.len(), 1);
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note.contains("holds 2 images; the primary one is drawn")),
        "{:?}",
        pages[0].notes
    );
}

#[test]
fn a_floating_picture_wraps_text_and_reports_its_alt_text() {
    let directory = scratch();
    let pages = rendered(&directory, "floating-picture-wrap.docx");
    let picture = &pages[0].pictures[0];
    let right = picture.x_pt + picture.width_pt;
    let bottom = picture.y_pt + picture.height_pt;
    let lines = &pages[0].lines;
    assert!(
        lines
            .iter()
            .any(|line| line.x_pt > right && line.y_pt > picture.y_pt && line.y_pt < bottom),
        "a line beside the picture starts past its right edge: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.y_pt > bottom && line.x_pt <= picture.x_pt + 1.0),
        "a line below the picture returns to the column margin: {lines:?}"
    );
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note.contains("alt text: A sample picture")),
        "{:?}",
        pages[0].notes
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.text.contains("A sample picture")),
        "alt text is never drawn: {lines:?}"
    );
}

#[test]
fn a_picture_treatment_colours_its_pixels_and_an_effect_is_drawn_or_named() {
    let directory = scratch();
    let body = concat!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>"#,
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1828800" cy="914400"/>"#,
        r#"<wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData "#,
        r#"uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
        r#"<pic:pic><pic:blipFill><a:blip r:embed="rId1"><a:grayscl/></a:blip>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></pic:blipFill></pic:pic>"#,
        r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>"#,
        r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#,
        r#"</w:sectPr></w:body></w:document>"#,
    );
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" "#,
        r#"Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" "#,
        r#"Target="media/image1.png"/></Relationships>"#,
    );
    let bytes = zip_parts(&[
        ("word/document.xml", body.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", &build::png()),
    ]);
    let path = write(directory.path(), "grey.docx", &bytes);
    let (_, pages) = pages(&path, "grey.docx");
    let picture = &pages[0].pictures[0];
    let grey = pixel(&pages[0], picture.x_pt + 12.0, picture.y_pt + 12.0);
    assert!(
        grey[0].abs_diff(grey[1]) <= 2 && grey[1].abs_diff(grey[2]) <= 2,
        "the greyscale treatment removes the colour: {grey:?}"
    );
    assert!(!(grey[0] > 240 && grey[1] > 240 && grey[2] > 240));

    let pages = rendered(&directory, "picture-effects.pptx");
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line.contains("2 picture effects not drawn")),
        "the glow and soft edge are named: {:?}",
        pages[0].unshown
    );
    let picture = &pages[0].pictures[0];
    let shadow = pixel(
        &pages[0],
        picture.x_pt + picture.width_pt / 2.0,
        picture.y_pt + picture.height_pt + 5.0,
    );
    assert!(
        !(shadow[0] > 240 && shadow[1] > 240 && shadow[2] > 240),
        "the shadow draws ink below the picture: {shadow:?}"
    );
    let reflected = pixel(
        &pages[0],
        picture.x_pt + picture.width_pt / 2.0,
        picture.y_pt + picture.height_pt + 40.0,
    );
    assert!(
        !(reflected[0] > 240 && reflected[1] > 240 && reflected[2] > 240),
        "the reflection draws the flipped picture below it: {reflected:?}"
    );
}

#[test]
fn an_engine_created_webp_picture_renders() {
    let directory = scratch();
    let image = write(directory.path(), "picture.webp", &build::webp_picture());
    let destination = directory.path().join("out");
    std::fs::create_dir_all(&destination).expect("a destination");
    let values = serde_json::json!({
        "format": "docx",
        "content": [
            {"type": "paragraph", "text": "Above the picture."},
            {"type": "image", "image": image.to_str().expect("a path")}
        ]
    });
    let request = Request {
        operation: "create".to_string(),
        values: values.as_object().expect("a map").clone(),
        destination: Destination {
            directory: destination,
            base_name: "webp".to_string(),
        },
    };
    let outcome = execute(&request);
    assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    let output = outcome.outputs[0].clone();
    let (_, pages) = pages(&output, "webp.docx");
    assert_eq!(pages[0].pictures.len(), 1, "{:?}", pages[0].unshown);
    let picture = &pages[0].pictures[0];
    let centre = pixel(
        &pages[0],
        picture.x_pt + picture.width_pt / 2.0,
        picture.y_pt + picture.height_pt / 2.0,
    );
    assert!(
        !(centre[0] > 240 && centre[1] > 240 && centre[2] > 240),
        "the WebP picture draws its ink: {centre:?}"
    );
}

#[test]
fn a_word_table_is_drawn_as_its_style_and_cells_state() {
    let directory = scratch();
    let pages = rendered(&directory, "tables.docx");
    assert_eq!(pages.len(), 3, "the long table spans three pages");
    let first = &pages[0];
    let text: Vec<&str> = first.lines.iter().map(|line| line.text.as_str()).collect();
    assert!(
        text.iter().any(|line| line.contains("Head A")
            && line.contains("Head B")
            && line.contains("Head C")),
        "all three header cells are drawn: {text:?}"
    );
    assert_eq!(
        text.iter()
            .filter(|line| line.contains("Merged down"))
            .count(),
        1,
        "the vertically merged cell is drawn once: {text:?}"
    );
    assert!(
        text.iter().any(|line| line.contains("Merged across pages")),
        "the merged cell starts on the first page: {text:?}"
    );
    // The header row carries its style's dark shading with white text on top.
    let picture = first.picture.as_ref().expect("the page is drawn");
    let width = picture.width as usize;
    let mut box_ = (usize::MAX, usize::MAX, 0_usize, 0_usize);
    for (index, px) in picture.rgba.chunks(4).enumerate() {
        if px[0].abs_diff(31) <= 6 && px[1].abs_diff(78) <= 6 && px[2].abs_diff(121) <= 6 {
            let (x, y) = (index % width, index / width);
            box_.0 = box_.0.min(x);
            box_.1 = box_.1.min(y);
            box_.2 = box_.2.max(x);
            box_.3 = box_.3.max(y);
        }
    }
    assert!(box_.2 > box_.0, "the header row's style shading is drawn");
    let white = (box_.1..=box_.3)
        .flat_map(|y| (box_.0..=box_.2).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let at = (y * width + x) * 4;
            picture.rgba[at] > 230 && picture.rgba[at + 1] > 230 && picture.rgba[at + 2] > 230
        })
        .count();
    assert!(
        white > 20,
        "the white header text is visible on its shading"
    );
    assert!(
        first
            .unshown
            .iter()
            .any(|line| line.contains("clipped by its height")),
        "the clipped lines are named: {:?}",
        first.unshown
    );
    assert!(
        first.notes.iter().any(|line| line.contains("wave form")),
        "the wave border's fallback is named: {:?}",
        first.notes
    );
    assert!(
        first
            .notes
            .iter()
            .any(|line| line.contains("merged cell crosses a page or column boundary")),
        "the split merge is named: {:?}",
        first.notes
    );
    let second = &pages[1];
    assert!(
        second
            .lines
            .iter()
            .any(|line| line.text.starts_with("Row Number Value")),
        "the heading row repeats on the next page: {:?}",
        second
            .lines
            .iter()
            .map(|line| &line.text)
            .collect::<Vec<_>>()
    );
    assert!(
        second
            .notes
            .iter()
            .any(|line| line.contains("splits anyway")),
        "the forced row split is named: {:?}",
        second.notes
    );
    let third = &pages[2];
    assert!(
        third.notes.iter().any(|line| line.contains("NoSuchStyle")),
        "the missing table style is named on its page: {:?}",
        third.notes
    );
}

#[test]
fn a_deck_table_is_drawn_with_its_style_fill_and_merges() {
    let directory = scratch();
    let pages = rendered(&directory, "tables.pptx");
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let text: Vec<&str> = page.lines.iter().map(|line| line.text.as_str()).collect();
    assert!(
        text.iter()
            .any(|line| line.contains("Item") && line.contains("Total")),
        "the header row's top-anchored cells are one line: {text:?}"
    );
    assert!(
        text.iter().any(|line| line.contains("Item Qty Total")),
        "the header row's top-anchored cells are one line: {text:?}"
    );
    assert!(
        text.iter().any(|line| line.contains("Merged across")),
        "the horizontal merge is drawn across its columns: {text:?}"
    );
    assert!(text.iter().any(|line| line.contains("One")), "{text:?}");
    assert!(
        text.iter()
            .any(|line| line.contains("Merged down") && line.contains("Dashed")),
        "the vertical merge is drawn once across its rows: {text:?}"
    );
    assert_eq!(
        text.iter()
            .filter(|line| line.contains("Merged down"))
            .count(),
        1,
        "the merged cell is drawn once: {text:?}"
    );
    let picture = page.picture.as_ref().expect("the page is drawn");
    let has = |target: [u8; 3]| {
        picture.rgba.chunks(4).any(|px| {
            px[0].abs_diff(target[0]) <= 8
                && px[1].abs_diff(target[1]) <= 8
                && px[2].abs_diff(target[2]) <= 8
        })
    };
    assert!(
        has([0x44, 0x72, 0xC4]),
        "the style's first-row fill is drawn"
    );
    assert!(has([0xFF, 0xC0, 0x00]), "the direct cell fill is drawn");
    assert!(has([0xE2, 0xEF, 0xDA]), "the centred cell's fill is drawn");
    assert!(
        has([0xED, 0x7D, 0x31]),
        "the theme-coloured border is drawn"
    );
    let merged = page
        .lines
        .iter()
        .find(|line| line.text.contains("Merged across"))
        .expect("the top-anchored cell");
    let one = page
        .lines
        .iter()
        .find(|line| line.text.contains("One"))
        .expect("the bottom-anchored cell");
    assert!(
        one.y_pt > merged.y_pt + 1.0,
        "the cell's bottom anchor moves its text down: {} vs {}",
        one.y_pt,
        merged.y_pt
    );
}

#[test]
fn a_workbook_cell_paint_and_conditional_formats_are_drawn() {
    let directory = scratch();
    let pages = rendered(&directory, "cell-paint.xlsx");
    assert_eq!(pages.len(), 2);
    let first = &pages[0];
    let lines: Vec<&str> = first.lines.iter().map(|line| line.text.as_str()).collect();
    assert!(
        lines.iter().any(|line| line.contains("Alpha beta")),
        "the wrapped cell breaks: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("gamma")),
        "the wrapped cell's next line is drawn: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("Overflowing text")),
        "the overflow text is drawn: {lines:?}"
    );
    assert!(lines.iter().any(|line| line.contains('↓')), "{lines:?}");
    assert!(lines.iter().any(|line| line.contains('→')), "{lines:?}");
    assert!(lines.iter().any(|line| line.contains('↑')), "{lines:?}");
    let second = &pages[1];
    assert!(
        pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .any(|line| line.text.contains("###")),
        "the wide number draws hashes: {:?}",
        pages
            .iter()
            .flat_map(|page| page.lines.iter())
            .map(|line| &line.text)
            .collect::<Vec<_>>()
    );
    assert!(
        second.lines.iter().any(|line| line.text.contains("Rot")),
        "the rotated cell's text is drawn"
    );
    let unshown: Vec<&str> = first.unshown.iter().map(String::as_str).collect();
    assert!(
        unshown
            .iter()
            .any(|line| line.contains("cellIs conditional format")),
        "{unshown:?}"
    );
    assert!(
        unshown.iter().any(|line| line.contains("lightGrid fill")),
        "{unshown:?}"
    );
    assert!(
        unshown.iter().any(|line| line.contains("5Boxes")),
        "{unshown:?}"
    );
    assert!(
        unshown.iter().any(|line| line.contains("sparkline")),
        "{unshown:?}"
    );
    let picture = first.picture.as_ref().expect("the page is drawn");
    let has = |target: [u8; 3]| {
        picture.rgba.chunks(4).any(|px| {
            px[0].abs_diff(target[0]) <= 8
                && px[1].abs_diff(target[1]) <= 8
                && px[2].abs_diff(target[2]) <= 8
        })
    };
    assert!(has([0xFF, 0xFF, 0x00]), "the solid yellow fill is drawn");
    assert!(has([0x63, 0x8E, 0xC6]), "the data bar's colour is drawn");
    assert!(
        has([0xF8, 0x69, 0x6B]),
        "the colour scale's low stop is drawn"
    );
    assert!(
        has([0x63, 0xBE, 0x7B]),
        "the colour scale's high stop is drawn"
    );
}

#[test]
fn an_engine_written_table_draws_its_cell_fill_and_vertical_alignment() {
    use document_engine::test_support::part;
    let directory = scratch();
    for format in ["docx", "pptx"] {
        let request = Request {
            operation: "create".to_string(),
            values: serde_json::json!({
                "format": format,
                "content": [{
                    "type": "table",
                    "rows": [[
                        {"text": "Bottom", "fill": "FF0000", "vertical": "bottom"},
                        "A long second cell whose text wraps over several lines so the row is tall"
                    ]]
                }]
            })
            .as_object()
            .expect("an object")
            .clone(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: format!("styled-{format}"),
            },
        };
        let outcome = execute(&request);
        assert!(outcome.failure.is_none(), "{format}: {:?}", outcome.failure);
        let path = outcome.outputs.first().expect("one file").clone();
        let name = format!("styled-{format}.{format}");
        let (_, pages) = pages(&path, &name);
        let page = &pages[0];
        let picture = page.picture.as_ref().expect("the page is drawn");
        assert!(
            picture
                .rgba
                .chunks(4)
                .any(|px| px[0] > 230 && px[1] < 30 && px[2] < 30),
            "{format}: the cell's red fill is drawn"
        );
        let bottom = page
            .lines
            .iter()
            .find(|line| line.text.contains("Bottom"))
            .expect("the bottom cell's text");
        let other = page
            .lines
            .iter()
            .find(|line| line.text.contains("A long second cell"))
            .expect("the other cell's first line");
        assert!(
            bottom.y_pt > other.y_pt + 1.0,
            "{format}: the bottom-aligned cell sits below the row's first line: {} vs {}",
            bottom.y_pt,
            other.y_pt
        );
        if format == "docx" {
            let xml = part(&path, "word/document.xml");
            assert!(
                xml.contains("<w:shd"),
                "the created cell states its shading: {xml}"
            );
            assert!(xml.contains("<w:vAlign w:val=\"bottom\"/>"), "{xml}");
        } else {
            let xml = part(&path, "ppt/slides/slide1.xml");
            assert!(xml.contains("anchor=\"b\""), "{xml}");
            assert!(xml.contains("<a:srgbClr val=\"FF0000\"/>"), "{xml}");
        }
    }
}

#[test]
fn a_created_cell_vertical_justification_round_trips() {
    use document_engine::test_support::part;
    let directory = scratch();
    for format in ["docx", "pptx"] {
        let request = Request {
            operation: "create".to_string(),
            values: serde_json::json!({
                "format": format,
                "content": [{
                    "type": "table",
                    "rows": [[
                        {"text": "Just one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty", "vertical": "distributed"},
                        "A long second cell whose text wraps over several lines so the row is tall"
                    ]]
                }]
            })
            .as_object()
            .expect("an object")
            .clone(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: format!("justified-{format}"),
            },
        };
        let outcome = execute(&request);
        assert!(outcome.failure.is_none(), "{format}: {:?}", outcome.failure);
        let path = outcome.outputs.first().expect("one file").clone();
        let name = format!("justified-{format}.{format}");
        let (_, pages) = pages(&path, &name);
        let page = &pages[0];
        let just = page
            .lines
            .iter()
            .find(|line| line.text.contains("Just"))
            .expect("the justified cell's text");
        let other = page
            .lines
            .iter()
            .find(|line| line.text.contains("A long second cell"))
            .expect("the other cell's first line");
        assert!(
            (just.y_pt - other.y_pt).abs() < 1.0,
            "{format}: the justified cell starts at the top: {} vs {}",
            just.y_pt,
            other.y_pt
        );
        let last = page
            .lines
            .iter()
            .find(|line| line.text.contains("twenty"))
            .expect("the justified cell's last line");
        assert!(
            last.y_pt - just.y_pt > 20.0,
            "{format}: the justified lines are distributed: {} vs {}",
            last.y_pt,
            just.y_pt
        );
        if format == "docx" {
            assert!(
                part(&path, "word/document.xml").contains("<w:vAlign w:val=\"both\"/>"),
                "the Word cell states both"
            );
        } else {
            assert!(
                part(&path, "ppt/slides/slide1.xml").contains("anchor=\"dist\""),
                "the deck cell states dist"
            );
        }
    }
}

#[test]
fn nested_tables_stop_at_the_depth_bound() {
    let directory = scratch();
    let mut body = String::new();
    for level in 1..=12 {
        body.push_str(&format!(
            "<w:tbl><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc>\
             <w:p><w:r><w:t>Level {level}</w:t></w:r></w:p>"
        ));
    }
    for _ in 1..=12 {
        body.push_str("</w:tc></w:tr></w:tbl>");
    }
    body.push_str(
        "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr>",
    );
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{body}</w:body></w:document>"
    );
    let bytes = zip_parts(&[("word/document.xml", document.as_bytes())]);
    let path = write(directory.path(), "nested.docx", &bytes);
    let (_, pages) = pages(&path, "nested.docx");
    let text: Vec<String> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.clone())
        .collect();
    let bound = vocabulary().render.table_depth_max;
    assert!(
        text.iter()
            .any(|line| line.contains(&format!("Level {bound}"))),
        "the table at the bound is drawn: {text:?}"
    );
    assert!(
        !text
            .iter()
            .any(|line| line.contains(&format!("Level {}", bound + 1))),
        "the table past the bound is not drawn: {text:?}"
    );
}

#[test]
fn an_engine_edited_table_carries_a_cell_fill_and_vertical_alignment() {
    use document_engine::test_support::part;
    let directory = scratch();
    for (family, document, part_name) in [
        ("docx", documents::BASIC_DOCX, "word/document.xml"),
        ("pptx", documents::BASIC_PPTX, "ppt/slides/slide1.xml"),
    ] {
        let input = write(directory.path(), document.name, &(document.build)());
        let edit = if family == "docx" {
            serde_json::json!({
                "op": "add_table",
                "after": "Alpha paragraph one",
                "rows": [[{"text": "Cell", "fill": "00FF00", "vertical": "center"}, "Other"]]
            })
        } else {
            serde_json::json!({
                "op": "add_table",
                "slide": 1,
                "rows": [[{"text": "Cell", "fill": "00FF00", "vertical": "center"}, "Other"]]
            })
        };
        let request = Request {
            operation: format!("{family}_edit"),
            values: serde_json::json!({
                "input": input.to_string_lossy(),
                "edits": [edit]
            })
            .as_object()
            .expect("an object")
            .clone(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: format!("edited-{family}"),
            },
        };
        let outcome = execute(&request);
        assert!(outcome.failure.is_none(), "{family}: {:?}", outcome.failure);
        let path = outcome.outputs.first().expect("one file").clone();
        let xml = part(&path, part_name);
        if family == "docx" {
            assert!(
                xml.contains("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"00FF00\"/>"),
                "{xml}"
            );
            assert!(xml.contains("<w:vAlign w:val=\"center\"/>"), "{xml}");
        } else {
            assert!(xml.contains("anchor=\"ctr\""), "{xml}");
            assert!(xml.contains("<a:srgbClr val=\"00FF00\"/>"), "{xml}");
        }
    }
    // A cell fill that is not six hex digits and a vertical alignment the rules do not list are
    // refused as the caller's own.
    for (cell, expected) in [
        (
            serde_json::json!({"text": "Cell", "fill": "zz"}),
            "hex digits",
        ),
        (
            serde_json::json!({"text": "Cell", "vertical": "middle"}),
            "vertical must be",
        ),
    ] {
        let request = Request {
            operation: "create".to_string(),
            values: serde_json::json!({
                "format": "docx",
                "content": [{"type": "table", "rows": [[cell]]}]
            })
            .as_object()
            .expect("an object")
            .clone(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: "bad-cell".to_string(),
            },
        };
        let outcome = execute(&request);
        let failure = outcome.failure.expect("the cell is refused");
        assert_eq!(failure.class, "usage");
        assert!(
            failure.reason.contains(expected),
            "{} does not name {expected:?}",
            failure.reason
        );
    }
}

/// The page is the page the document states: a deck's master and layout, its background and its
/// slide-number field; a Word page's background and a header taller than the top margin; a
/// workbook's print area and printed header; and a deck stating no slide size at the assumed page.
#[test]
fn the_page_is_the_page_the_document_states() {
    let directory = scratch();

    // A deck stating no slide size is drawn at 720 by 540 points and says so.
    let path = write(directory.path(), "no-size.pptx", &build::pptx_no_size());
    let Rendered::Pages { pages, notes, .. } = render(&path, "no-size.pptx", faces()) else {
        panic!("the no-size deck renders");
    };
    assert_eq!(pages.len(), 2);
    assert!(
        pages
            .iter()
            .all(|page| (page.width_pt, page.height_pt) == (720.0, 540.0))
    );
    assert!(
        notes
            .iter()
            .any(|line| line.contains("the deck states no slide size")),
        "{notes:?}"
    );

    // A deck with a master and layout draws their shapes behind the slide's, its theme-referenced
    // background, and the slide number the field names rather than its cached text.
    let path = write(
        directory.path(),
        "master-background.pptx",
        &build::pptx_master_background(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "master-background.pptx", faces()) else {
        panic!("the master-background deck renders");
    };
    assert_eq!(pages.len(), 1);
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    for expected in ["Existing slide", "Master bar", "Layout bar", "1"] {
        assert!(
            lines.iter().any(|line| line.contains(expected)),
            "{expected:?} in {lines:?}"
        );
    }
    assert!(
        !lines.iter().any(|line| line.contains("99")),
        "the field's cached text is not drawn: {lines:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a page picture");
    let pixel = |x: usize, y: usize| {
        let at = (y * picture.width as usize + x) * 4;
        [picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]]
    };
    let background = pixel(2, 2);
    assert!(
        background[2] > background[0] && background[2] > 120,
        "the theme-referenced background is drawn: {background:?}"
    );

    // A Word page draws its displayed background and starts the body below a header taller than the
    // top margin; a background it does not display is named.
    let path = write(
        directory.path(),
        "background-tall-header.docx",
        &build::docx_background_tall_header(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "background-tall-header.docx", faces())
    else {
        panic!("the background Word page renders");
    };
    let header_bottom = pages[0]
        .lines
        .iter()
        .filter(|line| line.text.starts_with("Tall header line"))
        .map(|line| line.y_pt)
        .fold(0.0_f64, f64::max);
    let body_top = pages[0]
        .lines
        .iter()
        .find(|line| line.text.contains("Alpha paragraph one"))
        .expect("the body is drawn")
        .y_pt;
    assert!(
        body_top > header_bottom,
        "the header pushes the body down: {body_top} vs {header_bottom}"
    );
    let picture = pages[0].picture.as_ref().expect("a page picture");
    let at = (2 * picture.width as usize + 2) * 4;
    assert!(
        picture.rgba[at] > 240 && picture.rgba[at + 1] > 230 && picture.rgba[at + 2] < 220,
        "the page background is drawn: {:?}",
        &picture.rgba[at..at + 3]
    );

    let path = write(
        directory.path(),
        "background-hidden.docx",
        &build::docx_background_hidden(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "background-hidden.docx", faces()) else {
        panic!("the hidden-background Word page renders");
    };
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line.contains("1 background not drawn")),
        "{:?}",
        pages[0].unshown
    );

    // A workbook prints its print area and its printed header and footer.
    let path = write(
        directory.path(),
        "print-area-header.xlsx",
        &build::xlsx_print_area_header(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "print-area-header.xlsx", faces()) else {
        panic!("the print-area workbook renders");
    };
    assert_eq!(pages.len(), 1);
    let text: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    for expected in [
        "Printed report Print page 1 of 1",
        "Item 1 1 Note 1",
        "Item 6 14 Note 6",
        "Footer 1/1",
    ] {
        assert!(
            text.iter().any(|line| line.contains(expected)),
            "{expected:?} in {text:?}"
        );
    }
    for absent in ["Outside", "Item 7"] {
        assert!(
            !text.iter().any(|line| line.contains(absent)),
            "{absent:?} is outside the print area: {text:?}"
        );
    }

    // A header's date field prints the caller's moment and never the wall clock; with no moment it
    // prints nothing and the page names it.
    let path = write(
        directory.path(),
        "print-options.xlsx",
        &build::xlsx_print_options(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "print-options.xlsx", faces()) else {
        panic!("the print-options workbook renders");
    };
    let unshown = pages[0].unshown.join("\n");
    for expected in [
        "5 print options not honoured",
        "states a picture code",
        "formatting code &K",
        "formatting code &S",
        "field code &Z",
        "no moment was given",
    ] {
        assert!(unshown.contains(expected), "{expected:?} in {unshown}");
    }
    assert!(!pages[0].lines.iter().any(|line| line.text.contains("1970")));
    assert!(
        !pages[0]
            .lines
            .iter()
            .any(|line| line.text.contains("FF0000")),
        "the colour argument is consumed: {:?}",
        pages[0].lines
    );
    let Rendered::Pages { pages, .. } = render_with(
        &path,
        "print-options.xlsx",
        faces(),
        &FormulaInput {
            moment: Some(Moment {
                unix_seconds: 0,
                zone_offset_minutes: 0,
            }),
            seed: None,
        },
    ) else {
        panic!("the print-options workbook renders with a moment");
    };
    assert!(
        pages[0]
            .lines
            .iter()
            .any(|line| line.text.contains("Date 1970-01-01")),
        "{:?}",
        pages[0].lines
    );
    assert!(
        !pages[0]
            .unshown
            .iter()
            .any(|line| line.contains("no moment")),
        "{:?}",
        pages[0].unshown
    );
}

/// Render one corpus document, requiring its pages, its document notes and its losses.
fn rendered_report(
    directory: &tempfile::TempDir,
    document: document_engine::test_support::Document,
) -> (Vec<RenderedPage>, Vec<String>, Vec<String>) {
    let path = write(directory.path(), document.name, &(document.build)());
    match render(&path, document.name, faces()) {
        Rendered::Pages {
            pages,
            unshown,
            notes,
            ..
        } => (pages, notes, unshown),
        Rendered::Refused(failure) => panic!("{}: refused: {}", document.name, failure.reason),
    }
}

#[test]
fn a_tracked_change_is_drawn_as_a_reviewer_sees_it() {
    let directory = scratch();
    let (pages, _, _) = rendered_report(&directory, documents::TRACKED_RENDER_DOCX);
    let first: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    for expected in [
        "The committee approved rejected the proposal.",
        "A formatting-only change in this paragraph.",
        "The plan was drafted is final now.",
        "An inserted paragraph stands on its own.",
        "Inserted cell A Inserted cell B",
        "A deleted paragraph stays visible to a reviewer.",
    ] {
        assert!(
            first.iter().any(|line| line.contains(expected)),
            "the page draws {expected:?}: {first:?}"
        );
    }
    assert!(
        pages[0].notes.iter().any(|note| note
            == "this page draws 8 unaccepted changes by Anna Petrova, Ivan Petrov, Maria"),
        "{:?}",
        pages[0].notes
    );
    assert!(
        pages[1]
            .notes
            .iter()
            .any(|note| note == "this page draws 1 unaccepted change by Maria"),
        "{:?}",
        pages[1].notes
    );
    for kind in [
        "paragraph-mark revision",
        "table revision",
        "table row revision",
        "table cell revision",
    ] {
        assert!(
            pages[0].unshown.iter().any(|line| line.contains(kind)),
            "the page names the {kind}: {:?}",
            pages[0].unshown
        );
    }
}

#[test]
fn a_footnote_is_numbered_as_the_document_states_and_reflows_the_body() {
    let directory = scratch();
    let (pages, _, unshown) = rendered_report(&directory, documents::FOOTNOTE_HEAVY_DOCX);
    assert!(
        unshown
            .iter()
            .any(|line| line.contains("1 unreferenced footnote not drawn")),
        "{unshown:?}"
    );
    for page in &pages {
        assert!(
            !page
                .notes
                .iter()
                .any(|note| note.contains("did not settle")),
            "the note numbering and reflow settle: {:?}",
            page.notes
        );
    }
    let all: Vec<String> = pages
        .iter()
        .flat_map(|page| page.lines.iter().map(|line| line.text.clone()))
        .collect();
    assert!(
        all.iter().any(|line| line.starts_with("i The first note.")),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|line| line.starts_with("ii This note keeps running")),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|line| line.contains("The second section restarts its numbering i.")),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|line| line.starts_with("i The second section's note.")),
        "{all:?}"
    );
    let page_text = |index: usize| -> Vec<String> {
        pages[index]
            .lines
            .iter()
            .map(|line| line.text.clone())
            .collect()
    };
    let first = page_text(0);
    let second = page_text(1);
    // The note takes room on the first page and pushes the body above it onto the next one.
    assert!(
        first
            .iter()
            .any(|line| line.contains("The first paragraph names two notes")),
        "{first:?}"
    );
    assert!(
        !first
            .iter()
            .any(|line| line.contains("Body line 2 stands above")),
        "the body reflows off the first page: {first:?}"
    );
    assert!(
        second
            .iter()
            .any(|line| line.contains("Body line 2 stands above the note area")),
        "the body continues on the next page: {second:?}"
    );
    // The long note continues on the next page above the continuation rule.
    assert!(
        first
            .iter()
            .any(|line| line.contains("ii This note keeps running")),
        "{first:?}"
    );
    assert!(
        second
            .iter()
            .any(|line| line.contains("goes on overleaf with its own rule.")),
        "the note continues on the next page: {second:?}"
    );
    assert!(
        has_drawn_rule(&pages[0]),
        "the first page draws its separator"
    );
    assert!(
        has_drawn_rule(&pages[1]),
        "the continuation page draws the continuation separator"
    );
    let body_y = pages[1]
        .lines
        .iter()
        .find(|line| line.text.contains("Body line 2 stands above"))
        .map(|line| line.y_pt);
    let note_y = pages[1]
        .lines
        .iter()
        .find(|line| line.text.contains("goes on overleaf"))
        .map(|line| line.y_pt);
    if let (Some(body_y), Some(note_y)) = (body_y, note_y) {
        assert!(
            body_y < note_y,
            "the body stands above the notes on the continuation page: {body_y} < {note_y}"
        );
    }
    let section_page = pages
        .iter()
        .position(|page| {
            page.lines.iter().any(|line| {
                line.text
                    .contains("The second section restarts its numbering")
            })
        })
        .expect("the second section has a page");
    assert!(
        pages[section_page]
            .lines
            .iter()
            .any(|line| line.text.starts_with("i The second section's note.")),
        "the section restarts its footnote numbering"
    );
}

/// Whether the page's picture holds a horizontal rule at least 100 points long: a row of dark
/// pixels with no gap, which text does not make.
fn has_drawn_rule(page: &RenderedPage) -> bool {
    let Some(picture) = &page.picture else {
        return false;
    };
    let scale = f64::from(picture.width) / page.width_pt;
    let needed = (100.0 * scale).round() as usize;
    (0..picture.height as usize).any(|row| {
        let mut run = 0_usize;
        for column in 0..picture.width as usize {
            let at = (row * picture.width as usize + column) * 4;
            let dark =
                picture.rgba[at] < 128 && picture.rgba[at + 1] < 128 && picture.rgba[at + 2] < 128;
            run = if dark { run + 1 } else { 0 };
            if run >= needed {
                return true;
            }
        }
        false
    })
}

#[test]
fn an_endnote_story_is_drawn_at_the_end_with_its_own_numbering() {
    let directory = scratch();
    let (pages, _, unshown) = rendered_report(&directory, documents::ENDNOTE_STORY_DOCX);
    assert_eq!(pages.len(), 2, "the endnote story starts a page of its own");
    assert!(
        !pages[0]
            .lines
            .iter()
            .any(|line| line.text.contains("The first source")),
        "the body page holds no endnote text"
    );
    let story: Vec<&str> = pages[1]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        story
            .iter()
            .any(|line| line.contains("i The first source.")),
        "{story:?}"
    );
    assert!(
        story
            .iter()
            .any(|line| line.contains("ii The second source.")),
        "{story:?}"
    );
    assert!(
        unshown
            .iter()
            .any(|line| line.contains("1 unreferenced endnote not drawn")),
        "{unshown:?}"
    );
}

#[test]
fn hidden_text_is_not_drawn() {
    let directory = scratch();
    let (pages, _, _) = rendered_report(&directory, documents::HIDDEN_RUN_DOCX);
    let text: String = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!text.contains("hidden middle"), "{text:?}");
    assert!(!text.contains("style hidden"), "{text:?}");
    assert!(!text.contains("hidden paragraph text"), "{text:?}");
    assert!(text.contains("Visible start"), "{text:?}");
    assert!(text.contains("visible end."), "{text:?}");
    assert!(text.contains("Shown again."), "{text:?}");
    let path = write(
        directory.path(),
        documents::HIDDEN_RUN_DOCX.name,
        &(documents::HIDDEN_RUN_DOCX.build)(),
    );
    let reading = reading_text(&path, documents::HIDDEN_RUN_DOCX.name, directory.path());
    assert!(
        reading.contains("[hidden]hidden middle[/hidden]"),
        "{reading:?}"
    );
    assert!(
        reading.contains("[hidden] style hidden[/hidden]"),
        "{reading:?}"
    );
    assert!(
        reading.contains("[hidden]hidden paragraph text[/hidden]"),
        "{reading:?}"
    );
}

#[test]
fn comments_are_named_as_not_drawn() {
    let directory = scratch();
    let (pages, notes, _) = rendered_report(&directory, documents::COMMENT_THREAD_DOCX);
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note == "this page carries 2 comments it does not draw"),
        "{:?}",
        pages[0].notes
    );
    assert!(
        notes.iter().any(|note| note == "1 comment not drawn"),
        "{notes:?}"
    );
    let (pages, _, _) = rendered_report(&directory, documents::COMMENT_CELL_XLSX);
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note == "comment not drawn: Legacy comment on B2"),
        "{:?}",
        pages[0].notes
    );
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note == "comment not drawn: Threaded comment on B3"),
        "{:?}",
        pages[0].notes
    );
    let (pages, _, _) = rendered_report(&directory, documents::COMMENT_SLIDE_PPTX);
    assert!(
        pages[0]
            .notes
            .iter()
            .any(|note| note == "this page carries 4 comments it does not draw"),
        "{:?}",
        pages[0].notes
    );
}

#[test]
fn conditional_hidden_table_geometry_agrees_between_the_reading_and_the_page() {
    let directory = scratch();
    let name = "conditional-geometry.docx";
    let path = write(
        directory.path(),
        name,
        &build::docx_conditional_hidden_geometry(),
    );
    let (_, pages) = pages(&path, name);
    let drawn: String = pages
        .iter()
        .flat_map(|page| page.lines.iter().map(|line| line.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    let reading = reading_text(&path, name, directory.path());
    for token in [
        "T1GRIDBEFORE",
        "T1VISIBLE",
        "T2EMPTYROW",
        "T3EMPTYCELLVISIBLE",
        "T4CONTINUESECOND",
    ] {
        assert!(
            !reading.contains(&format!("[hidden]{token}[/hidden]")),
            "{token} is visible to the reading: {reading:?}"
        );
        assert!(
            drawn.contains(token),
            "{token} is drawn on the page: {drawn:?}"
        );
    }
    for token in [
        "T1HIDDEN",
        "T3EMPTYCELLHIDDEN",
        "T4ORIGIN",
        "T4CONTINUEFIRST",
    ] {
        assert!(
            reading.contains(&format!("[hidden]{token}[/hidden]")),
            "{token} is hidden to the reading: {reading:?}"
        );
        assert!(
            !drawn.contains(token),
            "{token} is not drawn on the page: {drawn:?}"
        );
    }
}

// ── legacy symbol faces ──────────────────────────────────────────────────────────────────────

/// A Word body part on the standard section, for a hand-built symbol document.
fn symbol_docx(blocks: &str) -> Vec<u8> {
    format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            "{blocks}",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        blocks = blocks,
    )
    .into_bytes()
}

/// A Word symbol document carrying a styles part.
fn symbol_docx_styled(blocks: &str, styles: &str) -> Vec<u8> {
    let document = symbol_docx(blocks);
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" "#,
        r#"Target="styles.xml"/></Relationships>"#,
    );
    zip_parts(&[
        ("word/document.xml", &document),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ])
}

/// An Excel stylesheet with `body` as its content.
fn xlsx_styles(body: &str) -> String {
    format!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{body}</styleSheet>"#
    )
}

/// An Excel stylesheet whose fonts are the Wingdings face alone, with `body` beside them.
fn wingdings_styles(body: &str) -> String {
    xlsx_styles(&format!(
        r#"<fonts><font><name val="Wingdings"/></font></fonts>{body}"#
    ))
}

/// Every note a render states, the document's and each page's.
fn all_notes(pages: &[RenderedPage], notes: &[String]) -> Vec<String> {
    notes
        .iter()
        .cloned()
        .chain(pages.iter().flat_map(|page| page.notes.iter().cloned()))
        .collect()
}

/// Whether any note matches one of the face-choice marks that a symbol run must not raise.
fn names_a_face_choice(notes: &[String]) -> bool {
    [
        "render_face_substituted",
        "render_face_absent",
        "render_face_script",
        "render_line_face",
    ]
    .iter()
    .any(|mark| {
        let pattern = sentence(vocabulary().marks.get(mark)).expect("a sentence");
        notes.iter().any(|note| pattern.is_match(note))
    })
}

#[test]
fn word_symbol_codes_draw_the_characters_the_table_maps() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Task one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> Task two</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Symbol" w:char="F061"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> alpha</w:t></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "symbols.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "symbols.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(
        unsupported.is_empty(),
        "the carried set draws every mapped character: {unsupported:?}"
    );
    let lines: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{1F5F9}')),
        "F0FE draws its mapped character: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "F0FC draws its mapped check: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains('\u{03B1}')),
        "Symbol F061 draws alpha: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a mapped symbol run raises no note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_some(),
        "the page draws ink where the symbol stands"
    );
}

#[test]
fn a_symbol_face_holding_the_slot_draws_its_own_glyph() {
    let directory = scratch();
    let blocks = r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r></w:p>"#;
    let path = write(
        directory.path(),
        "held.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let held = Faces::of(vec![
        Builder::new("Wingdings")
            .glyph(1, 600, &SQUARE_OUTLINE)
            .map('\u{F0FE}', 1)
            .build(),
    ]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "held.docx", &held)
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{1F5F9}')),
        "the line reports the mapped character: {lines:?}"
    );
    assert!(
        pages[0].faces.iter().any(|face| face == "Wingdings"),
        "the page draws in the symbol face that holds the slot: {:?}",
        pages[0].faces
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a symbol face that drew its own glyph raises no note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_some(),
        "the symbol face's own glyph is ink on the page"
    );
}

#[test]
fn an_unknown_symbol_code_draws_a_box_and_is_named_once() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FF"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> label</w:t></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "unknown.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "unknown.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(
        unsupported.is_empty(),
        "a symbol box is not a character no face draws: {unsupported:?}"
    );
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("[symbol Wingdings F0FF]")),
        "the line reports the bracketed mark: {lines:?}"
    );
    let named = vocabulary().marks.format(
        "render_symbol_unknown",
        &[("face", "Wingdings"), ("code", "F0FF")],
    );
    assert!(
        pages[0].notes.contains(&named),
        "the page names the unknown code: {:?}",
        pages[0].notes
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "an unknown symbol raises no substitution note: {notes:?}"
    );
    // The box takes its own advance: the label starts after it, so the line and its ink reach
    // further than the same label alone.
    let control = write(
        directory.path(),
        "label.docx",
        &zip_parts(&[(
            "word/document.xml",
            &symbol_docx(r#"<w:p><w:r><w:t xml:space="preserve"> label</w:t></w:r></w:p>"#),
        )]),
    );
    let (_, marked) =
        document_engine::test_support::drawn::render_with_marks(&path, "unknown.docx", faces());
    let (_, control_marked) =
        document_engine::test_support::drawn::render_with_marks(&control, "label.docx", faces());
    assert!(
        marked[0].lines[0].width_pt > control_marked[0].lines[0].width_pt + 1.0,
        "the box occupies space before the label: {} vs {}",
        marked[0].lines[0].width_pt,
        control_marked[0].lines[0].width_pt
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    let (_, _, right, _) = ink(picture).expect("the box and label carry ink");
    let Rendered::Pages {
        pages: control_pages,
        ..
    } = render(&control, "label.docx", faces())
    else {
        panic!("the control renders");
    };
    let (_, _, control_right, _) = ink(control_pages[0]
        .picture
        .as_ref()
        .expect("the control picture"))
    .expect("the label carries ink");
    assert!(
        right > control_right,
        "the box stands before the label in the picture: {right} vs {control_right}"
    );
}

#[test]
fn an_unknown_symbol_code_is_named_once_per_code_and_capped() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FF"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FF"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F001"/></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "dedup.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages { pages, .. } = render(&path, "dedup.docx", faces()) else {
        panic!("the document renders");
    };
    let unknown = sentence(vocabulary().marks.get("render_symbol_unknown")).expect("a sentence");
    let expected = [
        vocabulary().marks.format(
            "render_symbol_unknown",
            &[("face", "Wingdings"), ("code", "F0FF")],
        ),
        vocabulary().marks.format(
            "render_symbol_unknown",
            &[("face", "Wingdings"), ("code", "F001")],
        ),
    ];
    let named: Vec<&String> = pages[0]
        .notes
        .iter()
        .filter(|note| unknown.is_match(note))
        .collect();
    assert_eq!(
        named,
        expected.iter().collect::<Vec<_>>(),
        "each code is named once, in first-use order, however often it repeats"
    );

    let max = vocabulary().render.report_names_max;
    let many: String = (0..=max)
        .map(|at| {
            format!(r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0{at:02X}"/></w:r></w:p>"#)
        })
        .collect();
    let path = write(
        directory.path(),
        "many.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(&many))]),
    );
    let Rendered::Pages { pages, .. } = render(&path, "many.docx", faces()) else {
        panic!("the document renders");
    };
    assert!(
        pages[0].notes.contains(&vocabulary().marks.format(
            "render_symbol_unknown",
            &[("face", "Wingdings"), ("code", "F000")],
        )),
        "the first code within the bound is named: {:?}",
        pages[0].notes
    );
    assert!(
        !pages[0].notes.contains(&vocabulary().marks.format(
            "render_symbol_unknown",
            &[("face", "Wingdings"), ("code", &format!("F0{max:02X}"))],
        )),
        "the code past the bound is not named: {:?}",
        pages[0].notes
    );
    assert!(
        pages[0].notes.contains(
            &vocabulary()
                .marks
                .format("render_symbol_more", &[("count", "1"), ("s", "")],)
        ),
        "the codes past the bound are counted: {:?}",
        pages[0].notes
    );
}

#[test]
fn a_symbol_face_bullet_draws_the_mapped_marker() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
        r#"<w:r><w:t>Item</w:t></w:r></w:p>"#,
    );
    let numbering = concat!(
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0">"#,
        r#"<w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xFC;"/>"#,
        r#"<w:lvlJc w:val="left"/><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/>"#,
        r#"</w:rPr></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#,
    );
    let path = write(
        directory.path(),
        "bullet.docx",
        &zip_parts(&[
            ("word/document.xml", &symbol_docx(blocks)),
            ("word/numbering.xml", numbering.as_bytes()),
        ]),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "bullet.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "the bullet draws the mapped check: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a symbol bullet raises no note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(
        ink(picture).is_some(),
        "the bullet's mapped character is ink on the page"
    );
}

/// One shape box holding `body` as its text body, at a visible place on the slide.
fn symbol_pptx_shape(body: &str) -> String {
    format!(
        concat!(
            r#"<p:sp><p:spPr><a:xfrm><a:off x="838200" y="838200"/>"#,
            r#"<a:ext cx="6858000" cy="1143000"/></a:xfrm></p:spPr>"#,
            r#"<p:txBody>{body}</p:txBody></p:sp>"#,
        ),
        body = body,
    )
}

#[test]
fn a_pptx_symbol_run_draws_the_mapped_character() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(
        r#"<a:bodyPr/><a:p><a:r><a:rPr lang="en-US"><a:sym typeface="Wingdings"/></a:rPr><a:t>ü</a:t></a:r></a:p>"#,
    );
    let path = write(
        directory.path(),
        "symbol.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "symbol.pptx", faces())
    else {
        panic!("the deck renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "the symbol run reports the mapped check: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a mapped symbol run raises no note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(ink(picture).is_some(), "the mapped character is ink");
}

#[test]
fn a_pptx_run_naming_a_symbol_face_through_latin_raises_no_substitution_note() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(
        r#"<a:bodyPr/><a:p><a:r><a:rPr lang="en-US"><a:latin typeface="Wingdings"/></a:rPr><a:t>ü</a:t></a:r></a:p>"#,
    );
    let path = write(
        directory.path(),
        "latin-symbol.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "latin-symbol.pptx", faces()) else {
        panic!("the deck renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('ü')),
        "a run naming a symbol face through latin draws its ordinary text: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains('\u{2713}')),
        "the ordinary text is not symbol-mapped: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "a symbol face is never a class stand-in: {notes:?}"
    );
}

#[test]
fn a_pptx_bullet_character_inherits_the_face_below_it() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(concat!(
        r#"<a:bodyPr/><a:p><a:pPr marL="342900" indent="-342900">"#,
        r#"<a:buChar char="ü"/></a:pPr>"#,
        r#"<a:r><a:rPr lang="en-US"/><a:t>item</a:t></a:r></a:p>"#,
    ));
    let default_style = r#"<p:defaultTextStyle><a:lvl1pPr><a:buFont typeface="Wingdings"/></a:lvl1pPr></p:defaultTextStyle>"#;
    let path = write(
        directory.path(),
        "inherited-bullet-face.pptx",
        &common::pptx_shapes_package_with(&shapes, default_style),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "inherited-bullet-face.pptx", faces())
    else {
        panic!("the deck renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "the bullet inherits the symbol face from the style below it: {lines:?}"
    );
    assert!(all_notes(&pages, &notes).is_empty(), "{notes:?}");
}

#[test]
fn a_pptx_symbol_face_bullet_draws_the_mapped_marker() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(concat!(
        r#"<a:bodyPr/><a:p><a:pPr marL="342900" indent="-342900">"#,
        r#"<a:buFont typeface="Wingdings"/><a:buChar char="ü"/></a:pPr>"#,
        r#"<a:r><a:rPr lang="en-US"/><a:t>item</a:t></a:r></a:p>"#,
    ));
    let path = write(
        directory.path(),
        "bullet.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "bullet.pptx", faces())
    else {
        panic!("the deck renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "the bullet draws the mapped check: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a symbol bullet raises no note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(ink(picture).is_some(), "the mapped bullet is ink");
}

#[test]
fn a_pptx_symbol_face_numbered_bullet_maps_its_marker() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(concat!(
        r#"<a:bodyPr/><a:p><a:pPr marL="342900" indent="-342900">"#,
        r#"<a:buFont typeface="Wingdings"/><a:buAutoNum type="arabicPeriod"/></a:pPr>"#,
        r#"<a:r><a:rPr lang="en-US"/><a:t>item</a:t></a:r></a:p>"#,
    ));
    let path = write(
        directory.path(),
        "numbered.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "numbered.pptx", faces())
    else {
        panic!("the deck renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{1F5C1}')),
        "the numbered bullet maps its marker through the face: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a mapped numbered bullet raises no note: {notes:?}"
    );
}

#[test]
fn an_xlsx_symbol_face_cell_draws_the_mapped_character() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>üü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = xlsx_styles(concat!(
        r#"<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font>"#,
        r#"<font><sz val="11"/><name val="Wingdings"/></font></fonts>"#,
        r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="1"/></cellStyleXfs>"#,
        r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" xfId="0" applyFont="0"/></cellXfs>"#,
    ));
    let path = write(
        directory.path(),
        "symbol.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "symbol.xlsx", faces())
    else {
        panic!("the workbook renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("\u{2713}\u{2713}")),
        "the cell reports the mapped checks without a space between them: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("\u{2713} \u{2713}")),
        "symbol pieces are not separated by a space: {lines:?}"
    );
    assert!(
        reading_text(&path, "symbol.xlsx", directory.path()).contains("\u{2713}\u{2713}"),
        "the reading agrees with the page"
    );
    let notes = all_notes(&pages, &notes);
    assert!(notes.is_empty(), "a symbol cell raises no note: {notes:?}");
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(ink(picture).is_some(), "the mapped character is ink");
}

#[test]
fn a_word_run_naming_a_symbol_face_through_rfonts_maps_its_text() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr>"#,
        r#"<w:t>ü</w:t></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "rfonts.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "rfonts.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "the run maps its slot through the face it names: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a mapped symbol run raises no note: {notes:?}"
    );
}

#[test]
fn a_word_symbol_face_holding_the_mapped_character_draws_in_that_face() {
    let directory = scratch();
    let blocks = r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r></w:p>"#;
    let path = write(
        directory.path(),
        "mapped.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let held = Faces::of(vec![
        Builder::new("Wingdings")
            .glyph(1, 600, &SQUARE_OUTLINE)
            .map('\u{2713}', 1)
            .build(),
    ]);
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "mapped.docx", &held)
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    assert!(
        pages[0].faces.iter().any(|face| face == "Wingdings"),
        "the face that holds the mapped character draws it: {:?}",
        pages[0].faces
    );
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{2713}')),
        "{lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        notes.is_empty(),
        "a mapped symbol run raises no note: {notes:?}"
    );
}

#[test]
fn a_word_symbol_without_a_code_reads_and_draws_as_unknown() {
    let directory = scratch();
    let blocks = r#"<w:p><w:r><w:sym w:font="Wingdings"/></w:r></w:p>"#;
    let path = write(
        directory.path(),
        "missing-code.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "missing-code.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("[symbol Wingdings ?]")),
        "a missing code prints the bracketed mark: {lines:?}"
    );
    let named = vocabulary().marks.format(
        "render_symbol_unknown",
        &[("face", "Wingdings"), ("code", "?")],
    );
    assert!(pages[0].notes.contains(&named), "{:?}", pages[0].notes);
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "no substitution note: {notes:?}"
    );
    assert!(
        !notes.iter().any(|note| note.contains("missing-glyph box")),
        "the symbol note is not also a missing-glyph note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(ink(picture).is_some(), "the box is ink on the page");
}

#[test]
fn a_pptx_symbol_without_a_face_draws_a_box_and_names_the_code() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(
        r#"<a:bodyPr/><a:p><a:r><a:rPr lang="en-US"><a:sym/></a:rPr><a:t>ü</a:t></a:r></a:p>"#,
    );
    let path = write(
        directory.path(),
        "no-face.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "no-face.pptx", faces())
    else {
        panic!("the deck renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("[symbol ? 00FC]")),
        "a symbol with no face prints its mark: {lines:?}"
    );
    let named = vocabulary()
        .marks
        .format("render_symbol_unknown", &[("face", "?"), ("code", "00FC")]);
    assert!(pages[0].notes.contains(&named), "{:?}", pages[0].notes);
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "no substitution note: {notes:?}"
    );
    assert!(
        !notes.iter().any(|note| note.contains("missing-glyph box")),
        "the symbol note is not also a missing-glyph note: {notes:?}"
    );
    let picture = pages[0].picture.as_ref().expect("a picture");
    assert!(ink(picture).is_some(), "the box is ink on the page");
}

#[test]
fn a_pptx_paragraph_symbol_is_not_inherited_by_its_runs() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(concat!(
        r#"<a:bodyPr/><a:p><a:pPr><a:defRPr><a:sym typeface="Wingdings"/></a:defRPr></a:pPr>"#,
        r#"<a:r><a:rPr lang="en-US"/><a:t>ü</a:t></a:r>"#,
        r#"<a:endParaRPr><a:sym typeface="Wingdings"/></a:endParaRPr></a:p>"#,
    ));
    let path = write(
        directory.path(),
        "inherited.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "inherited.pptx", faces()) else {
        panic!("the deck renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('ü')),
        "the run's own text is not a slot code: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains('\u{2713}')),
        "the paragraph-level symbol is not inherited: {lines:?}"
    );
    assert!(all_notes(&pages, &notes).is_empty(), "{notes:?}");
}

#[test]
fn a_pptx_normal_bullet_after_a_symbol_run_is_not_symbol_mapped() {
    let directory = scratch();
    let shapes = symbol_pptx_shape(concat!(
        r#"<a:bodyPr/><a:p><a:pPr marL="342900" indent="-342900">"#,
        r#"<a:buChar char="ü"/></a:pPr>"#,
        r#"<a:r><a:rPr lang="en-US"><a:sym typeface="Wingdings"/></a:rPr><a:t>þ</a:t></a:r>"#,
        r#"</a:p>"#,
    ));
    let path = write(
        directory.path(),
        "bullet-after.pptx",
        &common::pptx_shapes_package(&shapes),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "bullet-after.pptx", faces()) else {
        panic!("the deck renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        !lines.iter().any(|line| line.contains('\u{2713}')),
        "the normal bullet is not mapped through the run's symbol face: {lines:?}"
    );
    assert!(all_notes(&pages, &notes).is_empty(), "{notes:?}");
}

#[test]
fn every_symbol_table_target_is_drawable_by_the_carried_set() {
    // The table's targets are the characters the crate promises to draw for a legacy symbol code;
    // the carried set is the same on every machine, so this answer is exact.
    let table = document_engine::vocabulary::symbols();
    let mut text = String::new();
    for face in table.faces() {
        for code in 0x20..=0xFF {
            if let Some(character) = table.map(face, code)
                && !character.is_whitespace()
            {
                text.push(character);
            }
        }
    }
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let body = format!(
        concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            r"<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
            r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
            r"</w:body></w:document>",
        ),
        escaped
    );
    let directory = scratch();
    let bytes = zip_parts(&[("word/document.xml", body.as_bytes())]);
    let path = write(directory.path(), "targets.docx", &bytes);
    let Rendered::Pages { unsupported, .. } = render(&path, "targets.docx", faces()) else {
        panic!("the document renders");
    };
    assert!(
        unsupported.is_empty(),
        "every mapped target is drawn by a carried face: {unsupported:?}"
    );
}

#[test]
fn a_word_symbol_face_named_by_a_style_is_resolved_as_a_symbol_run() {
    let directory = scratch();
    let styles = concat!(
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="character" w:styleId="SymChar"><w:rPr>"#,
        r#"<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="SymPara"><w:rPr>"#,
        r#"<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:style>"#,
        r#"</w:styles>"#,
    );
    let blocks = concat!(
        r#"<w:p><w:r><w:rPr><w:rStyle w:val="SymChar"/></w:rPr><w:t>ü</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="SymPara"/></w:pPr><w:r><w:t>ü</w:t></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "styled-symbol.docx",
        &symbol_docx_styled(blocks, styles),
    );
    let Rendered::Pages {
        pages,
        notes,
        unsupported,
        ..
    } = render(&path, "styled-symbol.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(unsupported.is_empty(), "{unsupported:?}");
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["\u{2713}", "\u{2713}"],
        "both style-inherited symbol runs draw their mapped check: {lines:?}"
    );
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "a style-inherited symbol face is never a class stand-in: {notes:?}"
    );
    let text = reading_text(&path, "styled-symbol.docx", directory.path());
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["\u{2713}", "\u{2713}"],
        "the reading resolves both style-inherited symbol runs: {text:?}"
    );
}

#[test]
fn a_word_style_overriding_one_slot_clears_an_inherited_symbol_face_on_both_sides() {
    let directory = scratch();
    let styles = concat!(
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:styleId="SymBase"><w:rPr>"#,
        r#"<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="SymChild"><w:basedOn w:val="SymBase"/><w:rPr>"#,
        r#"<w:rFonts w:eastAsia="Arial"/></w:rPr></w:style></w:styles>"#,
    );
    let blocks = r#"<w:p><w:pPr><w:pStyle w:val="SymChild"/></w:pPr><w:r><w:t>ü</w:t></w:r></w:p>"#;
    let path = write(
        directory.path(),
        "style-slot.docx",
        &symbol_docx_styled(blocks, styles),
    );
    let Rendered::Pages { pages, .. } = render(&path, "style-slot.docx", faces()) else {
        panic!("the document renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["ü"],
        "the child style's ordinary statement clears the inherited symbol face: {lines:?}"
    );
    let text = reading_text(&path, "style-slot.docx", directory.path());
    assert_eq!(
        text.trim(),
        "ü",
        "the reading and the page agree the run is ordinary: {text:?}"
    );
}

#[test]
fn a_word_no_break_hyphen_in_a_symbol_face_maps_on_both_sides() {
    let directory = scratch();
    let blocks = concat!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr>"#,
        r#"<w:noBreakHyphen/></w:r></w:p>"#,
    );
    let path = write(
        directory.path(),
        "no-break.docx",
        &zip_parts(&[("word/document.xml", &symbol_docx(blocks))]),
    );
    let Rendered::Pages { pages, .. } = render(&path, "no-break.docx", faces()) else {
        panic!("the document renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains('\u{1F4EB}')),
        "the page maps the hyphen as the symbol slot: {lines:?}"
    );
    let text = reading_text(&path, "no-break.docx", directory.path());
    assert!(
        text.contains('\u{1F4EB}'),
        "the reading maps the hyphen as the symbol slot: {text:?}"
    );
}

#[test]
fn an_unreadable_symbol_face_reaches_the_face_report() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "unreadable-symbol.docx",
        &build::docx_unreadable_symbol_face(),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "unreadable-symbol.docx", faces())
    else {
        panic!("the document renders");
    };
    assert!(
        notes
            .iter()
            .any(|note| note.contains("Wingdings") && note.contains("could not be read")),
        "the unreadable symbol face is named in the face report: {notes:?}; {:?}",
        pages[0].notes
    );
}

#[test]
fn a_malformed_xlsx_font_inheritance_does_not_symbol_map_on_one_side_only() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = wingdings_styles(concat!(
        r#"<cellStyleXfs><xf numFmtId="0" fontId="bad"/></cellStyleXfs>"#,
        r#"<cellXfs><xf numFmtId="0" fontId="0" xfId="0" applyFont="0"/></cellXfs>"#,
    ));
    let path = write(
        directory.path(),
        "malformed-font.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, .. } = render(&path, "malformed-font.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        !lines.iter().any(|line| line.contains('\u{2713}')),
        "an unreadable font declaration does not symbol-map on the page: {lines:?}"
    );
    assert!(
        !reading_text(&path, "malformed-font.xlsx", directory.path()).contains('\u{2713}'),
        "an unreadable font declaration does not symbol-map in the reading"
    );
}

#[test]
fn a_malformed_xlsx_cell_style_does_not_symbol_map_on_one_side_only() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" s="oops" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = wingdings_styles(r#"<cellXfs><xf numFmtId="0" fontId="0"/></cellXfs>"#);
    let path = write(
        directory.path(),
        "malformed-cell.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, .. } = render(&path, "malformed-cell.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["ü"],
        "an unreadable cell style draws ordinary text: {lines:?}"
    );
    let text = reading_text(&path, "malformed-cell.xlsx", directory.path());
    assert!(
        text.contains("A1: ü") && !text.contains('\u{2713}'),
        "the reading agrees the unreadable cell style is ordinary: {text:?}"
    );
}

#[test]
fn an_xlsx_stylesheet_without_cell_formats_does_not_symbol_map_on_one_side_only() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = wingdings_styles(r#"<cellStyleXfs><xf numFmtId="0" fontId="0"/></cellStyleXfs>"#);
    let path = write(
        directory.path(),
        "no-cell-formats.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, .. } = render(&path, "no-cell-formats.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["ü"],
        "a stylesheet with no cell format draws ordinary text: {lines:?}"
    );
    let text = reading_text(&path, "no-cell-formats.xlsx", directory.path());
    assert!(
        text.contains("A1: ü") && !text.contains('\u{2713}'),
        "the reading agrees the stylesheet is lost: {text:?}"
    );
}

#[test]
fn an_xlsx_underivable_number_format_shows_the_stored_value_on_both_sides() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" s="0"><v>45000.50</v></c></row>"#,
        r#"<row r="2"><c r="A2" s="1"><v>45000.50</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = xlsx_styles(concat!(
        r#"<cellStyleXfs><xf numFmtId="14"/></cellStyleXfs>"#,
        r#"<cellXfs><xf numFmtId="bad" fontId="0"/><xf numFmtId="0" xfId="bad" fontId="0"/></cellXfs>"#,
    ));
    let path = write(
        directory.path(),
        "underivable-format.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, .. } = render(&path, "underivable-format.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["45000.50", "45000.50"],
        "an underivable format draws the stored value, not a General display: {lines:?}"
    );
    let text = reading_text(&path, "underivable-format.xlsx", directory.path());
    assert!(
        text.contains("A1: 45000.50 (stored number, format not shown)")
            && text.contains("A2: 45000.50 (stored number, format not shown)"),
        "the reading agrees both formats are underivable: {text:?}"
    );
}

#[test]
fn a_relocated_xlsx_styles_part_is_read_by_both_halves() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook = concat!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let relationships = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" "#,
        r#"Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" "#,
        r#"Target="book/styles.xml"/></Relationships>"#,
    );
    let styles = wingdings_styles(r#"<cellXfs><xf numFmtId="0" fontId="0"/></cellXfs>"#);
    let path = write(
        directory.path(),
        "relocated-styles.xlsx",
        &zip_parts(&[
            ("xl/workbook.xml", workbook.as_bytes()),
            ("xl/_rels/workbook.xml.rels", relationships.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/book/styles.xml", styles.as_bytes()),
        ]),
    );
    let Rendered::Pages { pages, .. } = render(&path, "relocated-styles.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["\u{2713}"],
        "the relocated stylesheet's symbol font is drawn: {lines:?}"
    );
    assert!(
        reading_text(&path, "relocated-styles.xlsx", directory.path()).contains('\u{2713}'),
        "the reading follows the styles relationship too"
    );
}

#[test]
fn the_first_styles_relationship_in_document_order_is_read_by_both_halves() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let workbook = concat!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let relationships = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" "#,
        r#"Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" "#,
        r#"Target="first/styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" "#,
        r#"Target="second/styles.xml"/></Relationships>"#,
    );
    let first = wingdings_styles(r#"<cellXfs><xf numFmtId="0" fontId="0"/></cellXfs>"#);
    let second = xlsx_styles(
        r#"<fonts><font><name val="Arial"/></font></fonts><cellXfs><xf numFmtId="0" fontId="0"/></cellXfs>"#,
    );
    let path = write(
        directory.path(),
        "two-styles.xlsx",
        &zip_parts(&[
            ("xl/workbook.xml", workbook.as_bytes()),
            ("xl/_rels/workbook.xml.rels", relationships.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/first/styles.xml", first.as_bytes()),
            ("xl/second/styles.xml", second.as_bytes()),
        ]),
    );
    let Rendered::Pages { pages, .. } = render(&path, "two-styles.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["\u{2713}"],
        "the first styles relationship in document order is drawn: {lines:?}"
    );
    assert!(
        reading_text(&path, "two-styles.xlsx", directory.path()).contains('\u{2713}'),
        "the reading takes the same first styles relationship"
    );
}

#[test]
fn an_xlsx_styles_part_that_is_not_a_stylesheet_shows_stored_values_on_both_sides() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" s="0"><v>45000.50</v></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let path = write(
        directory.path(),
        "not-a-stylesheet.xlsx",
        &common::xlsx_package(sheet, Some("<html/>")),
    );
    let Rendered::Pages { pages, .. } = render(&path, "not-a-stylesheet.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["45000.50"],
        "a part that is no stylesheet draws the stored value: {lines:?}"
    );
    let text = reading_text(&path, "not-a-stylesheet.xlsx", directory.path());
    assert!(
        text.contains("A1: 45000.50 (stored number, format not shown)"),
        "the reading agrees the formats are lost: {text:?}"
    );
}

#[test]
fn an_xlsx_symbol_font_inherited_from_a_row_or_column_maps_on_both_sides() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cols><col min="1" max="1" style="1"/></cols><sheetData>"#,
        r#"<row r="1" s="1" customFormat="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#,
    );
    let styles = xlsx_styles(concat!(
        r#"<fonts><font><name val="Calibri"/></font><font><name val="Wingdings"/></font></fonts>"#,
        r#"<cellXfs><xf numFmtId="0" fontId="0"/><xf numFmtId="0" fontId="1"/></cellXfs>"#,
    ));
    let path = write(
        directory.path(),
        "row-col.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, .. } = render(&path, "row-col.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let lines: Vec<&str> = pages[0]
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["\u{2713}", "\u{2713}"],
        "row and column default symbol styles map on the page: {lines:?}"
    );
    let text = reading_text(&path, "row-col.xlsx", directory.path());
    assert!(
        text.contains("A1: \u{2713}") && text.contains("A2: \u{2713}"),
        "the reading maps the row and column default symbol styles: {text:?}"
    );
}

#[test]
fn an_xlsx_hashed_symbol_cell_does_not_name_the_symbol_face_as_a_substitute() {
    let directory = scratch();
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" s="0"><v>12345678901234567890</v></c></row>"#,
        r#"</sheetData><cols><col min="1" max="1" width="2" customWidth="1"/></cols></worksheet>"#,
    );
    let styles = wingdings_styles(r#"<cellXfs><xf numFmtId="0" fontId="0"/></cellXfs>"#);
    let path = write(
        directory.path(),
        "hashed-symbol.xlsx",
        &common::xlsx_package(sheet, Some(&styles)),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "hashed-symbol.xlsx", faces()) else {
        panic!("the workbook renders");
    };
    let notes = all_notes(&pages, &notes);
    assert!(
        !names_a_face_choice(&notes),
        "a hashed symbol-font cell names no substitute face: {notes:?}"
    );
}

#[test]
fn a_pdf_page_names_what_it_could_not_draw() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "render-limits.pdf",
        &build::pdf_render_limits(),
    );
    let Rendered::Pages { pages, notes, .. } = render(&path, "render-limits.pdf", faces()) else {
        panic!("the file renders");
    };
    let marks = &vocabulary().marks;
    assert_eq!(pages.len(), 9);
    assert!(notes.is_empty(), "no document note: {notes:?}");
    assert_eq!(
        pages[0]
            .notes
            .iter()
            .filter(|line| **line == marks.get("render_pdf_font_fallback"))
            .count(),
        1,
        "the font warning is one note however many interpretations met it: {:?}",
        pages[0].notes
    );
    assert!(pages[0].unshown.is_empty());
    assert!(
        pages[1]
            .unshown
            .iter()
            .any(|line| line == "1 picture not drawn"),
        "the undecodable picture is the page's loss: {:?}",
        pages[1].unshown
    );
    assert!(pages[1].notes.is_empty());
    for page in &pages[2..4] {
        assert!(
            page.unshown
                .iter()
                .any(|line| line == "1 annotation not drawn"),
            "an annotation the page did not draw is named: {:?}",
            page.unshown
        );
        assert!(page.notes.is_empty());
    }
    let group = marks.get("render_pdf_group_uncomposited");
    for page in &pages[4..7] {
        assert!(
            page.notes.iter().any(|line| line == group),
            "{:?}",
            page.notes
        );
        assert!(page.unshown.is_empty());
    }
    for page in &pages[7..] {
        assert!(
            page.notes.is_empty(),
            "a plain group is left alone: {:?}",
            page.notes
        );
        assert!(page.unshown.is_empty());
    }
}

#[test]
fn a_pdf_annotation_is_named_only_when_content_and_not_drawn() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "annotations.pdf",
        &build::pdf_render_annotations(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "annotations.pdf", faces()) else {
        panic!("the file renders");
    };
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line == "6 annotations not drawn"),
        "content annotations nothing was drawn for are named once each: {:?}",
        pages[0].unshown
    );
    assert!(pages[0].notes.is_empty(), "{:?}", pages[0].notes);
}

#[test]
fn a_pdf_group_is_named_only_when_it_cannot_be_composited_as_stated() {
    let directory = scratch();
    let path = write(directory.path(), "groups.pdf", &build::pdf_render_groups());
    let Rendered::Pages { pages, .. } = render(&path, "groups.pdf", faces()) else {
        panic!("the file renders");
    };
    let group = vocabulary().marks.get("render_pdf_group_uncomposited");
    let named = [0, 1, 2, 3, 6, 8, 9, 11, 15, 16, 17, 18];
    for (index, page) in pages.iter().enumerate() {
        let has = page.notes.iter().any(|line| line == group);
        assert_eq!(
            has,
            named.contains(&index),
            "page {}: {:?}",
            index + 1,
            page.notes
        );
        assert_eq!(
            page.notes.len(),
            usize::from(has),
            "page {}: {:?}",
            index + 1,
            page.notes
        );
        assert!(page.unshown.is_empty());
    }
}

#[test]
fn a_pdf_group_edge_is_named_only_when_the_interpreter_draws_it() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "group-edges.pdf",
        &build::pdf_render_group_edges(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "group-edges.pdf", faces()) else {
        panic!("the file renders");
    };
    let group = vocabulary().marks.get("render_pdf_group_uncomposited");
    let named = [2, 3, 5, 6, 8, 12, 13, 16, 17, 21, 23, 25, 30, 31, 32, 35];
    for (index, page) in pages.iter().enumerate() {
        assert_eq!(
            page.notes.iter().any(|line| line == group),
            named.contains(&index),
            "page {}: {:?}",
            index + 1,
            page.notes
        );
    }
}

#[test]
fn a_pdf_group_route_and_undrawn_content_are_named_only_when_the_interpreter_draws_them() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "group-more.pdf",
        &build::pdf_render_group_more(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "group-more.pdf", faces()) else {
        panic!("the file renders");
    };
    let group = vocabulary().marks.get("render_pdf_group_uncomposited");
    let named = [1, 4, 5, 6, 12, 13, 19, 22, 28, 29, 30, 31];
    for (index, page) in pages.iter().enumerate() {
        assert_eq!(
            page.notes.iter().any(|line| line == group),
            named.contains(&index),
            "page {}: {:?}",
            index + 1,
            page.notes
        );
    }
}

#[test]
fn a_pdf_scan_reports_its_bound_rather_than_walking_without_end() {
    let directory = scratch();
    let path = write(directory.path(), "deep-forms.pdf", &build::pdf_deep_forms());
    let Rendered::Pages { pages, .. } = render(&path, "deep-forms.pdf", faces()) else {
        panic!("the file renders");
    };
    let expected = vocabulary()
        .marks
        .get("render_pdf_scan_depth_truncated")
        .to_string();
    assert!(
        pages[0].unshown.contains(&expected),
        "the scan's bound is reported: {:?}",
        pages[0].unshown
    );
    let path = write(
        directory.path(),
        "cyclic-forms.pdf",
        &build::pdf_cyclic_forms(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "cyclic-forms.pdf", faces()) else {
        panic!("the file renders");
    };
    assert_eq!(pages.len(), 2, "every page the file states");
    for page in &pages {
        assert!(
            page.unshown.contains(&expected),
            "a cycle reports that the scan stopped short: {:?}",
            page.unshown
        );
    }
    let path = write(
        directory.path(),
        "deep-color-space.pdf",
        &build::pdf_deep_color_space(),
    );
    let Rendered::Pages { pages, .. } = render(&path, "deep-color-space.pdf", faces()) else {
        panic!("the file renders");
    };
    assert!(
        pages[0].unshown.contains(&expected),
        "a deep color space reports that the scan stopped short: {:?}",
        pages[0].unshown
    );
}

#[test]
fn a_pdf_page_drawn_in_several_passes_names_an_undecodable_picture_once() {
    use document_engine::test_support::font::SQUARE_OUTLINE;
    let mut document =
        lopdf::Document::load_mem(&build::pdf_mixed_script_composite()).expect("a readable PDF");
    let page = *document.get_pages().values().next().expect("one page");
    let image = document.add_object(lopdf::Stream::new(
        lopdf::Dictionary::from_iter([
            ("Type", lopdf::Object::Name(b"XObject".to_vec())),
            ("Subtype", lopdf::Object::Name(b"Image".to_vec())),
            ("Width", 4.into()),
            ("Height", 2.into()),
            ("ColorSpace", lopdf::Object::Name(b"DeviceRGB".to_vec())),
            ("BitsPerComponent", 8.into()),
            ("Filter", lopdf::Object::Name(b"DCTDecode".to_vec())),
        ]),
        b"not a jpeg image".to_vec(),
    ));
    let draw = document.add_object(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        b"q 40 0 0 40 40 40 cm /Im1 Do Q".to_vec(),
    ));
    {
        let page = document
            .get_object_mut(page)
            .expect("the page")
            .as_dict_mut()
            .expect("a dict");
        let resources = page
            .get_mut(b"Resources")
            .expect("resources")
            .as_dict_mut()
            .expect("a dict");
        let mut xobjects = lopdf::Dictionary::new();
        xobjects.set("Im1", lopdf::Object::Reference(image));
        resources.set("XObject", xobjects);
        let previous = page.get(b"Contents").expect("contents").clone();
        page.set(
            "Contents",
            lopdf::Object::Array(vec![previous, lopdf::Object::Reference(draw)]),
        );
    }
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("a written PDF");
    let directory = scratch();
    let path = write(directory.path(), "mixed-image.pdf", &bytes);
    let latin = Builder::new("Fixture Latin")
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 600, &SQUARE_OUTLINE)
        .map('A', 2)
        .build();
    let han = Builder::new("Fixture Han")
        .glyph(1, 250, &[])
        .map(' ', 1)
        .glyph(2, 1000, &SQUARE_OUTLINE)
        .map('\u{4E2D}', 2)
        .build();
    let Rendered::Pages { pages, .. } =
        render(&path, "mixed-image.pdf", &Faces::of(vec![latin, han]))
    else {
        panic!("the file renders");
    };
    assert!(
        pages[0]
            .unshown
            .iter()
            .any(|line| line == "1 picture not drawn"),
        "the picture is one loss however many passes drew the page: {:?}",
        pages[0].unshown
    );
    assert_eq!(
        pages[0]
            .unshown
            .iter()
            .filter(|line| *line == "1 picture not drawn")
            .count(),
        1
    );
}
