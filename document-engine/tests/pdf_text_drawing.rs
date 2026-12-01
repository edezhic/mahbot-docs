//! The graphics state a `pdf_text` mark is drawn under, frozen, and the text a written PDF states
//! for a run that was shaped.
//!
//! The canonical model compares a page's text runs and its path operators, and states that it does
//! not compare the colour, line width or dash a painted path is drawn under. The two-writer
//! comparison that pinned those operands retired with the producing kit, and no recorded case
//! distinguishes one stroke colour or width from another, so the first part of this file pins what
//! the crate draws for the one path it paints itself — a stamped mark's box — as the operators it
//! writes. Those values are the kit's and are frozen expectations: nothing can re-derive them, and a
//! change here is a deliberate replacement rather than a re-capture.
//!
//! The second part reads a written PDF back: a word of a complex script is drawn, written, and its
//! `/ToUnicode` map read, so that what an extractor gets is what was typed. The map states a unit's
//! characters at the first glyph that draws it — a conjunct keeps its virama, a ligature its second
//! letter — which is what those tests assert.

use document_engine::operation::{Destination, Request, execute};
use document_engine::test_support::documents::BASIC_PDF;
use serde_json::{Map, Value, json};

/// Draw `text` into the first page of a copy of the two-page fixture, stamped when `stamp` is set,
/// and answer the page's decompressed content stream.
fn drawn(name: &str, values: Value) -> String {
    let directory = tempfile::TempDir::new().expect("a temporary directory");
    let input = directory.path().join("input.pdf");
    std::fs::write(&input, (BASIC_PDF.build)()).expect("the fixture is written");
    let mut request = Map::new();
    request.insert("input".to_string(), json!(input.to_string_lossy()));
    if let Value::Object(values) = values {
        request.extend(values);
    }
    let outcome = execute(&Request {
        operation: "pdf_text".to_string(),
        values: request,
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: name.to_string(),
        },
    });
    assert_eq!(
        outcome.failure, None,
        "{name}: the mark was refused: {:?}",
        outcome.failure
    );
    let bytes = std::fs::read(&outcome.outputs[0]).expect("the produced file");
    let document = pdf_extract::Document::load_mem(&bytes).expect("a readable PDF");
    let page = document
        .get_pages()
        .into_iter()
        .next()
        .map(|(_, id)| id)
        .expect("the file holds a page");
    let content = document
        .get_page_content(page)
        .expect("the page's content stream");
    String::from_utf8_lossy(&content).into_owned()
}

/// The operators that draw a stamped mark, with the text state that draws the mark itself.
#[test]
fn a_stamped_mark_is_drawn_with_the_frozen_graphics_state() {
    let content = drawn("stamped", json!({ "text": "Draft", "stamp": true }));
    assert!(
        content.contains("0.7 0 0 RG 1.5 w"),
        "the stamp's box is stroked in the frozen colour and width: {content:?}"
    );
    // The block states the fill only: each run states its own font and size in the `Tf` beside its
    // matrix, and nothing in the block consumes a text leading, so neither stands at its head.
    assert!(
        content.contains("BT 0 0 0 rg") && !content.contains(" TL"),
        "an unstated colour is the frozen default, and no leading is stated: {content:?}"
    );
    assert!(
        content.contains("/NotoSans-Regular 12 Tf 1 0 0 1"),
        "an unstated size is the frozen default, stated by the run itself: {content:?}"
    );
    // The box is a closed path: four corners, then `h S` — not a filled shape.
    assert!(
        content.contains("0 0 m 0 "),
        "the box starts at its own origin: {content:?}"
    );
    assert!(
        content.trim_end().ends_with("ET Q"),
        "the mark closes its own graphics state: {content:?}"
    );
}

/// A caller's colour and size are written where the frozen defaults would be.
#[test]
fn a_stated_colour_and_size_replace_the_frozen_defaults() {
    let content = drawn(
        "coloured",
        json!({ "text": "Draft", "color": "#ff8000", "size": 20 }),
    );
    assert!(
        content.contains("BT 1 0.5019607843137255 0 rg")
            && content.contains("/NotoSans-Regular 20 Tf"),
        "the caller's colour and size are the ones drawn: {content:?}"
    );
    assert!(
        !content.contains("0.7 0 0 RG"),
        "a mark with no stamp draws no box: {content:?}"
    );
}

/// An unstamped mark states no box at all, so the stroke never appears.
#[test]
fn an_unstamped_mark_states_no_stroke() {
    let content = drawn("plain", json!({ "text": "Draft" }));
    assert!(
        !content.contains("RG") && !content.contains(" w "),
        "no stroke operator is written: {content:?}"
    );
}

/// Write `text` into a PDF and read the produced file back: what an agent that wrote a document and
/// then read it gets.
fn round_trip(name: &str, text: &str) -> String {
    let directory = tempfile::TempDir::new().expect("a temporary directory");
    let input = directory.path().join("input.pdf");
    std::fs::write(&input, (BASIC_PDF.build)()).expect("the fixture is written");
    let mut request = Map::new();
    request.insert("input".to_string(), json!(input.to_string_lossy()));
    request.insert("text".to_string(), json!(text));
    let outcome = execute(&Request {
        operation: "pdf_text".to_string(),
        values: request,
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: name.to_string(),
        },
    });
    assert_eq!(outcome.failure, None, "{name}: the mark was refused");
    let produced = std::path::PathBuf::from(&outcome.outputs[0]);
    let reading = document_engine::reading::read(&produced, name, directory.path());
    let document_engine::reading::Reading::Text { text, .. } = reading else {
        panic!("{name}: the produced file reads as {reading:?}");
    };
    text
}

#[test]
fn a_conjunct_round_trips_through_the_written_file() {
    // A syllable states its characters at the glyph that draws the cluster, so the virama survives and
    // a pre-base sign reads after its base: a map stating one character per glyph would answer
    // `िहनदी` for `हिन्दी`.
    let text = round_trip("devanagari", "हिन्दी");
    assert!(text.contains("हिन्दी"), "the syllable reads back: {text:?}");
}

#[test]
fn a_ligature_round_trips_through_the_written_file() {
    // The same rule for a ligature: the glyph one pair of letters is drawn as states both of them.
    let text = round_trip("arabic", "لا");
    assert!(text.contains("لا"), "the pair reads back: {text:?}");
}
