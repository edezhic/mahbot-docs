//! The layout pass, from the outside: the parts a created document is made of, read back and laid
//! out, and the contents field the writer writes read back by the reader that finds its bookmarks.
//!
//! Most tests lay out parts the independent fixture builder (`test_support::docx_fixture`) makes, and
//! one holds that builder to the writer: the parts it builds are the parts `create` writes. The
//! recorded `docx/create` comparison cases hold the writer to the answers recorded for them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::Path;

use document_engine::operation::{Destination, Request, execute};
use document_engine::test_support::{
    Estimate, Layout, docx_content, docx_fixture, docx_layout, docx_rewritten_parts,
    docx_written_parts,
};
use serde_json::{Value, json};

/// The parts a `create` request's document is packed into.
fn parts(values: Value) -> Vec<(String, Vec<u8>)> {
    let Value::Object(values) = values else {
        panic!("a request is an object");
    };
    docx_written_parts(values)
}

/// A `create` request with `content`, a footer and nothing else.
fn document(content: Value, footer: &str) -> Value {
    json!({ "format": "docx", "content": content, "footer": footer })
}

/// The path of a sample picture the writer can read, written once per test process.
fn picture() -> String {
    static PICTURE: std::sync::LazyLock<(tempfile::TempDir, String)> =
        std::sync::LazyLock::new(|| {
            let directory = tempfile::TempDir::new().expect("a directory");
            let path = directory.path().join("picture.png");
            std::fs::write(&path, document_engine::test_support::build::png())
                .expect("the picture");
            let path = path.display().to_string();
            (directory, path)
        });
    PICTURE.1.clone()
}

/// `count` paragraphs whose text differs, so a table of contents would list them all.
fn paragraphs(count: usize) -> Vec<Value> {
    (0..count)
        .map(|index| json!({ "type": "paragraph", "text": format!("Paragraph number {index}.") }))
        .collect()
}

/// The numbers from a layout that settled.
fn settled(layout: Layout) -> Estimate {
    match layout {
        Layout::Numbers(estimate) => estimate,
        other => panic!("the layout did not settle: {other:?}"),
    }
}

/// The page count from a settled layout.
fn pages_of(layout: Layout) -> Option<u32> {
    settled(layout).page_count
}

/// The numbers from the layout of a document made of `content`, with a page-count footer.
fn numbers_of(content: Value) -> Estimate {
    settled(docx_layout(&parts(document(content, "{pages}"))))
}

/// Every part of a produced package, by its archive name.
fn produced(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).expect("the produced file");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("an archive");
    let mut parts = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("an entry");
        if entry.is_dir() {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).expect("an entry's bytes");
        parts.insert(entry.name().expect("an entry's name").into_owned(), bytes);
    }
    parts
}

/// The text of one part.
fn text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    parts
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_else(|| panic!("{name} is not in the package"))
}

/// The data's tables, one of which the moves record names for each group.
const TABLES: [&str; 4] = [
    "widths.json",
    "more_widths.json",
    "arabic_widths.json",
    "east_asian.json",
];

/// The East Asian fallback's line metrics, which one group's record states the retired numbers of.
fn east_asian() -> Value {
    serde_json::from_str(include_str!("../assets/docx-layout/east_asian.json"))
        .expect("the East Asian table is JSON")
}

/// The moves record: what moved when the layout data became this project's own measurement.
fn moves() -> Value {
    serde_json::from_str(include_str!("../assets/docx-layout/moves.json"))
        .expect("the moves record is JSON")
}

/// The code points one heading of the moves record ranges over.
fn moves_codes(block: &Value) -> Vec<char> {
    block["ranges"]
        .as_array()
        .map(|ranges| {
            ranges
                .iter()
                .flat_map(|range| {
                    document_engine::test_support::docx_layout_moves_codes(
                        range.as_str().expect("a range is a string"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The one code point a sample names.
fn moves_code(text: &str) -> char {
    document_engine::test_support::docx_layout_moves_codes(text)[0]
}

/// The retired number a sample states. A sample of a rule's code point or of a line metric must state
/// a number: only a `moved` sample may state `null`, for a code point the retired table stated none for.
fn retired(sample: &Value, script: &str) -> f64 {
    sample["was"].as_f64().unwrap_or_else(|| {
        panic!(
            "{script}: {}'s sample states no retired number",
            sample["code_point"].as_str().unwrap_or("a metric")
        )
    })
}

/// The number a table states for a character in the weight a sample names: the Arabic table's isolated
/// form, or the width table's. No rule is applied, which is what makes it the number the moves record's
/// retired `was` is compared with.
fn committed_width(table: &str, character: char, bold: bool) -> Option<f64> {
    if table == "arabic_widths.json" {
        document_engine::test_support::docx_layout_arabic_width(character, 0, bold)
    } else {
        document_engine::test_support::docx_layout_table_width(character, bold)
    }
}

#[test]
fn the_fixture_parts_are_read_as_the_document_they_are() {
    // The document model the layout reads: the fixture is one of every shape a created document can
    // carry, and the model answers each of them.
    let content = docx_content(&docx_fixture::parts(3, 1));
    assert_eq!(content.tables, 1);
    assert_eq!(content.footnotes, 1);
    assert!(content.paragraphs >= 8, "{content:?}");
    // The page is the writer's own A4, in points: 11 906 x 16 838 twips.
    assert!((content.page_width - 595.3).abs() < 1e-9, "{content:?}");
    assert!((content.page_height - 841.9).abs() < 1e-9, "{content:?}");
    assert_eq!(content.bookmarks, vec!["_Toc1".to_string()]);
}

#[test]
fn the_fixture_parts_are_laid_out() {
    // The line and page machinery, over the same independent builder's parts.
    assert_eq!(pages_of(docx_layout(&docx_fixture::parts(3, 1))), Some(1));

    // Sixty one-line paragraphs take a second page, and the heading's bookmark stays on the first.
    let estimate = settled(docx_layout(&docx_fixture::parts(60, 1)));
    assert_eq!(estimate.page_count, Some(2));
    assert_eq!(estimate.bookmark_numbers.get("_Toc1"), Some(&1));

    // A table's rows break across pages: eighty rows take more than one page.
    assert_eq!(pages_of(docx_layout(&docx_fixture::parts(3, 80))), Some(2));
}

#[test]
fn the_writer_s_documents_are_laid_out() {
    // A footnote takes room at the bottom of its page, so a document that fits one page without it
    // takes two with it.
    let mut content: Vec<Value> = paragraphs(58);
    content.push(json!({
        "type": "paragraph",
        "text": "The paragraph the note belongs to.",
        "footnote": "A note long enough that the note area it takes at the bottom of the page is more \
                     than one line of the page's text, which is what moves the last line of the body \
                     on to the next page.",
    }));
    let without = parts(document(Value::Array(paragraphs(59)), "{pages}"));
    let footnote = parts(document(Value::Array(content), "{pages}"));
    assert_eq!(pages_of(docx_layout(&without)), Some(1));
    assert_eq!(pages_of(docx_layout(&footnote)), Some(2));

    // A picture stands on its line's baseline, so a picture the page's height leaves no room for a
    // heading after it.
    let pushed = parts(document(
        json!([
            { "type": "image", "image": picture(), "width": 400, "height": 690 },
            { "type": "heading", "level": 1, "text": "After the picture" }
        ]),
        "{pages}",
    ));
    assert_eq!(pages_of(docx_layout(&pushed)), Some(2));

    // A header taller than the top margin takes its height out of the body.
    let tall = parts(json!({
        "format": "docx",
        "content": paragraphs(60),
        "header": (0..10).map(|index| format!("Header line {index}")).collect::<Vec<_>>().join("\n"),
        "footer": "{pages}",
    }));
    assert_eq!(pages_of(docx_layout(&tall)), Some(2));
}

/// `count` one-line headings of one level.
fn headings(count: usize, level: u64) -> Vec<Value> {
    (0..count)
        .map(|index| json!({ "type": "heading", "level": level, "text": format!("Heading {index}") }))
        .collect()
}

/// A contents block over `count` one-line headings of one level.
fn contents_of(count: usize, level: u64) -> Value {
    let mut content = vec![json!({ "type": "contents" })];
    content.extend(headings(count, level));
    Value::Array(content)
}

/// The page count of a document made of `content`, with a page-count footer.
fn pages_with_a_page_count(content: Value) -> Option<u32> {
    numbers_of(content).page_count
}

#[test]
fn a_heading_is_measured_at_the_size_its_style_states() {
    // The body is 697.9 points tall. A level-1 heading is 18.4 points a line, so 37 fit and 38 do
    // not; level 2's 14.95 fit 46 and level 3's 13.8 fit 50. At the body's ten points — 11.5 a line —
    // sixty would fit and every count here would answer one page.
    for (count, level, pages) in [
        (37, 1, Some(1)),
        (38, 1, Some(2)),
        (46, 2, Some(1)),
        (47, 2, Some(2)),
        (50, 3, Some(1)),
        (51, 3, Some(2)),
    ] {
        assert_eq!(
            pages_with_a_page_count(Value::Array(headings(count, level))),
            pages,
            "{count} level-{level} headings"
        );
    }
}

#[test]
fn a_heading_of_nothing_but_a_space_is_as_tall_as_its_mark() {
    // A space is no text, so a heading that carries one has nothing started on its line and the
    // pinned Word library measures the line as the paragraph's mark: 14.95 points at level 2.
    // Forty-six headings with text fill the page and the forty-seventh line crosses it; measured at
    // nothing it would leave the count at one.
    let mut content = headings(46, 2);
    content.push(json!({ "type": "heading", "level": 2, "text": " " }));
    assert_eq!(pages_with_a_page_count(Value::Array(content)), Some(2));
}

#[test]
fn an_empty_heading_is_as_tall_as_its_mark() {
    // An empty level-1 heading is a paragraph with no run, and the pinned Word library measures
    // its mark in the style's own run properties: 18.4 points. Thirty-seven headings with text fill
    // the page; the empty thirty-eighth line crosses it. Measured at the body's 11.5 it would fit.
    let mut content = headings(37, 1);
    content.push(json!({ "type": "heading", "level": 1, "text": "" }));
    assert_eq!(pages_with_a_page_count(Value::Array(content)), Some(2));
    let mut content = headings(36, 1);
    content.push(json!({ "type": "heading", "level": 1, "text": "" }));
    assert_eq!(pages_with_a_page_count(Value::Array(content)), Some(1));
}

#[test]
fn a_contents_entry_s_page_number_ends_on_its_right_stop() {
    // Thirty level-1 entries cost one line each, and the empty paragraph that ends the contents
    // field is one more: thirty-one short lines of the page's sixty, which leave room for eighteen
    // 18.4-point headings, so the nineteenth heading starts page two. A number that started at the
    // stop instead of ending on it would cost two lines an entry, and no heading would fit page one.
    let estimate = numbers_of(contents_of(30, 1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc1"), Some(&1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc18"), Some(&1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc19"), Some(&2));
    assert_eq!(estimate.page_count, Some(2));

    // The same at level 2 (220 twips in) and level 3 (440): the stop stays at the column's end while
    // the text starts at the indent, which only works when both are in one frame.
    let estimate = numbers_of(contents_of(30, 2));
    assert_eq!(estimate.bookmark_numbers.get("_Toc22"), Some(&1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc23"), Some(&2));
    let estimate = numbers_of(contents_of(30, 3));
    assert_eq!(estimate.bookmark_numbers.get("_Toc24"), Some(&1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc25"), Some(&2));
}

#[test]
fn a_contents_block_alone_writes_its_field() {
    // No page-count token anywhere in the request: the contents block alone writes the field, and
    // there is no footer part to carry a count. What its entries read is the right-stop test's and
    // the recorded comparison's contents-only case.
    let parts = parts(json!({ "format": "docx", "content": contents_of(30, 1) }));
    let body = text(&parts, "word/document.xml");
    assert!(body.contains("TOC \\h"), "{body}");
    assert!(body.contains("PAGEREF _Toc19 \\h"), "{body}");
    let footer = parts
        .iter()
        .any(|(name, _)| name.starts_with("word/footer"));
    assert!(!footer, "a contents block alone needs no footer");
}

#[test]
fn a_wrapped_contents_title_costs_exactly_the_two_lines_the_pinned_word_library_lays_it_in() {
    // At the entry's ten-point face the title is wider than the 451.3-point column and the pinned
    // Word library breaks it before its last word, `column`; the number follows on that second
    // line. The pair of documents below pins the count at two: forty-nine one-line paragraphs
    // leave the body at 694.5 of its 697.9 points, so the entry's second line fits and a third
    // would not, while one paragraph more crosses the boundary with it — at one line both
    // documents are one page, at three both are two. The tail heading rides the same boundary,
    // which is what `_Toc3` reads.
    let title = "A very long heading text that must wrap inside the table of contents entry because it is much wider than the column";
    let case = |count: usize| {
        let mut content = vec![
            json!({ "type": "contents" }),
            json!({ "type": "heading", "level": 1, "text": title }),
            json!({ "type": "heading", "level": 1, "text": "Second" }),
        ];
        content.extend(
            (0..count).map(|index| json!({ "type": "paragraph", "text": format!("Line {index}") })),
        );
        content.push(json!({ "type": "heading", "level": 1, "text": "Tail" }));
        Value::Array(content)
    };
    let estimate = numbers_of(case(49));
    assert_eq!(estimate.page_count, Some(1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc3"), Some(&1));
    let estimate = numbers_of(case(50));
    assert_eq!(estimate.page_count, Some(2));
    assert_eq!(estimate.bookmark_numbers.get("_Toc3"), Some(&2));
}

#[test]
fn a_document_that_carries_no_contents_and_no_page_count_is_never_laid_out() {
    // A `{page}` token neither asks for the pass nor is filled; the writer's own answer is that the
    // page field is present and blank.
    let parts = parts(document(json!(paragraphs(3)), "Page {page}"));
    let footer = text(&parts, "word/footer1.xml");
    assert!(footer.contains("PAGE"), "{footer}");
    assert!(!footer.contains("NUMPAGES"), "{footer}");
}

#[test]
fn the_contents_field_the_writer_writes_is_the_one_the_reader_finds() {
    // The structured field, its entries, its bookmarks and its page references.
    let parts = parts(document(
        json!([
            { "type": "contents" },
            { "type": "heading", "level": 1, "text": "First" },
            { "type": "heading", "level": 2, "text": "Second" }
        ]),
        "{pages}",
    ));
    let body = text(&parts, "word/document.xml");
    assert!(body.contains("TOC \\h \\o &quot;1-3&quot;"), "{body}");
    assert!(body.contains("w:leader=\"dot\""), "{body}");
    assert!(body.contains("w:name=\"_Toc1\""), "{body}");
    assert!(body.contains("w:name=\"_Toc2\""), "{body}");
    assert!(body.contains("PAGEREF _Toc1 \\h"), "{body}");
    assert!(body.contains("w:dirty=\"true\""), "{body}");
    // The reader finds the same bookmarks the field points at.
    assert_eq!(
        docx_content(&parts).bookmarks,
        vec!["_Toc1".to_string(), "_Toc2".to_string()]
    );
}

#[test]
fn the_fixture_builder_and_the_writer_produce_the_same_parts() {
    // The parts the tests above were proved against are the parts the writer actually produces.
    let fixture = docx_fixture::parts(3, 1);
    let directory = tempfile::TempDir::new().expect("a directory");
    let request = Request {
        operation: "create".to_string(),
        values: docx_fixture::request(3, 1),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "fixture".to_string(),
        },
    };
    let outcome = execute(&request);
    assert_eq!(outcome.failure, None, "{:?}", outcome.failure);
    let written = produced(&outcome.outputs[0]);
    // The core properties state the moment the document was made, so they are the one part the
    // fixture does not build; a folder entry is not a part the archive reader hands back.
    let built: BTreeSet<&str> = fixture
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| *name != "docProps/core.xml")
        .collect();
    let packed: BTreeSet<&str> = written
        .keys()
        .map(String::as_str)
        .filter(|name| *name != "docProps/core.xml")
        .collect();
    assert_eq!(
        built, packed,
        "the fixture and the writer pack different parts"
    );
    for (name, bytes) in &fixture {
        if name == "docProps/core.xml" {
            continue;
        }
        assert_eq!(
            written.get(name),
            Some(bytes),
            "{name} differs between the fixture and the writer"
        );
    }
}

#[test]
fn the_arabic_case_text_takes_another_page_count_when_it_is_not_joined() {
    // The recorded comparison's Arabic-document case: a level-1 heading and a long Arabic
    // paragraph, recorded at NUMPAGES = 2. The measurer's own seam (the crate's `text.rs` test
    // `a_joined_arabic_run_is_narrower_than_its_letters_alone`) proves the joined advance differs;
    // this proves the page count does, through the layout itself. The heading and the paragraph are
    // the case's own, read from the module that states them.
    let text = docx_fixture::arabic_case_text();
    // A zero-width non-joiner between every pair of adjacent characters: it joins nothing and takes
    // no room, so the same letters measure unjoined.
    let mut unjoined = String::with_capacity(text.len() * 2);
    for (index, character) in text.chars().enumerate() {
        if index > 0 {
            unjoined.push('\u{200c}');
        }
        unjoined.push(character);
    }
    let case = |text: &str| {
        json!({
            "format": "docx",
            "content": [
                { "type": "heading", "level": 1, "text": docx_fixture::arabic_case_heading() },
                { "type": "paragraph", "text": text },
            ],
            "footer": "Page {page} of {pages}",
        })
    };
    let joined = parts(case(&text));
    let unjoined = parts(case(&unjoined));
    assert_eq!(pages_of(docx_layout(&joined)), Some(2));
    assert_eq!(pages_of(docx_layout(&unjoined)), Some(3));
}

#[test]
fn the_moves_record_states_what_moved() {
    // A code point filed under the wrong heading, or a sample whose number the tables still state,
    // fails here.
    let data = moves();
    for group in data["groups"]
        .as_array()
        .expect("the record states its groups")
    {
        let table = group["table"].as_str().expect("a table");
        let script = group["script"].as_str().expect("a script");
        assert!(
            TABLES.contains(&table),
            "{script}: {table} is not one of the data's tables"
        );
        assert!(group["document"].is_string(), "{script} names no document");
        if !moves_codes(&group["stopped"]).is_empty() {
            assert!(
                group["stopped"]["reason"]
                    .as_str()
                    .is_some_and(|reason| !reason.is_empty()),
                "{script}: the stopped code points state no reason"
            );
        }
        let mut filed: Vec<char> = Vec::new();
        for heading in ["moved", "takes_no_room", "stopped"] {
            let codes = moves_codes(&group[heading]);
            for character in &codes {
                assert!(
                    !filed.contains(character),
                    "{script}: {character:?} is filed under two headings"
                );
            }
            filed.extend(codes);
        }
        // A moved code point is one the tables now state a number for, in both weights: a character
        // nothing states would stop the layout instead.
        for character in moves_codes(&group["moved"]) {
            for bold in [false, true] {
                assert!(
                    committed_width(table, character, bold).is_some(),
                    "{script}: {character:?} is recorded as moved and no table states a width for it"
                );
            }
        }
        for character in moves_codes(&group["takes_no_room"]) {
            assert!(
                document_engine::test_support::docx_layout_takes_no_room(character),
                "{script}: {character:?} is recorded as taking no room and the rule gives it room"
            );
            for bold in [false, true] {
                assert!(
                    committed_width(table, character, bold).is_none(),
                    "{script}: {character:?} is recorded as taking no room and a table states one"
                );
            }
        }
        for sample in group["takes_no_room"]["samples"]
            .as_array()
            .into_iter()
            .flatten()
        {
            retired(sample, script);
        }
        for character in moves_codes(&group["stopped"]) {
            assert!(
                !document_engine::test_support::docx_layout_takes_no_room(character),
                "{script}: {character:?} is recorded as stopping and the rule gives it no room"
            );
            for bold in [false, true] {
                assert!(
                    !document_engine::test_support::docx_layout_states_width(character, bold),
                    "{script}: {character:?} is recorded as stopping and the layout measures it"
                );
            }
        }
        for sample in group["stopped"]["samples"].as_array().into_iter().flatten() {
            retired(sample, script);
        }
        // A moved sample is a code point whose number moved: its retired number is not one the tables
        // state. The other two headings have no number to compare — the rule gives the code point no
        // room, or nothing measures it — so their samples state only what the retired table said.
        for sample in group["moved"]["samples"].as_array().into_iter().flatten() {
            let character = moves_code(sample["code_point"].as_str().expect("a code point"));
            // A sample states the regular weight's number unless it says otherwise: the one move the
            // bold class alone carries is recorded that way.
            let bold = sample["weight"].as_str() == Some("bold");
            let stated = committed_width(table, character, bold);
            assert!(
                stated.is_some(),
                "{script}: {character:?} is sampled as moved and no table states a width for it"
            );
            // A moved sample states a number, or `null` for a code point the retired table stated none
            // for; a missing key is neither.
            assert!(
                sample
                    .get("was")
                    .is_some_and(|was| was.is_null() || was.is_number()),
                "{script}: {character:?}'s sample states no retired number"
            );
            assert_ne!(
                sample["was"].as_f64(),
                stated,
                "{script}: {character:?}'s sample states a number that did not move"
            );
        }
        // A line metric moves like a width does, and is the one number here that is not a code point.
        for (metric, sample) in group["moved_metrics"].as_object().into_iter().flatten() {
            assert_eq!(
                table, "east_asian.json",
                "{script}: {metric} is a line metric of another table"
            );
            let stated = east_asian()["faces"][0][match metric.as_str() {
                "line_height" => "lineHeight",
                "descent" => "descent",
                other => panic!("{script}: east_asian.json states no metric {other}"),
            }]
            .as_f64()
            .unwrap_or_else(|| panic!("{script}: east_asian.json states no number for {metric}"));
            assert_ne!(
                retired(sample, script),
                stated,
                "{script}: {metric}'s sample states a number that did not move"
            );
        }
    }
}

#[test]
fn every_code_point_a_width_table_does_not_measure_is_filed() {
    // A width table states a width for every code point of its ranges except the ones the rule gives
    // no room — a mark, a default ignorable, a code point that is not a character — and the ones it
    // leaves to stop the layout. The rule itself is one home, in the font layer; this holds the
    // record to it.
    let data = moves();
    let mut no_room = BTreeSet::new();
    let mut stopped = BTreeSet::new();
    for group in data["groups"]
        .as_array()
        .expect("the record states its groups")
    {
        no_room.extend(moves_codes(&group["takes_no_room"]));
        stopped.extend(moves_codes(&group["stopped"]));
    }
    for table in [
        include_str!("../assets/docx-layout/widths.json"),
        include_str!("../assets/docx-layout/more_widths.json"),
    ] {
        let table: Value = serde_json::from_str(table).expect("a width table is JSON");
        for range in table["ranges"].as_array().expect("the ranges") {
            let pair = range.as_array().expect("a range is a pair");
            let first = u32::try_from(pair[0].as_u64().expect("a first")).expect("a code point");
            let last = u32::try_from(pair[1].as_u64().expect("a last")).expect("a code point");
            for character in (first..=last).filter_map(char::from_u32) {
                if !document_engine::test_support::docx_layout_states_width(character, false)
                    && !document_engine::test_support::docx_layout_states_width(character, true)
                {
                    assert!(
                        stopped.contains(&character),
                        "{character:?} stops the layout and the record does not say so"
                    );
                } else if document_engine::test_support::docx_layout_takes_no_room(character) {
                    assert!(
                        no_room.contains(&character),
                        "{character:?} takes no room by rule and the record does not say so"
                    );
                }
            }
        }
    }
}

#[test]
fn a_stop_in_the_footer_blanks_every_number_not_only_the_later_ones() {
    // The header and the footer are laid out before anything is placed, so a character nothing
    // measures in one of them answers the document with no numbers at all, where the same character
    // in the body keeps the numbers placed before it.
    let Value::Array(mut blocks) = contents_of(3, 1) else {
        panic!("a contents block and its headings are an array of blocks");
    };
    blocks.push(json!({ "type": "paragraph", "text": "\u{e000}" }));
    let body = numbers_of(Value::Array(blocks));
    assert_eq!(body.bookmark_numbers.len(), 3);
    assert_eq!(body.page_count, None);
    let footed = docx_layout(&parts(document(contents_of(3, 1), "Page {pages} \u{e000}")));
    assert_eq!(settled(footed), Estimate::default());
}

#[test]
fn a_tab_and_a_line_break_in_a_run_s_text_are_shown_rather_than_stopping_the_layout() {
    // A created document's text is arbitrary, so it can hold a tab or a line break. Word shows a tab
    // at the next tab stop and a line break inside `<w:t>` as a space, so neither is a character the
    // measurer has to know; a private-use character is, so it blanks the page count instead.
    let with = |text: &str| {
        json!({
            "format": "docx",
            "content": [{ "type": "paragraph", "text": text }],
            "footer": "Page {pages}",
        })
    };
    for text in ["one\ttwo", "one\ntwo", "one\r\ntwo"] {
        assert_eq!(
            pages_of(docx_layout(&parts(with(text)))),
            Some(1),
            "{text:?}"
        );
    }
    assert_eq!(pages_of(docx_layout(&parts(with("one\u{e000}two")))), None);
}

#[test]
fn a_part_the_reader_cannot_read_is_a_failed_layout() {
    // The re-write path's trigger: the pass cannot read what it was given, so `create` writes the
    // document again without an estimate.
    let failed = docx_layout(&[("word/document.xml".to_string(), b"<not xml".to_vec())]);
    assert!(matches!(failed, Layout::Failed), "{failed:?}");
}

#[test]
fn the_re_write_numbers_bookmarks_from_where_the_first_pass_left_them() {
    // The pinned Word library's second pass constructs a new document whose bookmark counter has
    // already advanced, so a document written again numbers its bookmarks from where the first pack
    // left them — and its fields keep the dirty flag a stop does not.
    let values = json!({
        "format": "docx",
        "content": [
            { "type": "contents" },
            { "type": "heading", "level": 1, "text": "A heading" },
            { "type": "image", "image": picture(), "width": 40, "height": 40 }
        ]
    });
    let Value::Object(values) = values else {
        unreachable!()
    };
    let (first, again) = docx_rewritten_parts(values);
    let first_body = text(&first, "word/document.xml");
    let again_body = text(&again, "word/document.xml");
    // The bookmark counter advances across the two packs, and the `w:id` it writes with it — the
    // identifier the pinned Word library compares as written.
    assert!(
        first_body.contains("w:name=\"_Toc1\" w:id=\"1\""),
        "{first_body}"
    );
    assert!(
        again_body.contains("w:name=\"_Toc2\" w:id=\"2\""),
        "{again_body}"
    );
    // The drawing's own identifier does not advance: the pinned Word library packs the same
    // children twice, so its drawing counter is consumed once. Measured against the pinned Word
    // library.
    assert!(first_body.contains("wp:docPr id=\"1\""), "{first_body}");
    assert!(again_body.contains("wp:docPr id=\"1\""), "{again_body}");
    assert!(again_body.contains("w:dirty=\"true\""), "{again_body}");
}

#[test]
fn a_section_break_starts_its_heading_on_the_next_stated_page() {
    let body = parts(json!({
        "format": "docx",
        "content": [
            { "type": "contents" },
            { "type": "heading", "level": 1, "text": "One" },
            { "type": "section_break", "start": "odd_page" },
            { "type": "heading", "level": 1, "text": "Two" },
        ],
    }));
    let estimate = settled(docx_layout(&body));
    assert_eq!(estimate.bookmark_numbers.get("_Toc1"), Some(&1));
    assert_eq!(estimate.bookmark_numbers.get("_Toc2"), Some(&3));
}
