//! Template filling, end to end and by its sentences.
//!
//! `fill_template` is the surface with the least of its own coverage for what the recording corpus
//! exercises: the corpus compares a filled package against the recorded baseline, and the crate's own
//! tests reach the fill through one helper or two. This file states what the operation says and
//! what it leaves, for all three OOXML families, with the sentences written as literals — the
//! words a caller's user reads, not a value read back out of the vocabulary. `vocabulary.json` is
//! the one non-test home of those words; `tests/sentences.rs` freezes every sentence the producing
//! half prints, the fill's included, so a reworded sentence is a reviewed diff in both files.
//!
//! Every test drives `operation::execute` and reads the produced package back with the crate's own
//! reader, so a fill that writes a package nothing can open fails here rather than in a comparison.
//!
//! The section cases are the Word and presentation families': a section is docxtemplater's
//! construct, and only those two families render one. The workbook family's filler is the plain
//! `{name}` pass and has no sections — a section tag in a cell is a name no value answers for, and
//! the test below states that rather than pretending the feature is there. For the same reason the
//! nesting bound has one witness: a section walk is the Word and presentation path's, and only a
//! Word sample can be built past the bound from `test_support`.
//!
//! Two sentences end in a value rather than in the engine's own words — the operating system's
//! message for a sample that is not there, and the container library's for one that is not a
//! package — so those are asserted up to the value, and the words before it are asserted whole.

use document_engine::operation::{Destination, Outcome, Request, execute};
use document_engine::reading::{Reading, read};
use document_engine::render::{Faces, Rendered, render};
use document_engine::test_support::documents::{
    DECK_AS_DOCX, FILL_DOT_DOCX, FILL_DOT_XLSX, FILL_LIST_DOCX, FILL_NESTED_DOCX, FILL_NOTES_PPTX,
    FILL_OWN_SECTIONS_DOCX, FILL_REPEATED_SECTION_DOCX, FILL_ROWS_DOCX,
    FILL_SECTION_OUTSIDE_BODY_DOCX, FILL_SECTIONS_DOCX, FILL_STRINGS_XLSX, FILL_TABLE_PPTX,
    FILL_TAGS_PPTX, FILL_TWO_ROW_TABLE_PPTX, FILL_UNREADABLE_DOCX, FILL_WORD_AS_XLSX,
    TEMPLATE_DOCX, TEMPLATE_PPTX, TEMPLATE_XLSX, WORD_AS_PPTX,
};
use document_engine::test_support::{Document, build, part};
use document_engine::vocabulary::vocabulary;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// A fresh directory for one test's files.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// Write `bytes` into `directory` under `name` and answer the path.
fn sample(directory: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("the sample is written");
    path
}

/// Write `document` into `directory` under its own name and answer the path.
fn document_in(directory: &Path, document: Document) -> PathBuf {
    sample(directory, document.name, &(document.build)())
}

/// Fill `template` with `values` into `directory`, under the base name `filled`.
fn fill(directory: &Path, template: &Path, format: &str, values: Value) -> Outcome {
    let mut request = Map::new();
    request.insert("template".to_string(), json!(template.to_string_lossy()));
    request.insert("format".to_string(), json!(format));
    request.insert("values".to_string(), values);
    execute(&Request {
        operation: "fill_template".to_string(),
        values: request,
        destination: Destination {
            directory: directory.to_path_buf(),
            base_name: "filled".to_string(),
        },
    })
}

/// The one file a fill produced, with the answer's own account of what it left.
fn produced(outcome: &Outcome) -> PathBuf {
    assert_eq!(
        outcome.failure, None,
        "the sample was refused: {:?}",
        outcome.failure
    );
    assert_eq!(outcome.outputs.len(), 1, "{outcome:?}");
    outcome.outputs[0].clone()
}

/// The refusal a fill answered, with its reason.
fn refusal(outcome: &Outcome) -> String {
    let failure = outcome.failure.clone().expect("the sample is refused");
    failure.reason
}

/// The text the produced file reads back as.
fn text_of(path: &Path) -> String {
    let shown = path.display().to_string();
    let out = path.parent().expect("a directory").join("read");
    match read(path, &shown, &out) {
        Reading::Text { text, .. } => text,
        other => panic!("the filled package could not be read: {other:?}"),
    }
}

/// The `a16:rowId` every row of a presentation slide carries, in the order it draws them.
fn row_ids(slide: &str) -> Vec<&str> {
    slide
        .split("<a16:rowId")
        .skip(1)
        .filter_map(|rest| rest.split("val=\"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// The first section properties a Word body states, without the tags around them.
fn first_section(body: &str) -> &str {
    body.split_once("<w:sectPr")
        .and_then(|(_, rest)| rest.split_once('>'))
        .map(|(_, properties)| properties)
        .and_then(|properties| properties.split_once("</w:sectPr>"))
        .map(|(properties, _)| properties)
        .expect("the first copy states a section")
}

/// Assert no two rows of `slide` carry the same id.
fn assert_distinct(ids: &[&str], slide: &str) {
    let mut distinct = ids.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        ids.len(),
        "every row carries an id of its own: {slide}"
    );
}

// ── the Word family ──────────────────────────────────────────────────────────────────────────

#[test]
fn a_word_sample_fills_every_placeholder_it_states() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada", "city": "Minsk" }),
    );
    let filled = produced(&outcome);
    assert!(outcome.missing.is_empty(), "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(2), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("Hello Ada from Minsk"),
        "the filled sentence is not in the reading: {text:?}"
    );
    assert!(
        !text.contains("{name}"),
        "a placeholder survived the fill: {text:?}"
    );
}

#[test]
fn a_word_sample_left_unfilled_names_the_placeholder_it_left() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    let filled = produced(&outcome);
    assert_eq!(outcome.missing, vec!["city".to_string()], "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(2), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("Hello Ada from {city}"),
        "the unfilled placeholder is not left as it was written: {text:?}"
    );
}

#[test]
fn a_name_the_template_states_is_one_line_in_the_answer() {
    // A tag's name is the document's own text, so a break inside one would add a line to the answer
    // the engine did not write. The name is flattened where it becomes answer text, as every
    // document-sourced name the reading half reports is.
    let directory = scratch();
    let body = "<w:p><w:r><w:t xml:space=\"preserve\">{a\nb}</w:t></w:r></w:p>";
    let template = sample(
        directory.path(),
        "broken-name.docx",
        &build::docx_fill_body(body),
    );
    let outcome = fill(directory.path(), &template, "docx", json!({}));
    assert_eq!(outcome.missing, vec![r"a\nb".to_string()], "{outcome:?}");
    let listed = scratch();
    let outcome = fill(listed.path(), &template, "docx", json!({ "a\nb": ["Ada"] }));
    let reason = refusal(&outcome);
    assert!(
        reason.contains(r#"the value for "a\nb" must be text, a number or a boolean"#),
        "{reason}"
    );
    // A compile failure quotes the tag the document states, and that line is one line too.
    let unclosed = scratch();
    let template = sample(
        unclosed.path(),
        "unclosed-name.docx",
        &build::docx_fill_body(
            r#"<w:p><w:r><w:t xml:space="preserve">{#a
b}</w:t></w:r></w:p>"#,
        ),
    );
    let outcome = fill(unclosed.path(), &template, "docx", json!({}));
    let reason = refusal(&outcome);
    assert!(
        reason.contains(r#"The loop with tag "a\nb" is unclosed"#),
        "{reason}"
    );
}

#[test]
fn a_header_reference_whose_attributes_start_on_the_next_line_is_dropped_too() {
    // XML allows a tag's attributes to begin on the line below its name, and the lexer reads such a
    // tag as the header reference element: the copies past the first still drop it, so only the
    // first copy and the trailing section state one.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "wrapped-header.docx",
        &build::docx_fill_wrapped_header_ref(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("<w:headerReference").count(),
        2,
        "the first copy's and the trailing section's: {body}"
    );
}

#[test]
fn a_table_whose_tags_are_spaced_is_repaired_the_same_way() {
    // The repair walk reads a table's, row's and cell's end tags however they are spelled: the cell
    // that holds no paragraph gets one and the table that holds no row is dropped, as for `</w:tc>`.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-empty-table.docx",
        &build::docx_fill_spaced_empty_table(),
    );
    let outcome = fill(directory.path(), &template, "docx", json!({}));
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("<w:tbl>").count(),
        1,
        "the table holding no row is dropped: {body}"
    );
    assert!(
        body.contains(r#"<w:tcPr><w:tcW w:w="4675" w:type="dxa"/></w:tcPr><w:p></w:p>"#),
        "the cell holding no paragraph got one: {body}"
    );
    assert!(
        body.contains("</w:tbl ><w:p/>"),
        "the document ends with a paragraph after the table: {body}"
    );
}

#[test]
fn a_paragraph_loop_finds_a_close_tag_spelled_with_a_space() {
    // The pairing walk reads the close tag of the paragraph the closing tag sits in, however it is
    // spelled, so the loop still expands to whole paragraphs and every item renders its own.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-paragraph.docx",
        &build::docx_fill_spaced_paragraph_close(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("<w:p>").count(),
        3,
        "one paragraph per item: {body}"
    );
}

#[test]
fn a_page_break_lands_inside_a_paragraph_spelled_with_a_space() {
    // Each copy's own paragraph spells its end tag with the space XML allows, and the break the fill
    // adds lands inside it rather than in a paragraph of the break's own.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-page-break.docx",
        &build::docx_fill_spaced_page_break(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches(r#"<w:br w:type="page"/>"#).count(),
        3,
        "one break per copy: {body}"
    );
    assert_eq!(
        body.matches(r#"<w:br w:type="page"/></w:r></w:p >"#)
            .count(),
        3,
        "every break sits inside the copy's own paragraph: {body}"
    );
}

#[test]
fn a_section_close_tag_spelled_with_a_space_still_gets_the_continuous_type() {
    // XML allows whitespace before the close tag's bracket and the lexer reads such a tag as the
    // element's end, so a copy still declares itself continuous rather than starting a page of its
    // own.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-section-close.docx",
        &build::docx_fill_spaced_section_close(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches(r#"<w:type w:val="continuous"/>"#).count(),
        3,
        "each copy after the first declares itself continuous, beside the template's own trailing \
         section: {body}"
    );
}

#[test]
fn a_table_repair_reads_a_spaced_header_and_footer_close_tag() {
    // The repair that puts an empty paragraph after a table must not fire before a header's or a
    // footer's own close, however that close tag is spelled.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-repair-closes.docx",
        &build::docx_fill_spaced_repair_closes(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    let filled = produced(&outcome);
    let header = part(&filled, "word/header1.xml");
    let footer = part(&filled, "word/footer1.xml");
    assert!(
        header.contains("Cell Ada") && header.contains("</w:tbl></w:hdr >"),
        "the header's table is followed by the header's close, not an empty paragraph: {header}"
    );
    assert!(
        footer.contains("Cell Ada") && footer.contains("</w:tbl></w:ftr >"),
        "the footer's table is followed by the footer's close, not an empty paragraph: {footer}"
    );
}

#[test]
fn a_space_preserve_check_reads_a_spaced_text_close_tag() {
    // Two sections each hold an empty text element, one closing with the space XML allows and one
    // as OOXML ordinarily spells it: both stay empty, so the spaced tag takes the same branch.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "spaced-text-close.docx",
        &build::docx_fill_spaced_text_close(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "spaced": [1], "plain": [1] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert!(
        body.contains("<w:t></w:t >") && body.contains("<w:t></w:t>"),
        "both empty text elements are left as they were written: {body}"
    );
}

#[test]
fn a_word_section_renders_its_body_once_when_no_value_answers_it() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_SECTIONS_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "off": false, "flip": false, "on": true, "row": true }),
    );
    let text = text_of(&produced(&outcome));
    assert_eq!(
        text.matches("Absent body").count(),
        1,
        "a section no value answers for renders its body exactly once: {text:?}"
    );
    assert!(
        !text.contains("{#gone}"),
        "a section tag survived the fill: {text:?}"
    );
}

#[test]
fn a_word_inverted_section_renders_only_when_its_value_is_false() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_SECTIONS_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "off": false, "flip": false, "on": true, "row": true }),
    );
    let text = text_of(&produced(&outcome));
    assert!(
        text.contains("Inverted falsy body"),
        "a present-falsy inverted section renders its body: {text:?}"
    );
    assert!(
        !text.contains("Falsy body"),
        "a present-falsy section does not render its body: {text:?}"
    );
    assert!(
        !text.contains("Inverted truthy body"),
        "a present-truthy inverted section does not render its body: {text:?}"
    );
    assert!(
        !text.contains("Inverted absent body"),
        "an inverted section whose name no value answers is skipped: {text:?}"
    );
}

#[test]
fn a_word_table_row_repeats_once_per_item() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_ROWS_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "people": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                { "name": "Bo", "role": "Designer", "city": "Grodno" },
                { "name": "Cy", "role": "Writer", "city": "Vitebsk" },
            ],
            "total": "3",
        }),
    );
    let filled = produced(&outcome);
    assert!(outcome.missing.is_empty(), "{outcome:?}");
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("<w:tr").count(),
        5,
        "the table keeps its header row, renders one row per item and keeps its total row: {body}"
    );
    let text = text_of(&filled);
    for (name, city) in [("Ada", "Minsk"), ("Bo", "Grodno"), ("Cy", "Vitebsk")] {
        assert_eq!(
            text.matches(name).count(),
            1,
            "`{name}` appears in its own row only: {text:?}"
        );
        assert_eq!(
            text.matches(city).count(),
            1,
            "`{city}` appears in its own row only: {text:?}"
        );
    }
    assert!(
        text.contains("Name") && text.contains("Total"),
        "the rows around the section are kept once: {text:?}"
    );
}

#[test]
fn a_word_section_repeats_once_per_item() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_LIST_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": ["Ada", "Bo"] }),
    );
    let text = text_of(&produced(&outcome));
    assert_eq!(
        text.matches("Item Ada").count(),
        1,
        "the first item's copy renders once: {text:?}"
    );
    assert_eq!(
        text.matches("Item Bo").count(),
        1,
        "the second item's copy renders once: {text:?}"
    );
    assert!(
        !text.contains("No items"),
        "a non-empty list skips the template's own empty marker: {text:?}"
    );
}

#[test]
fn an_empty_list_produces_no_repetition_and_says_so() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(directory.path(), &template, "docx", json!({ "orders": [] }));
    let filled = produced(&outcome);
    assert_eq!(
        outcome.notes,
        vec![r#"[the section "orders" produced nothing — its value is an empty list]"#.to_string()],
        "{outcome:?}"
    );
    let text = text_of(&filled);
    assert!(
        !text.contains("Order") && !text.contains("{id}"),
        "no text from the loop survives an empty list: {text:?}"
    );
}

#[test]
fn a_templates_own_inverted_marker_is_used_instead_of_the_note() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_LIST_DOCX);
    let outcome = fill(directory.path(), &template, "docx", json!({ "items": [] }));
    let text = text_of(&produced(&outcome));
    assert!(
        text.contains("No items"),
        "the template's own marker renders the empty case: {text:?}"
    );
    assert!(
        outcome.notes.is_empty(),
        "a template that states its own marker is not also told the section produced nothing: \
         {outcome:?}"
    );
}

#[test]
fn nested_lists_repeat_one_level_at_a_time_and_read_the_enclosing_scope() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "company": "Acme",
            "orders": [
                { "id": 1, "lines": [
                    { "sku": "A", "qty": 2 },
                    { "sku": "B", "qty": 3 },
                ] },
                { "id": 2, "lines": [
                    { "sku": "C" },
                    { "sku": "D", "qty": 5 },
                ] },
            ],
        }),
    );
    let filled = produced(&outcome);
    let text = text_of(&filled);
    let expected = [
        "Order 1 for Acme",
        "A x 2",
        "B x 3",
        "Order 2 for Acme",
        "C x {qty}",
        "D x 5",
    ];
    let mut previous = 0;
    for needle in expected {
        let position = text
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} is in the reading: {text:?}"));
        assert!(
            position >= previous,
            "the order lines appear in order: {needle:?} is out of place in {text:?}"
        );
        previous = position;
    }
    assert_eq!(
        text.matches("Acme").count(),
        2,
        "a name an item lacks is read from the enclosing scope in every copy: {text:?}"
    );
    assert_eq!(
        outcome.missing,
        vec!["orders[1].lines[0].qty".to_string()],
        "a name missing inside a repeated list is reported by its whole path: {outcome:?}"
    );
}

#[test]
fn two_placeholders_of_one_name_in_one_copy_are_one_gap() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_DOCX);
    let outcome = fill(directory.path(), &template, "docx", json!({}));
    assert_eq!(
        outcome.missing,
        vec!["name".to_string(), "city".to_string()],
        "a name two placeholders of one copy lack is one gap, not two copies: {outcome:?}"
    );
}

#[test]
fn a_name_missing_from_every_item_is_one_entry_with_its_count() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "company": "Acme",
            "orders": [
                { "id": 1, "lines": [{ "sku": "A" }, { "sku": "B" }] },
                { "id": 2, "lines": [{ "sku": "C" }, { "sku": "D" }] },
            ],
        }),
    );
    assert_eq!(
        outcome.missing,
        vec!["orders[].lines[].qty (missing from 4 copies)".to_string()],
        "a name every copy of the sections that read it lacks is one entry stating how many copies \
         lacked it — every line of every order, not one section's share: {outcome:?}"
    );
}

#[test]
fn a_name_only_some_items_lack_is_named_by_each_of_them() {
    // Two of four lines state no `qty`: the answer names each item it was missing from, since
    // collapsing to a count would lose the places a reader has to fix.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "company": "Acme",
            "orders": [
                { "id": 1, "lines": [{ "sku": "A" }, { "sku": "B", "qty": 1 }] },
                { "id": 2, "lines": [{ "sku": "C", "qty": 1 }, { "sku": "D" }] },
            ],
        }),
    );
    assert_eq!(
        outcome.missing,
        vec![
            "orders[0].lines[0].qty".to_string(),
            "orders[1].lines[1].qty".to_string(),
        ],
        "a name only some items lack names each of them: {outcome:?}"
    );
}

#[test]
fn a_name_missing_from_many_items_names_a_few_and_counts_the_rest() {
    // The paths a partial gap names are bounded like every other answer: a hundred-item report that
    // lacks one name in every item names the first `template_missing_max` and counts the rest, so
    // the values cannot choose the answer's size.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let max = vocabulary().engine.template_missing_max;
    let orders: Vec<Value> = (0..max + 2)
        .map(|index| json!({ "id": index, "lines": [{ "sku": "A" }, { "sku": "B", "qty": 1 }] }))
        .collect();
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "company": "Acme", "orders": orders }),
    );
    assert_eq!(outcome.failure, None, "{outcome:?}");
    let named: Vec<&String> = outcome.missing.iter().take(max).collect();
    for (index, path) in named.iter().enumerate() {
        assert_eq!(
            path.as_str(),
            format!("orders[{index}].lines[0].qty"),
            "the first gaps are named by their own paths: {outcome:?}"
        );
    }
    assert_eq!(
        outcome.missing.len(),
        max + 1,
        "the rest of the gaps are one entry: {outcome:?}"
    );
    assert_eq!(
        outcome.missing[max],
        "orders[].lines[].qty (missing from 2 more)"
    );
}

#[test]
fn a_partial_gap_in_a_section_that_renders_once_is_still_named_by_its_item() {
    // Every copy of a repeating section lacking a name collapses to a count; a section that renders
    // one copy per order is not that, however many orders lack the name: each gap keeps its index,
    // which is the whole point of reporting where a name was missing.
    let directory = scratch();
    let body = concat!(
        "<w:p><w:r><w:t xml:space=\"preserve\">{#orders}</w:t></w:r></w:p>",
        "<w:p><w:r><w:t xml:space=\"preserve\">{#lines}</w:t></w:r></w:p>",
        "<w:p><w:r><w:t xml:space=\"preserve\">{qty}</w:t></w:r></w:p>",
        "<w:p><w:r><w:t xml:space=\"preserve\">{/lines}</w:t></w:r></w:p>",
        "<w:p><w:r><w:t xml:space=\"preserve\">{/orders}</w:t></w:r></w:p>",
    );
    let template = sample(
        directory.path(),
        "nested.docx",
        &build::docx_fill_body(body),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "orders": [
                { "lines": [{ "sku": "A" }] },
                { "lines": [{ "sku": "B" }] },
                { "lines": [{ "sku": "C", "qty": 1 }] },
            ],
        }),
    );
    assert_eq!(
        outcome.missing,
        vec![
            "orders[0].lines[0].qty".to_string(),
            "orders[1].lines[0].qty".to_string(),
        ],
        "two one-item sections are two gaps, not two copies of one section: {outcome:?}"
    );
}

#[test]
fn one_root_name_missing_from_two_parts_is_one_gap() {
    // The root scope is one copy of the whole fill, so a name neither the body nor the header
    // answers is one gap: naming its path and then counting it again would report the same place
    // twice.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "root-twice.docx",
        &build::docx_fill_root_twice(),
    );
    let outcome = fill(directory.path(), &template, "docx", json!({}));
    assert_eq!(
        outcome.missing,
        vec!["name".to_string()],
        "one name, one path: {outcome:?}"
    );
}

/// Two sections of one name, each holding a plain `{missing}`: the shape a name read in two loops of
/// the same name makes.
const TWO_LOOPS: &str = concat!(
    "<w:p><w:r><w:t xml:space=\"preserve\">{#items}</w:t></w:r></w:p>",
    "<w:p><w:r><w:t xml:space=\"preserve\">{missing}</w:t></w:r></w:p>",
    "<w:p><w:r><w:t xml:space=\"preserve\">{/items}</w:t></w:r></w:p>",
    "<w:p><w:r><w:t xml:space=\"preserve\">{#items}</w:t></w:r></w:p>",
    "<w:p><w:r><w:t xml:space=\"preserve\">{missing}</w:t></w:r></w:p>",
    "<w:p><w:r><w:t xml:space=\"preserve\">{/items}</w:t></w:r></w:p>",
);

#[test]
fn one_name_in_two_sections_counts_every_copy() {
    // The count is of the copies that lacked the name, however many sections read it: a name read
    // in two loops of the same name is counted once per copy of each.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "twice.docx",
        &build::docx_fill_body(TWO_LOOPS),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2] }),
    );
    assert_eq!(
        outcome.missing,
        vec!["items[].missing (missing from 4 copies)".to_string()],
        "the count is of every copy that lacked the name, and the two loops are one entry: \
         {outcome:?}"
    );
}

#[test]
fn a_gap_named_by_its_path_is_not_counted_again_in_the_tail() {
    // Two sections of one name, each missing the name in the same item: the path names both gaps, so
    // the answer states it once instead of naming it and then counting it as one place more.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "twice-gap.docx",
        &build::docx_fill_body(TWO_LOOPS),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [{ "missing": "here" }, {}] }),
    );
    assert_eq!(
        outcome.missing,
        vec!["items[1].missing".to_string()],
        "the path names the gap in both loops, and the tail counts no place already named: \
         {outcome:?}"
    );
}

#[test]
fn a_place_two_loops_reach_is_counted_once_in_the_tail() {
    // Past the cap a gap is counted rather than named, and the count is of places: two loops over
    // one name meet the same paths, so the same item missing the name in both is one place and not
    // two. Only the first item provides the name, so neither loop's copies are all lacking it and
    // the counted tail is what answers.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "twice-tail.docx",
        &build::docx_fill_body(TWO_LOOPS),
    );
    let max = vocabulary().engine.template_missing_max;
    let items: Vec<Value> = (0..max + 4)
        .map(|index| {
            if index == 0 {
                json!({ "missing": "here" })
            } else {
                json!({})
            }
        })
        .collect();
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": items }),
    );
    let mut expected: Vec<String> = (1..=max)
        .map(|index| format!("items[{index}].missing"))
        .collect();
    expected.push("items[].missing (missing from 3 more)".to_string());
    assert_eq!(
        outcome.missing, expected,
        "the paths past the cap are counted once however many loops reach them: {outcome:?}"
    );
}

#[test]
fn two_tags_of_one_name_in_different_sections_are_named_separately() {
    // The place a refusal is deduped by is the tag with the sections around it: a repeated section's
    // copies are one failure, but two sections holding a tag of one name are two, each named where
    // it failed.
    let directory = scratch();
    let body = concat!(
        "<w:p><w:r><w:t xml:space=\"preserve\">{#a}{x}{/a}</w:t></w:r></w:p>",
        "<w:p><w:r><w:t xml:space=\"preserve\">{#b}{x}{/b}</w:t></w:r></w:p>",
    );
    let template = sample(directory.path(), "sites.docx", &build::docx_fill_body(body));
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "a": { "x": ["A"] }, "b": { "x": ["B"] } }),
    );
    let reason = refusal(&outcome);
    assert_eq!(
        reason
            .matches("must be text, a number or a boolean, not a structure")
            .count(),
        2,
        "two tags of one name in two sections are two failures: {reason}"
    );
    assert!(
        reason.contains(r#"the value for "a.x""#) && reason.contains(r#"the value for "b.x""#),
        "each failure names the section it failed in: {reason}"
    );
}

#[test]
fn an_empty_list_is_noted_once_per_section() {
    // The note names the section's path, not each instance of it: a report whose every order has no
    // lines is told once, and it says which section was empty.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "company": "Acme",
            "orders": [
                { "id": 1, "lines": [] },
                { "id": 2, "lines": [] },
            ],
        }),
    );
    assert_eq!(
        outcome.notes,
        vec![
            r#"[the section "orders[].lines" produced nothing — its value is an empty list]"#
                .to_string()
        ],
        "{outcome:?}"
    );
}

#[test]
fn a_structure_inside_a_repetition_is_named_once() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "company": "Acme",
            "orders": [
                { "id": 1, "lines": [{ "sku": ["A"], "qty": 1 }] },
                { "id": 2, "lines": [{ "sku": ["B"], "qty": 2 }] },
            ],
        }),
    );
    let reason = refusal(&outcome);
    assert_eq!(
        reason
            .matches("must be text, a number or a boolean, not a structure")
            .count(),
        1,
        "one tag is named once however many copies reach it: {reason}"
    );
    assert!(
        reason.contains(r#"the value for "orders[0].lines[0].sku""#),
        "the sentence names the item that failed: {reason}"
    );
}

#[test]
fn a_root_dot_names_the_whole_value_map() {
    // `{.}` at the root names the request's own `values` map, which is what the refusal calls it.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_DOT_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.contains(
            r#"the value for "values" must be text, a number or a boolean, not a structure"#
        ),
        "{reason}"
    );
}

#[test]
fn a_falsy_item_provides_no_names_and_the_enclosing_scope_is_read() {
    // A value that is not a map has no members, so a name inside a copy over one is read from the
    // scope around it rather than answered with the value itself.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "sku": "root",
            "qty": 1,
            "orders": [{ "id": 1, "company": "Acme", "lines": [false, 0, ""] }],
        }),
    );
    let filled = produced(&outcome);
    let text = text_of(&filled);
    assert_eq!(
        text.matches("root x 1").count(),
        3,
        "every falsy item reads the names it does not provide from the enclosing scope: {text:?}"
    );
    assert!(outcome.missing.is_empty(), "{outcome:?}");
}

#[test]
fn a_null_item_is_a_name_no_value_answered() {
    // A null is never written as text, not even for `{.}`: docxtemplater prints its own spelling of
    // one, and this port keeps the tag and reports the item, as every other path treats a null.
    let directory = scratch();
    let body = "<w:p><w:r><w:t xml:space=\"preserve\">{#items}[{.}]{/items}</w:t></w:r></w:p>";
    let template = sample(directory.path(), "nulls.docx", &build::docx_fill_body(body));
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": ["Ada", null] }),
    );
    let filled = produced(&outcome);
    let text = text_of(&filled);
    assert!(
        text.contains("[Ada][{.}]") && !text.contains("null"),
        "a null item keeps its tag rather than being written as text: {text:?}"
    );
    assert_eq!(
        outcome.missing,
        vec!["items[1]".to_string()],
        "the item that held no value is the one reported: {outcome:?}"
    );
}

#[test]
fn a_map_sections_names_are_reported_without_an_index() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "orders": { "id": 7, "lines": [] } }),
    );
    assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    assert_eq!(
        outcome.missing,
        vec!["orders.company".to_string()],
        "a map is not a list, so its names carry no item number: {outcome:?}"
    );
}

#[test]
fn a_map_value_is_a_sections_own_scope() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({
            "orders": {
                "id": 7,
                "company": "Acme",
                "lines": [
                    { "sku": "A", "qty": 1 },
                    { "sku": "B", "qty": 2 },
                ],
            },
        }),
    );
    let filled = produced(&outcome);
    assert!(outcome.missing.is_empty(), "{outcome:?}");
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    let text = text_of(&filled);
    assert_eq!(
        text.matches("Order 7 for Acme").count(),
        1,
        "a map renders its section once with itself as the scope: {text:?}"
    );
    assert!(
        text.contains("A x 1") && text.contains("B x 2"),
        "the list inside the map repeats its own section: {text:?}"
    );
}

#[test]
fn more_copies_than_one_fill_renders_is_refused() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_LIST_DOCX);
    let bound = vocabulary().engine.template_repeat_max;
    // The sample's own copy is not the values' to pay for: a list of `bound + 1` items adds exactly
    // `bound` copies and is allowed, so the first refused list holds `bound + 2` items.
    let items: Vec<Value> = (0..=bound + 1).map(|index| json!(index)).collect();
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": items }),
    );
    let failure = outcome.failure.clone().expect("the sample is refused");
    assert!(failure.is_usage(), "{failure:?}");
    assert_eq!(
        failure.reason,
        format!("the values add more than {bound} copies of the sample's sections")
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_hundred_orders_of_a_hundred_lines_fits_the_repeat_bound() {
    // The bound counts what a list multiplies: 99 copies for the orders and 99 for each order's
    // lines, which is the report the bound's own justification cites.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NESTED_DOCX);
    let lines: Vec<Value> = (0..100)
        .map(|index| json!({ "sku": index, "qty": 1 }))
        .collect();
    let orders: Vec<Value> = (0..100)
        .map(|index| json!({ "id": index, "lines": lines }))
        .collect();
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "company": "Acme", "orders": orders }),
    );
    assert_eq!(outcome.failure, None, "{outcome:?}");
    assert_eq!(outcome.outputs.len(), 1, "{outcome:?}");
}

#[test]
fn a_fill_that_adds_too_much_text_is_refused() {
    // A copy count alone is not a bound: a sample whose section body is large asks for more than a
    // fill writes from a list far shorter than the copy bound.
    let directory = scratch();
    let large = "x".repeat(2_000_000);
    let body = format!(
        r#"<w:p><w:r><w:t xml:space="preserve">{{#rows}}</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">{large}</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">{{/rows}}</w:t></w:r></w:p>"#
    );
    let template = sample(
        directory.path(),
        "large.docx",
        &build::docx_fill_body(&body),
    );
    let rows: Vec<Value> = (0..20).map(|index| json!(index)).collect();
    let outcome = fill(directory.path(), &template, "docx", json!({ "rows": rows }));
    let reason = refusal(&outcome);
    let limit = vocabulary().engine.template_fill_max_bytes / (1024 * 1024);
    assert_eq!(
        reason,
        format!(
            "the values add more text to the sample's parts than one call fills (limit {limit} MB) \
             — hint: fill fewer items at a time"
        )
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_repeated_word_section_keeps_one_header_reference_and_declares_its_copies_continuous() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_REPEATED_SECTION_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    let section = first_section(&body);
    assert!(
        section.contains("<w:headerReference"),
        "the first copy keeps the body's header reference: {body}"
    );
    assert_eq!(
        body.matches("<w:headerReference").count(),
        2,
        "only the first copy keeps the body's header reference, and the trailing section keeps its \
         own: {body}"
    );
    assert_eq!(
        body.matches(r#"<w:type w:val="continuous"/>"#).count(),
        3,
        "each copy after the first declares itself continuous, beside the template's own trailing \
         section: {body}"
    );
}

#[test]
fn a_body_stating_two_header_references_keeps_them_in_every_copy() {
    // A copy drops the body's header and footer references only when the body states exactly one in
    // all; a body stating two keeps both in every copy, the first one included.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "two-headers.docx",
        &build::docx_fill_two_header_refs(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("<w:headerReference").count(),
        7,
        "each of the three copies keeps both of the body's reference elements, beside the \
         trailing section's own: {body}"
    );
}

#[test]
fn a_paired_header_reference_is_dropped_with_its_close_tag() {
    // A copy drops the header or footer reference element the body states with the close tag that
    // follows it, however the sample spelled that tag: one written as a pair leaves no close tag
    // behind, so the document the fill produces is still well-formed.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "paired-header.docx",
        &build::docx_fill_paired_header_ref(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    assert_eq!(
        body.matches("</w:headerReference").count(),
        1,
        "only the first copy's reference survives, with its close tag; every copy after it drops \
         the pair: {body}"
    );
    assert_eq!(
        body.matches("<w:headerReference").count(),
        2,
        "the first copy's and the trailing section's: {body}"
    );
}

#[test]
fn an_unclosed_header_reference_is_refused_by_its_part_and_fault() {
    // A reference the sample never closes is malformed XML, and an operation on a body that is not
    // well-formed refuses by naming the part and the fault rather than writing a repaired file the
    // caller did not ask for.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "unclosed-header.docx",
        &build::docx_fill_unclosed_header_ref(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let reason = refusal(&outcome);
    assert!(reason.contains("word/document.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

#[test]
fn a_body_of_two_section_breaks_reads_the_section_past_both() {
    // The section a copy after the first declares itself continuous after is the one that follows
    // the pair: past both of the breaks the body states, not the body's second one. The body states
    // no type, so nothing but that answer can put a continuous type in a copy.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "two-sections.docx",
        &build::docx_fill_two_body_sections(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "items": [1, 2, 3] }),
    );
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    let section = first_section(&body);
    assert!(
        !section.contains("w:type"),
        "the sample's own section is left as it stands: {body}"
    );
    assert_eq!(
        body.matches(r#"<w:type w:val="continuous"/>"#).count(),
        5,
        "each of the two sections of each copy after the first declares itself continuous, beside \
         the template's own trailing section: {body}"
    );
}

#[test]
fn a_section_outside_the_body_borrows_no_break() {
    // The body states a next-page section at the index every other part's section pair spans, so a
    // fill that handed the body's list to every part would insert that break into each of them.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_SECTION_OUTSIDE_BODY_DOCX);
    let outcome = fill(directory.path(), &template, "docx", json!({ "page": true }));
    let filled = produced(&outcome);
    for (name, text) in [
        ("word/header1.xml", "Header"),
        ("word/footer1.xml", "Footer"),
        ("word/footnotes.xml", "Footnote"),
        ("word/comments.xml", "Comment"),
    ] {
        let xml = part(&filled, name);
        assert!(
            !xml.contains("<w:sectPr") && !xml.contains("<w:br"),
            "{name} borrowed the body's break: {xml}"
        );
        assert_eq!(
            xml.matches(text).count(),
            1,
            "{name} rendered its section once: {xml}"
        );
        assert!(
            !xml.contains("{#page}") && !xml.contains("{/page}"),
            "{name} consumed its section tags: {xml}"
        );
    }
    assert!(
        outcome.missing.is_empty(),
        "a supplied section is not unfilled: {:?}",
        outcome.missing
    );
    let text = text_of(&filled);
    assert!(text.contains("Body"), "{text:?}");
    assert!(
        matches!(
            render(&filled, "filled.docx", Faces::carried()),
            Rendered::Pages { pages, .. } if !pages.is_empty()
        ),
        "the filled package still draws"
    );
}

#[test]
fn each_part_fills_its_own_section_breaks() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_OWN_SECTIONS_DOCX);
    let outcome = fill(directory.path(), &template, "docx", json!({ "page": true }));
    let filled = produced(&outcome);
    let body = part(&filled, "word/document.xml");
    let header = part(&filled, "word/header1.xml");
    let footer = part(&filled, "word/footer1.xml");
    for (name, xml, own, absent) in [
        (
            "word/document.xml",
            body.as_str(),
            "<w:cols",
            ["<w:docGrid", "<w:pgMar"],
        ),
        (
            "word/header1.xml",
            header.as_str(),
            "<w:docGrid",
            ["<w:cols", "<w:pgMar"],
        ),
        (
            "word/footer1.xml",
            footer.as_str(),
            "<w:pgMar",
            ["<w:cols", "<w:docGrid"],
        ),
    ] {
        assert_eq!(
            xml.matches("<w:sectPr").count(),
            1,
            "{name} holds its own section alone: {xml}"
        );
        assert_eq!(
            xml.matches(r#"<w:br w:type="page""#).count(),
            1,
            "{name} holds its own page break alone: {xml}"
        );
        assert!(
            xml.contains(own),
            "{name} keeps its own section property: {xml}"
        );
        for element in absent {
            assert!(
                !xml.contains(element),
                "{name} borrowed another part's section property {element}: {xml}"
            );
        }
    }
    assert!(
        !header.contains("w:headerReference") && !footer.contains("w:headerReference"),
        "a header or footer borrows the body's reference: {header} {footer}"
    );
    let text = text_of(&filled);
    assert!(
        text.contains("Body") && text.contains("Header") && text.contains("Footer"),
        "{text:?}"
    );
    assert!(
        matches!(
            render(&filled, "filled.docx", Faces::carried()),
            Rendered::Pages { pages, .. } if !pages.is_empty()
        ),
        "the filled package still draws"
    );
}

#[test]
fn a_word_value_that_is_a_structure_is_refused_by_its_name() {
    // A map is a section's own scope and a list repeats a section, so what is refused is a list or a
    // map where one value is expected: the shared rule, framed by the compile failure.
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": ["Ada"] }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.contains(
            r#"the value for "name" must be text, a number or a boolean, not a structure"#
        ),
        "{reason}"
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_word_sample_that_is_not_there_is_refused_by_its_name() {
    let directory = scratch();
    let template = directory.path().join("missing.docx");
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("missing.docx is not a readable .docx package: "),
        "{reason}"
    );
}

#[test]
fn a_word_sample_of_another_family_is_refused_with_a_hint() {
    let directory = scratch();
    let template = document_in(directory.path(), DECK_AS_DOCX);
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    assert_eq!(
        refusal(&outcome),
        "the sample is really a .pptx package, not the .docx one its name says — hint: rename it \
         to match its content"
    );
}

#[test]
fn a_word_sample_that_is_not_a_package_is_refused_by_its_name() {
    let directory = scratch();
    let template = sample(
        directory.path(),
        "unreadable.docx",
        &(FILL_UNREADABLE_DOCX.build)(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("unreadable.docx is not a readable .docx package: "),
        "{reason}"
    );
}

#[test]
fn a_word_sample_nested_past_the_bound_is_refused_rather_than_walked() {
    // The walk is the Word and presentation path's own; only a Word sample can be built past the
    // bound from `test_support`, so this is the nesting bound's one end-to-end witness.
    let directory = scratch();
    let bound = vocabulary().engine.template_nesting_max;
    let depth = bound + 1;
    let mut body = String::from("<w:p><w:r><w:t>");
    for level in 0..depth {
        body.push_str(&format!("{{#s{level}}}"));
    }
    body.push('x');
    for level in (0..depth).rev() {
        body.push_str(&format!("{{/s{level}}}"));
    }
    body.push_str("</w:t></w:r></w:p>");
    let template = sample(
        directory.path(),
        "nested.docx",
        &build::docx_fill_body(&body),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "docx",
        json!({ "name": "Ada" }),
    );
    assert_eq!(
        refusal(&outcome),
        format!("the sample nests sections {depth} deep, and the engine reads at most {bound}")
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

// ── the presentation family ─────────────────────────────────────────────────────────────────

#[test]
fn a_presentation_sample_fills_every_placeholder_it_states() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada" }),
    );
    let filled = produced(&outcome);
    assert!(outcome.missing.is_empty(), "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(1), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("Hello Ada"),
        "the filled slide is not in the reading: {text:?}"
    );
    assert!(
        !text.contains("{name}"),
        "a placeholder survived the fill: {text:?}"
    );
}

#[test]
fn a_presentation_sample_left_unfilled_names_the_placeholder_it_left() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_PPTX);
    let outcome = fill(directory.path(), &template, "pptx", json!({}));
    let filled = produced(&outcome);
    assert_eq!(outcome.missing, vec!["name".to_string()], "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(1), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("Hello {name}"),
        "the unfilled placeholder is not left as it was written: {text:?}"
    );
}

#[test]
fn a_presentation_section_renders_its_body_once_when_a_value_answers_it() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TAGS_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada", "sec": true, "inv": false }),
    );
    let text = text_of(&produced(&outcome));
    assert_eq!(
        text.matches("Section body").count(),
        1,
        "a section renders its body once, not once per anything: {text:?}"
    );
    assert!(
        !text.contains("{#sec}"),
        "a section tag survived the fill: {text:?}"
    );
    assert!(
        text.contains("Plain Ada"),
        "the run's text is filled: {text:?}"
    );
}

#[test]
fn a_presentation_inverted_section_renders_only_when_its_value_is_false() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TAGS_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada", "sec": true, "inv": false }),
    );
    let text = text_of(&produced(&outcome));
    assert!(
        text.contains("Inverted body"),
        "a falsy inverted section renders its body: {text:?}"
    );
    assert!(
        !text.contains("{^inv}"),
        "an inverted section tag survived the fill: {text:?}"
    );
}

#[test]
fn a_list_on_a_presenter_notes_page_is_refused_rather_than_joined() {
    // A notes page is the plain pass, with no sections: a list there is a list where one
    // value is expected, and the shared rule refuses it rather than writing the values joined.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_NOTES_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "y": ["Ada", "Bo"] }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason
            .contains(r#"the value for "y" must be text, a number or a boolean, not a structure"#),
        "{reason}"
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_presentation_table_row_repeats_once_per_item_and_the_frame_grows() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TABLE_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                { "name": "Bo", "role": "Designer", "city": "Grodno" },
            ],
            "total": "2",
        }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    let rows = slide.matches("<a:tr").count();
    assert_eq!(
        rows, 4,
        "the table keeps its header row, renders one row per item and keeps its total row: {slide}"
    );
    let text = text_of(&filled);
    for needle in ["Ada", "Grodno"] {
        assert_eq!(
            text.matches(needle).count(),
            1,
            "`{needle}` appears in its own row only: {text:?}"
        );
    }
    assert!(
        slide.contains(&format!(r#"cy="{}""#, rows as u32 * build::PPTX_ROW_HEIGHT)),
        "the frame grows by one row's height for the copy past the first, and the extension element \
         beside its extent is not the extent: {slide}"
    );
    let ids = row_ids(&slide);
    assert_eq!(
        ids,
        ["1000", "2000", "2001", "3000"],
        "the repeated row steps its id once per copy and the rows outside the section keep their \
         own: {slide}"
    );
}

#[test]
fn a_body_of_two_rows_numbers_every_row_of_every_copy_and_the_frame_holds_them() {
    // A repeated body that spans two rows gives every copy two ids, and no two rows may share one:
    // the first copy keeps the ids the sample wrote, and every copy after it numbers its rows past
    // the highest id the slide has drawn, so the sample's own gap — here a multiple of the body's row
    // count — cannot make two copies meet. The frame grows by both rows of every copy, so the height
    // it states is the height of the rows the slide draws.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TWO_ROW_TABLE_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk", "note": "first" },
                { "name": "Bo", "role": "Designer", "city": "Grodno", "note": "second" },
                { "name": "Cy", "role": "Analyst", "city": "Brest", "note": "third" },
            ],
            "total": "3",
        }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    let ids = row_ids(&slide);
    assert_eq!(
        ids,
        [
            "1000", "2000", "2004", "2005", "2006", "2007", "2008", "3000"
        ],
        "the first copy keeps the sample's own ids, each copy after it numbers both of its rows past \
         the highest id drawn, and the rows outside the section keep theirs: {slide}"
    );
    // The sample's own row height, which the frame it states must hold: a header row, three copies
    // of two rows and a total row.
    let rows = slide.matches("<a:tr").count();
    assert_eq!(rows, 8, "a header, three copies and a total: {slide}");
    assert!(
        slide.contains(&format!(r#"cy="{}""#, rows as u32 * build::PPTX_ROW_HEIGHT)),
        "the frame holds every row it draws, not the body's first row per copy: {slide}"
    );
}

#[test]
fn a_table_whose_frame_states_no_extent_grows_no_earlier_shape() {
    // The extent the fill grows is the table's own frame's. A table whose frame states none has
    // nothing to grow, so the chart drawn before it keeps its own extent.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "frameless-table.pptx",
        &build::pptx_fill_frameless_table(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                { "name": "Bo", "role": "Designer", "city": "Grodno" },
            ],
            "total": "2",
        }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    assert!(
        slide.contains(r#"cy="700000""#),
        "the chart's extent is not grown in the table's place: {slide}"
    );
}

#[test]
fn absurd_stated_row_heights_saturate_instead_of_overflowing() {
    // A body of two rows each stating the largest height a row can: summing them plainly overflows,
    // which a debug build answers as an engine failure for a document's own numbers and a release
    // build as a wrapped frame. The growth saturates instead.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "overgrown-rows.pptx",
        &build::pptx_fill_overgrown_rows_table(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk", "note": "first" },
                { "name": "Bo", "role": "Designer", "city": "Grodno", "note": "second" },
            ],
            "total": "2",
        }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    assert!(
        slide.contains(&format!(r#"cy="{}""#, i64::MAX)),
        "the frame's growth saturates rather than overflowing: {slide}"
    );
}

#[test]
fn a_row_a_nested_section_draws_is_numbered_by_the_part_too() {
    // A table a repeated row draws holds rows of its own, and a nested section numbers them whenever
    // it is a copy after the first of a repetition — of its own list or of the one around it — so a
    // row inside a copy never carries the id of a row inside another copy.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "nested-rows.pptx",
        &build::pptx_fill_nested_rows_table(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                {
                    "name": "Ada",
                    "role": "Engineer",
                    "city": "Minsk",
                    "notes": [
                        { "note": "a", "label": "b" },
                        { "note": "c", "label": "d" },
                    ],
                },
                {
                    "name": "Bo",
                    "role": "Designer",
                    "city": "Grodno",
                    "notes": [
                        { "note": "e", "label": "f" },
                        { "note": "g", "label": "h" },
                    ],
                },
            ],
            "total": "2",
        }),
    );
    let filled = produced(&outcome);
    assert!(
        outcome.missing.is_empty(),
        "both names the nested rows state answer: {outcome:?}"
    );
    let slide = part(&filled, "ppt/slides/slide1.xml");
    let ids = row_ids(&slide);
    assert_eq!(
        ids.len(),
        12,
        "a header row, two outer copies, four inner rows in each and a total row: {slide}"
    );
    assert_distinct(&ids, &slide);
    // The frame states the outer table's own rows and grows by the outer row each extra copy adds:
    // a header, two copies and a total. The rows its cell's table draws add none to that table.
    assert!(
        slide.contains(&format!(r#"cy="{}""#, 4 * build::PPTX_ROW_HEIGHT)),
        "the frame holds the outer table's rows, not the rows its cell draws: {slide}"
    );
}

#[test]
fn a_table_a_cell_draws_adds_no_row_to_the_table_around_it() {
    // The repeated row's cell holds a table of two rows that no section repeats. Those rows add no
    // row to the outer table, so the frame grows by the outer row alone, while their ids are the
    // copy's own and are numbered with it.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "static-nested-table.pptx",
        &build::pptx_fill_static_nested_table(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": [
                { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                { "name": "Bo", "role": "Designer", "city": "Grodno" },
            ],
            "total": "2",
        }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    assert_eq!(
        slide.matches("<a:tr").count(),
        8,
        "a header, two copies of a row and the two rows its cell draws, and a total: {slide}"
    );
    assert!(
        slide.contains(&format!(r#"cy="{}""#, 4 * build::PPTX_ROW_HEIGHT)),
        "the frame holds the outer table's four rows, not the two its cell draws: {slide}"
    );
    let ids = row_ids(&slide);
    assert_eq!(
        ids.len(),
        8,
        "every row of the slide carries an id: {slide}"
    );
    assert_distinct(&ids, &slide);
}

#[test]
fn a_repeated_row_that_reaches_a_following_rows_id_takes_it_as_docxtemplater_does() {
    // Only the repeated row's own id is numbered, so a table long enough for the numbering to reach
    // a following row's id gives two rows the same one — docxtemplater's own answer, and the deck
    // opens. A table that long is stated here rather than in a corpus sample.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TABLE_PPTX);
    let rows: Vec<Value> = (0..1001)
        .map(|index| json!({ "name": index, "role": "Engineer", "city": "Minsk" }))
        .collect();
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "rows": rows, "total": "1001" }),
    );
    let filled = produced(&outcome);
    let slide = part(&filled, "ppt/slides/slide1.xml");
    let ids = row_ids(&slide);
    assert_eq!(ids.len(), 1003, "a header row, 1001 copies and a total row");
    assert_eq!(
        &ids[1001..],
        ["3000", "3000"],
        "the thousand-and-first copy reaches the total row's own id, as docxtemplater's answer does"
    );
}

#[test]
fn a_presentation_table_that_does_not_repeat_keeps_every_row_id() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_TABLE_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({
            "rows": { "name": "Ada", "role": "Engineer", "city": "Minsk" },
            "total": "1",
        }),
    );
    let slide = part(&produced(&outcome), "ppt/slides/slide1.xml");
    assert_eq!(
        slide.matches("<a:tr").count(),
        3,
        "a map renders the row once: {slide}"
    );
    for row_id in ["1000", "2000", "3000"] {
        assert_eq!(
            slide.matches(&format!(r#"val="{row_id}""#)).count(),
            1,
            "a row id only steps when the section repeats: {slide}"
        );
    }
}

#[test]
fn a_presentation_value_that_is_a_structure_is_refused_by_its_name() {
    // The same rule as the Word family's: a list where one value is expected.
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": ["Ada"] }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.contains(
            r#"the value for "name" must be text, a number or a boolean, not a structure"#
        ),
        "{reason}"
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_presentation_sample_that_is_not_there_is_refused_by_its_name() {
    let directory = scratch();
    let template = directory.path().join("missing.pptx");
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("missing.pptx is not a readable .pptx package: "),
        "{reason}"
    );
}

#[test]
fn a_presentation_sample_of_another_family_is_refused_with_a_hint() {
    let directory = scratch();
    let template = document_in(directory.path(), WORD_AS_PPTX);
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada" }),
    );
    assert_eq!(
        refusal(&outcome),
        "the sample is really a .docx package, not the .pptx one its name says — hint: rename it \
         to match its content"
    );
}

#[test]
fn a_presentation_sample_that_is_not_a_package_is_refused_by_its_name() {
    let directory = scratch();
    let template = sample(
        directory.path(),
        "unreadable.pptx",
        &(FILL_UNREADABLE_DOCX.build)(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "pptx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("unreadable.pptx is not a readable .pptx package: "),
        "{reason}"
    );
}

// ── the workbook family ─────────────────────────────────────────────────────────────────────

#[test]
fn a_workbook_sample_fills_every_placeholder_it_states() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_XLSX);
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada", "city": "Minsk" }),
    );
    let filled = produced(&outcome);
    assert!(outcome.missing.is_empty(), "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(2), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("Ada") && text.contains("Minsk"),
        "the filled cells are not in the reading: {text:?}"
    );
}

#[test]
fn a_workbook_sample_left_unfilled_names_the_placeholder_it_left() {
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_XLSX);
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    let filled = produced(&outcome);
    assert_eq!(outcome.missing, vec!["city".to_string()], "{outcome:?}");
    assert_eq!(outcome.placeholders, Some(2), "{outcome:?}");
    let text = text_of(&filled);
    assert!(
        text.contains("{city}"),
        "the unfilled placeholder is not left as it was written: {text:?}"
    );
}

#[test]
fn a_workbook_cell_that_names_the_whole_map_is_refused() {
    // `{.}` names the values map, which is a structure: the plainer pass answers it with the same
    // rule the rendered path does, rather than reporting a name the caller never wrote.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_DOT_XLSX);
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.contains(
            r#"the value for "values" must be text, a number or a boolean, not a structure"#
        ),
        "{reason}"
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_whole_cell_shared_string_is_refused_once_by_the_table_that_holds_it() {
    // A whole-cell shared string is rewritten by the table's own pass, so the cell pass leaves it
    // alone: the answer names one failure, in the part the entry lives in, rather than the same
    // sentence twice under two parts' names.
    let directory = scratch();
    let template = sample(
        directory.path(),
        "fill-dot-shared.xlsx",
        &build::xlsx_fill_dot_shared(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert_eq!(
        reason
            .matches(
                r#"the value for "values" must be text, a number or a boolean, not a structure"#
            )
            .count(),
        1,
        "one cell is refused once: {reason}"
    );
    assert!(reason.contains("xl/sharedStrings.xml"), "{reason}");
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_workbook_section_tag_is_a_name_no_value_answers_for() {
    // The workbook filler is the plain `{name}` pass: it has no sections, so a section tag
    // is a placeholder whose name no value answers for and the cell keeps the tag as it was
    // written.
    let directory = scratch();
    let template = document_in(directory.path(), FILL_STRINGS_XLSX);
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({
            "inline": "Inline",
            "wholeText": "Whole",
            "wholeBool": true,
            "wholeNum": 42,
            "partialName": "Part",
            "unreferenced": "Unref",
            "numInline": 7,
            "dbl": "Dbl",
            "noAddr": "Addr",
            "formula": "=SUM(A1:A2)",
            "boolInline": true,
            "runs": "V",
        }),
    );
    let filled = produced(&outcome);
    for name in ["#sec", "/sec"] {
        assert!(
            outcome.missing.iter().any(|missing| missing == name),
            "a section tag is a name no value answers for, and `{name}` is not reported: {:?}",
            outcome.missing
        );
    }
    let text = text_of(&filled);
    assert!(
        text.contains("{#sec}x{/sec}"),
        "the section tag is left as it was written: {text:?}"
    );
}

#[test]
fn a_workbook_value_that_is_a_structure_is_refused_by_its_name() {
    // A null value is a structure to this surface too: the recorded cases state the same refusal
    // for one as for an object or a list.
    let directory = scratch();
    let template = document_in(directory.path(), TEMPLATE_XLSX);
    let outcome = fill(directory.path(), &template, "xlsx", json!({ "name": null }));
    assert_eq!(
        refusal(&outcome),
        r#"the value for "name" must be text, a number or a boolean, not a structure"#
    );
    assert!(outcome.outputs.is_empty(), "{outcome:?}");
}

#[test]
fn a_workbook_sample_that_is_not_there_is_refused_by_its_name() {
    let directory = scratch();
    let template = directory.path().join("missing.xlsx");
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("missing.xlsx is not a readable .xlsx package: "),
        "{reason}"
    );
}

#[test]
fn a_workbook_sample_of_another_family_is_refused_with_a_hint() {
    let directory = scratch();
    let template = document_in(directory.path(), FILL_WORD_AS_XLSX);
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    assert_eq!(
        refusal(&outcome),
        "the sample is really a .docx package, not the .xlsx one its name says — hint: rename it \
         to match its content"
    );
}

#[test]
fn a_workbook_sample_that_is_not_a_package_is_refused_by_its_name() {
    let directory = scratch();
    let template = sample(
        directory.path(),
        "unreadable.xlsx",
        &(FILL_UNREADABLE_DOCX.build)(),
    );
    let outcome = fill(
        directory.path(),
        &template,
        "xlsx",
        json!({ "name": "Ada" }),
    );
    let reason = refusal(&outcome);
    assert!(
        reason.starts_with("unreadable.xlsx is not a readable .xlsx package: "),
        "{reason}"
    );
}
