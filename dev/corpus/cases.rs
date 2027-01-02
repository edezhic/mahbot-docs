//! Every scenario the gate runs, and the failure side. The documents they address are declared in
//! [`super::documents`].
//!
//! A case's request is the harness's own shape, with `$in/<name>` and `$out/<name>` standing for
//! the harness's paths — with one deliberate exception, stated beside the cases that break it.
//! `create`'s PDF family answers shapes a request can carry that the crate's surface does not check:
//! an empty, absent, null or non-list content, a block that is not an object, a notes or unknown
//! block, a heading, bullet or cell value of the wrong kind, a non-string image, a `size`, a header
//! or footer, a link, page-break or contents block, a footnote, and every metadata shape. Its
//! presentation family answers the same kind of shapes: an empty content list, a missing or null
//! content value, a string, number, boolean or array block, an unknown block type, an out-of-range
//! level, a non-array `items` value, a non-scalar item or cell, a numeric `headers` value, a falsy
//! `rows` value, a non-string image, a non-string or unknown `size`, and the `sheets` and `metadata`
//! properties a deck request does not have. Those cases exist because the harness drives the engine
//! directly: every shape a request can carry is the engine's to answer, and the comments above them
//! say which is which. The effect lists are what the operation promises, confirmed against the
//! produced document: an effect that only a no-op could satisfy is not a check.

use super::documents::{
    BASIC_DOCX, BASIC_PDF, BASIC_PPTX, BASIC_XLSX, BODY_UNPARSABLE_PDF, BROKEN_FORM_PDF,
    BROKEN_PAIR_OPTIONS_FORM_PDF, CATALOG_WITHOUT_TYPE_PDF, CHART_MALFORMED_XLSX, CHART_NAMED_XLSX,
    CHART_SHEET_XLSX, CHART_UNRESOLVED_XLSX, CHARTS_EDIT_XLSX, COMBED_FORM_PDF,
    COMBED_OVERFLOW_FORM_PDF, COMMENT_CELL_XLSX, COMMENT_SLIDE_PPTX, COMMENT_THREAD_DOCX,
    CONTENTS_DICTIONARY_PDF, CONTENTS_SELF_PDF, DAMAGED_BODY_PDF, DAMAGED_ENCRYPTED_PDF,
    DAMAGED_INCREMENTAL_PDF, DAMAGED_INDEX_STREAM_PDF, DAMAGED_INDEX_SYNTAX_PDF,
    DAMAGED_LENGTH_ABSENT_PDF, DAMAGED_LENGTH_LONG_MANY_PDF, DAMAGED_LENGTH_LONG_PDF,
    DAMAGED_LENGTH_SHORT_PDF, DAMAGED_NO_INDEX_PDF, DAMAGED_OBJECT_STREAM_LENGTH_PDF,
    DAMAGED_OBJECT_STREAM_PDF, DAMAGED_POINTER_PDF, DAMAGED_ROOT_PDF, DAMAGED_SHIFTED_PDF,
    DANGLING_REFERENCE_PDF, DECK_AS_DOCX, DEGENERATE_PAGE_PDF, DESCRIBED_DOCX, DIAGRAM_MEDIA_PPTX,
    DOCX_BODYLESS, DOCX_BREAKS, DOCX_BROKEN, DOCX_COLUMNS, DOCX_EDIT, DOCX_FONT_TABLE_BAD_ROOT,
    DOCX_FONT_TABLE_NO_ROOT, DOCX_MACRO, DOCX_NOTES_NO_ROOT, DOCX_NUMBERING_BROKEN,
    DOCX_NUMBERING_MISSING_ROOT, DOCX_REVISIONS, DOCX_RUN_PROPERTIES_BROKEN, DOCX_STRICT,
    DOCX_TABLE_EDGES, DOCX_UNRELATED_UNSAFE, DOCX_UNSPLITTABLE_CARRIER, EMPTY_CHOICE_FORM_PDF,
    ENCRYPTED_PDF, FILL_ARCHIVE_DOCX, FILL_BAD_DELIMITERS_DOCX, FILL_COMPILE_BEFORE_RENDER_DOCX,
    FILL_CORRUPT_DOCX, FILL_DELIMITER_DOCX, FILL_DOT_DOCX, FILL_DUPLICATE_CLOSE_DOCX,
    FILL_DUPLICATE_OPEN_DOCX, FILL_DUPLICATE_XLSX, FILL_EMPTY_ZIP, FILL_FORMULA_XLSX,
    FILL_HEADER_ONLY_DOCX, FILL_INVALID_XML_DOCX, FILL_LIST_DOCX, FILL_LOOP_POSITION_DOCX,
    FILL_MACRO_DOCM, FILL_MACRO_PLAIN_XLSX, FILL_MACRO_PPTM, FILL_MACRO_XLSX,
    FILL_MALFORMED_XML_DOCX, FILL_MISMATCH_CLOSE_DOCX, FILL_MISSING_DOCX, FILL_MULTI_ERROR_DOCX,
    FILL_NESTED_DOCX, FILL_NEXT_PAGE_DOCX, FILL_NO_CONTENT_TYPES_XLSX, FILL_NO_MAIN_DOCX,
    FILL_NOTES_PPTX, FILL_NUMBER_XLSX, FILL_NUMBERED_XLSX, FILL_ODD_SHEETS_XLSX, FILL_ORDER_XLSX,
    FILL_OWN_SECTIONS_DOCX, FILL_PARTS_DOCX, FILL_PLAIN_DOCX, FILL_PREFIX_DELIMITERS_DOCX,
    FILL_RAW_AND_SECTION_DOCX, FILL_RAW_NOT_IN_PARAGRAPH_DOCX, FILL_RAW_TEXT_DOCX,
    FILL_RAW_TWO_IN_PARAGRAPH_DOCX, FILL_RAW_TWO_OUTSIDE_DOCX, FILL_RAW_VALUE_DOCX,
    FILL_REPEATED_SECTION_DOCX, FILL_ROWS_DOCX, FILL_SCOPE_DOCX, FILL_SECTION_OUTSIDE_BODY_DOCX,
    FILL_SECTIONS_DOCX, FILL_SIGNED_DOCX, FILL_SIGNED_XLSX, FILL_SLIDE_ONLY_PPTX,
    FILL_STRINGS_XLSX, FILL_TABLE_PPTX, FILL_TABLES_DOCX, FILL_TAG_NOT_FOUND_DOCX, FILL_TAGS_DOCX,
    FILL_TAGS_PPTX, FILL_TEMPLATE_DOCX, FILL_TEMPLATE_TYPE_XLSX, FILL_THROWN_BEFORE_POSTPARSE_DOCX,
    FILL_TOP_ROW_XLSX, FILL_TWO_MAIN_PARTS_DOCX, FILL_TWO_MAIN_SECTIONS_DOCX,
    FILL_TWO_ROW_TABLE_PPTX, FILL_UNBALANCED_LOOPS_DOCX, FILL_UNCLOSED_DOCX,
    FILL_UNCLOSED_LOOP_DOCX, FILL_UNOPENED_DOCX, FILL_UNOPENED_LOOP_DOCX, FILL_UNREADABLE_DOCX,
    FILL_UNREADABLE_XLSX, FILL_UNTERMINATED_AFTER_TAG_DOCX, FILL_UNTERMINATED_DELIMITER_DOCX,
    FILL_UNTERMINATED_DELIMITER_THEN_TAG_DOCX, FILL_UNTERMINATED_UNCLOSED_DOCX,
    FILL_UNTERMINATED_UNOPENED_DOCX, FILL_WORD_AS_XLSX, FILL_ZERO_XLSX, FORM_PDF,
    FORMULAS_DERIVED_XLSX, GENERATION_OUT_OF_RANGE_PDF, HYBRID_DIRECT_FORM_PDF, HYBRID_FORM_PDF,
    LAYOUT_DECK_PPTX, LAYOUT_TEXT_PPTX, LISTED_FIELD_FORM_PDF, MANY_CHARTS_XLSX, MANY_PIVOTS_XLSX,
    MAX_LENGTH_FORM_PDF, MEDIA_BOX_BY_REFERENCE_PDF, MERGE_A_PDF, MERGE_B_PDF, MERGE_C_PDF,
    MISPLACED_FORM_PDF, MULTILINE_FORM_PDF, NO_GEOMETRY_PDF, OBJECT_NESTED_PAST_THE_BOUND_PDF,
    OBJECT_NUMBERED_PAST_A_MILLION_PDF, OBJECT_STREAM_ASCII_HEX_PDF,
    OBJECT_STREAM_DECODING_EIGHTY_MIB_PDF, OBJECT_STREAM_INFLATED_PDF, OBJECT_STREAM_LZW_PDF,
    OBJECT_STREAM_LZW_PREDICTOR_PDF, OBJECT_STREAM_ONE_OFFSET_PDF, OBJECT_STREAM_PDF,
    OBJECT_STREAM_TRUNCATED_FLATE_PDF, OBJECT_STREAM_TRUNCATED_RUN_LENGTH_PDF, OPTION_FORM_PDF,
    PAGE_DICTIONARY_INLINE_PDF, PAGE_TREE_DEEP_PDF, PAGE_TREE_KIDS_BY_REFERENCE_PDF,
    PAGE_TREE_NAMED_TWICE_PDF, PAGE_TREE_NAMES_ITSELF_PDF, PAGE_TREE_ROOT_BY_REFERENCE_PDF,
    PAGE_TREE_ROOT_WITHOUT_TYPE_PDF, PAGE_UNPARSABLE_PDF, PAIRED_OPTIONS_FORM_PDF,
    PAIRED_RADIO_FORM_PDF, PICTURE_BMP, PICTURE_BROKEN_PNG, PICTURE_JPEG, PICTURE_LARGE,
    PICTURE_OVERSIZE, PICTURE_PDF, PICTURE_PIXEL, PICTURE_PNG, PICTURE_STALE_CRC_PNG, PICTURE_TALL,
    PICTURE_WEBP, PIVOT_AMBIGUOUS_XLSX, PIVOT_EDIT_XLSX, PIVOT_MALFORMED_XLSX, PIVOT_SHIFT_XLSX,
    PIVOTS_SHARED_XLSX, PIVOTS_XLSX, PPTX_ASSETS, PPTX_BOXES, PPTX_BROKEN_SLOT, PPTX_CHART_COMBO,
    PPTX_LIST_DISAGREES, PPTX_LIST_REORDERED, PPTX_MACRO, PPTX_MISSING_NOTES,
    PPTX_NO_CONTENT_TYPES, PPTX_NO_LAYOUT, PPTX_NO_NOTES_MASTER, PPTX_NO_SHAPE_TREE, PPTX_NO_SIZE,
    PPTX_NO_SLIDE_LIST, PPTX_NOTES_NO_BODY, PPTX_NOTES_TWO, PPTX_RUNS, PPTX_SECTIONS, PPTX_SIGNED,
    PPTX_SLIDE_OUTSIDE, PPTX_TABLE, PPTX_TWO_NOTES_MASTERS, PPTX_TWO_TABLES, PPTX_UNLISTED_MASTER,
    PUSHBUTTON_CAPTION_FORM_PDF, PUSHBUTTON_FORM_PDF, RADIO_OPTIONS_FORM_PDF,
    RADIO_OUTRUN_FORM_PDF, RECTLESS_BUTTON_FORM_PDF, RECTLESS_FLAT_FORM_PDF, RECTLESS_FORM_PDF,
    REPEATED_PAGE_ANNOTATED_PDF, REPEATED_PAGE_PDF, RICH_PDF, RICH_PPTX, ROTATED_PDF,
    SHARED_COMMENTS_XLSX, SHEET_BOUNDS_XLSX, SHEET_FEATURES_XLSX, SIGNATURE_FORM_PDF,
    STATE_APPEARANCE_FORM_PDF, STATED_SIZE_FORM_PDF, TEMPLATE_DOCX, TEMPLATE_PPTX, TEMPLATE_XLSX,
    TRACKED_DOCX, TRUNCATED_PDF, TRUNCATED_XLSX, TWO_CATALOGS_PDF, WORD_AS_PPTX, XLSX_ALL_HIDDEN,
    XLSX_BAD_MERGE_REF, XLSX_BROKEN_MERGES, XLSX_EDIT, XLSX_FOREIGN_SHEET_ROOT, XLSX_MACRO,
    XLSX_NO_CONTENT_TYPES, XLSX_NO_FAMILY, XLSX_ONE_VISIBLE, XLSX_ONLY_SHEET, XLSX_SELF_CLOSING,
    XLSX_UNCLOSED_MERGE_CELL,
};
use super::effect::{BoxKind, Scalar, Scope};
use super::{
    Case, Document, Effect, Expect, Reason, arabic_case_heading, arabic_case_text, tall_cell_text,
};
use crate::engine::Family;
use serde_json::{Value, json};

// ── the case constructors ─────────────────────────────────────────────────────────────────────

/// A case the engine is expected to carry out.
fn produced(
    family: Family,
    operation: &'static str,
    sub_operation: Option<&'static str>,
    documents: Vec<Document>,
    request: Value,
    outputs: Vec<&'static str>,
    effects: Vec<Effect>,
) -> Case {
    Case {
        family,
        operation,
        sub_operation,
        id: None,
        documents,
        request,
        outputs,
        effects,
        expect: Expect::Produced,
        machine_faces: false,
    }
}

/// A case the engine declines: either a refusal it classes as the caller's to fix or a failure it
/// classes as its own, with the reason it must give.
fn declined(
    family: Family,
    operation: &'static str,
    sub_operation: Option<&'static str>,
    documents: Vec<Document>,
    request: Value,
    outputs: Vec<&'static str>,
    expect: Expect,
) -> Case {
    Case {
        family,
        operation,
        sub_operation,
        id: None,
        documents,
        request,
        outputs,
        effects: Vec::new(),
        expect,
        machine_faces: false,
    }
}

/// The inputs an edit needs: its family's basic document, and the sample picture when the
/// sub-operation places one.
fn inputs(sub_operation: &str, basic: Document) -> Vec<Document> {
    if sub_operation == "add_image" {
        vec![basic, PICTURE_PNG]
    } else {
        vec![basic]
    }
}

// ── create ────────────────────────────────────────────────────────────────────────────────────

/// A content list assembled from its blocks: `first`, then `before`, then `count` one-line
/// paragraphs, then `after`, then `last`.
///
/// A layout case is mostly one-line paragraphs, and stating sixty of them inline would hide the
/// one block that moves the number.
fn laid_out(
    first: Value,
    before: Vec<Value>,
    count: usize,
    after: Vec<Value>,
    last: Value,
) -> Vec<Value> {
    let mut content = vec![first];
    content.extend(before);
    content.extend(
        (0..count).map(|index| json!({ "type": "paragraph", "text": format!("Line {index}") })),
    );
    content.extend(after);
    content.push(last);
    content
}

/// `count` one-line headings of one level: the shape whose height alone decides a page boundary.
fn headings(count: usize, level: u64) -> Vec<Value> {
    (0..count)
        .map(|index| json!({ "type": "heading", "level": level, "text": format!("Heading {index}") }))
        .collect()
}

/// `count` one-line headings of each of the three levels, in level order.
fn headings_of_every_level(count: usize) -> Vec<Value> {
    (1..=3)
        .flat_map(|level| {
            (0..count).map(move |index| {
                json!({ "type": "heading", "level": level, "text": format!("Heading {level}.{index}") })
            })
        })
        .collect()
}

/// A contents block over `content`.
fn with_contents(content: Vec<Value>) -> Vec<Value> {
    let mut all = vec![json!({ "type": "contents" })];
    all.extend(content);
    all
}

/// A contents block over `count` one-line headings of one level.
fn contents_of(count: usize, level: u64) -> Vec<Value> {
    with_contents(headings(count, level))
}

/// `count` one-line headings of one level, and one more heading of the same level whose text is
/// `last`.
fn headings_then(count: usize, level: u64, last: &str) -> Vec<Value> {
    let mut content = headings(count, level);
    content.push(json!({ "type": "heading", "level": level, "text": last }));
    content
}

/// A heading title wider than the contents column, so its contents entry wraps: the engine breaks
/// it before its last word, `column`, and the entry costs two lines.
const WRAPPED_TITLE: &str = "A very long heading text that must wrap inside the table of contents entry because it is much wider than the column";

fn create_cases() -> Vec<Case> {
    // A table past the writer's Word-only column bound: 64 columns, one header each.
    let wide_headers: Vec<String> = (0..64).map(|index| format!("h{index}")).collect();
    // A list past the bullet bound: the create path applies no cap of its own.
    let long_list: Vec<String> = (0..120).map(|index| format!("item {index}")).collect();
    // A list whose own height reaches pptxgenjs's hundred-inch threshold on the default deck.
    let threshold_list: Vec<String> = (0..200).map(|index| format!("item {index}")).collect();
    // A paragraph past the shared edit-text cap, with a marker at each end so a truncated one loses
    // its tail.
    let long_paragraph = format!("start {} end", "x".repeat(20_050));
    // One sentence of ordinary words three times, about nine hundred points of text: three lines in
    // the column a table fits to its content, and six in the grid's equal half.
    let sentence = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore";
    let long_cell = [sentence; 3].join(" ");
    vec![
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Report title" },
                    { "type": "paragraph", "text": "Body text here." },
                    { "type": "list", "items": ["One", "Two"] },
                    { "type": "table", "headers": ["A", "B"], "rows": [["1", "2"]] },
                    { "type": "image", "image": "$in/picture.png", "width": 120, "height": 60 },
                    { "type": "page_break" },
                    { "type": "paragraph", "text": "Second page body." },
                ],
                "header": "Running header",
                "footer": "Page {page} of {pages}",
                "output": "$out/report.docx",
            }),
            vec!["report.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Body text here.",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: None,
                    text: "Running header",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tbl",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:drawing",
                    count: 1,
                },
            ],
        ),
        // A request with no content value is an internal failure, not a usage refusal: the walk
        // faults on it, so the case expects the engine's own reason rather than a sentence the
        // crate reproduces.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("no_content"),
        // A block kind the writer does not know is refused rather than dropped, naming the kinds it
        // does take.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "notes", "text": "Speaker notes." }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a content block of unknown type \"notes\" — a document takes a heading, a paragraph, a list, a table, an image, a link, a page break, a section break or a table of contents",
            )),
        )
        .named("unknown_type"),
        // A second table of contents is a second field over the same headings, which no caller could
        // tell apart.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "One" },
                    { "type": "contents" },
                ],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains("a document holds one table of contents")),
        )
        .named("two_contents"),
        // A link's address is checked where it is written: it must parse as an absolute URL, and its
        // scheme must be one an application can follow.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "link", "text": "Here", "url": "example.com" }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a link's address must be an absolute URL, e.g. https://example.com, got: \"example.com\"",
            )),
        )
        .named("link_not_absolute"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "link", "text": "Here", "url": "ftp://example.com/file" }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a link's address must be an http, https, mailto or tel address, got: \"ftp://example.com/file\"",
            )),
        )
        .named("link_scheme"),
        // A picture the caller sized past the page is placed as named, and the answer says so.
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_OVERSIZE],
            json!({
                "op": "create",
                "format": "docx",
                "content": [{
                    "type": "image",
                    "image": "$in/oversize.png",
                    "width": 700,
                }],
                "output": "$out/past-edge.docx",
            }),
            vec!["past-edge.docx"],
            vec![Effect::ElementCount {
                output: None,
                part: "word/document.xml",
                element: "w:drawing",
                count: 1,
            }],
        )
        .named("picture_past_edge"),
        // The model rewrites a resolved reference to its target, so it cannot see a drawing pointing
        // at a relationship the package does not hold: `ReferencesResolve` reads the rewrite and
        // requires both drawings to reach the one relationship. Two identical pictures reach one
        // media part and one relationship, and every drawing's reference resolves.
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "image", "image": "$in/picture.png", "width": 40, "height": 40 },
                    { "type": "image", "image": "$in/picture.png", "width": 40, "height": 40 },
                ],
                "output": "$out/repeated-picture.docx",
            }),
            vec!["repeated-picture.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:drawing",
                    count: 2,
                },
                Effect::ImageParts {
                    output: None,
                    count: 1,
                },
                Effect::ReferencesResolve {
                    output: None,
                    part: "word/document.xml",
                    count: 2,
                },
            ],
        )
        .named("repeated_picture"),
        // A character no table states a width for stops the layout, and a stop blanks only what
        // follows it. The heading before the stop keeps its number; the one after it has none, and
        // the answer says so. The character is ↆ, the early Roman numeral fifty — one of the few
        // printable symbols the tables state no width for, because none of the programs they measure
        // draws a glyph for it.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "Before" },
                    { "type": "paragraph", "text": "ↆ" },
                    { "type": "heading", "level": 1, "text": "After" },
                ],
                "footer": "{pages}",
                "output": "$out/unstated-one.docx",
            }),
            vec!["unstated-one.docx"],
            vec![
                // The entry before the stop keeps its number; the one after it is blank.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                // The blank entry really is blank: no number follows its page reference, which a
                // stop would have written as 1 or 2.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: None,
                },
            ],
        )
        .named("unstated_stop_one_gap"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "Before" },
                    { "type": "paragraph", "text": "ↆ" },
                    { "type": "heading", "level": 1, "text": "After one" },
                    { "type": "heading", "level": 1, "text": "After two" },
                ],
                "footer": "{pages}",
                "output": "$out/unstated-two.docx",
            }),
            vec!["unstated-two.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 3,
                },
                // The entry before the stop keeps its number; both after it are blank, so neither
                // page reference carries a number.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: None,
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc3 \\h",
                    value: None,
                },
            ],
        )
        .named("unstated_stop_two_gaps"),
        // ── create: the Word family ──────────────────────────────────────────────────────────────
        //
        // The Word arm's checks are the content walk, then the header and footer (`docx/create`'s
        // module doc states why it runs no Word-only scan). Its answer is also the one that carries
        // both notes and losses. The cases below pin the
        // block kinds, the layout's own numbers, the direct-call shapes a typed port would guess
        // wrong, and the two caps a created document can actually reach.
        //
        // A layout case carries a `{pages}` token or a contents block, because a document without
        // one never asks for the pass: a case meant to prove a number must ask for it. The effect
        // that ties a field to its number is `FieldValue`, which reads the field's own result run —
        // `PAGEREF _Toc1 \h` shows `1` here.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "One" },
                    { "type": "heading", "level": 2, "text": "Two" },
                    { "type": "paragraph", "text": "Body text here." },
                ],
                "output": "$out/contents.docx",
            }),
            vec!["contents.docx"],
            vec![
                // The entries the field carries, and the page each was worked out to start on.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("1"),
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:bookmarkStart",
                    count: 2,
                },
                // A level past the first is indented 220 twips, which the entry's own properties
                // state.
                Effect::ParagraphAttribute {
                    output: None,
                    part: "word/document.xml",
                    text: "Two",
                    property: "ind",
                    child: None,
                    attribute: "left",
                    value: "220",
                },
            ],
        )
        .named("contents_pages"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Chapter" },
                    { "type": "paragraph", "text": "Text." },
                ],
                "header": "Running header",
                "footer": "Page {page} of {pages}",
                "output": "$out/counted.docx",
            }),
            vec!["counted.docx"],
            vec![
                // The page count the layout worked out, tied to its field: one page here.
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
                // A `{page}` token is written as a field and never filled; the `page_token_only`
                // case proves that, by carrying one and no `{pages}`, and finding no page count.
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "Running header",
                    present: true,
                },
            ],
        )
        .named("counted_pages"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Many" },
                    { "type": "list", "ordered": true, "items": ["One", "Two", "Three"] },
                    { "type": "list", "items": ["Bullet"] },
                    { "type": "paragraph", "text": "A footnote host.", "footnote": "The note." },
                    { "type": "link", "text": "Example", "url": "https://example.com/a?b=c" },
                    { "type": "link", "text": "Part", "url": "https://example.com/page#part" },
                    { "type": "page_break" },
                    { "type": "paragraph", "text": "After the break." },
                ],
                "output": "$out/blocks.docx",
            }),
            vec!["blocks.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "After the break.",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "The note.",
                    present: true,
                },
                // The link's own text is what the document says; its address is a relationship's
                // target and its fragment an attribute, which the baseline compares.
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Example",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Part",
                    present: true,
                },
                // The numbered list and the bullet list take different numbering definitions.
                Effect::ParagraphAttribute {
                    output: None,
                    part: "word/document.xml",
                    text: "One",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "2",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: "word/document.xml",
                    text: "Bullet",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "1",
                },
            ],
        )
        .named("block_kinds"),
        // An empty table is produced: the engine accepts one, and it is the edit path's add-table
        // sub-operation that refuses it, not the shared table helper.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "table", "headers": [], "rows": [] }],
                "output": "$out/empty-table.docx",
            }),
            vec!["empty-table.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tbl",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 0,
                },
            ],
        )
        .named("empty_table"),
        // A table past the edit path's column bound is produced: the create path inherits none of the
        // edit path's caps, and the shared table helper must not be what decides it. The `{pages}`
        // footer makes the document ask for the layout, which stops at a row wider than the page: the
        // field is written and left blank, and the answer says the count could not be worked out.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{
                    "type": "table",
                    "headers": (0..64).map(|index| format!("h{index}")).collect::<Vec<String>>(),
                }],
                "footer": "{pages}",
                "output": "$out/wide-table.docx",
            }),
            vec!["wide-table.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:gridCol",
                    count: 64,
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 0,
                    column: 63,
                    text: "h63",
                },
                // The count's field is in the footer; the layout stops at the row, which keeps the
                // numbers it placed before the stop and leaves the page count unknown, so the field
                // is blank.
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: None,
                },
            ],
        )
        .named("wide_table"),
        // A paragraph past the edit path's text cap is produced whole. Its text is ordinary words,
        // not one unbroken 20,050-character run, because ordinary words are what a paragraph past
        // the cap looks like. A paragraph cut short loses its tail, so the case asserts both ends:
        // the opening word is there and the closing one survived.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": format!("start {} end", "word ".repeat(4_010)) }],
                "output": "$out/long-text.docx",
            }),
            vec!["long-text.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "start ",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: " end",
                    present: true,
                },
            ],
        )
        .named("paragraph_over_the_text_cap"),
        // A WebP picture is a real axis: the engine adds the media type to the content types part
        // after packing, so that part is not static across a WebP request.
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_WEBP],
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "image", "image": "$in/picture.webp" }],
                "output": "$out/webp.docx",
            }),
            vec!["webp.docx"],
            // The media type the engine adds after packing is an attribute of the content types
            // part, which the baseline compares; the drawing the picture becomes is the effect.
            vec![Effect::ElementCount {
                output: None,
                part: "word/document.xml",
                element: "w:drawing",
                count: 1,
            }],
        )
        .named("webp_picture"),
        // A page break at either edge of the document is left out and said, once per edge.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "page_break" },
                    { "type": "paragraph", "text": "Only." },
                    { "type": "page_break" },
                ],
                "output": "$out/edges.docx",
            }),
            vec!["edges.docx"],
            vec![
                // Neither break reaches the document: a body of one paragraph holds no break.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:br",
                    count: 0,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Only.",
                    present: true,
                },
            ],
        )
        .named("edge_breaks"),
        // A table of contents with no heading is empty, and said.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "contents" }, { "type": "paragraph", "text": "No headings." }],
                "output": "$out/no-headings.docx",
            }),
            vec!["no-headings.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:bookmarkStart",
                    count: 0,
                },
                // The instruction's own quotation marks are character references, which the model
                // drops, so the fragment stops where they stand.
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "TOC \\h \\o ",
                    present: true,
                },
            ],
        )
        .named("empty_contents"),
        // A heading whose own text is empty is listed nowhere and still counts as a heading the
        // request named, so the table of contents is not called empty — the note `empty_contents`
        // records is absent here, and the transcript comparison is what holds that.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "" },
                    { "type": "paragraph", "text": "No listed headings." },
                ],
                "footer": "{pages}",
                "output": "$out/empty-heading.docx",
            }),
            vec!["empty-heading.docx"],
            vec![
                // The heading is written as its own paragraph and listed by no entry.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:bookmarkStart",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:pStyle",
                    count: 1,
                },
                // The contents block asks for a pass, which settles on the one page the document is.
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
            ],
        )
        .named("empty_text_heading"),
        // A document that spans pages: a hundred one-line paragraphs are two pages of sixty and
        // forty, and the page count is the whole document's.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": (0..100)
                    .map(|index| json!({ "type": "paragraph", "text": format!("Line {index}") }))
                    .collect::<Vec<serde_json::Value>>(),
                "footer": "Page {page} of {pages}",
                "output": "$out/spanning.docx",
            }),
            vec!["spanning.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("spanning_pages"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "contents" },
                    { "type": "heading", "level": 1, "text": "One" },
                    { "type": "paragraph", "text": "Paragraphs follow." },
                ],
                "output": "$out/one-entry.docx",
            }),
            vec!["one-entry.docx"],
            vec![Effect::ElementCount {
                output: None,
                part: "word/document.xml",
                element: "w:hyperlink",
                count: 1,
            }],
        )
        .named("one_entry"),
        // ── create: the Word family, the shapes a second pass reaches ───────────────────────────
        //
        // The cases above pin the block kinds, the layout's own numbers and the two caps. The cases
        // below add what the first pass does not: text the layout must break without a space, the
        // four addresses a link's serialisation can move, the direct-call shapes no caller builds,
        // and the layout situations that move a number from one page to the next.
        //
        // A link's target is a relationship's attribute, and every effect reads a part's text, so a
        // link case pins the block (one `w:hyperlink` holding the link's text) and states the
        // address the engine serialises in its comment; the recorded baseline compares the
        // relationship part, whose `Target` is the serialisation.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "heading", "level": 1, "text": "東アジアの改行" },
                    // One paragraph, no space anywhere in it: every line break is a break between
                    // two East Asian characters.
                    { "type": "paragraph", "text": "日本語の文章には単語の間の空白がありませんから、行は文字の間で折り返さなければなりません。".repeat(160) },
                ],
                "footer": "Page {page} of {pages}",
                "output": "$out/cjk.docx",
            }),
            vec!["cjk.docx"],
            vec![
                // Four pages of text that holds no space: the layout broke the run, and its count
                // is the number the field carries.
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("4"),
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "東アジアの改行",
                    present: true,
                },
            ],
        )
        .named("cjk_document"),
        // An Arabic paragraph and a heading over it: the layout measures right-to-left text the
        // same way, and the count is the two pages the joined letters take. The text is chosen so a
        // measurement without joining lands on three: the crate-side test
        // `the_arabic_case_text_takes_another_page_count_when_it_is_not_joined` in
        // `tests/docx_layout.rs` proves the page count through the layout's own
        // pagination, so this recorded count is not vacuous. Both read the heading and the paragraph
        // from `test_support`, so the text measured and the text recorded cannot drift apart.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "heading", "level": 1, "text": arabic_case_heading() },
                    { "type": "paragraph", "text": arabic_case_text() },
                ],
                "footer": "Page {page} of {pages}",
                "output": "$out/arabic.docx",
            }),
            vec!["arabic.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "عنوان عربي",
                    present: true,
                },
            ],
        )
        .named("arabic_document"),
        // ── create: the four addresses a link's serialisation moves ──────────────────────────────
        //
        // The engine writes the address its own parse produced, not the string it was given.
        // Each case below is one way the two differ, and its comment states the target the
        // engine writes.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "link", "text": "Here", "url": "https://bücher.example/path" }],
                "output": "$out/link.docx",
            }),
            vec!["link.docx"],
            vec![
                // `https://xn--bcher-kva.example/path` — the host is the name the URL standard's
                // own IDNA form spells.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 1,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Here",
                    present: true,
                },
            ],
        )
        .named("link_idn_host"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "link", "text": "Here", "url": "https://example.com:443/x" }],
                "output": "$out/link.docx",
            }),
            vec!["link.docx"],
            vec![
                // `https://example.com/x` — a port the scheme's own default is dropped.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 1,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Here",
                    present: true,
                },
            ],
        )
        .named("link_default_port"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "link", "text": "Here", "url": "HTTPS://EXAMPLE.COM/A" }],
                "output": "$out/link.docx",
            }),
            vec!["link.docx"],
            vec![
                // `https://example.com/A` — the scheme and the host are lowercased, the path is not.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 1,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "Here",
                    present: true,
                },
            ],
        )
        .named("link_upper_case"),
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "link", "text": "Escaped", "url": "https://example.com/a%20b" },
                    { "type": "link", "text": "Raw", "url": "https://example.com/a b" },
                ],
                "output": "$out/link.docx",
            }),
            vec!["link.docx"],
            vec![
                // Both addresses serialise to `https://example.com/a%20b`: the escaped one keeps its
                // escape and the raw space becomes one, so the two blocks name one target.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 2,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "EscapedRaw",
                    present: true,
                },
            ],
        )
        .named("link_percent_encoded"),
        // ── create: the direct-call shapes ────────────────────────────────────────────────────────
        //
        // A request the engine answers as it arrives. Each case expects the answer the engine gives:
        // a bullet and a cell are stringified, a text field is checked,
        // a list iterates its `items` without checking that one is a list, and a row is written only
        // when it has a length.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "list", "items": [5, true, "x"] }],
                "output": "$out/bullets.docx",
            }),
            vec!["bullets.docx"],
            vec![
                // The number and the boolean are written as the bullets they stringify to.
                Effect::Text {
                    output: None,
                    part: Some("word/document.xml"),
                    text: "5truex",
                    present: true,
                },
                // And they are bullets: the shared bullet definition, not a plain paragraph.
                Effect::ParagraphAttribute {
                    output: None,
                    part: "word/document.xml",
                    text: "5",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "1",
                },
            ],
        )
        .named("list_scalar_items"),
        // A level that is text is refused, and the sentence names the value it read.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "heading", "level": "1", "text": "H" }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 1",
            )),
        )
        .named("heading_level_string"),
        // A list with no `items` is an internal failure: the engine iterates a value it never
        // checked, so its reason is the engine's own and nothing is written.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "list" }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("list_without_items"),
        // An empty `items` is a list that draws nothing: produced, with no paragraph in the body.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "list", "items": [] }],
                "output": "$out/empty-list.docx",
            }),
            vec!["empty-list.docx"],
            vec![Effect::ElementCount {
                output: None,
                part: "word/document.xml",
                element: "w:p",
                count: 0,
            }],
        )
        .named("list_empty_items"),
        // A row that is not an array has no length, so it is dropped and the table keeps its header.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "table", "headers": ["A"], "rows": [5, { "a": 1 }] }],
                "output": "$out/rows.docx",
            }),
            vec!["rows.docx"],
            vec![
                // The header is the only row: both wrong-shaped rows were dropped.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 1,
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 0,
                    column: 0,
                    text: "A",
                },
            ],
        )
        .named("row_not_array"),
        // A numeric `headers` has no length either, so the header row is dropped and the rows stand.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "table", "headers": 5, "rows": [["one"]] }],
                "output": "$out/headers.docx",
            }),
            vec!["headers.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 1,
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 0,
                    column: 0,
                    text: "one",
                },
            ],
        )
        .named("headers_number"),
        // An object `headers` reads the same way.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "table", "headers": { "a": 1 }, "rows": [["one"]] }],
                "output": "$out/headers.docx",
            }),
            vec!["headers.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 1,
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 0,
                    column: 0,
                    text: "one",
                },
            ],
        )
        .named("headers_object"),
        // A string `headers` is iterable but not mappable, so the engine faults: internal, and
        // its reason is the engine's own.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "table", "headers": "A", "rows": [["one"]] }],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("headers_string"),
        // A block that is not an object has no type, and the refusal names that absence: `undefined`
        // is what the engine's own stringification of the missing type produces.
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": ["hello"],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a content block of unknown type undefined — a document takes a heading, a paragraph, a list, a table, an image, a link, a page break, a section break or a table of contents",
            )),
        )
        .named("block_string"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [5],
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "a content block of unknown type undefined — a document takes a heading, a paragraph, a list, a table, an image, a link, a page break, a section break or a table of contents",
            )),
        )
        .named("block_number"),
        // A table whose rows mix an array with a number keeps the header and both real rows.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{
                    "type": "table",
                    "headers": ["H"],
                    "rows": [["one"], 5, ["two"]],
                }],
                "output": "$out/rows.docx",
            }),
            vec!["rows.docx"],
            vec![
                // The header and the two array rows; the number row was dropped.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 3,
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 1,
                    column: 0,
                    text: "one",
                },
                Effect::TableCell {
                    output: None,
                    part: "word/document.xml",
                    row: 2,
                    column: 0,
                    text: "two",
                },
            ],
        )
        .named("rows_mixed"),
        // ── create: the requests this family refuses ──────────────────────────────────────────────
        //
        // An empty content list is a document with no body paragraph. `size` and `metadata` are
        // values another family reads, so a request naming them is refused rather than dropped.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [],
                "output": "$out/empty.docx",
            }),
            vec!["empty.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:p",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tbl",
                    count: 0,
                },
            ],
        )
        .named("empty_content"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body." }],
                "size": { "width": 1024, "height": 768 },
                "metadata": { "title": "Ignored", "author": "Nobody" },
                "output": "$out/plain.docx",
            }),
            vec!["plain.docx"],
            Expect::Refused(Reason::contains("the create request has no property size")),
        )
        .named("unknown_property_size"),
        // ── create: the page token with no count ──────────────────────────────────────────────────
        //
        // `{page}` is a field and never a number, and a footer with no `{pages}` asks the layout for
        // nothing: the footer states the field and no count beside it.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body." }],
                "footer": "Page {page}",
                "output": "$out/token.docx",
            }),
            vec!["token.docx"],
            vec![
                // The whole footer line: the field, and nothing after it.
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "Page PAGE",
                    present: true,
                },
                // No count is written where the caller stated none.
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "NUMPAGES",
                    present: false,
                },
            ],
        )
        .named("page_token_only"),
        // The same token twice, in two parts: the header's `{page}` and the footer's count.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body." }],
                "header": "Page {page}",
                "footer": "Page {page} of {pages}",
                "output": "$out/tokens.docx",
            }),
            vec!["tokens.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "Page PAGE",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "Page PAGE of",
                    present: true,
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
            ],
        )
        .named("repeated_tokens"),
        // ── create: the layout situations that move a number ───────────────────────────────────────
        //
        // Each case states a field together with the number the layout worked out for it:
        // `FieldValue` reads the whole digit run of the field's own result, so `PAGEREF _Toc2 \h`
        // showing `2` is the entry whose heading the layout placed on page two, and a `1` that is a
        // prefix of a longer number does not pass.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": "Rows" }),
                        // Eighty rows: more than one page holds, so the tail heading starts page two.
                        json!({
                            "type": "table",
                            "headers": ["Name", "Value"],
                            "rows": (0..80)
                                .map(|index| json!([format!("r{index}"), format!("v{index}")]))
                                .collect::<Vec<serde_json::Value>>(),
                        }),
                    ],
                    0,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "Tail" }),
                ),
                "footer": "{pages}",
                "output": "$out/rows.docx",
            }),
            vec!["rows.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("rows_spanning_pages"),
        // A table whose one row is taller than a page: the row's lines break across the page they
        // reach, as the engine lays them out, so the row's remaining lines and the heading after
        // it land on the second page. A layout that moved the whole row to the next page would leave
        // the first page holding only what came before the table, and put the heading on a third.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": "Tall" }),
                        json!({ "type": "table", "rows": [[tall_cell_text(), "1"]] }),
                    ],
                    20,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "After" }),
                ),
                "footer": "{pages}",
                "output": "$out/tall-row.docx",
            }),
            vec!["tall-row.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("row_taller_than_a_page"),
        // A table longer than a page holds. The engine counts the border above every row it places
        // and the table's bottom border below a row that breaks, so a row costs its line and a half
        // point, and the room it must fit in is short by another half: fifty-six rows of one line fit
        // under a contents block, so the fifty-seventh and the fifty-eighth are on page two, where the
        // heading after them goes. A port that counted no border would fit all fifty-eight on the
        // first page, with the heading.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![json!({
                        "type": "table",
                        "rows": (0..58)
                            .map(|index| json!([format!("r{index}")]))
                            .collect::<Vec<serde_json::Value>>(),
                    })],
                    0,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "Tail" }),
                ),
                "footer": "{pages}",
                "output": "$out/boundary.docx",
            }),
            vec!["boundary.docx"],
            vec![
                // The one heading, after the table, is on the second page.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("table_at_a_page_boundary"),
        // A table of empty cells. The engine keeps a header row's empty cell and drops only a row
        // with no cells, so the document carries a table of one column and two rows and lays it out on
        // one page: the column carries its cells' margins even when they hold nothing, and each row is
        // as tall as its margins, its borders and one empty line.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{
                    "type": "table",
                    "headers": [""],
                    "rows": [[""]],
                }],
                "footer": "{pages}",
                "output": "$out/empty-cells.docx",
            }),
            vec!["empty-cells.docx"],
            vec![
                // The empty header cell is kept, and the body row with it: two rows of one cell.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tr",
                    count: 2,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tc",
                    count: 2,
                },
                // The layout runs over the empty table and settles on the one page the document is.
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
            ],
        )
        .named("empty_cells"),
        // The pinned Word library sizes each table column to the content of its cells and widens the
        // columns to the text column less half the table's borders, so a table whose cells hold
        // unequal text does not get the equal widths its grid states.
        // `assets/docx-layout/probes/table.mjs` records the engine's own answer: a row of unequal
        // cells is one line tall, the same text beside itself two. The long cell here holds one
        // sentence three times, about nine hundred points of text: at the fitted widths the table is
        // three lines and the document is one page; at the grid's equal widths it is six lines and
        // the document is two, because the fifty one-line paragraphs after it fill the page to
        // within two lines of its end. A layout that used the grid's widths would move the second
        // heading, and the count with it, onto page two.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": "Table" }),
                        json!({ "type": "table", "rows": [[long_cell, "1"]] }),
                    ],
                    50,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "After" }),
                ),
                "footer": "{pages}",
                "output": "$out/fitted-table.docx",
            }),
            vec!["fitted-table.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                // The heading after the table, and the count with it, are on page one: the columns
                // were fitted to the cells, not given the grid's equal widths.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
            ],
        )
        .named("table_columns_fit_their_content"),
        // A footnote at the bottom of the first page: the same body without the footnote paragraph
        // is one page, and the paragraph's own reference pushes the next heading over.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    Vec::new(),
                    56,
                    vec![json!({ "type": "paragraph", "text": "Note host.", "footnote": "The note." })],
                    json!({ "type": "heading", "level": 1, "text": "After" }),
                ),
                "footer": "{pages}",
                "output": "$out/footnote.docx",
            }),
            vec!["footnote.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "The note.",
                    present: true,
                },
                // The heading after the footnote is on page two.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("footnote_at_page_bottom"),
        // A picture the bottom of the first page has no room for: placed at a stated size it moves
        // to page two, and the heading after it with it. Without the picture both headings are on
        // page one.
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![json!({ "type": "heading", "level": 1, "text": "Start" })],
                    40,
                    vec![json!({ "type": "image", "image": "$in/picture.png", "width": 200, "height": 300 })],
                    json!({ "type": "heading", "level": 1, "text": "After" }),
                ),
                "footer": "Page {page} of {pages}",
                "output": "$out/picture.docx",
            }),
            vec!["picture.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:drawing",
                    count: 1,
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                // The picture did not fit, so this heading is on page two.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("2"),
                },
            ],
        )
        .named("picture_pushed_to_next_page"),
        // A ten-line header takes the room the body had: fifty-five one-line paragraphs and the two
        // headings span two pages where a one-line header leaves them one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![json!({ "type": "heading", "level": 1, "text": "Start" })],
                    55,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "End" }),
                ),
                "header": (0..10).map(|index| format!("H{index}")).collect::<Vec<String>>().join("\n"),
                "footer": "Page {page} of {pages}",
                "output": "$out/header.docx",
            }),
            vec!["header.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "H0H1H2H3H4H5H6H7H8H9",
                    present: true,
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("2"),
                },
            ],
        )
        .named("tall_header"),
        // Every shape a created document carries, in one body: a table, a list, a footnote, a
        // picture, a running header and a page-count token, with a heading on each page — headings
        // landing on different pages in a document that also holds all of the above. No other case
        // holds these shapes together.
        produced(
            Family::Docx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": "Start" }),
                        json!({ "type": "table", "headers": ["A", "B"], "rows": [["1", "2"], ["3", "4"]] }),
                        json!({ "type": "list", "items": ["One", "Two"] }),
                        json!({ "type": "paragraph", "text": "Note host.", "footnote": "The note." }),
                        json!({ "type": "image", "image": "$in/picture.png", "width": 200, "height": 300 }),
                    ],
                    40,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "Tail" }),
                ),
                "header": "Running header",
                "footer": "{pages}",
                "output": "$out/every-shape.docx",
            }),
            vec!["every-shape.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:tbl",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:drawing",
                    count: 1,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "Running header",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "The note.",
                    present: true,
                },
                // The first heading is on page one and the last on page two: the body's own shapes
                // take the room between them.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("every_shape_on_two_pages"),
        // A heading wider than the contents column, so its entry wraps: the entry is still one field,
        // and the number the layout worked out for it is one. The wrapping entry is the *first* one,
        // which is the entry a reader that skips a field's result drops — and the tail heading stands
        // far enough down the body that the line the wrapped entry adds is what decides its page:
        // measured as one empty line instead, `_Toc3` and the page count are one page shorter, which is
        // what this case would then record.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": WRAPPED_TITLE }),
                        json!({ "type": "heading", "level": 1, "text": "Second" }),
                    ],
                    50,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "Tail" }),
                ),
                "footer": "{pages}",
                "output": "$out/wrapped.docx",
            }),
            vec!["wrapped.docx"],
            vec![
                // The tail heading is on the second page, and it is there only because the first
                // entry takes two lines: measured as one, the body fits on a single page.
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc3 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
                // Three entries, each a hyperlink anchored at its heading's bookmark: the contents
                // block is written and the wrapped entry is among them. The numbers above are what
                // prove the wrapping — an entry's text is its heading's, so no fragment can.
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:hyperlink",
                    count: 3,
                },
            ],
        )
        .named("wrapped_contents_entry"),
        // ── create: the Word layout's heading sizes and its contents' tab stops ──────────────────
        //
        // A created document states its heading sizes in its styles part — 16, 13 and 12 points for
        // the three levels — and the layout measures a heading at its style's size. The body is
        // 697.9 points tall: 37 level-1 headings fit a page (18.4 each), 46 level-2 (14.95) and 50
        // level-3 (13.8). A pass that measured every heading at the body's ten points (11.5 a line)
        // would fit 60 of any level and answer one page where the engine answers two.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings(40, 1),
                "footer": "{pages}",
                "output": "$out/headings-one.docx",
            }),
            vec!["headings-one.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("headings_level_one_pages"),
        // 50 level-2 headings: 747.5 points at 14.95 a line, so two pages, where 46 fit one; at the
        // body's 11.5 a line the same 50 are 575 points and fit one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings(50, 2),
                "footer": "{pages}",
                "output": "$out/headings-two.docx",
            }),
            vec!["headings-two.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("headings_level_two_pages"),
        // 60 level-3 headings: 828 points at 13.8 a line, so two pages, where 50 fit one; at the
        // body's 11.5 a line the same 60 are 690 points and fit one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings(60, 3),
                "footer": "{pages}",
                "output": "$out/headings-three.docx",
            }),
            vec!["headings-three.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("headings_level_three_pages"),
        // Sixteen headings of each level: 16 x 18.4 + 16 x 14.95 + 16 x 13.8 = 754.4 points, two
        // pages, where forty-eight lines at the body's 11.5 are 552 and fit one. Sixteen is the
        // count that also refuses a fix measuring one level right and the others at the body's size:
        // a level 1 at its own size with the other thirty-two at the body's is 662.4 points, a level
        // 2's is 607.2 and a level 3's 588.8, so each of those answers one page and this case
        // refuses it.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings_of_every_level(16),
                "footer": "{pages}",
                "output": "$out/headings-mixed.docx",
            }),
            vec!["headings-mixed.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("headings_mixed_levels_pages"),
        // An empty heading is a heading: the engine measures its paragraph mark in the style's own
        // run properties, 18.4 points for a level-1 heading, not the body's 11.5. Thirty-seven
        // headings with text take 680.8 of the page's 697.9 points; the empty one after them is the
        // thirty-eighth line and crosses it, where a pass that measured the mark at the body's size
        // would leave the page count at one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings_then(37, 1, ""),
                "footer": "{pages}",
                "output": "$out/empty-heading.docx",
            }),
            vec!["empty-heading.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("empty_heading_measures_its_mark"),
        // A space is no text: a heading whose text is one has nothing started on its line, and the
        // engine measures that line as the paragraph's mark, 14.95 points at level 2. Forty-six
        // headings with text take 687.7 of the page's 697.9 points and the space-only one after them
        // crosses it, where a pass that gave a line of spaces no height would leave the count at one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": headings_then(46, 2, " "),
                "footer": "{pages}",
                "output": "$out/space-heading.docx",
            }),
            vec!["space-heading.docx"],
            vec![Effect::FieldValue {
                output: None,
                part: "word/footer1.xml",
                instruction: "NUMPAGES",
                value: Some("2"),
            }],
        )
        .named("space_only_heading_measures_its_mark"),
        // A contents entry's tab stop is a right stop at the column's end: the page number ends on
        // it, so a title that fits the column costs one line. Thirty entries and the empty paragraph
        // that ends the field take 31 of the page's 60 short lines, so 18 headings fit after them and
        // `_Toc19` onwards start on page two. A pass that let the number start at the stop instead of
        // ending on it costs every entry two lines and places all thirty headings on page two.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": contents_of(30, 1),
                "footer": "{pages}",
                "output": "$out/contents-level-one.docx",
            }),
            vec!["contents-level-one.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc18 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc19 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc30 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("contents_entries_level_one"),
        // The same document with no page-count token: a contents block asks for the pass on its own,
        // and the entries carry the numbers the footer case's page count agrees with. `_Toc1` is the
        // witness — a pass that started each number at the stop instead of ending it there would cost
        // every entry two lines, put all thirty headings on page two and answer two here.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": contents_of(30, 1),
                "output": "$out/contents-only.docx",
            }),
            vec!["contents-only.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc18 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc19 \\h",
                    value: Some("2"),
                },
            ],
        )
        .named("contents_only_document"),
        // The same thirty entries at level 2, whose indent is 220 twips: the stop stays at the
        // column's end while the text starts 220 twips in, so the entry is one line only when the
        // stop and the text share the frame. The entries take 31 short lines, so 22 level-2 headings
        // fit after them on page one; a pass that read the stop as an absolute position against an
        // indent-relative line costs three lines an entry and moves the boundary.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": contents_of(30, 2),
                "footer": "{pages}",
                "output": "$out/contents-level-two.docx",
            }),
            vec!["contents-level-two.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc22 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc23 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc30 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("contents_entries_level_two"),
        // And at level 3, 440 twips in: the entries take 31 short lines and twenty-four headings fit
        // after them on page one.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": contents_of(30, 3),
                "footer": "{pages}",
                "output": "$out/contents-level-three.docx",
            }),
            vec!["contents-level-three.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc24 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc25 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc30 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("contents_entries_level_three"),
        // Ten entries of each level, where a per-level fix and the engine's own flow can still
        // disagree: each level's own height and indent take part, and the twenty headings that fit
        // after the entries are ten of level 1 and ten of level 2, not ten or twenty-two.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": with_contents(headings_of_every_level(10)),
                "footer": "{pages}",
                "output": "$out/contents-mixed.docx",
            }),
            vec!["contents-mixed.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc20 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc21 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc30 \\h",
                    value: Some("2"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("2"),
                },
            ],
        )
        .named("contents_mixed_levels"),
        // A title the engine wraps, with its wrap point stated: at the entry's ten-point face the
        // title is wider than the 451.3-point column, and the engine breaks it before its last
        // word, `column`, so the entry costs two lines — the title's second line carries the number
        // up to the right stop. Forty-nine one-line paragraphs after the entries leave the document
        // at 694.5 of its 697.9 points, so the two lines fit and a third would not: a pass that
        // started the number at the stop instead of ending it there would cost three, and would put
        // the tail heading and the page count on a second page.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": laid_out(
                    json!({ "type": "contents" }),
                    vec![
                        json!({ "type": "heading", "level": 1, "text": WRAPPED_TITLE }),
                        json!({ "type": "heading", "level": 1, "text": "Second" }),
                    ],
                    49,
                    Vec::new(),
                    json!({ "type": "heading", "level": 1, "text": "Tail" }),
                ),
                "footer": "{pages}",
                "output": "$out/contents-wrapped.docx",
            }),
            vec!["contents-wrapped.docx"],
            vec![
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc1 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc2 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/document.xml",
                    instruction: "PAGEREF _Toc3 \\h",
                    value: Some("1"),
                },
                Effect::FieldValue {
                    output: None,
                    part: "word/footer1.xml",
                    instruction: "NUMPAGES",
                    value: Some("1"),
                },
            ],
        )
        .named("contents_wrapped_title_boundary"),
        produced(
            Family::Xlsx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "xlsx",
                "sheets": [{
                    "name": "Data",
                    "rows": [["Name", "Value"], ["Alpha", 1], ["Beta", 2]],
                    "merges": ["A5:B5"],
                }],
                "output": "$out/report.xlsx",
            }),
            vec!["report.xlsx"],
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Data"],
                },
                Effect::Cell {
                    output: None,
                    sheet: "Data",
                    cell: "B2",
                    value: Scalar::Number(1.0),
                },
                Effect::Merged {
                    output: None,
                    sheet: "Data",
                    range: "A5:B5",
                    present: true,
                },
            ],
        ),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "widescreen",
                "content": [
                    { "type": "heading", "level": 1, "text": "Deck title" },
                    { "type": "paragraph", "text": "First body" },
                    { "type": "notes", "text": "Speaker note" },
                    { "type": "heading", "level": 1, "text": "Second topic" },
                    { "type": "list", "items": ["a", "b"] },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Deck title",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Speaker note",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Second topic",
                    present: true,
                },
            ],
        ),
        // A PDF has no page-break block: the engine refused one as a Word document's own, so the
        // page this case makes is the one its text flows onto.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "metadata": {
                    "title": "Parity PDF",
                    "author": "Harness",
                    "subject": "Model",
                    "keywords": "one, two",
                },
                "content": [
                    { "type": "heading", "level": 1, "text": "PDF heading" },
                    { "type": "paragraph", "text": "A body paragraph long enough to be read." },
                ],
                "output": "$out/report.pdf",
            }),
            vec!["report.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "Parity PDF",
                },
                Effect::Info {
                    output: None,
                    key: "author",
                    value: "Harness",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "PDF heading",
                },
            ],
        ),
        // ── create: the PDF family ───────────────────────────────────────────────────────────────
        //
        // The engine checks, in this order: a scan over the blocks for a Word-only shape, then the
        // verdict on the requested format, then the picture-only scan, then the metadata object, then
        // the fields of each block. Only the pairs a case can actually straddle are pinned:
        //
        // - the picture-only scan before the metadata (`picture_scan_before_metadata`): the scan's
        //   fault is internal and the metadata's is a usage refusal, so the class tells them apart;
        // - the metadata before the per-block fields (`metadata_before_fields`): both are usage
        //   refusals, and their sentences differ.
        //
        // Three pairs no case states, named here rather than left to look forgotten. The two
        // involving the format verdict cannot be cases at all: the crate's surface answers an
        // unknown format before the arm runs, so a case carrying one is refused there and states
        // nothing. The first scan against the picture-only scan cannot be violated at once either: a
        // non-list content faults in the first scan and never reaches the picture-only one, and the
        // shapes that fault in the picture-only scan — an absent or null list — do not fault in the
        // first, which reads them as no list at all.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "list", "items": ["One", "Two"], "ordered": true },
                    { "type": "list", "items": ["Alpha"] },
                ],
                "output": "$out/lists.pdf",
            }),
            vec!["lists.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "1. One",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "2. Two",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "\u{2022} Alpha",
                },
            ],
        )
        .named("lists"),
        // This case pins the ragged table: its short row leaves an empty cell that is still drawn.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    {
                        "type": "table",
                        "headers": ["A", "B"],
                        "rows": [["1", "2"], ["three"]],
                    },
                ],
                "output": "$out/table.pdf",
            }),
            vec!["table.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "three",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "A",
                },
            ],
        )
        .named("ragged_table"),
        // A word wider than the column is cut mid-way; this one cuts a plain word, and the crate's
        // own note states the surrogate case.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": format!("alpha {}", "W".repeat(100)) },
                ],
                "output": "$out/wrap.pdf",
            }),
            vec!["wrap.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "alpha",
                },
                // The word's first cut line, so the case fails if the wrapper stops cutting where
                // the column ends.
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
                },
            ],
        )
        .named("midword_wrap"),
        // A paragraph longer than the shared edit-text cap is laid out in full: the engine's layout
        // has no such cap, which bounds an edit's string fields and not a block's text. A port that
        // reused the capped edit helper would refuse this case, and one that truncated the text
        // would lose its last page.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "word ".repeat(4_001) },
                ],
                "output": "$out/long-paragraph.pdf",
            }),
            vec!["long-paragraph.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 6,
                },
                Effect::PageText {
                    output: None,
                    page: 5,
                    text: "word word word word word word word word word word",
                },
            ],
        )
        .named("paragraph_over_the_edit_text_cap"),
        // A paragraph of nothing but whitespace is pushed through as one empty drawn string, which
        // still advances the column: the paragraph after it is drawn below it.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "   \t  " },
                    { "type": "paragraph", "text": "after" },
                ],
                "output": "$out/whitespace.pdf",
            }),
            vec!["whitespace.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("whitespace_paragraph"),
        // The two code points the two languages' whitespace definitions disagree on. JavaScript does
        // not split on U+0085, so it survives the wrapper and the text pipeline draws it as four
        // spaces; it does split on U+FEFF, so that one is a word separator. A port that used its own
        // language's predicate draws a different string.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "a\u{85}b\u{feff}c" },
                ],
                "output": "$out/whitespace-codes.pdf",
            }),
            vec!["whitespace-codes.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "a    b c",
                },
            ],
        )
        .named("nel_and_bom"),
        // Two pictures, so "one page per picture" is distinguishable from "one page in total".
        produced(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_PIXEL],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "image", "image": "$in/pixel.png" },
                    { "type": "image", "image": "$in/pixel.png" },
                ],
                "output": "$out/pictures.pdf",
            }),
            vec!["pictures.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::PageImages {
                    output: None,
                    page: 1,
                    count: 1,
                },
            ],
        )
        .named("two_pictures"),
        // A picture that names both sides names a box it is fitted inside whole: the 4 by 2 picture
        // asked for 100 by 2000 points is drawn 100 by 50, not stretched to the box.
        produced(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "image", "image": "$in/picture.png", "width": 100, "height": 2000 },
                ],
                "output": "$out/picture-box.pdf",
            }),
            vec!["picture-box.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::ImagePlacement {
                    output: None,
                    page: 0,
                    index: 0,
                    matrix: [100.0, 0.0, 0.0, 50.0, 247.64, 395.945],
                },
            ],
        )
        .named("picture_box"),
        // A streaming picture taller than the text column is drawn past the page's bottom edge on a
        // page of its own, and the answer carries no note about it: `create`'s PDF module states
        // why. The height is named, because a picture that names no side is fitted whole into the
        // column and could never overflow it.
        produced(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_TALL],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "intro" },
                    { "type": "image", "image": "$in/tall.png", "height": 2000 },
                ],
                "output": "$out/tall-picture.pdf",
            }),
            vec!["tall-picture.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "intro",
                },
                Effect::PageImages {
                    output: None,
                    page: 1,
                    count: 1,
                },
            ],
        )
        .named("tall_picture"),
        // A picture at the PDF model's per-image charge: 4096 by 4096 pixels is exactly the charge
        // in declared samples. Its samples do not compress, so each engine's produced file is about
        // fifty megabytes — inside the harness's read limit and near enough to it that the limit is
        // exercised rather than assumed. The samples have to be incompressible: the engine
        // decodes a picture and re-deflates its samples rather than carrying the file's own bytes,
        // so a picture of one repeated colour produces a file of tens of kilobytes however large it
        // is. The builder states what the case costs; this comment does not restate it.
        produced(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_LARGE],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "image", "image": "$in/large.png" },
                ],
                "output": "$out/large-picture.pdf",
            }),
            vec!["large-picture.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
            ],
        )
        .named("large_picture"),
        // An empty content list is a one-page blank file, not a refusal.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "output": "$out/blank.pdf",
            }),
            vec!["blank.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("empty_content"),
        // A list block with an empty items list is produced; one whose items is absent faults (see
        // the failed case below). The two shapes are not the same.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "list", "items": [] },
                    { "type": "paragraph", "text": "after" },
                ],
                "output": "$out/empty-list.pdf",
            }),
            vec!["empty-list.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("empty_list_items"),
        // A table with no rows draws nothing but still advances the column by one body line, so the
        // paragraph after it is drawn below where it would otherwise be. The recorded model cannot
        // see a text position, which is why the model's permanent test pins this advance.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "table" },
                    { "type": "paragraph", "text": "after" },
                ],
                "output": "$out/empty-table.pdf",
            }),
            vec!["empty-table.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("table_no_rows"),
        // A string block and a number block are ignored, and so is a block whose type this family
        // does not know; a null block faults (see below).
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    "a string block",
                    5,
                    { "type": "notes", "text": "notes are ignored here" },
                    { "type": "unknown" },
                    { "type": "paragraph", "text": "after" },
                ],
                "output": "$out/ignored.pdf",
            }),
            vec!["ignored.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("ignored_blocks"),
        // A picture-only list with a notes block is not picture-only: the notes block sends the whole
        // list through the streaming layout, where the two pictures are stacked down one column on
        // one page rather than given a page each.
        produced(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_PIXEL],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "image", "image": "$in/pixel.png" },
                    { "type": "notes", "text": "ignored" },
                    { "type": "image", "image": "$in/pixel.png" },
                ],
                "output": "$out/notes-mix.pdf",
            }),
            vec!["notes-mix.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 2,
                },
            ],
        )
        .named("notes_breaks_picture_only"),
        // Text alone breaks pages: sixty one-line paragraphs fill two columns, so the second page is
        // the streaming layout's own and not a picture's.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": (0..60)
                    .map(|index| json!({ "type": "paragraph", "text": format!("line {index}") }))
                    .collect::<Vec<Value>>(),
                "output": "$out/flow.pdf",
            }),
            vec!["flow.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "line 33",
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "line 34",
                },
            ],
        )
        .named("text_page_break"),
        // A bullet and a cell accept a scalar and stringify it the way JavaScript does, where a
        // heading's text refuses one (see the refusals below).
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "list", "items": [1, true] },
                    { "type": "table", "rows": [[true, 2]] },
                ],
                "output": "$out/scalars.pdf",
            }),
            vec!["scalars.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "\u{2022} 1",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "\u{2022} true",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "true",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "2",
                },
            ],
        )
        .named("scalar_values"),
        // `ordered` is read for truth, not for identity with `true`, so a non-empty string numbers
        // the list.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "list", "items": ["a", "b"], "ordered": "yes" },
                ],
                "output": "$out/ordered.pdf",
            }),
            vec!["ordered.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "1. a",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "2. b",
                },
            ],
        )
        .named("ordered_not_boolean"),
        // An empty list is true in JavaScript, so `ordered: []` numbers the list: a port that read a
        // list for its content, or for identity with `true`, would draw bullets.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "list", "items": ["a", "b"], "ordered": [] },
                ],
                "output": "$out/ordered.pdf",
            }),
            vec!["ordered.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "1. a",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "2. b",
                },
            ],
        )
        .named("ordered_empty_list"),
        // An empty headers list is a row of its own that the row filter drops, so the table is its
        // one body row.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "table", "headers": [], "rows": [["x"]] },
                ],
                "output": "$out/empty-headers.pdf",
            }),
            vec!["empty-headers.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "x",
                },
            ],
        )
        .named("empty_headers"),
        // A row given as a string is kept and drawn character by character, one cell each, while a
        // row given as a number is dropped (the next case). Two outcomes, two cases.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "table", "headers": ["A", "B"], "rows": ["str row"] },
                ],
                "output": "$out/string-row.pdf",
            }),
            vec!["string-row.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "s",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "w",
                },
            ],
        )
        .named("string_row"),
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "table", "headers": ["A", "B"], "rows": [5] },
                ],
                "output": "$out/number-row.pdf",
            }),
            vec!["number-row.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "A",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "B",
                },
            ],
        )
        .named("number_row"),
        // A table past the writer's column bound. That bound is the engine's own and applies to
        // Word alone, so this shape is reachable here, and this arm applies no cap.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "table", "headers": wide_headers, "rows": [["x"]] },
                ],
                "output": "$out/wide-table.pdf",
            }),
            vec!["wide-table.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "h",
                },
            ],
        )
        .named("wide_table"),
        // A metadata key the description has no entry for is ignored, and the call is produced. The
        // model reads only the content-bearing entries, so the key's absence is held by the
        // permanent model test rather than by a case.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": { "title": "Known", "bogus": "ignored" },
                "output": "$out/unknown-key.pdf",
            }),
            vec!["unknown-key.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "Known",
                },
            ],
        )
        .named("metadata_unknown_key"),
        // A non-object metadata value that is not null is ignored, not refused.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": "not an object",
                "output": "$out/metadata-text.pdf",
            }),
            vec!["metadata-text.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("metadata_non_object"),
        // An empty metadata object is produced.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": {},
                "output": "$out/metadata-empty.pdf",
            }),
            vec!["metadata-empty.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("metadata_empty_object"),
        // An empty string clears the entry instead of writing it: the title is absent and the author
        // beside it survives.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": { "title": "", "author": "Ada" },
                "output": "$out/metadata-cleared.pdf",
            }),
            vec!["metadata-cleared.pdf"],
            vec![
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "",
                },
                Effect::Info {
                    output: None,
                    key: "author",
                    value: "Ada",
                },
            ],
        )
        .named("metadata_cleared_title"),
        // A heading with no level and one with a null level both take the first level.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "heading", "text": "no level" },
                    { "type": "heading", "level": null, "text": "null level" },
                ],
                "output": "$out/levels.pdf",
            }),
            vec!["levels.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "no level",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "null level",
                },
            ],
        )
        .named("heading_level_default"),
        // A null size, header and footer each count as absent, and `size` is never read by this
        // family at all.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "after" },
                ],
                "size": null,
                "header": null,
                "footer": null,
                "output": "$out/nulls.pdf",
            }),
            vec!["nulls.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("null_size_header_footer"),
        // A size this family does not read is accepted and ignored.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "after" },
                ],
                "size": "16:9",
                "output": "$out/size.pdf",
            }),
            vec!["size.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "after",
                },
            ],
        )
        .named("size_ignored"),
        // A Latin run with a Georgian letter in it, drawn in the two faces the crate carries for them,
        // and one astral character no face carries: a plane-15 private-use code point, which no face
        // maps, so the answer's unsupported list names it while the run beside it is drawn rather
        // than left as boxes. Every face the call draws in is one the crate carries, so the
        // transcript is the same on every machine.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "paragraph", "text": "Hello \u{10d0}\u{f0000}" },
                ],
                "output": "$out/undrawable.pdf",
            }),
            vec!["undrawable.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("carried_face_and_astral"),
        // Chinese text: a heading and a paragraph, in characters no face the crate carries can draw.
        // They come from whatever face the machine installs for CJK, so the page is a picture drawn
        // with the machine's faces and its transcript is only comparable under the set the baseline
        // was recorded with — hence the declaration, which has a run on another set report this case
        // as not compared rather than fail a difference nobody asked about. What the case promises
        // about the document holds on any machine, drawn or undrawn: one page, produced.
        produced(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [
                    { "type": "heading", "level": 1, "text": "中文文档" },
                    { "type": "paragraph", "text": "这是一个用中文字体排版的段落。" },
                ],
                "output": "$out/chinese.pdf",
            }),
            vec!["chinese.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("machine_faces")
        .machine_faces(),
        // A picture whose extension the shared reader refuses.
        declined(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_BMP],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "image", "image": "$in/picture.bmp" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "only PNG, JPEG or WebP images can be embedded, got: picture.bmp",
            )),
        )
        .named("image_extension"),
        // A WebP is a sentence of its own; the existing image action's case already witnesses it.
        declined(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_WEBP],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "image", "image": "$in/picture.webp" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a PDF cannot embed picture.webp: a PDF holds a picture as PNG or JPEG",
            )),
        )
        .named("image_webp"),
        // A truncated container is refused, and this one is a PNG: a truncated JPEG or
        // WebP would witness a label mark the writing ledger records as unreached.
        declined(
            Family::Pdf,
            "create",
            None,
            vec![PICTURE_BROKEN_PNG],
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "image", "image": "$in/broken.png" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "cannot embed broken.png as a PNG image: the file's bytes are not a whole PNG image",
            )),
        )
        .named("image_truncated"),
        // The content shapes the engine faults on. An absent or null list faults where the
        // engine asks it for its length — the picture-only scan — and a non-list where its first
        // scan asks it for `find`; all are the engine's own class, and the recorded transcript
        // carries the class rather than a wording.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({ "op": "create", "format": "pdf", "output": "$out/fault.pdf" }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_absent"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": null,
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_null"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": "not a list",
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_not_a_list"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "list" }],
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("list_items_absent"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [null],
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("block_null"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "image", "image": 5 }],
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("image_not_a_string"),
        // A null metadata object is the engine's own fault on every fresh-document path; the
        // edit actions normalise one away before the shared applier sees it.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": null,
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("metadata_null"),
        // The picture-only scan runs before the metadata: a null content list answers its fault even
        // though the metadata would be refused too, and the two classes differ.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": null,
                "metadata": { "title": 5 },
                "output": "$out/fault.pdf",
            }),
            vec!["fault.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("picture_scan_before_metadata"),
        // The metadata runs before the blocks' own fields: both are usage refusals, and this one
        // carries the metadata's sentence.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "level": 9, "text": "x" }],
                "metadata": { "title": 5 },
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains("\"title\" must be text")),
        )
        .named("metadata_before_fields"),
        // A null field value inside the metadata object is a usage refusal, unlike the null object.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "metadata": { "title": null },
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains("\"title\" must be text")),
        )
        .named("metadata_field_null"),
        // Which values count as text is not one rule: a heading's text refuses a number, a null and
        // a structure, where a bullet and a cell accept a scalar (see `scalar_values` above).
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "text": 5 }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains("a heading's text must be text")),
        )
        .named("heading_text_number"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "text": null }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains("a heading's text must be text")),
        )
        .named("heading_text_null"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "text": { "a": 1 } }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains("a heading's text must be text")),
        )
        .named("heading_text_structure"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "list", "items": [null] }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a bullet must be text, a number or a boolean",
            )),
        )
        .named("bullet_null"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "list", "items": [{ "a": 1 }] }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a bullet must be text, a number or a boolean",
            )),
        )
        .named("bullet_structure"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "table", "rows": [[null]] }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a table cell must be text, a number, a boolean, or an object carrying text, fill or vertical",
            )),
        )
        .named("cell_null"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "table", "rows": [[{ "a": 1 }]] }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a table cell must be text, a number, a boolean, or an object carrying text, fill or vertical",
            )),
        )
        .named("cell_structure"),
        // A heading's level is one of the rules' own, refused rather than clamped; the string form
        // of a number is not one of them.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "level": "2", "text": "L" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 2",
            )),
        )
        .named("heading_level_string"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "heading", "level": 9, "text": "L" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 9",
            )),
        )
        .named("heading_level_out_of_range"),
        // Each block kind only a Word document holds is refused, and so is a running header or
        // footer.
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "link", "url": "https://example.com" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a link block is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_link"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "page_break" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a page_break block is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_page_break"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "contents" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a contents block is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_contents"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [{ "type": "paragraph", "text": "x", "footnote": "a note" }],
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a paragraph's footnote is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_footnote"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "header": "Running header",
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_header"),
        declined(
            Family::Pdf,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pdf",
                "content": [],
                "footer": "Running footer",
                "output": "$out/refused.pdf",
            }),
            vec!["refused.pdf"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pdf holds none",
            )),
        )
        .named("word_only_footer"),
        // ── create: the presentation family ───────────────────────────────────────────────────────
        //
        // The engine's check sequence is stated in the port's own module
        // (`src/writing/pptx/create/mod.rs`), not restated here. What these cases record is the
        // measured winner of each pair of faults a caller can violate at once, in the comment above
        // it, and the shapes the engine answers: a null block; a
        // block that is a string, a number, a boolean or an array; an empty content list; a content
        // value that is absent, null or not a list; an unknown block type; a text value that is not
        // text; a heading level the rules do not list; a list's `items` that is not a list; an item
        // or a cell that is not a scalar; a `headers` value that is a number; a `rows` value that
        // is falsy or not a list; an image that is not a string; a size that is not a string or not
        // a named one; and a sheets or metadata value. A list block with an empty `items` array is
        // the one shape of that kind the engine does let through, so its case is a produced one. A
        // produced deck's size and a picture's fitted extent are pinned by the baseline, which
        // compares the package element for element; an effect states what the canonical model can
        // see.
        //
        // The ordinary deck: a heading, a paragraph, a bulleted list and a numbered one,
        // a table, a picture and speaker notes. The table, the picture and the notes land on the
        // second slide, so the case pins both slides rather than one.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Deck title" },
                    { "type": "paragraph", "text": "First body" },
                    { "type": "list", "items": ["one", "two"] },
                    { "type": "list", "items": ["a", "b"], "ordered": true },
                    { "type": "table", "headers": ["A", "B"], "rows": [["1", "2"]] },
                    { "type": "image", "image": "$in/picture.png" },
                    { "type": "notes", "text": "Speaker note" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Deck title",
                    present: true,
                },
                // What separates a bulleted list from a numbered one is the bullet element each
                // paragraph carries: a character for one, automatic numbering for the other.
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:buChar",
                    count: 2,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:buAutoNum",
                    count: 2,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 2,
                    element: "a:tbl",
                    on: true,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 2,
                    element: "p:pic",
                    on: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 2,
                    text: "Speaker note",
                    present: true,
                },
            ],
        )
        .named("ordinary_deck"),
        // A list block with no `items`: the engine reads `block.items.length`, so an absent list
        // is its own fault rather than an empty one.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list" }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("list_items_absent"),
        // An empty `items` array does not leave the shape with no paragraph: pptxgenjs's own
        // `addText` substitutes one empty text item for an empty array, so the block draws an
        // unbulleted empty paragraph rather than nothing at all. The paragraph's own properties —
        // `<a:buNone/>` and the shape's closing size — are what this effect pins.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list", "items": [] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:buNone",
                    count: 1,
                },
            ],
        )
        .named("list_items_empty"),
        // The create path applies no cap to a list: the bullet bound is an edit's, not a
        // block's. All 120 items are drawn, and the list is long enough to open a second slide.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Long list" },
                    { "type": "list", "items": long_list },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide2.xml",
                    element: "a:p",
                    count: 120,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "item 119",
                    present: true,
                },
            ],
        )
        .named("list_over_bullet_cap"),
        // pptxgenjs takes a length of a hundred inches or more to be EMU already and writes it as
        // it stands, so this list's own height — 200 items of half an inch each on the default deck
        // — reaches the slide as `cy="100"` rather than as the ninety-one million an inch-to-EMU
        // conversion would write.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Past the threshold" },
                    { "type": "list", "items": threshold_list },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide2.xml",
                    element: "a:p",
                    count: 200,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "item 199",
                    present: true,
                },
            ],
        )
        .named("list_past_emu_threshold"),
        // An absent level is the first level: the block opens a slide and is declared its title.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "text": "No level" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:ph",
                    on: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "No level",
                    present: true,
                },
            ],
        )
        .named("heading_level_absent"),
        // A null level is the first level too.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": null, "text": "Null level" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:ph",
                    on: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Null level",
                    present: true,
                },
            ],
        )
        .named("heading_level_null"),
        // A level given as text is refused, and the sentence prints the value without quotes.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": "two", "text": "x" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: two",
            )),
        )
        .named("heading_level_string"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": "x" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 9",
            )),
        )
        .named("heading_level_out_of_range"),
        // A level that is not a number at all still prints the value the engine interpolates:
        // `String(true)`, and `String([1])` for a one-element array, which reads like a level the
        // sentence would accept.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": true, "text": "x" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: true",
            )),
        )
        .named("heading_level_boolean"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": [1], "text": "x" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 1",
            )),
        )
        .named("heading_level_array"),
        // The first block opens the slide whatever its level: a level-2 heading with no slide yet is
        // declared the slide's title, not drawn as an ordinary block.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 2, "text": "Topic two" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:ph",
                    on: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Topic two",
                    present: true,
                },
            ],
        )
        .named("first_heading_level_two"),
        // A blank first heading opens a slide and declares no title: the shape stays an ordinary text
        // box, so no title placeholder is written.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:ph",
                    on: false,
                },
            ],
        )
        .named("first_heading_blank"),
        // A level-2 heading once a slide is open is an ordinary block: only the slide's first
        // heading is declared a title, so the slide holds exactly one placeholder.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Deck" },
                    { "type": "heading", "level": 2, "text": "Section" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "p:ph",
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Section",
                    present: true,
                },
            ],
        )
        .named("heading_level_two_mid_deck"),
        // A footnote is a Word document's own on every block kind, and the refusal names the block
        // it sits on — the heading's own noun, a paragraph's footnote, or the type as written.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "x", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_heading"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": "x", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a paragraph's footnote is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_paragraph"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "link", "url": "https://example.com", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a link block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_link"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "page_break", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a page_break block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_page_break"),
        // The same block with no footnote at all: the type alone is what a Word document owns.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "page_break" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a page_break block is a Word document's own, and pptx holds none",
            )),
        )
        .named("page_break_block"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "contents", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a contents block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_contents"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "contents" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a contents block is a Word document's own, and pptx holds none",
            )),
        )
        .named("contents_block"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "mystery", "footnote": "note" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a mystery block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_unknown"),
        // A null footnote is no footnote, so the block is produced.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "x", "footnote": null }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("null_footnote"),
        // A running header or footer is a Word document's own, refused by name.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [],
                "header": "Running header",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("running_header"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [],
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("running_footer"),
        // A header and a footer on one request: the engine names the header first, which is the
        // adjacent pair its check sequence states and the only way to observe the order.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [],
                "header": "Running header",
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_and_footer"),
        // A null header is no header at all.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "x" }],
                "header": null,
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("null_header"),
        // A block type this family does not know is ignored when it carries no footnote.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "mystery", "text": "Unknown body" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Unknown body",
                    present: false,
                },
            ],
        )
        .named("unknown_block"),
        // A null block is read for its type and faults; a string, a number, a boolean and an array
        // block carry no type and no footnote, so they are ignored rather than refused.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [null],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("block_null"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    "a string block",
                    5,
                    true,
                    [1, 2],
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "a string block",
                    present: false,
                },
            ],
        )
        .named("ignored_non_object_blocks"),
        // A bullet accepts a scalar and stringifies it the way JavaScript does; a structure is
        // refused, because the writer would otherwise draw nothing for it.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list", "items": [1, true, "x"] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "1",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "true",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "x",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:buChar",
                    count: 3,
                },
            ],
        )
        .named("bullet_scalar"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list", "items": [{ "text": "object" }] }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a bullet must be text, a number or a boolean",
            )),
        )
        .named("bullet_object"),
        // A block's text is text alone: a number, and an absent value, are both refused — a heading,
        // a paragraph and a speaker-notes block each print their own sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": 5 }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("a heading's text must be text")),
        )
        .named("heading_text_number"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1 }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("a heading's text must be text")),
        )
        .named("heading_text_absent"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": 5 }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("a paragraph's text must be text")),
        )
        .named("paragraph_text_number"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("a paragraph's text must be text")),
        )
        .named("paragraph_text_absent"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "notes", "text": 5 }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("speaker notes must be text")),
        )
        .named("notes_text_number"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "notes" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("speaker notes must be text")),
        )
        .named("notes_text_absent"),
        // An `items` value that is not a list is mapped over and faults; an absent one faults on
        // its length (see above). The two are the engine's own class, not a refusal.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list", "items": 5 }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("list_items_not_a_list"),
        // A picture's value must be a path: a number, and an absent value, both fault in the reader
        // before any refusal could name them.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": 5 }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("image_not_a_string"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image" }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("image_absent"),
        // `ordered` is read for truth, not for identity with `true`, so a non-empty string numbers
        // the list.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "list", "items": ["a", "b"], "ordered": "yes" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::ElementCount {
                output: None,
                part: "ppt/slides/slide1.xml",
                element: "a:buAutoNum",
                count: 2,
            }],
        )
        .named("ordered_not_boolean"),
        // The content value itself: absent, null and non-list each fault in the writer's walk,
        // while an empty list produces a deck of one blank slide.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({ "op": "create", "format": "pptx", "output": "$out/fault.pptx" }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_absent"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": null,
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_null"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": "not a list",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_not_a_list"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("empty_content"),
        // A deck request has no `sheets` or `metadata` property: the request is refused with the
        // first unknown property, `sheets`. This is `size_default_omitted`'s request with the two
        // values beside it.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "sheets": [{ "name": "Ignored" }],
                "metadata": { "title": "Ignored" },
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            Expect::Refused(Reason::contains("the create request has no property sheets")),
        )
        .named("sheets_and_metadata"),
        // A paragraph past the shared edit-text cap is produced in full: the engine's layout has
        // no such cap, and a port that reused the capped edit helper would refuse this one while one
        // that truncated the text would lose its tail.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "paragraph", "text": long_paragraph },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "start",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "end",
                    present: true,
                },
            ],
        )
        .named("paragraph_over_edit_text_cap"),
        // A character outside the basic multilingual plane is one run of text, not a lost glyph.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "paragraph", "text": "astral \u{1F600} text" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "astral \u{1F600} text",
                present: true,
            }],
        )
        .named("astral_character"),
        // Enough paragraphs to push the flow past the slide's floor: the deck grows a slide rather
        // than reporting a caveat or a loss.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "paragraph", "text": "p0" },
                    { "type": "paragraph", "text": "p1" },
                    { "type": "paragraph", "text": "p2" },
                    { "type": "paragraph", "text": "p3" },
                    { "type": "paragraph", "text": "p4" },
                    { "type": "paragraph", "text": "p5" },
                    { "type": "paragraph", "text": "p6" },
                    { "type": "paragraph", "text": "p7" },
                    { "type": "paragraph", "text": "p8" },
                    { "type": "paragraph", "text": "p9" },
                    { "type": "paragraph", "text": "p10" },
                    { "type": "paragraph", "text": "p11" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 4,
            }],
        )
        .named("overflowing_deck"),
        // ── create: the presentation family's tables ──────────────────────────────────────────────
        // A table with a header row and a body row draws both, in one table.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": ["A", "B"], "rows": [["1", "2"]] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "a:tbl",
                    on: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:tc",
                    count: 4,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "A",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "2",
                    present: true,
                },
            ],
        )
        .named("table"),
        // A table with nothing to draw is skipped: it opens no slide of its own, and a content list
        // that holds only it still produces the deck's one blank slide.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [], "rows": [] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "a:tbl",
                    on: false,
                },
            ],
        )
        .named("table_empty"),
        // A table whose rows are all cell-less is skipped the same way.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [], "rows": [[], []] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "a:tbl",
                    on: false,
                },
            ],
        )
        .named("table_rows_empty"),
        // `headers` is read for its length: a number has none, so no header row is produced and the
        // body row is the table's only row.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": 5, "rows": [["x"]] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:tc",
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "x",
                    present: true,
                },
            ],
        )
        .named("table_numeric_headers"),
        // A cell that is a scalar is stringified by the writer: a number arrives as its own text.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "rows": [[7, true]] }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "7",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "true",
                    present: true,
                },
            ],
        )
        .named("table_scalar_cells"),
        // A heading that is not a scalar is refused by the shared sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [null], "rows": [["x"]] }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a table heading must be text, a number, a boolean, or an object carrying text, fill or vertical",
            )),
        )
        .named("table_headers_not_scalar"),
        // A cell that is not a scalar is refused by the shared sentence, and it names the cell rather
        // than the heading: `scalarOf(cell, "a table cell")`.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": ["A"], "rows": [[null]] }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a table cell must be text, a number, a boolean, or an object carrying text, fill or vertical",
            )),
        )
        .named("table_cell_not_scalar"),
        // A row that is not an array is mapped over and faults.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": ["A"], "rows": ["not a row"] }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("table_row_not_a_list"),
        // `rows` is read as `rows || []`: a falsy value is no rows at all. With no headers either,
        // the block has nothing to draw and is skipped; with headers it is a header-only table.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [], "rows": null }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "a:tbl",
                on: false,
            }],
        )
        .named("table_falsy_rows_no_headers"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": ["H"], "rows": null }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:tc",
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "H",
                    present: true,
                },
            ],
        )
        .named("table_falsy_rows_headers"),
        // A truthy value that is not a list is mapped over and faults.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [], "rows": "not rows" }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("table_rows_not_a_list"),
        // A ragged table writes exactly the cells each row holds: the short row is not padded, so
        // the table's cell count is the sum of the rows' own lengths.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{
                    "type": "table",
                    "headers": ["A", "B"],
                    "rows": [["1"], ["2", "3", "4"]],
                }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:tc",
                    count: 6,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "4",
                    present: true,
                },
            ],
        )
        .named("table_ragged"),
        // The grid's column width is pptxgenjs's `Math.round(w / intColCnt)`: a frame width that
        // does not divide evenly rounds up. Seven columns on the deck divide 8,412,480
        // into 1,201,782.86, which the engine writes as `w="1201783"`; a truncating port writes
        // `1201782` and the model sees it.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{
                    "type": "table",
                    "headers": ["A", "B", "C", "D", "E", "F", "G"],
                    "rows": [["1", "2", "3", "4", "5", "6", "7"]],
                }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:gridCol",
                    count: 7,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "G",
                    present: true,
                },
            ],
        )
        .named("table_columns_seven"),
        // The same rounding on a scaled frame: eleven columns at the widescreen width divide
        // 11,216,640 into 1,019,694.5454…, which rounds up where a truncating port rounds down.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "widescreen",
                "content": [{
                    "type": "table",
                    "headers": ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K"],
                    "rows": [["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"]],
                }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:gridCol",
                    count: 11,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "K",
                    present: true,
                },
            ],
        )
        .named("table_columns_widescreen"),
        // ── create: the presentation family's notes ───────────────────────────────────────────────
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "Speaker note" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::NotesText {
                output: None,
                slide: 1,
                text: "Speaker note",
                present: true,
            }],
        )
        .named("speaker_notes"),
        // Two notes blocks on one slide are concatenated in order with no separator, so both texts
        // are in the one notes run.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "first" },
                    { "type": "notes", "text": "second" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "first",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "second",
                    present: true,
                },
            ],
        )
        .named("notes_two_blocks"),
        // A notes block whose text is blank once trimmed is no notes page at all: the engine's own
        // post-pass drops the page, and this port never writes one. The page and the relationship
        // naming it are one rule, so both are asserted absent.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    present: false,
                },
                // The layout is the slide's only relationship: no notes page is named.
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/_rels/slide1.xml.rels",
                    element: "Relationship",
                    count: 1,
                },
            ],
        )
        .named("notes_text_empty"),
        // A notes-only list still opens a slide for the notes page to hang from.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "notes", "text": "only" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "only",
                    present: true,
                },
            ],
        )
        .named("notes_only_slide"),
        // The notes part keeps its own slide's number: a deck whose first slide carries no notes
        // puts the later slide's notes on the later slide, not on the first.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "One" },
                    { "type": "heading", "level": 1, "text": "Two" },
                    { "type": "notes", "text": "later" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "later",
                    present: false,
                },
                Effect::NotesText {
                    output: None,
                    slide: 2,
                    text: "later",
                    present: true,
                },
            ],
        )
        .named("notes_on_later_slide"),
        // A newline in notes text stays inside one run: the notes body holds the notes' single run
        // (the page's slide-number field is not a run), so a port that split it into paragraphs
        // would count more.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "line one\nline two" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    element: "a:r",
                    count: 1,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "line one",
                    present: true,
                },
            ],
        )
        .named("notes_newline"),
        // A lone carriage return is not a line break to either half: it stays in the text as it was
        // written, in the notes and on the slide.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "car\rreturn" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::NotesText {
                output: None,
                slide: 1,
                text: "car\rreturn",
                present: true,
            }],
        )
        .named("notes_carriage_return"),
        // A run of carriage returns before a line feed is one break, which is pptxgenjs's own
        // `/\r*\n/g`: the two carriage returns below collapse into the single break, and the notes
        // text the reading shows is `a` and `b` around it rather than an extra return.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "a\r\r\nb" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    element: "a:r",
                    count: 1,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "a\r\nb",
                    present: true,
                },
            ],
        )
        .named("notes_carriage_returns"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "paragraph", "text": "car\rreturn" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "car\rreturn",
                present: true,
            }],
        )
        .named("slide_carriage_return"),
        // A newline in slide text becomes a paragraph break: the slide holds the title's paragraph
        // and the two lines' own, rather than one run carrying a newline.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "paragraph", "text": "line one\nline two" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    element: "a:p",
                    count: 3,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "line one",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "line two",
                    present: true,
                },
            ],
        )
        .named("slide_newline"),
        // A notes block draws nothing but still takes a position in the object list, so the shapes
        // after it take later identifiers — which the baseline's element-for-element comparison
        // pins; the effect can only say both blocks are there.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "notes", "text": "note" },
                    { "type": "paragraph", "text": "after" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "note",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "after",
                    present: true,
                },
            ],
        )
        .named("notes_then_block"),
        // ── create: the presentation family's pictures ────────────────────────────────────────────
        // A picture larger than the flow's 400 by 374 pixel box is fitted inside it rather than
        // drawn at its own size; the baseline pins the fitted frame.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_OVERSIZE],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/oversize.png" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        )
        .named("picture_over_fit_box"),
        // A picture that already fits keeps its own size.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.png" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        )
        .named("picture_inside_fit_box"),
        // A picture the flow takes before the wrap: the block after it still fits, and the one after
        // that opens the next slide. `ordinary_deck` pins the other order, where the wrap comes first.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "T" },
                    { "type": "image", "image": "$in/picture.png" },
                    { "type": "paragraph", "text": "One" },
                    { "type": "paragraph", "text": "Two" },
                    { "type": "paragraph", "text": "Three" },
                    { "type": "paragraph", "text": "Four" },
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:pic",
                    on: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Three",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Four",
                    present: true,
                },
            ],
        )
        .named("picture_before_wrap"),
        // A picture given one side only takes the other from its own proportions, and a picture
        // given only a width never consults the fit box at all.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.png", "width": 100 }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        )
        .named("picture_width_only"),
        // The same rule for a picture: a stated width of 7 200 points is a hundred inches, so
        // pptxgenjs writes `cx="100"` while the height it derives — fifty inches — is still converted.
        // The writer writes `cx="100"` and `cy="45720000"`.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.png", "width": 7200 }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        )
        .named("picture_past_emu_threshold"),
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.png", "height": 100 }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        )
        .named("picture_height_only"),
        // A picture whose bytes are not a whole image of the kind its name claims is refused before
        // it is embedded.
        declined(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_BROKEN_PNG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/broken.png" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "cannot embed broken.png as a PNG image: the file's bytes are not a whole PNG image",
            )),
        )
        .named("picture_broken"),
        // A picture under an extension the shared reader does not name is refused before it reads a
        // byte.
        declined(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_BMP],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.bmp" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "only PNG, JPEG or WebP images can be embedded, got: picture.bmp",
            )),
        )
        .named("picture_extension"),
        // The source extension, its content type and the media part's extension form one chain: a
        // WebP and a JPEG are embedded as their own types, and `[Content_Types].xml` keeps only the
        // defaults its parts use — the two fixed ones and the picture's.
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_WEBP],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.webp" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:pic",
                    on: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: "[Content_Types].xml",
                    element: "Default",
                    count: 3,
                },
            ],
        )
        .named("picture_webp"),
        produced(
            Family::Pptx,
            "create",
            None,
            vec![PICTURE_JPEG],
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": "$in/picture.jpg" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "p:pic",
                    on: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: "[Content_Types].xml",
                    element: "Default",
                    count: 3,
                },
            ],
        )
        .named("picture_jpeg"),
        // ── create: the presentation family's sizes ───────────────────────────────────────────────
        // Each named size is its own deck; the slide size itself is pinned by the baseline.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "widescreen",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("size_widescreen"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "standard",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("size_standard"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "portrait",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("size_portrait"),
        // The default deck is the one an omitted key and a null key both reach.
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("size_default_omitted"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": null,
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![Effect::SlideCount {
                output: None,
                count: 1,
            }],
        )
        .named("size_default_null"),
        // A size that is not a name the rules hold is refused, and the sentence quotes the value as
        // `JSON.stringify` renders it: a number without quotes, an unknown name with them.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": 5,
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "unknown slide size 5 — hint: use widescreen, standard or portrait",
            )),
        )
        .named("size_not_a_string"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "size": "huge",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "unknown slide size \"huge\" — hint: use widescreen, standard or portrait",
            )),
        )
        .named("size_unknown"),
        // ── create: the presentation family's ordering pairs ──────────────────────────────────────
        //
        // Each case below violates two checks at once and records the winner the engine
        // measured; the name reads "the winner before the loser". A pair is only a witness when the
        // two answers differ in class or in sentence.
        //
        // The Word-only scan reads a block before it reads the header, so a null block's fault
        // (internal) wins over the header's refusal (usage).
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [null],
                "header": "Running header",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_block_before_header"),
        // And before the requested size: the scan runs whole before the size is looked up, so the
        // null block's fault wins over the unknown name's refusal.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [null],
                "size": "huge",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_block_before_unknown_size"),
        // A null *list* is no list at all to the scan (`content ?? []`), so the header is the only
        // check that fires: the header's sentence, where the walk would have faulted on the content.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": null,
                "header": "Running header",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_before_null_content"),
        // The same for the footer, and for the size: the scan and the size lookup both run before
        // the walk reads the content list.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": null,
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("footer_before_null_content"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": null,
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "unknown slide size \"huge\" — hint: use widescreen, standard or portrait",
            )),
        )
        .named("unknown_size_before_null_content"),
        // The scan finds the offending block but names the header first: the header's sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "link", "url": "https://example.com" }],
                "header": "Running header",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_before_word_only"),
        // The footer is named after the header and before the block: the footer's sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "link", "url": "https://example.com" }],
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("footer_before_word_only"),
        // The Word-only scan runs before the requested size is looked up: the block's sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "link", "url": "https://example.com" }],
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a link block is a Word document's own, and pptx holds none",
            )),
        )
        .named("word_only_before_unknown_size"),
        // And before the walk reaches a heading's level: the block's sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "link", "url": "https://example.com" },
                    { "type": "heading", "level": 9, "text": "x" },
                ],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a link block is a Word document's own, and pptx holds none",
            )),
        )
        .named("word_only_before_heading_level"),
        // The size is looked up before the walk: the size's sentence, not the level's.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": "x" }],
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "unknown slide size \"huge\" — hint: use widescreen, standard or portrait",
            )),
        )
        .named("unknown_size_before_heading_level"),
        // A heading's level is read before its text: the level's sentence, not the text's.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": 5 }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 9",
            )),
        )
        .named("heading_level_before_text"),
        // The walk is in list order: the first block's paragraph text is refused before the second
        // block's level is read.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "paragraph", "text": 5 },
                    { "type": "heading", "level": 9, "text": "x" },
                ],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains("a paragraph's text must be text")),
        )
        .named("first_block_text_before_second_level"),
        // The Word-only scan stops at the first offending block, so a later null block is never
        // read: the block's sentence, not the fault.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "link", "url": "https://example.com" },
                    null,
                ],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a link block is a Word document's own, and pptx holds none",
            )),
        )
        .named("word_only_before_later_null_block"),
        // A table's headers are read before its rows: the heading's sentence, not the row's fault.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [null], "rows": "not rows" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a table heading must be text, a number, a boolean, or an object carrying text, fill or vertical",
            )),
        )
        .named("table_headers_before_rows"),
        // Falsy headers produce no row and no refusal, so the fault is the rows': internal.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "table", "headers": [], "rows": "not rows" }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("table_falsy_headers_before_rows"),
        // The walk is in list order here too: the first block's picture value faults (internal)
        // before the second block's level would be refused (usage).
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "image", "image": 5 },
                    { "type": "heading", "level": 9, "text": "x" },
                ],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("image_value_before_later_level"),
        // The Word-only scan reads the content list before it reads the header, the footer or the
        // size, so a content value that is not a list faults (internal) whatever else is wrong: the
        // engine calls `.find` on it. Only a null or absent list is no list at all.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": "not a list",
                "header": "Running header",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_not_a_list_before_header"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": 5,
                "footer": "Running footer",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_not_a_list_before_footer"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": "not a list",
                "size": "huge",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("content_not_a_list_before_unknown_size"),
        // The null block is found by the same scan that finds a Word-only block, and it faults
        // before the footer is read, as it does before the header.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [null],
                "footer": "Running footer",
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_block_before_footer"),
        // The scan stops at the first block that offends, so a null block ahead of a Word-only one
        // faults where the reverse order refuses. `word_only_before_later_null_block` is that order.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    null,
                    { "type": "link", "url": "https://example.com" },
                ],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_block_before_later_word_only"),
        // And before a block the walk would refuse: the scan runs whole before the walk reads
        // anything, so the null block's fault wins over a later heading's out-of-range level.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    null,
                    { "type": "heading", "level": 9, "text": "x" },
                ],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_block_before_later_level"),
        // The header, the footer and a block's footnote are all read before the size is looked up:
        // the scan is step 1 and the size step 2, so each refusal wins over an unknown name.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "header": "Running header",
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_before_unknown_size"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 1, "text": "T" }],
                "footer": "Running footer",
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("footer_before_unknown_size"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": "x", "footnote": "n" }],
                "size": "huge",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a paragraph's footnote is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_before_unknown_size"),
        // And before the walk: the scan is step 1 and the walk step 3, so the header's refusal wins
        // over a heading level the rules do not list.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": "T" }],
                "header": "Running header",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_before_heading_level"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": "T" }],
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("footer_before_heading_level"),
        // A block's own footnote is refused after the header and the footer are named, so a header
        // wins over the footnote the same request carries: measured, the engine prints the
        // header's sentence.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": "P", "footnote": "n" }],
                "header": "Running header",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running header is a Word document's own, and pptx holds none",
            )),
        )
        .named("header_before_footnote_block"),
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": "P", "footnote": "n" }],
                "footer": "Running footer",
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a running footer is a Word document's own, and pptx holds none",
            )),
        )
        .named("footer_before_footnote_block"),
        // A heading that carries a footnote is the block the scan stops on, and the sentence names
        // the heading rather than a paragraph — measured against the engine, which prints "a
        // heading block is a Word document's own" for this request.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "heading", "level": 9, "text": "T", "footnote": "n" }],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading block is a Word document's own, and pptx holds none",
            )),
        )
        .named("footnote_before_heading_level"),
        // The walk is in list order, and an earlier block's refusal wins over a later block's
        // fault: the level is read before the picture is.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 9, "text": "T" },
                    { "type": "image", "image": 5 },
                ],
                "output": "$out/refused.pptx",
            }),
            vec!["refused.pptx"],
            Expect::Refused(Reason::contains(
                "a heading's level must be 1, 2 or 3, got: 9",
            )),
        )
        .named("heading_level_before_later_image_fault"),
        // Within one block, the picture's own value is read before the side it states: a value that
        // is not a path faults even when the width is wrong too.
        declined(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "image", "image": 5, "width": "wide" }],
                "output": "$out/fault.pptx",
            }),
            vec!["fault.pptx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("image_value_before_size"),
        // A created document in columns says the layout pass left those sections out of its page
        // numbers.
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [
                    { "type": "paragraph", "text": "One" },
                    { "type": "paragraph", "text": "Two" },
                ],
                "footer": "{pages}",
                "page": { "columns": 2 },
                "output": "$out/columns-layout.docx",
            }),
            vec!["columns-layout.docx"],
            vec![Effect::Text {
                output: None,
                part: Some("word/document.xml"),
                text: "One",
                present: true,
            }],
        )
        .named("columns_layout_note"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [
                    { "type": "heading", "level": 1, "text": "Deck" },
                    {
                        "type": "chart",
                        "kind": "column",
                        "title": "Sales",
                        "categories": ["Jan", "Feb"],
                        "series": [{ "name": "Revenue", "values": [10, 20] }]
                    }
                ],
                "output": "$out/deck.pptx",
            }),
            vec!["deck.pptx"],
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "c:chart",
                    on: true,
                },
                Effect::ChartKind {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    title: Some("Sales"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: true,
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "Sheet1!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "Sheet1!$B$2:$B$3",
                },
            ],
        )
        .named("chart_block"),
    ]
}

// ── create: the workbook family ───────────────────────────────────────────────────────────────

/// One `create` request for the workbook family, written to `$out/report.xlsx`.
fn xlsx_request(values: Value) -> Value {
    let Value::Object(values) = values else {
        panic!("a workbook case's own values are an object");
    };
    let mut request = json!({ "op": "create", "format": "xlsx", "output": "$out/report.xlsx" });
    request
        .as_object_mut()
        .expect("a request object")
        .extend(values);
    request
}

/// A workbook the request produces, with the effects its case declares.
fn xlsx_created(id: &'static str, values: Value, effects: Vec<Effect>) -> Case {
    produced(
        Family::Xlsx,
        "create",
        None,
        Vec::new(),
        xlsx_request(values),
        vec!["report.xlsx"],
        effects,
    )
    .named(id)
}

/// A workbook request the engine refuses as the caller's, with the reason it must give.
fn xlsx_refused(id: &'static str, values: Value, reason: &'static str) -> Case {
    declined(
        Family::Xlsx,
        "create",
        None,
        Vec::new(),
        xlsx_request(values),
        vec!["report.xlsx"],
        Expect::Refused(Reason::contains(reason)),
    )
    .named(id)
}

/// A malformed workbook request: the engine's own failure, never a usage refusal. A fault and a
/// contained panic answer the same sentence, so the class is all a case can assert.
fn xlsx_faulted(id: &'static str, values: Value) -> Case {
    declined(
        Family::Xlsx,
        "create",
        None,
        Vec::new(),
        xlsx_request(values),
        vec!["report.xlsx"],
        Expect::Failed(Reason::third_party()),
    )
    .named(id)
}

/// The sheets a workbook case names, as its request's `sheets` value.
fn sheets(value: Value) -> Value {
    json!({ "sheets": value })
}

/// `create`'s workbook family. The shapes here are the ones a port can get wrong while every other
/// case still passes: the two prefixes a sheet is named by, the orderings two faults can be paired
/// in, the five number spellings, the empty-cell and empty-row omissions, and every malformed shape
/// the engine faults on rather than refusing.
fn xlsx_create_cases() -> Vec<Case> {
    // A row padded out to the column bound the vocabulary states, so the cell past it is the only
    // one written: the padding is empty strings, which a created sheet leaves out of its row.
    let columns = document_engine::vocabulary::vocabulary().rules["sheet_column_max"]
        .as_u64()
        .and_then(|max| usize::try_from(max).ok())
        .expect("the column bound the vocabulary states");
    let mut padded = vec![json!(""); columns];
    padded.push(json!("past"));
    // The five number spellings, each built from a literal so the request carries the same bits
    // whichever parser reads it: a float shape parsed from a decimal tie is a value two parsers may
    // read differently, which no case could then fix.
    // Past 2^53, and printed as the shortest spelling of the double it rounds to — a 17-digit
    // spelling, because the determinism check reads a sixteen-character run of hex digits as a
    // possible nonce and a transcript must carry none.
    let rounded_integer = 18_014_398_509_481_985_i64;
    let past_range = 9_223_372_036_854_775_807_i64;
    let rounded_float = 1_234_567_890_123_456_768.0_f64;
    vec![
        xlsx_created(
            "one_sheet",
            sheets(json!([{
                "name": "Data",
                "rows": [["Name", "Value"], ["Alpha", 1], ["Beta", true]],
            }])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Data"],
                },
                Effect::Cell {
                    output: None,
                    sheet: "Data",
                    cell: "B2",
                    value: Scalar::Number(1.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Data",
                    cell: "B3",
                    value: Scalar::Bool(true),
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    present: true,
                },
            ],
        ),
        xlsx_created(
            "several_sheets",
            sheets(json!([
                { "name": "First", "rows": [["a"]] },
                { "name": "Second", "rows": [["b"]] },
                { "name": "Third", "rows": [["c"]] },
            ])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["First", "Second", "Third"],
                },
                Effect::Cell {
                    output: None,
                    sheet: "Third",
                    cell: "A1",
                    value: Scalar::Text("c"),
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet3.xml",
                    present: true,
                },
            ],
        ),
        // A sheet with no name takes the one its position derives, counting from one.
        xlsx_created(
            "default_name",
            sheets(json!([{}, { "name": "Two" }])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Sheet1", "Two"],
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Sheet1",
                    cell: "A1",
                },
            ],
        ),
        // The format's schema requires at least one sheet; the engine writes none.
        xlsx_created(
            "empty_sheets",
            sheets(json!([])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &[],
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    present: false,
                },
            ],
        ),
        xlsx_created(
            "empty_row",
            sheets(json!([{ "name": "E", "rows": [[], ["", ""], ["", "a", ""]] }])),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "row",
                    count: 1,
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "E",
                    cell: "A1",
                },
                Effect::Cell {
                    output: None,
                    sheet: "E",
                    cell: "B3",
                    value: Scalar::Text("a"),
                },
            ],
        ),
        xlsx_created(
            "empty_cell",
            sheets(json!([{ "name": "E", "rows": [["", "a", ""]] }])),
            vec![
                Effect::CellAbsent {
                    output: None,
                    sheet: "E",
                    cell: "A1",
                },
                Effect::Cell {
                    output: None,
                    sheet: "E",
                    cell: "B1",
                    value: Scalar::Text("a"),
                },
            ],
        ),
        // The all-empty row is the create loop's own omission, not the cell serialiser's.
        xlsx_created(
            "all_empty_row",
            sheets(json!([{ "name": "E", "rows": [["", ""]] }])),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "row",
                    count: 0,
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "E",
                    cell: "A1",
                },
            ],
        ),
        xlsx_created(
            "two_merges",
            sheets(json!([{ "name": "M", "merges": ["A1:B2", "C3:D4"] }])),
            vec![
                Effect::Merged {
                    output: None,
                    sheet: "M",
                    range: "A1:B2",
                    present: true,
                },
                Effect::Merged {
                    output: None,
                    sheet: "M",
                    range: "C3:D4",
                    present: true,
                },
            ],
        ),
        // The merge path applies no cell bound.
        xlsx_created(
            "merge_past_bound",
            sheets(json!([{ "name": "M", "merges": ["A1:AAA1000"] }])),
            vec![Effect::Merged {
                output: None,
                sheet: "M",
                range: "A1:AAA1000",
                present: true,
            }],
        ),
        // A cell's column is named by its position, so one past the bound is written.
        xlsx_created(
            "cell_past_bound",
            sheets(json!([{ "name": "P", "rows": [padded] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "P",
                cell: "XFE1",
                value: Scalar::Text("past"),
            }],
        ),
        // A formula cell stores the formula, where a string that begins with `=` stores the text;
        // its cached value is the one the engine computed, which is what another program reads.
        xlsx_created(
            "formula",
            sheets(json!([{ "name": "F", "rows": [[1, 2, { "formula": "=SUM(A1:B1)" }]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "C1",
                    value: Scalar::Formula("SUM(A1:B1)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "C1",
                    value: Scalar::Computed(3.0),
                },
            ],
        ),
        xlsx_created(
            "text_formula",
            sheets(json!([{ "name": "F", "rows": [["=SUM(A1:A2)"]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "F",
                cell: "A1",
                value: Scalar::Text("=SUM(A1:A2)"),
            }],
        ),
        // A table's own brackets hold the table's own `#` and `@`, so a structured reference is
        // stored as the caller wrote it: a writer that read either as one of Excel's two operators
        // would store `SUM(_xlfn.ANCHORARRAY(Table1[)Data])`.
        xlsx_created(
            "formula_table_reference",
            sheets(json!([{
                "name": "F",
                "rows": [[
                    { "formula": "=SUM(Table1[#Data])" },
                    { "formula": "=Table1[@Amount]*2" }
                ]]
            }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Formula("SUM(Table1[#Data])"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "B1",
                    value: Scalar::Formula("Table1[@Amount]*2"),
                },
            ],
        ),
        // A name written in another script is a reference like any other: the writer takes what a
        // reference character is from the formula's own lexer, so an `@` before a Cyrillic name is
        // the implicit-intersection operator rather than part of the name.
        xlsx_created(
            "formula_cyrillic_reference",
            sheets(json!([{
                "name": "Данные",
                "rows": [[5, { "formula": "=@Данные!A1" }]]
            }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "Данные",
                    cell: "B1",
                    value: Scalar::Formula("_xlfn.SINGLE(Данные!A1)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Данные",
                    cell: "B1",
                    value: Scalar::Computed(5.0),
                },
            ],
        ),
        // The kinds a computed value takes beyond a number, each asserted as the cache the produced
        // file carries: text, a logical and an error are read by a different `t` attribute, so a
        // writer that stored the wrong kind would fail here even with the right transcript.
        xlsx_created(
            "computed_text",
            sheets(json!([{
                "name": "F",
                "rows": [[{ "formula": "=UPPER(TRUE)" }]]
            }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Formula("UPPER(TRUE)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::ComputedText("TRUE"),
                },
            ],
        ),
        xlsx_created(
            "computed_logical",
            sheets(json!([{ "name": "F", "rows": [[{ "formula": "=1=1" }]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Formula("1=1"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::ComputedBool(true),
                },
            ],
        ),
        xlsx_created(
            "computed_error",
            sheets(json!([{ "name": "F", "rows": [[{ "formula": "=NA()" }]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Formula("NA()"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::ComputedError("#N/A"),
                },
            ],
        ),
        // The cache is the double the arithmetic made, not a value rounded to the fifteen digits a
        // display shows: `100/3*3` is 100, and a cache written from a rounded intermediate states
        // 99.9999999999999 here.
        xlsx_created(
            "computed_arithmetic",
            sheets(json!([{ "name": "F", "rows": [[{ "formula": "=100/3*3" }]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Formula("100/3*3"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "F",
                    cell: "A1",
                    value: Scalar::Computed(100.0),
                },
            ],
        ),
        // A volatile formula is computed from the moment the request states: 2023-11-14 in a zone
        // at UTC, so the produced file carries the serial a person would see rather than no value
        // and a recalculation request.
        xlsx_created(
            "computed_volatile_moment",
            json!({
                "sheets": [{ "name": "V", "rows": [[{ "formula": "=TODAY()" }]] }],
                "formula": { "moment": { "unix_seconds": 1_700_000_000, "zone_offset_minutes": 0 } },
            }),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "V",
                    cell: "A1",
                    value: Scalar::Formula("TODAY()"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "V",
                    cell: "A1",
                    value: Scalar::Computed(45244.0),
                },
            ],
        ),
        // A reference to a spill's anchor is the cell, not the array the anchor spills: the file the
        // engine writes carries the anchor's own value beside the formula that reads it, so another
        // program reads 2 where a spilled array would have given it 2, 3 and 4.
        xlsx_created(
            "computed_spill_anchor",
            sheets(json!([{ "name": "S", "rows": [[
                { "formula": "=SEQUENCE(3)" },
                { "formula": "=A1+1" }
            ]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "A1",
                    value: Scalar::Formula("_xlfn.SEQUENCE(3)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "A1",
                    value: Scalar::Computed(1.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "B1",
                    value: Scalar::Formula("A1+1"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "B1",
                    value: Scalar::Computed(2.0),
                },
            ],
        ),
        // An array formula the refresh materialises: the anchor states the formula and the range it
        // fills, and the cells that range reaches carry the result's own elements — so the cell
        // beside the array that reads the second element reads 2 and answers 3.
        xlsx_created(
            "computed_array_rectangle",
            sheets(json!([{ "name": "A", "rows": [[
                { "formula": "={1;2}" },
                { "formula": "=A2+1" }
            ]] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "A",
                    cell: "A1",
                    value: Scalar::Formula("{1;2}"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "A",
                    cell: "A1",
                    value: Scalar::Computed(1.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "A",
                    cell: "A2",
                    value: Scalar::Number(2.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "A",
                    cell: "B1",
                    value: Scalar::Formula("A2+1"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "A",
                    cell: "B1",
                    value: Scalar::Computed(3.0),
                },
            ],
        ),
        // A spill anchor blocked by a value in its rectangle answers `#SPILL!`, and so does every
        // cell that reads it — but `#SPILL!` states a placement rather than a value the formula
        // produced, so the produced file states no value for those cells and the workbook asks for a
        // recalculation instead: the formula and the obstruction are both still there, so a program
        // that recalculates arrives at the same error.
        xlsx_created(
            "computed_blocked_spill_read",
            sheets(json!([{ "name": "S", "rows": [
                [{ "formula": "=SEQUENCE(3)" }, { "formula": "=A1" }],
                [7, { "formula": "=SUM(A1)" }]
            ] }])),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "A1",
                    value: Scalar::Formula("_xlfn.SEQUENCE(3)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "B1",
                    value: Scalar::Formula("A1"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "S",
                    cell: "B2",
                    value: Scalar::Formula("SUM(A1)"),
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/worksheets/sheet1.xml"),
                    text: "#SPILL!",
                    present: false,
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/workbook.xml",
                    element: "calcPr",
                    count: 1,
                },
            ],
        ),
        xlsx_created(
            "number_rounded_integer",
            sheets(json!([{ "name": "N", "rows": [[rounded_integer]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "N",
                cell: "A1",
                value: Scalar::Number(18_014_398_509_481_984.0),
            }],
        ),
        xlsx_created(
            "number_rounded_float",
            sheets(json!([{ "name": "N", "rows": [[rounded_float]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "N",
                cell: "A1",
                value: Scalar::Number(1_234_567_890_123_456_800.0),
            }],
        ),
        xlsx_created(
            "number_past_range",
            sheets(json!([{ "name": "N", "rows": [[past_range]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "N",
                cell: "A1",
                value: Scalar::Number(9_223_372_036_854_776_000.0),
            }],
        ),
        xlsx_created(
            "number_exponent",
            sheets(json!([{ "name": "N", "rows": [[1e21_f64]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "N",
                cell: "A1",
                value: Scalar::Number(1e21),
            }],
        ),
        // Between the fraction and exponent thresholds: the fraction branch, not the exponent one.
        xlsx_created(
            "number_fraction",
            sheets(json!([{ "name": "N", "rows": [[1.5e-6_f64]] }])),
            vec![Effect::Cell {
                output: None,
                sheet: "N",
                cell: "A1",
                value: Scalar::Number(1.5e-6),
            }],
        ),
        // A content list is a property this family does not take, so the request is refused rather
        // than the blocks being silently dropped.
        xlsx_refused(
            "harmless_block",
            json!({
                "sheets": [{ "name": "H", "rows": [["x"]] }],
                "content": [
                    { "type": "paragraph", "text": "ignored" },
                    { "type": "table", "headers": ["a"], "rows": [["b"]] },
                ],
            }),
            "the create request has no property content",
        ),
        xlsx_created(
            "null_header_footer",
            json!({
                "sheets": [{ "name": "H", "rows": [["x"]] }],
                "header": null,
                "footer": null,
            }),
            vec![Effect::SheetNames {
                output: None,
                names: &["H"],
            }],
        ),
        // A sheet object's unknown keys are refused, as the edit path refuses one.
        xlsx_refused(
            "unknown_key",
            sheets(json!([{ "name": "H", "rows": [["x"]], "colour": "red" }])),
            "sheet 1 has no property colour",
        ),
        // A sheet given as a list is an object to the engine and states none of its fields.
        xlsx_created(
            "array_sheet",
            sheets(json!([[["a"]]])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Sheet1"],
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Sheet1",
                    cell: "A1",
                },
            ],
        ),
        // A falsy `rows` value is no rows at all, whatever shape it has.
        xlsx_created(
            "falsy_rows",
            sheets(json!([
                { "name": "Zero", "rows": 0 },
                { "name": "Empty", "rows": "" },
                { "name": "False", "rows": false },
                { "name": "Null", "rows": null },
            ])),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Zero", "Empty", "False", "Null"],
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Null",
                    cell: "A1",
                },
            ],
        ),
        // A content list is a property this family does not take, whatever its entries are.
        xlsx_refused(
            "non_object_block",
            json!({
                "sheets": [{ "name": "H" }],
                "content": ["a paragraph that is not a block", 5],
            }),
            "the create request has no property content",
        ),
        // A null content list is no list at all, exactly as an absent one is.
        xlsx_created(
            "null_content",
            json!({ "sheets": [{ "name": "H" }], "content": null }),
            vec![Effect::SheetNames {
                output: None,
                names: &["H"],
            }],
        ),
        // A null footnote does not make the content property one this family takes.
        xlsx_refused(
            "null_footnote",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "paragraph", "text": "x", "footnote": null }],
            }),
            "the create request has no property content",
        ),
        // ── refusals ────────────────────────────────────────────────────────────────────────────
        xlsx_refused(
            "malformed_formula_input",
            json!({ "sheets": [{ "name": "Data", "rows": [[1]] }], "formula": "soon" }),
            "the formula input is not a moment and a seed",
        ),
        xlsx_refused(
            "null_sheet",
            sheets(json!([null])),
            "sheet 1 must be an object, got: null",
        ),
        xlsx_refused(
            "non_object_sheet",
            sheets(json!(["Data"])),
            "sheet 1 must be an object, got: \"Data\"",
        ),
        xlsx_refused(
            "number_sheet",
            sheets(json!([5])),
            "sheet 1 must be an object, got: 5",
        ),
        // A name that is present and null is refused; only a missing one takes the default.
        xlsx_refused(
            "null_name",
            sheets(json!([{ "name": null }])),
            "sheet 1: a sheet name must be text, got: null",
        ),
        xlsx_refused(
            "empty_name",
            sheets(json!([{ "name": "" }])),
            "sheet 1: a sheet name must be 1 to 31 characters, got:",
        ),
        xlsx_refused(
            "name_case",
            sheets(json!([{ "name": "Data" }, { "name": "data" }])),
            "sheet 2: a sheet name must be unique, ignoring case, got: data",
        ),
        // A defaulted name goes through the same uniqueness check an explicit one does.
        xlsx_refused(
            "default_collision",
            sheets(json!([{ "name": "Sheet2" }, {}])),
            "sheet 2: a sheet name must be unique, ignoring case, got: Sheet2",
        ),
        // A null `merges` is a refusal, not an absent list — the opposite of `rows`.
        xlsx_refused(
            "null_merges",
            sheets(json!([{ "merges": null }])),
            "sheet 1: merges must be a list of A1:B2 ranges",
        ),
        xlsx_refused(
            "merges_object",
            sheets(json!([{ "merges": { "a": 1.0 } }])),
            "sheet 1: merges must be a list of A1:B2 ranges",
        ),
        xlsx_refused(
            "merges_string",
            sheets(json!([{ "merges": "A1:B2" }])),
            "sheet 1: merges must be a list of A1:B2 ranges",
        ),
        // A merge fault names its sheet in quotes; a name fault names it by position.
        xlsx_refused(
            "merge_one_cell",
            sheets(json!([{ "name": "Data", "merges": ["A1"] }])),
            "sheet \"Data\": the range A1 covers one cell, and a merge needs at least two — hint: name a range like A1:B2",
        ),
        // The two address marks need two malformed ranges: one row part, one column part.
        xlsx_refused(
            "merge_row_out_of_range",
            sheets(json!([{ "name": "Data", "merges": ["A0:B2"] }])),
            "sheet \"Data\": range A0: the row must be between 1 and 1048576",
        ),
        xlsx_refused(
            "merge_column_out_of_range",
            sheets(json!([{ "name": "Data", "merges": ["XFE1:XFF2"] }])),
            "sheet \"Data\": range XFE1: the column must be between A and XFD",
        ),
        // The two routes a structure takes into a refusal: a merge entry that is an object and one
        // that is an array. Both are stringified, so both pin the JS-faithful JSON writer: a
        // whole-valued double keeps no fraction, and a magnitude the exponent form covers is
        // written with a signed exponent.
        xlsx_refused(
            "merge_shape_object",
            sheets(json!([{ "name": "Data", "merges": [{ "a": 1.0 }] }])),
            "sheet \"Data\": range must be an A1 address or an A1:B2 range, got: {\"a\":1}",
        ),
        xlsx_refused(
            "merge_shape_array",
            sheets(json!([{ "name": "Data", "merges": [[1e21_f64]] }])),
            "sheet \"Data\": range must be an A1 address or an A1:B2 range, got: [1e+21]",
        ),
        // A structure's key order is the request's own, not a sorted one: the request keeps the
        // order it was written in, and so does the refusal.
        xlsx_refused(
            "merge_shape_key_order",
            sheets(json!([{ "name": "Data", "merges": [{ "z": 1.0, "a": 2.0 }] }])),
            "sheet \"Data\": range must be an A1 address or an A1:B2 range, got: {\"z\":1,\"a\":2}",
        ),
        // Every range is converted before an overlap is looked for, so a malformed later range wins
        // over the overlap an earlier pair makes.
        xlsx_refused(
            "merge_shape_before_overlap",
            sheets(json!([{ "name": "Data", "merges": ["A1:B2", "B2:C3", "nonsense"] }])),
            "sheet \"Data\": range must be an A1 address like B7, got: \"nonsense\"",
        ),
        xlsx_refused(
            "merge_overlap",
            sheets(json!([{ "name": "Data", "merges": ["A1:B2", "B2:C3"] }])),
            "sheet \"Data\": the merge A1:B2 overlaps B2:C3, and a workbook with two merges over one cell needs repairing",
        ),
        // A legal name carrying a quote or a newline, quoted by a merge refusal: a name fault would
        // be refused at the name check and quote nothing.
        xlsx_refused(
            "merge_name_quoted",
            sheets(json!([{ "name": "O'Brien", "merges": ["A1"] }])),
            "sheet \"O'Brien\": the range A1 covers one cell",
        ),
        xlsx_refused(
            "merge_name_newline",
            sheets(json!([{ "name": "a\nb", "merges": ["A1"] }])),
            "sheet \"a\\nb\": the range A1 covers one cell",
        ),
        xlsx_refused(
            "header",
            json!({ "sheets": [{ "name": "H" }], "header": "Run" }),
            "a running header is a Word document's own, and xlsx holds none",
        ),
        xlsx_refused(
            "footer",
            json!({ "sheets": [{ "name": "H" }], "footer": "Page" }),
            "a running footer is a Word document's own, and xlsx holds none",
        ),
        // An empty string is present: the engine tests for presence, not for null alone.
        xlsx_refused(
            "header_empty",
            json!({ "sheets": [{ "name": "H" }], "header": "" }),
            "a running header is a Word document's own, and xlsx holds none",
        ),
        xlsx_refused(
            "footer_empty",
            json!({ "sheets": [{ "name": "H" }], "footer": "" }),
            "a running footer is a Word document's own, and xlsx holds none",
        ),
        // The header is refused before any block is named.
        xlsx_refused(
            "header_before_block",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "link", "text": "x", "url": "https://example.com" }],
                "header": "h",
            }),
            "a running header is a Word document's own",
        ),
        // The header wins where both are present.
        xlsx_refused(
            "header_and_footer",
            json!({ "sheets": [{ "name": "H" }], "header": "h", "footer": "f" }),
            "a running header is a Word document's own",
        ),
        // A footnote is a property of a paragraph, and the refusal says so rather than naming a
        // block kind.
        xlsx_refused(
            "footnote",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "paragraph", "text": "x", "footnote": "a note" }],
            }),
            "a paragraph's footnote is a Word document's own, and xlsx holds none",
        ),
        xlsx_refused(
            "link_block",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "link", "text": "x", "url": "https://example.com" }],
            }),
            "a link block is a Word document's own, and xlsx holds none",
        ),
        // The fragment is transcribed from the engine, which spells the type `page_break`.
        xlsx_refused(
            "page_break_block",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "page_break" }],
            }),
            "a page_break block is a Word document's own, and xlsx holds none",
        ),
        xlsx_refused(
            "contents_block",
            json!({
                "sheets": [{ "name": "H" }],
                "content": [{ "type": "contents" }],
            }),
            "a contents block is a Word document's own, and xlsx holds none",
        ),
        xlsx_refused(
            "cell_null",
            sheets(json!([{ "name": "C", "rows": [[null]] }])),
            "cell A1 must be text, a number or a boolean",
        ),
        xlsx_refused(
            "formula_shape",
            sheets(json!([{ "name": "F", "rows": [[{ "formula": "SUM(A1)", "extra": 1 }]] }])),
            "cell A1: an object value must be {\"formula\": \"SUM(A1:A2)\"}",
        ),
        // ── the orderings two faults can be paired in ──────────────────────────────────────────
        // The content side runs before any sheet is read.
        xlsx_refused(
            "order_content_before_name",
            json!({ "sheets": [{ "name": null }], "header": "h" }),
            "a running header is a Word document's own",
        ),
        // The `merges` container is refused before any sheet's name is checked.
        xlsx_refused(
            "order_merges_before_name",
            sheets(json!([{ "name": null, "merges": "A1:B2" }])),
            "sheet 1: merges must be a list of A1:B2 ranges",
        ),
        // A merge range loses to a name check.
        xlsx_refused(
            "order_name_before_range",
            sheets(json!([{ "name": null, "merges": ["A0:B2"] }])),
            "sheet 1: a sheet name must be text, got: null",
        ),
        // Every sheet's ranges are read before any cell is written, so a range fault wins.
        xlsx_refused(
            "order_range_before_cell",
            sheets(json!([{ "name": "D", "merges": ["A0:B2"], "rows": [[null]] }])),
            "sheet \"D\": range A0: the row must be between 1 and 1048576",
        ),
        // A range fault loses to a defined-name check.
        xlsx_refused(
            "order_range_before_defined_name",
            json!({
                "sheets": [{ "name": "D", "merges": ["A0:B2"] }],
                "names": [{ "name": "A1", "reference": "D!$A$1" }]
            }),
            "sheet \"D\": range A0: the row must be between 1 and 1048576",
        ),
        // A defined-name fault wins over a cell fault.
        xlsx_refused(
            "order_defined_name_before_cell",
            json!({
                "sheets": [{ "name": "D", "rows": [[null]] }],
                "names": [{ "name": "A1", "reference": "D!$A$1" }]
            }),
            "a defined name must start",
        ),
        // Both are read in one loop, sheet by sheet, so an earlier sheet's `merges` wins.
        xlsx_refused(
            "order_merges_before_sheet_object",
            sheets(json!([{ "name": "A", "merges": "x" }, 5])),
            "sheet 1: merges must be a list of A1:B2 ranges",
        ),
        // A created workbook can be given defined names in the same call.
        xlsx_created(
            "names",
            json!({
                "sheets": [
                    { "name": "Data", "rows": [["Value"], [2]] },
                    { "name": "Other", "rows": [["Name"]] }
                ],
                "names": [
                    { "name": "Total", "reference": "Data!$A$2" },
                    { "name": "Local", "reference": "Other!$A$1", "sheet": "Other" }
                ]
            }),
            vec![
                Effect::DefinedName {
                    output: None,
                    name: "Total",
                    sheet: None,
                    text: "Data!$A$2",
                },
                Effect::DefinedName {
                    output: None,
                    name: "Local",
                    sheet: Some("Other"),
                    text: "Other!$A$1",
                },
            ],
        ),
        xlsx_refused(
            "names_not_list",
            json!({ "sheets": [{ "name": "Data" }], "names": "Rate" }),
            "names must be a list",
        ),
        xlsx_refused(
            "name_not_object",
            json!({ "sheets": [{ "name": "Data" }], "names": ["Rate"] }),
            "name 1 must be an object",
        ),
        xlsx_refused(
            "name_bad_shape",
            json!({
                "sheets": [{ "name": "Data" }],
                "names": [{ "name": "A1", "reference": "Data!$A$1" }]
            }),
            "a defined name must start",
        ),
        xlsx_refused(
            "name_bad_reference",
            json!({
                "sheets": [{ "name": "Data" }],
                "names": [{ "name": "Rate", "reference": "SUM(" }]
            }),
            "reference must be formula text",
        ),
        xlsx_refused(
            "name_collides_with_sheet",
            json!({
                "sheets": [{ "name": "Data" }],
                "names": [{ "name": "Data", "reference": "Data!$A$1" }]
            }),
            "a defined name cannot be named \"Data\": it would collide with a sheet name",
        ),
        xlsx_refused(
            "name_missing_scope",
            json!({
                "sheets": [{ "name": "Data" }],
                "names": [{ "name": "Rate", "reference": "Data!$A$1", "sheet": "Nope" }]
            }),
            "there is no sheet named",
        ),
        xlsx_created(
            "hyperlink",
            sheets(json!([{
                "name": "Links",
                "rows": [[
                    {
                        "value": "Site",
                        "hyperlink": {
                            "kind": "external",
                            "target": "https://example.com",
                            "tooltip": "Open"
                        }
                    },
                    {
                        "formula": "=1+1",
                        "hyperlink": { "kind": "location", "target": "Links!A1" }
                    },
                    {
                        "value": "File",
                        "hyperlink": { "kind": "file", "target": "/data.csv" }
                    }
                ]]
            }])),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "hyperlink",
                    count: 3,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/_rels/sheet1.xml.rels",
                    present: true,
                },
            ],
        ),
        xlsx_refused(
            "hyperlink_alone",
            sheets(json!([{
                "name": "Links",
                "rows": [[{ "hyperlink": { "kind": "external", "target": "https://example.com" } }]]
            }])),
            "a created cell with a hyperlink also needs a value or a formula",
        ),
        xlsx_refused(
            "cell_shape",
            sheets(json!([{
                "name": "Links",
                "rows": [[{ "value": "x", "bogus": 1 }]]
            }])),
            "a created cell must be a value, a formula object or an object carrying a value or formula and a hyperlink",
        ),
        // ── faults: the engine's own, never a refusal ──────────────────────────
        xlsx_faulted("absent_sheets", json!({})),
        xlsx_faulted("null_sheets", sheets(json!(null))),
        xlsx_faulted("string_sheets", sheets(json!("Data"))),
        xlsx_faulted(
            "row_not_list",
            sheets(json!([{ "name": "R", "rows": [["a"], "b"] }])),
        ),
        xlsx_faulted("truthy_rows", sheets(json!([{ "name": "R", "rows": 5 }]))),
        xlsx_faulted(
            "null_block",
            json!({ "sheets": [{ "name": "H" }], "content": [null] }),
        ),
        // The content scan reads every block before the header is looked at, so a null block faults
        // even when a header is present.
        xlsx_faulted(
            "null_block_before_header",
            json!({ "sheets": [{ "name": "H" }], "content": [null], "header": "h" }),
        ),
        xlsx_faulted(
            "non_array_content",
            json!({ "sheets": [{ "name": "H" }], "content": "a paragraph" }),
        ),
        xlsx_created(
            "sheet_chart",
            sheets(json!([{
                "name": "Data",
                "rows": [["Month", "Sales"], ["Jan", 10], ["Feb", 20]],
                "charts": [{
                    "kind": "column",
                    "title": "Sales",
                    "range": "A1:B3",
                    "header_row": true,
                    "header_column": true
                }]
            }])),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Sales"),
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "Data!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "Data!$B$2:$B$3",
                },
            ],
        ),
        xlsx_refused(
            "charts_not_list",
            sheets(json!([{ "name": "Data", "charts": 5 }])),
            "a sheet's charts must be a list, got: 5",
        ),
        xlsx_refused(
            "chart_not_object",
            sheets(json!([{ "name": "Data", "charts": [5] }])),
            "a chart 1 must be an object, got: 5",
        ),
    ]
}

// ── fill_template ─────────────────────────────────────────────────────────────────────────────

fn fill_template_cases() -> Vec<Case> {
    vec![
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": { "name": "Ada", "city": "Minsk" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: None,
                    text: "Ada",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: None,
                    text: "Minsk",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: None,
                    text: "{name}",
                    present: false,
                },
            ],
        ),
        // The sample's one sheet is named `People`, which is the sheet its cells are read under.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![TEMPLATE_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/template.xlsx",
                "format": "xlsx",
                "values": { "name": "Ada", "city": "Minsk" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("Ada"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A2",
                    value: Scalar::Text("Minsk"),
                },
            ],
        )
        .named("template"),
        // A formula cell beside the placeholders it reads: the fill writes `{count}` as a real
        // number and the refresh computes `B1*2` from the number it just wrote, so the cache the
        // produced file carries is the filled value's and not the sample's own.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_FORMULA_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-formula.xlsx",
                "format": "xlsx",
                "values": { "name": "Ada", "city": "Minsk", "count": 21 },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "B1",
                    value: Scalar::Number(21.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "C1",
                    value: Scalar::Formula("B1*2"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "C1",
                    value: Scalar::Computed(42.0),
                },
            ],
        )
        .named("formula"),
        // The workbook family's own surface. A whole-cell shared string keeps its index and changes
        // only its entry; a partial one is substituted in the table's own pass, and so is an entry
        // nothing references; a cell whose writer left its `r` out is addressed by its position; a
        // whole-cell number becomes a real number cell; every other value — a boolean, a
        // formula-looking string — is written as an inline string, never as a `<v>` or an `<f>`.
        // `{{dbl}}` is a placeholder written with doubled braces, so its substitute keeps one brace
        // on each side, and a section tag is a name no value answers for.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_STRINGS_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-strings.xlsx",
                "format": "xlsx",
                "values": {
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
                },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("Inline"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "B1",
                    value: Scalar::Text("Whole"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "C1",
                    value: Scalar::Text("true"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "D1",
                    value: Scalar::Number(42.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "E1",
                    value: Scalar::Text("missing {absentPartial}"),
                },
                // A whole-cell shared string no value answers is reported at the cell's position,
                // before the table pass's own names.
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "F1",
                    value: Scalar::Text("{wholeAbsent}"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A2",
                    value: Scalar::Text("partial Part"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "B2",
                    value: Scalar::Number(7.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "C2",
                    value: Scalar::Text("{Dbl}"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "D2",
                    value: Scalar::Text("{#sec}x{/sec}"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A3",
                    value: Scalar::Text("Addr"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "B3",
                    value: Scalar::Text("=SUM(A1:A2)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "C3",
                    value: Scalar::Text("true"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A4",
                    value: Scalar::Text("V tail"),
                },
                // The table's pass reaches an entry no cell references.
                Effect::Text {
                    output: None,
                    part: Some("xl/sharedStrings.xml"),
                    text: "Unref",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/sharedStrings.xml"),
                    text: "{unreferenced}",
                    present: false,
                },
            ],
        )
        .named("fill_strings"),
        // The fill finds its worksheets by part name, not through the workbook's own sheet list: a
        // part named `data.xml` is not one it walks, so its placeholder stays and nothing is counted.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_ODD_SHEETS_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-odd.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Text("{a}"),
            }],
        )
        .named("odd_sheets"),
        // The names the sample declares are reported in the order its parts sit in the archive, not
        // the order the workbook lists its sheets: the second sheet's part is stored first.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_ORDER_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-order.xlsx",
                "format": "xlsx",
                "values": {},
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A1",
                    value: Scalar::Text("{a}"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Second",
                    cell: "A1",
                    value: Scalar::Text("{b}"),
                },
            ],
        )
        .named("order"),
        // Two archive records for one worksheet part: the archive library keeps one entry per name,
        // the last content at the first position, so the fill reads the second record's bytes.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_DUPLICATE_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-duplicate.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Text("A"),
            }],
        )
        .named("duplicate_part"),
        // A package with no `[Content_Types].xml`: the fill finds a workbook's parts by name, so it
        // is filled like any other.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NO_CONTENT_TYPES_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-no-content-types.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Text("A"),
            }],
        )
        .named("no_content_types"),
        // An array value map: `{0}` and `{1}` are its elements.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "values": ["Ada", "Minsk"],
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("Ada"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A2",
                    value: Scalar::Text("Minsk"),
                },
            ],
        )
        .named("numbered_array"),
        // A string value map: `{0}` and `{1}` are its code units.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "values": "AB",
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("A"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A2",
                    value: Scalar::Text("B"),
                },
            ],
        )
        .named("numbered_string"),
        // A value that is a structure has no place in a document: an array's element is refused once,
        // by the index that names it.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "values": [["x"]],
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Refused(Reason::contains(
                r#"the value for "0" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("numbered_array_of_structures"),
        // The same refusal for an object's member, where `null` is the structure.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "values": { "name": null },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Refused(Reason::contains(
                r#"the value for "name" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("null_value"),
        // The value map is read before the sample is opened, and an absent or null one is not a map
        // the engine can walk: the failure is the engine's own, so the case states the class.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("no_values"),
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-numbered.xlsx",
                "format": "xlsx",
                "values": null,
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("null_values"),
        // A value map with no entries — a number or a boolean — fills nothing: every placeholder is
        // missing and the sample is produced as it stands.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBER_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-number.xlsx",
                "format": "xlsx",
                "values": 5,
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Text("{n}"),
            }],
        )
        .named("scalar_values"),
        // A request naming no sample, and one naming a number for it: neither is a path the
        // engine can read, so both fail as the engine's own.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "format": "xlsx",
                "values": { "0": "Ada" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("no_template"),
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBERED_XLSX],
            json!({
                "op": "fill_template",
                "template": 3,
                "format": "xlsx",
                "values": { "0": "Ada" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("number_template"),
        // A macro-enabled workbook, named as one: its worksheet is filled and the macro project and
        // the signature are carried through untouched.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_MACRO_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-macro.xlsm",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsm",
            }),
            vec!["filled.xlsm"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("A"),
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/vbaProject.bin",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "_xmlsignatures/sig1.xml",
                    present: true,
                },
            ],
        )
        .named("macro_named"),
        // The same macro-enabled bytes under an ordinary `.xlsx` name: the family is the parts', and
        // the output keeps the name's extension.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_MACRO_PLAIN_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-macro-plain.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("A"),
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/vbaProject.bin",
                    present: true,
                },
            ],
        )
        .named("macro_plain_name"),
        // A sample carrying a signature part: the fill renders the sheet and says nothing about the
        // signature — the note an edit prints is the edit's own, and the transcript's notes are
        // compared by the baseline.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_SIGNED_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-signed.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("A"),
                },
                Effect::PartPresent {
                    output: None,
                    part: "_xmlsignatures/sig1.xml",
                    present: true,
                },
            ],
        )
        .named("signed"),
        // A template's main type under a workbook's name: the fill reads the parts by name, not the
        // type the package declares.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_TEMPLATE_TYPE_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-template.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Text("A"),
            }],
        )
        .named("template_type"),
        // A Word package asked for as a workbook: refused by the family its parts declare, naming
        // both extensions.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_WORD_AS_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-word.xlsx",
                "format": "xlsx",
                "values": { "name": "Ada" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Refused(Reason::contains(
                "the sample is really a .docx package, not the .xlsx one its name says — hint: \
                 rename it to match its content",
            )),
        )
        .named("other_family"),
        // Bytes that are not a ZIP at all: the package is refused by the name it was given.
        declined(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_UNREADABLE_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unreadable.xlsx",
                "format": "xlsx",
                "values": { "a": "b" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            Expect::Refused(Reason::template(
                "fill-unreadable.xlsx is not a readable .xlsx package: {}",
            )),
        )
        .named("unreadable"),
        // A workbook holding no placeholder at all: the sample is produced as it stands, with nothing
        // declared and nothing missing. The effects pin the workbook the output still is.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_ZERO_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-zero.xlsx",
                "format": "xlsx",
                "values": { "a": "b" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["First", "Second"],
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A1",
                    value: Scalar::Text("Name"),
                },
            ],
        )
        .named("zero"),
        // A worksheet whose crafted row numbers are the two a `u32` row state cannot advance past:
        // one stating a number no `u32` holds and one stating exactly `u32::MAX`, each followed by a
        // row that states none. The fallback and the saturating add both produce the sample rather
        // than taking the process down. Neither crafted row holds a placeholder, so no address is
        // written; the divergence that leaves is stated in the module docs.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_TOP_ROW_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-top-row.xlsx",
                "format": "xlsx",
                "values": { "a": "A" },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A1",
                    value: Scalar::Text("A"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A2",
                    value: Scalar::Text("wide"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "People",
                    cell: "A4",
                    value: Scalar::Text("top"),
                },
            ],
        )
        .named("top_row"),
        // A literal past `u64` in a whole-cell placeholder: the request's own parser rounds it into
        // a double before the engine sees it, and both spell it the same, which the cell takes as a
        // number.
        produced(
            Family::Xlsx,
            "fill_template",
            None,
            vec![FILL_NUMBER_XLSX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-number.xlsx",
                "format": "xlsx",
                "values": {
                    "n": serde_json::from_str::<Value>("123456789012345678901")
                        .expect("a JSON number"),
                },
                "output": "$out/filled.xlsx",
            }),
            vec!["filled.xlsx"],
            vec![Effect::Cell {
                output: None,
                sheet: "People",
                cell: "A1",
                value: Scalar::Number(1.234_567_890_123_456_7e20),
            }],
        )
        .named("long_literal"),
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![TEMPLATE_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/template.pptx",
                "format": "pptx",
                "values": { "name": "Ada" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Ada",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "{name}",
                    present: false,
                },
            ],
        ),
        // A Word fill renders the parts docxtemplater recognizes — the body, the header,
        // the footer, the footnotes, the endnotes and the comments, the settings and the
        // package's own properties, a diagram's data and drawing, and a `customXml` item in the
        // cover-page namespace — and carries every other part through untouched: a `customXml`
        // item in another namespace, a field instruction and a deleted tracked-change run all keep
        // the placeholder they were written with. Filling endnotes is a stated divergence from the
        // retired reference, which had no endnote type. The application and custom properties are
        // excluded from the canonical model, so the effects below do not pin them;
        // `the_property_parts_the_model_excludes_are_filled_too` in the crate's fill tests pins
        // them instead.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_PARTS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-parts.docx",
                "format": "docx",
                "values": {
                    "main": "Body value",
                    "x": "V",
                    "hdr": "Header value",
                    "ftr": "Footer value",
                    "ftn": "Footnote value",
                    "cmt": "Comment value",
                    "s": "Settings value",
                    "core": "Core title",
                    "app": "Company value",
                    "custom": "Custom value",
                    "diag": "Diagram data value",
                    "draw": "Diagram drawing value",
                    "cx": "Cover page abstract",
                    "cx2": "Other namespace value",
                    "e": "Endnote value",
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Body value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "V",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{x}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "Header value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "{hdr}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "Footer value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "{ftr}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "Footnote value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "{ftn}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/comments.xml"),
                    text: "Comment value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/comments.xml"),
                    text: "{cmt}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/settings.xml"),
                    text: "Settings value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/settings.xml"),
                    text: "{s}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("docProps/core.xml"),
                    text: "Core title",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("docProps/core.xml"),
                    text: "{core}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("customXml/item1.xml"),
                    text: "Cover page abstract",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("customXml/item1.xml"),
                    text: "{cx}",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "word/endnotes.xml",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/endnotes.xml"),
                    text: "Endnote value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/endnotes.xml"),
                    text: "{e}",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "customXml/item2.xml",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("customXml/item2.xml"),
                    text: "{cx2}",
                    present: true,
                },
            ],
        )
        .named("parts"),
        // One paragraph per tag kind: a section in a paragraph of its own is the paragraph loop,
        // so both its tags and the line they stood on leave no trace; a raw tag replaces its
        // paragraph with the markup it was given; a dash section drops the paragraph holding it;
        // a placeholder split across two runs is read as the one tag it looks like; and a value
        // with a line break is written as a break between two runs that both keep the run
        // properties.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TAGS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-tags.docx",
                "format": "docx",
                "values": {
                    "name": "Ada",
                    "sec": true,
                    "inv": false,
                    "raw": "<w:p><w:r><w:t>Raw paragraph</w:t></w:r></w:p>",
                    "dash": true,
                    "lb": "a\nb",
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Plain Ada",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Section body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{#sec}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{/sec}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Inverted body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{^inv}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Raw paragraph",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{@raw}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Dash body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{-w:p dash}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{na",
                    present: false,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:br",
                    count: 1,
                },
            ],
        )
        .named("tags"),
        // Five sections: the one no value answers for renders its body once, its inverted sibling
        // is skipped, a present-falsy section is skipped and a present-falsy inverted one renders,
        // and a section opened in one cell of a row and closed in the other makes the row its body.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_SECTIONS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-sections.docx",
                "format": "docx",
                "values": { "off": false, "flip": false, "on": true, "row": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Absent body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{#gone}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Inverted absent body",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{^noinv}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Falsy body",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{/off}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Inverted falsy body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{/flip}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Inverted truthy body",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{/on}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Kept cell",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{#row}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{/row}",
                    present: false,
                },
            ],
        )
        .named("sections"),
        // A section whose properties sit in the paragraph that opens it and declare the next-page
        // break: one rendered copy still inserts that section before itself and a page break at its
        // end, so the produced body carries the section paragraph and the break.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NEXT_PAGE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-next-page.docx",
                "format": "docx",
                "values": { "page": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Next page body",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:sectPr",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:br",
                    count: 1,
                },
            ],
        )
        .named("next_page"),
        // A section whose body is a table row: the row repeats once per item, between the header row
        // and the total row the fill keeps as it found them.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_ROWS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-rows.docx",
                "format": "docx",
                "values": {
                    "people": [
                        { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                        { "name": "Bo", "role": "Designer", "city": "Grodno" },
                        { "name": "Cy", "role": "Writer", "city": "Vitebsk" },
                    ],
                    "total": "3",
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:tr",
                    count: 5,
                },
                Effect::TableCell {
                    output: None,
                    part: DOCX_BODY,
                    row: 1,
                    column: 0,
                    text: "Ada",
                },
                Effect::TableCell {
                    output: None,
                    part: DOCX_BODY,
                    row: 3,
                    column: 2,
                    text: "Vitebsk",
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Total",
                    present: true,
                },
            ],
        )
        .named("rows"),
        // A paragraph loop over a list renders its body once per item, and the template's own
        // inverted section for the same name stays unrendered.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_LIST_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-list.docx",
                "format": "docx",
                "values": { "items": ["Ada", "Bo"] },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Item Ada",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Item Bo",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "No items",
                    present: false,
                },
            ],
        )
        .named("sections_repeat"),
        // An empty list renders nothing, so the template's own inverted marker is the only thing the
        // body says; the note the answer carries is compared by the baseline.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_LIST_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-list.docx",
                "format": "docx",
                "values": { "items": [] },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "No items",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Item",
                    present: false,
                },
            ],
        )
        .named("empty_list"),
        // A section inside a section: each order repeats, its lines repeat inside it, and the root
        // `company` is read from the enclosing scope of every copy. The one line that states no
        // `qty` keeps its tag and is reported by the path the baseline records.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NESTED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-nested.docx",
                "format": "docx",
                "values": {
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
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Order 1 for Acme",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Order 2 for Acme",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "A x 2",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "C x {qty}",
                    present: true,
                },
            ],
        )
        .named("nested"),
        // A name every copy of a repeated section lacks: one entry states how many copies lacked
        // it, so a long report's answer does not grow with its values.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NESTED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-nested.docx",
                "format": "docx",
                "values": {
                    "company": "Acme",
                    "orders": [
                        { "id": 1, "lines": [{ "sku": "A" }, { "sku": "B" }] },
                        { "id": 2, "lines": [{ "sku": "C" }, { "sku": "D" }] },
                    ],
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "A x {qty}",
                present: true,
            }],
        )
        .named("missing_from_every_item"),
        // A name only some copies lack: the answer names the first `engine.template_missing_max`
        // paths and counts the rest, so a report of any length answers with a bounded list.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NESTED_DOCX],
            {
                let orders: Vec<Value> = (0..10)
                    .map(|index| {
                        json!({ "id": index, "lines": [{ "sku": "A" }, { "sku": "B", "qty": 1 }] })
                    })
                    .collect();
                json!({
                    "op": "fill_template",
                    "template": "$in/fill-nested.docx",
                    "format": "docx",
                    "values": { "company": "Acme", "orders": orders },
                    "output": "$out/filled.docx",
                })
            },
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "A x {qty}",
                present: true,
            }],
        )
        .named("missing_many_items"),
        // A section an item repeats over and whose own section repeats over an empty list: the note
        // names the section, not the instance of it, so the answer carries one note.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NESTED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-nested.docx",
                "format": "docx",
                "values": {
                    "company": "Acme",
                    "orders": [
                        { "id": 1, "lines": [] },
                        { "id": 2, "lines": [] },
                    ],
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Order 1 for Acme",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Order 2 for Acme",
                    present: true,
                },
            ],
        )
        .named("empty_nested"),
        // A repeating paragraph loop whose body states its own section properties: the first copy
        // keeps the body's header reference, and each later copy drops it and declares itself
        // continuous, so the document holds one section per copy beside the trailing one.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_REPEATED_SECTION_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-repeated-section.docx",
                "format": "docx",
                "values": { "items": [1, 2, 3] },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Item 3",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:sectPr",
                    count: 4,
                },
            ],
        )
        .named("repeated_section"),
        // A map renders its section once with itself as the scope, and the list it holds repeats its
        // own section inside that one copy.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NESTED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-nested.docx",
                "format": "docx",
                "values": {
                    "orders": {
                        "id": 7,
                        "company": "Acme",
                        "lines": [
                            { "sku": "A", "qty": 1 },
                            { "sku": "B", "qty": 2 },
                        ],
                    },
                },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Order 7 for Acme",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "A x 1",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "B x 2",
                    present: true,
                },
            ],
        )
        .named("map_section"),
        // Every shape a name no value answers for takes: a plain placeholder is restated, an empty
        // brace pair is a tag with an empty name — counted, and reported missing as `""` — an
        // absent section renders its body, an absent inverted section is skipped, and a name that
        // is a member of `Object.prototype` is a name the caller gave no value for rather than the
        // prototype's own member.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_MISSING_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-missing.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Plain {plain} here",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Braces {}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Gone body",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Noinv body",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Proto {toString}",
                    present: true,
                },
            ],
        )
        .named("missing_shapes"),
        // A sample holding no placeholder at all: the fill declares nothing, finds nothing, and
        // carries the body through as it was written.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_PLAIN_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-plain.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Plain words and no placeholder",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{",
                    present: false,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:p",
                    count: 1,
                },
            ],
        )
        .named("zero"),
        // The two table shapes a fill repairs whatever the sample declares: a cell holding no
        // paragraph gets one, and a table holding no row is dropped. The body then ends with a
        // table, so the paragraph a document must end with is added after it — one table and two
        // paragraphs are what is left.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TABLES_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-tables.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:tbl",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:p",
                    count: 2,
                },
            ],
        )
        .named("zero_table"),
        // A macro-enabled sample: the main part's content type is the macro-enabled one, and the
        // fill reads it as the body it renders. The name keeps its extension in the output.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_MACRO_DOCM],
            json!({
                "op": "fill_template",
                "template": "$in/fill-macro.docm",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docm",
            }),
            vec!["filled.docm"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Macro body Ada",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: false,
                },
            ],
        )
        .named("macro"),
        // A template's main type under a document's name: the family is the one the part declares,
        // and the output keeps the name's extension.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-template.docx",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Template body Ada",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: false,
                },
            ],
        )
        .named("template_style"),
        // A sample carrying a signature part: the fill renders the body and says nothing about the
        // signature — the note an edit prints is the edit's own, and the transcript's notes are
        // compared by the baseline.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_SIGNED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-signed.docx",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Signed body Ada",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "_xmlsignatures/sig1.xml",
                    present: true,
                },
            ],
        )
        .named("signed"),
        // The family is read from the package's parts, not from the name or the request: a deck
        // asked for as a Word document is refused rather than rendered.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![DECK_AS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/deck-as-docx.docx",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample is really a .pptx package, not the .docx one its name says — hint: \
                 rename it to match its content",
            )),
        )
        .named("other_family"),
        // A request naming no family is a document's: the template is rendered as the Word sample
        // it is.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "values": { "name": "Ada", "city": "Minsk" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Hello Ada from Minsk",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: false,
                },
            ],
        )
        .named("no_format"),
        // A family naming neither of the two a fill renders takes the Word path, whatever the
        // template is.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "pdf",
                "values": { "name": "Ada", "city": "Minsk" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Hello Ada from Minsk",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{city}",
                    present: false,
                },
            ],
        )
        .named("format_other"),
        // The main type is declared on a part the package does not hold, and the real body is
        // declared only by the `xml` default: no main part is found, so nothing is rendered and the
        // body keeps its placeholder.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_NO_MAIN_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-no-main.docx",
                "format": "docx",
                "values": { "b": "Body value" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Body {b}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Body value",
                    present: false,
                },
            ],
        )
        .named("no_main_type"),
        // A package declaring a header part and no main type: the header is the one part a fill
        // renders, and the body is carried through with its placeholder.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_HEADER_ONLY_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-header-only.docx",
                "format": "docx",
                "values": { "h": "Header value", "b": "Body value" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "Header value",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "{h}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Body {b}",
                    present: true,
                },
            ],
        )
        .named("header_only"),
        // A request with no values at all is not one docxtemplater can render: the failure is
        // docxtemplater's own message, so the case states the class and not the wording.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Failed(Reason::third_party()),
        )
        .named("no_values"),
        // A map under a name no tag addresses is a section's own scope nobody renders: the fill
        // produces the sample and leaves the two names its own tags state unfilled.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": { "a": {} },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{city}",
                    present: true,
                },
            ],
        )
        .named("unused_map"),
        // A list where a single value is expected: the shared rule the workbook cell and the PDF
        // form field answer with, framed by the compile failure the part is named in.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": { "name": ["Ada"] },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the value for "name" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("list_in_placeholder"),
        // The same rule for a map: a structure where one value is expected is refused by its name
        // rather than written as the text JavaScript prints for an object.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": { "name": { "first": "Ada" } },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the value for "name" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("map_in_placeholder"),
        // `{.}` names the whole scope: a map where one value is expected is refused like any other
        // structure, and the name it is refused under is the scope's own path — an item's, here.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_LIST_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-list.docx",
                "format": "docx",
                "values": { "items": [{ "sku": "A" }] },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the value for "items[0]" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("dot_in_placeholder"),
        // `{.}` at the root names the request's whole `values` map, so the same rule refuses it
        // under that name.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_DOT_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-dot.docx",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the value for "values" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("dot_in_root"),
        // A member whose value is null is a name the caller gave no value for: the fill path's
        // lookup passes the question to the enclosing scope and reports the name when nothing
        // answers, so the tag is left as it was written.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": { "name": null },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{city}",
                    present: true,
                },
            ],
        )
        .named("null_value"),
        // Bytes that are not a ZIP at all: the package is refused by the name it was given.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNREADABLE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unreadable.docx",
                "format": "docx",
                "values": { "a": "b" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::template(
                "fill-unreadable.docx is not a readable .docx package: {}",
            )),
        )
        .named("unreadable"),
        // A ZIP holding no part of any document family: the archive is readable and its family is
        // not, which the fill refuses by naming the parts it found.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_ARCHIVE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-archive.docx",
                "format": "docx",
                "values": { "a": "b" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample cannot be filled: The filetype for this file could not be identified, \
                 is this file corrupted ? Zip file contains : hello.txt",
            )),
        )
        .named("no_filetype"),
        // ── the samples a fill cannot compile ─────────────────────────────────────────────────
        // Each is one paragraph and one mistake: the sentence is docxtemplater's own, and the part
        // and the surrounding text follow it.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNCLOSED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unclosed.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag beginning with "{name" is unclosed"#,
            )),
        )
        .named("unclosed"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_DUPLICATE_OPEN_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-duplicate-open.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag beginning with "{{name" has duplicate open tags"#,
            )),
        )
        .named("duplicate_open"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_DUPLICATE_CLOSE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-duplicate-close.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag ending with "name}}" has duplicate close tags"#,
            )),
        )
        .named("duplicate_close"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNOPENED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unopened.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag beginning with "name" is unopened"#,
            )),
        )
        .named("unopened"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNCLOSED_LOOP_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unclosed-loop.docx",
                "format": "docx",
                "values": { "a": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The loop with tag "a" is unclosed"#,
            )),
        )
        .named("unclosed_loop"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNOPENED_LOOP_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unopened-loop.docx",
                "format": "docx",
                "values": { "a": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The loop with tag "a" is unopened"#,
            )),
        )
        .named("unopened_loop"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_MISMATCH_CLOSE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-mismatch-close.docx",
                "format": "docx",
                "values": { "a": true, "b": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag "a" is closed by the tag "b""#,
            )),
        )
        .named("mismatch_close"),
        // A section opened in a cell beside text and closed after the table: no expansion of it
        // keeps the row whole, so the position is refused rather than spliced.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_LOOP_POSITION_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-loop-position.docx",
                "format": "docx",
                "values": { "a": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tags "a" are misplaced in the document, for example one of them is in a table and the other one outside the table"#,
            )),
        )
        .named("loop_position"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_TEXT_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-text.docx",
                "format": "docx",
                "values": { "raw": "<w:p/>" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The raw tag "raw" should be the only text in this paragraph."#,
            )),
        )
        .named("raw_with_text"),
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_VALUE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-value.docx",
                "format": "docx",
                "values": { "raw": 5 },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The value of the raw tag : "{@raw}" is not a string"#,
            )),
        )
        .named("raw_value_not_text"),
        // A value holding a character no XML document may carry is refused rather than escaped
        // into one.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_CORRUPT_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-corrupt.docx",
                "format": "docx",
                "values": { "v": "a\u{1}b" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: There are some corrupt characters for the field "v""#,
            )),
        )
        .named("corrupt_characters"),
        // A tag that changes the delimiters halfway through: the names read after it are the ones
        // in brackets, and one of them no value answers for is restated in the braces the sample
        // began with.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_DELIMITER_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-delimiter.docx",
                "format": "docx",
                "values": { "name": "A" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Hi A, then A and {x}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: false,
                },
            ],
        )
        .named("delimiter_change"),
        // A template answered by no value at all: the recorded answer's `missing` list pins the
        // order the engine reports the unfilled names in — the common property parts first, then
        // the family's parts, a custom XML item last.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_PARTS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-parts.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{main}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "{hdr}",
                    present: true,
                },
            ],
        )
        .named("missing_order"),
        // Two values the XML cannot carry in one part: the engine collects every render-time
        // error it meets and joins them, so both are reported rather than the first alone.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_MULTI_ERROR_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-multi-error.docx",
                "format": "docx",
                "values": { "a": "\u{1}", "b": "\u{2}" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: There are some corrupt characters for the field "a" word/document.xml; There are some corrupt characters for the field "b" word/document.xml"#,
            )),
        )
        .named("multi_error"),
        // A delimiter tag naming no delimiters: the fill path throws before it can parse the part,
        // so the sentence names no part.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_BAD_DELIMITERS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-bad-delimiters.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample cannot be filled: New Delimiters cannot be parsed",
            )),
        )
        .named("bad_delimiters"),
        // A body that is not well-formed XML: the parser's invalid-xml verdict.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_INVALID_XML_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-invalid-xml.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the part word/document.xml is not readable XML",
            )),
        )
        .named("invalid_xml"),
        // A body whose elements close the wrong way round: the parser's malformed-xml verdict.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_MALFORMED_XML_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-malformed-xml.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample cannot be filled: Malformed xml",
            )),
        )
        .named("malformed_xml"),
        // A ZIP with no entry at all: there is no content type to read a family from.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_EMPTY_ZIP],
            json!({
                "op": "fill_template",
                "template": "$in/fill-empty.zip",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample cannot be filled: The filetype for this file could not be identified, \
                 is this file corrupted ? Empty zip file",
            )),
        )
        .named("empty_zip"),
        // The engine compiles every part before it renders any: the settings part would render a
        // corrupt value, but the main part does not compile, so only the compile failure is
        // reported and the settings value is never substituted.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_COMPILE_BEFORE_RENDER_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-compile-before-render.docx",
                "format": "docx",
                "values": { "a": "\u{1}" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The loop with tag "a" is unclosed word/document.xml"#,
            )),
        )
        .named("compile_before_render"),
        // A raw tag outside any paragraph: the raw module's own sentence, not the generic
        // missing-tag one.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_NOT_IN_PARAGRAPH_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-not-in-paragraph.docx",
                "format": "docx",
                "values": { "x": "<w:p/>" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag "{@x}" is not inside a paragraph, putting raw tags inside an inline loop is disallowed."#,
            )),
        )
        .named("raw_not_in_paragraph"),
        // The engine lexes every part before it postparses any, so the main part's thrown
        // sentence wins over the settings part's pairing failure, which is only found later.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_THROWN_BEFORE_POSTPARSE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-thrown-before-postparse.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                "the sample cannot be filled: New Delimiters cannot be parsed",
            )),
        )
        .named("thrown_before_postparse"),
        // Two raw tags in one paragraph: the engine orders its limits by their left edge, the
        // earlier tag first, and skips the one inside the other — so the first is the one named as
        // the paragraph's only text.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_TWO_IN_PARAGRAPH_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-two-in-paragraph.docx",
                "format": "docx",
                "values": { "a": "<w:p/>", "b": "<w:p/>" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The raw tag "a" should be the only text in this paragraph. This means that this tag should not be surrounded by any text or spaces. word/document.xml"#,
            )),
        )
        .named("raw_two_in_paragraph"),
        // Two raw tags outside any paragraph: the module collected each misuse and the engine joined the
        // sentences with `; `.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_TWO_OUTSIDE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-two-outside.docx",
                "format": "docx",
                "values": { "a": "<w:p/>", "b": "<w:p/>" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag "{@a}" is not inside a paragraph, putting raw tags inside an inline loop is disallowed. word/document.xml; The tag "{@b}" is not inside a paragraph, putting raw tags inside an inline loop is disallowed. word/document.xml"#,
            )),
        )
        .named("raw_two_outside"),
        // A pairing failure and a raw failure in one part: the engine runs its modules one after
        // the other and joins their errors, so both sentences are reported.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_RAW_AND_SECTION_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-raw-and-section.docx",
                "format": "docx",
                "values": { "a": "<w:p/>", "s": "x", "t": "y" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag "s" is closed by the tag "t" word/document.xml; The raw tag "a" should be the only text in this paragraph. This means that this tag should not be surrounded by any text or spaces. word/document.xml"#,
            )),
        )
        .named("raw_and_section"),
        // A section expanding to a table row the sample does not hold: the engine looks the left
        // and the right edge up separately and reports each failure.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TAG_NOT_FOUND_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-tag-not-found.docx",
                "format": "docx",
                "values": { "a": "x" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: No tag "w:tr" was found at the left word/document.xml; No tag "w:tr" was found at the right word/document.xml"#,
            )),
        )
        .named("tag_not_found"),
        // Two top-level sections whose expanded rows overlap: the first opens in the first row and
        // closes in the second, and the second opens in that same row, so its expansion starts
        // inside the first's.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNBALANCED_LOOPS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unbalanced-loops.docx",
                "format": "docx",
                "values": { "a": "A", "b": "B" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: Unbalanced loop tags {#a}{/a}{#b}{/b} word/document.xml"#,
            )),
        )
        .named("unbalanced_loops"),
        // A change tag naming delimiters one of which is a prefix of the other: the engine
        // searches both again from the position after the one it consumed, so one index yields an
        // end and a start, and the three balance failures are collected.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_PREFIX_DELIMITERS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-prefix-delimiters.docx",
                "format": "docx",
                "values": { "a": "x" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag ending with "[[[=}[" has duplicate close tags …[[[=}[… word/document.xml; The tag beginning with "[[a" is unclosed …[[a… word/document.xml; The tag beginning with "[[x" is unclosed …[[x… word/document.xml"#,
            )),
        )
        .named("prefix_delimiters"),
        // An unterminated change still closes the delimiter being built and restarts the balance
        // scan with the delimiters it named, so a tag the new delimiters leave open is reported
        // even though nothing after the change is parsed.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNTERMINATED_UNCLOSED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unterminated-unclosed.docx",
                "format": "docx",
                "values": { "x": "V" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r#"the sample cannot be filled: The tag beginning with "@x" is unclosed …@x… word/document.xml"#,
            )),
        )
        .named("unterminated_unclosed"),
        // The same restart, with a tag the new delimiters close and never open.
        declined(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNTERMINATED_UNOPENED_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unterminated-unopened.docx",
                "format": "docx",
                "values": { "name": "V" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            Expect::Refused(Reason::contains(
                r##"the sample cannot be filled: The tag beginning with "#= name" is unopened …#= name… word/document.xml"##,
            )),
        )
        .named("unterminated_unopened"),
        // Two main-type parts: every one of them is templated, so both are filled.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TWO_MAIN_PARTS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-two-main-parts.docx",
                "format": "docx",
                "values": { "first": "One", "second": "Two" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "One",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/document2.xml"),
                    text: "Two",
                    present: true,
                },
            ],
        )
        .named("two_main_parts"),
        // Two main-type parts whose sections differ: each part's section walk reads its own list, so
        // the first part's continuous break inserts nothing and the second part inserts its own
        // `nextPage` section and a page break.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_TWO_MAIN_SECTIONS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-two-main-sections.docx",
                "format": "docx",
                "values": { "page": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Body A",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:br",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:sectPr",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document2.xml",
                    element: "w:br",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/document2.xml",
                    element: "w:sectPr",
                    count: 1,
                },
            ],
        )
        .named("two_main_sections"),
        // The body's next-page section sits at the index each outside part's section pair spans: a
        // fill that handed the body's list to every part would insert the body's section and page
        // break into the header, footer, footnotes and comments.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_SECTION_OUTSIDE_BODY_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-section-outside-body.docx",
                "format": "docx",
                "values": { "page": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some("word/header1.xml"),
                    text: "{#page}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footer1.xml"),
                    text: "{#page}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/footnotes.xml"),
                    text: "{#page}",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some("word/comments.xml"),
                    text: "{#page}",
                    present: false,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:sectPr",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:br",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:sectPr",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:br",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footnotes.xml",
                    element: "w:sectPr",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footnotes.xml",
                    element: "w:br",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/comments.xml",
                    element: "w:sectPr",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/comments.xml",
                    element: "w:br",
                    count: 0,
                },
            ],
        )
        .named("section_outside_body"),
        // Body, header and footer each state a next-page section with a property the others do not
        // state: each part inserts its own section and page break, and no other part's.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_OWN_SECTIONS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-own-sections.docx",
                "format": "docx",
                "values": { "page": true },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:sectPr",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:br",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:cols",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:docGrid",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:sectPr",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:br",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:docGrid",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/header1.xml",
                    element: "w:cols",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:sectPr",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:br",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:pgMar",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/footer1.xml",
                    element: "w:cols",
                    count: 0,
                },
            ],
        )
        .named("own_sections"),
        // An unterminated delimiter change: the engine records the change pair with its closing
        // end outside the text, and its per-part split stops at that first out-of-range match, so
        // nothing after the change is parsed and the sample is produced unchanged with a count of
        // zero.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNTERMINATED_DELIMITER_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unterminated-delimiter.docx",
                "format": "docx",
                "values": {},
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "{=@ #=",
                present: true,
            }],
        )
        .named("unterminated_delimiter"),
        // The same malformed change followed by text written in the delimiters it names: the split
        // stopped before that text, so the tag it looks like is never parsed and the whole part is
        // carried through unchanged.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNTERMINATED_DELIMITER_THEN_TAG_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unterminated-delimiter-then-tag.docx",
                "format": "docx",
                "values": { "name": "Ada" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "{=@ #= @name#",
                present: true,
            }],
        )
        .named("unterminated_then_text"),
        // A tag before an unterminated change is still filled, and the text between it and the
        // change appears twice: the change's opening half does not advance the parser's cursor,
        // and the missing closing half never does.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_UNTERMINATED_AFTER_TAG_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-unterminated-after-tag.docx",
                "format": "docx",
                "values": { "a": "V" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "V  {=@ #=",
                present: true,
            }],
        )
        .named("unterminated_after_tag"),
        // A `values` value that is not an object: the engine's lookup reads an array by index and
        // length and a string by its characters, so a sample addressing those names is filled from
        // it while one naming an object member is missing every one.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_SCOPE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-scope.docx",
                "format": "docx",
                "values": "ab",
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "ab2",
                present: true,
            }],
        )
        .named("values_string"),
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_SCOPE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-scope.docx",
                "format": "docx",
                "values": ["A", "B"],
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "AB2",
                present: true,
            }],
        )
        .named("values_array"),
        // A `values` value that is not an object and names nothing the sample asks for: every
        // placeholder is missing and the sample is produced unchanged.
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![TEMPLATE_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/template.docx",
                "format": "docx",
                "values": [],
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{name}",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "{city}",
                    present: true,
                },
            ],
        )
        .named("values_not_a_map"),
        // ── the presentation fill ─────────────────────────────────────────────────────────────
        // The same tag kinds on a slide. A presentation has no space-preserving module, so the
        // text element is written bare, and a line break is a break element between two runs.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_TAGS_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-tags.pptx",
                "format": "pptx",
                "values": { "name": "Ada", "sec": true, "inv": false, "lb": "a\nb" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Plain Ada",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Section body",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Inverted body",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "{name}",
                    present: false,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "{#sec}",
                    present: false,
                },
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:br",
                    count: 1,
                },
            ],
        )
        .named("tags"),
        // A notes page is not a part docxtemplater renders, so the fill substitutes its
        // placeholders itself — with the same syntax and none of its meaning: a section tag on a
        // notes page is a name no value answers for, and is restated as the text it was written
        // as. A `customXml` item is not a part a presentation renders at all.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_NOTES_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-notes.pptx",
                "format": "pptx",
                "values": { "sec": true, "x": "X", "v": "V", "name": "Ada" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "X",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "{#sec}",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Notes body Ada",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "customXml/item1.xml",
                    present: true,
                },
            ],
        )
        .named("notes"),
        // A macro-enabled deck: the presentation's own part is declared as the macro-enabled main
        // type, and the slide is rendered beside the macro project the package carries.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_MACRO_PPTM],
            json!({
                "op": "fill_template",
                "template": "$in/fill-macro.pptm",
                "format": "pptx",
                "values": { "name": "Ada" },
                "output": "$out/filled.pptm",
            }),
            vec!["filled.pptm"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Macro body Ada",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/vbaProject.bin",
                    present: true,
                },
            ],
        )
        .named("macro"),
        // A package declaring a slide part and no presentation main type, with the presentation
        // part present but undeclared: the slide is the one part a fill renders.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_SLIDE_ONLY_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-slide-only.pptx",
                "format": "pptx",
                "values": { "name": "Ada" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Slide body Ada",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "{name}",
                    present: false,
                },
            ],
        )
        .named("slide_only"),
        // A table row repeats once per item: the slide keeps its header row and total row and holds
        // one row per item, and the frame the table is drawn in grows by one row's height for the
        // copy past the first.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_TABLE_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-table.pptx",
                "format": "pptx",
                "values": {
                    "rows": [
                        { "name": "Ada", "role": "Engineer", "city": "Minsk" },
                        { "name": "Bo", "role": "Designer", "city": "Grodno" },
                    ],
                    "total": "2",
                },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(SLIDE_ONE),
                    text: "Grodno",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:tr",
                    count: 4,
                },
            ],
        )
        .named("rows"),
        // A repeated body of two rows: every copy draws both of them, the frame grows by both, and
        // every row of every copy carries an id of its own — a deliberate divergence from the
        // reference, which grows the frame by the body's first row and numbers by the body's row
        // count, so a sample whose ids are a gap apart gives two copies' rows one id.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_TWO_ROW_TABLE_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-two-row-table.pptx",
                "format": "pptx",
                "values": {
                    "rows": [
                        { "name": "Ada", "role": "Engineer", "city": "Minsk", "note": "first" },
                        { "name": "Bo", "role": "Designer", "city": "Grodno", "note": "second" },
                        { "name": "Cy", "role": "Analyst", "city": "Brest", "note": "third" },
                    ],
                    "total": "3",
                },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::Text {
                    output: None,
                    part: Some(SLIDE_ONE),
                    text: "third",
                    present: true,
                },
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:tr",
                    count: 8,
                },
            ],
        )
        .named("two_row_body"),
        // An empty list renders no row, and the repair drops the row that held the section, so the
        // table keeps its header and total rows; the note the answer carries is compared by the
        // baseline.
        produced(
            Family::Pptx,
            "fill_template",
            None,
            vec![FILL_TABLE_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-table.pptx",
                "format": "pptx",
                "values": { "rows": [], "total": "0" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            vec![
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:tr",
                    count: 2,
                },
                Effect::Text {
                    output: None,
                    part: Some(SLIDE_ONE),
                    text: "Total",
                    present: true,
                },
            ],
        )
        .named("empty_rows"),
        // A Word package asked for as a deck: refused by the family its parts declare, naming both
        // extensions.
        declined(
            Family::Pptx,
            "fill_template",
            None,
            vec![WORD_AS_PPTX],
            json!({
                "op": "fill_template",
                "template": "$in/word-as-pptx.pptx",
                "format": "pptx",
                "values": { "name": "Ada" },
                "output": "$out/filled.pptx",
            }),
            vec!["filled.pptx"],
            Expect::Refused(Reason::contains(
                "the sample is really a .docx package, not the .pptx one its name says — hint: \
                 rename it to match its content",
            )),
        )
        .named("other_family"),
    ]
}

// ── docx_edit ─────────────────────────────────────────────────────────────────────────────────

/// The Word body part every docx edit rewrites.
const DOCX_BODY: &str = "word/document.xml";

/// One docx edit against `basic.docx` and whatever else the request names, written to
/// `$out/edited.docx`.
fn docx_edit(sub_operation: &'static str, edits: Value, effects: Vec<Effect>) -> Case {
    produced(
        Family::Docx,
        "docx_edit",
        Some(sub_operation),
        inputs(sub_operation, BASIC_DOCX),
        json!({
            "op": "docx_edit",
            "input": "$in/basic.docx",
            "edits": edits,
            "output": "$out/edited.docx",
        }),
        vec!["edited.docx"],
        effects,
    )
}

fn docx_edit_cases() -> Vec<Case> {
    vec![
        docx_edit(
            "replace_text",
            json!([{ "op": "replace_text", "find": "Beta", "replace": "Bravo" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Bravo paragraph two",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Beta",
                    present: false,
                },
            ],
        ),
        docx_edit(
            "insert_text",
            json!([{ "op": "insert_text", "find": "Gamma", "insert": " (inserted)", "position": "after" }]),
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "Gamma (inserted) paragraph three",
                present: true,
            }],
        ),
        docx_edit(
            "remove_text",
            json!([{ "op": "remove_text", "find": "Delta" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Delta",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "paragraph four",
                    present: true,
                },
            ],
        ),
        docx_edit(
            "remove_paragraph",
            json!([{ "op": "remove_paragraph", "find": "Gamma paragraph three" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Gamma paragraph three",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: Some(DOCX_BODY),
                    text: "Delta paragraph four",
                    present: true,
                },
            ],
        ),
        // `bold` writes `<w:b/>` and `<w:bCs/>` into the run's `<w:rPr>`.
        docx_edit(
            "format_text",
            json!([{ "op": "format_text", "find": "Alpha", "bold": true }]),
            vec![Effect::FormatOn {
                output: None,
                part: DOCX_BODY,
                scope: Scope::Run,
                text: "Alpha",
                property: "b",
                value: None,
                on: true,
            }],
        ),
        // `align: "center"` writes `<w:jc w:val="center"/>` into the paragraph's `<w:pPr>`.
        docx_edit(
            "format_paragraph",
            json!([{ "op": "format_paragraph", "find": "Beta", "align": "center" }]),
            vec![Effect::FormatOn {
                output: None,
                part: DOCX_BODY,
                scope: Scope::Paragraph,
                text: "Beta",
                property: "jc",
                value: Some("center"),
                on: true,
            }],
        ),
        docx_edit(
            "add_paragraph",
            json!([{ "op": "add_paragraph", "text": "Added paragraph", "after": "Alpha paragraph one" }]),
            vec![Effect::Text {
                output: None,
                part: Some(DOCX_BODY),
                text: "Added paragraph",
                present: true,
            }],
        ),
        docx_edit(
            "add_image",
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "width": 120,
                "height": 60,
            }]),
            vec![Effect::ElementCount {
                output: None,
                part: DOCX_BODY,
                element: "w:drawing",
                count: 1,
            }],
        ),
        // The header row is row 0, so the data row the case names is row 1.
        docx_edit(
            "add_table",
            json!([{
                "op": "add_table",
                "after": "Alpha paragraph one",
                "headers": ["H1", "H2"],
                "rows": [["c1", "c2"]],
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:tbl",
                    count: 1,
                },
                Effect::TableCell {
                    output: None,
                    part: DOCX_BODY,
                    row: 1,
                    column: 0,
                    text: "c1",
                },
            ],
        ),
    ]
    .into_iter()
    .chain(docx_edit_paths())
    .collect()
}

// ── docx_edit: the paths that carry the risk ─────────────────────────────────────────────────

/// One docx edit against `document`, named by `id` because its sub-operation already has a case,
/// and written to `$out/edited.docx` (or `.docm` for a macro-enabled input).
fn docx_edit_on(
    sub_operation: &'static str,
    id: &'static str,
    document: Document,
    edits: Value,
    effects: Vec<Effect>,
) -> Case {
    let output = if document.name.ends_with(".docm") {
        "edited.docm"
    } else {
        "edited.docx"
    };
    produced(
        Family::Docx,
        "docx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        json!({
            "op": "docx_edit",
            "input": format!("$in/{}", document.name),
            "edits": edits,
            "output": format!("$out/{output}"),
        }),
        vec![output],
        effects,
    )
    .named(id)
}

/// One refused docx edit: the request a `docx_edit_on` would carry, with the reason the engine must
/// give.
fn docx_refusal_on(
    sub_operation: &'static str,
    id: &'static str,
    document: Document,
    edits: Value,
    reason: Reason,
) -> Case {
    declined(
        Family::Docx,
        "docx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        json!({
            "op": "docx_edit",
            "input": format!("$in/{}", document.name),
            "edits": edits,
            "output": "$out/edited.docx",
        }),
        vec!["edited.docx"],
        Expect::Refused(reason),
    )
    .named(id)
}

/// The text of a request value longer than the edit-text cap, for the six refusals it earns.
fn over_long() -> String {
    "x".repeat(20_001)
}

fn docx_edit_paths() -> Vec<Case> {
    let body = Some(DOCX_BODY);
    vec![
        // Every occurrence, in every matching paragraph, is rewritten — not just the first.
        docx_edit_on(
            "replace_text",
            "every_occurrence",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "paragraph", "replace": "section" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Alpha section one",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Beta section two",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Gamma section three",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "paragraph",
                    present: false,
                },
            ],
        ),
        // A body edit runs though an unrelated part binds a conventional prefix to an unknown
        // namespace.
        docx_edit_on(
            "replace_text",
            "unrelated_unsafe_part",
            DOCX_UNRELATED_UNSAFE,
            json!([{ "op": "replace_text", "find": "paragraph", "replace": "section" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Alpha section one",
                present: true,
            }],
        ),
        // A fragment that reaches from one paragraph into the next is refused, not joined.
        docx_refusal_on(
            "replace_text",
            "across_paragraphs",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "one\nBeta", "replace": "x" }]),
            Reason::contains("reaches across a paragraph boundary"),
        ),
        // A replacement spanning differently formatted runs takes the first one's formatting, and
        // says so as a loss.
        docx_edit_on(
            "replace_text",
            "formatted_runs",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Gamma paragraph", "replace": "Replaced" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Replaced three",
                present: true,
            }],
        ),
        // Inserting before, so the inserted text precedes the fragment it names.
        docx_edit_on(
            "insert_text",
            "before",
            DOCX_EDIT,
            json!([{ "op": "insert_text", "find": "Alpha", "insert": "Start ", "position": "before" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Start Alpha paragraph one",
                present: true,
            }],
        ),
        docx_refusal_on(
            "insert_text",
            "unknown_position",
            DOCX_EDIT,
            json!([{ "op": "insert_text", "find": "Alpha", "insert": "x", "position": "middle" }]),
            Reason::contains("position must be"),
        ),
        // A tab between two runs is markup of its own, so a match across it is refused.
        docx_refusal_on(
            "remove_text",
            "tab_bridged",
            DOCX_EDIT,
            json!([{ "op": "remove_text", "find": "Deltap" }]),
            Reason::contains("reaches across a tab in the file"),
        ),
        // A find carrying the reader's own label is refused rather than searched for.
        docx_refusal_on(
            "replace_text",
            "reading_mark",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "C2:", "replace": "x" }]),
            Reason::contains("is a label the reader prints"),
        ),
        docx_refusal_on(
            "replace_text",
            "header_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Header text here", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        docx_refusal_on(
            "replace_text",
            "footer_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Footer text here", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        docx_refusal_on(
            "replace_text",
            "footnote_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Footnote text here", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        docx_refusal_on(
            "replace_text",
            "endnote_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Endnote text here", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        docx_refusal_on(
            "replace_text",
            "comment_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Comment text here", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        // A table of contents' own entry is that field's result, not body text.
        docx_refusal_on(
            "replace_text",
            "contents_entry",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Contents entry", "replace": "x" }]),
            Reason::contains("is in this document's table of contents"),
        ),
        // A field's cached result outside the table of contents is named as the field's own text.
        docx_refusal_on(
            "replace_text",
            "field_result",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Page seven", "replace": "x" }]),
            Reason::contains("a field's cached result, which an edit does not address"),
        ),
        // A fragment the body does not hold falls through to the honest miss.
        docx_refusal_on(
            "replace_text",
            "absent",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Not in this document at all", "replace": "x" }]),
            Reason::contains("a text box's own text and a table cell's are addressed"),
        ),
        docx_refusal_on(
            "replace_text",
            "absent_cell",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Not in this cell at all", "replace": "x", "cell": { "table": 1, "row": 1, "column": 1 } }]),
            Reason::contains("is not in the body, table 1, row 1, column 1"),
        ),
        // Text a tracked deletion holds is not live text.
        docx_refusal_on(
            "replace_text",
            "revised_text",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Mu deleted", "replace": "x" }]),
            Reason::contains("it is text a tracked revision holds"),
        ),
        // A heading the table lists is protected, keyed on the bookmark the table wrote.
        docx_refusal_on(
            "replace_text",
            "listed_heading",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Chapter one", "replace": "x" }]),
            Reason::contains("is in a heading this document's table of contents lists"),
        ),
        docx_refusal_on(
            "remove_paragraph",
            "listed_heading",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Chapter one" }]),
            Reason::contains("is in a heading this document's table of contents lists"),
        ),
        // A text box's own text and a table cell's are addressable.
        docx_edit_on(
            "remove_text",
            "text_box",
            DOCX_EDIT,
            json!([{ "op": "remove_text", "find": "Iota text box" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Iota text box",
                present: false,
            }],
        ),
        docx_edit_on(
            "replace_text",
            "table_cell",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Cell A", "replace": "Cell X" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Cell X",
                present: true,
            }],
        ),
        // Removing a paragraph that carries a break, or the only one a container holds, is refused.
        docx_refusal_on(
            "remove_paragraph",
            "page_break",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Eta page" }]),
            Reason::contains("holds a page break"),
        ),
        docx_refusal_on(
            "remove_paragraph",
            "section_break",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Theta section" }]),
            Reason::contains("ends a section"),
        ),
        docx_refusal_on(
            "remove_paragraph",
            "container_last",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Cell A" }]),
            Reason::contains("would leave a table cell with no paragraph"),
        ),
        // A text box's own paragraph is the only one its container holds, so it is not removed.
        docx_refusal_on(
            "remove_paragraph",
            "text_box_paragraph",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Iota text box" }]),
            Reason::contains("would leave a text box with no paragraph"),
        ),
        docx_edit_on(
            "remove_paragraph",
            "every_match",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "paragraph" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Alpha",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Epsilon list item",
                    present: true,
                },
            ],
        ),
        // Each run property the request names: the four toggles, a size and a colour.
        docx_edit_on(
            "format_text",
            "toggles",
            DOCX_EDIT,
            json!([
                { "op": "format_text", "find": "Alpha", "bold": true },
                { "op": "format_text", "find": "Beta", "italic": true },
                { "op": "format_text", "find": "Gamma", "underline": true },
                { "op": "format_text", "find": "Epsilon", "strike": true },
                { "op": "format_text", "find": "Zeta", "size": 16 },
                { "op": "format_text", "find": "Kappa", "color": "1f4e79" },
            ]),
            vec![
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Alpha paragraph one",
                    property: "b",
                    value: None,
                    on: true,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Beta paragraph two",
                    property: "i",
                    value: None,
                    on: true,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Gamma",
                    property: "u",
                    value: Some("single"),
                    on: true,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Epsilon list item",
                    property: "strike",
                    value: None,
                    on: true,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Zeta",
                    property: "sz",
                    value: Some("32"),
                    on: true,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Kappa commented",
                    property: "color",
                    value: Some("1F4E79"),
                    on: true,
                },
            ],
        ),
        // A property switched off states the off value, so a style's own is not inherited.
        docx_edit_on(
            "format_text",
            "off_values",
            DOCX_EDIT,
            json!([
                { "op": "format_text", "find": "Beta", "bold": false },
                { "op": "format_text", "find": "Gamma", "underline": false },
                { "op": "format_text", "find": "Epsilon", "strike": false },
            ]),
            vec![
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Beta paragraph two",
                    property: "b",
                    value: None,
                    on: false,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Gamma",
                    property: "u",
                    value: None,
                    on: false,
                },
                Effect::FormatOn {
                    output: None,
                    part: DOCX_BODY,
                    scope: Scope::Run,
                    text: "Epsilon list item",
                    property: "strike",
                    value: None,
                    on: false,
                },
            ],
        ),
        // A fragment matching several runs formats every one of them, and says so.
        docx_edit_on(
            "format_text",
            "every_match",
            DOCX_EDIT,
            json!([{ "op": "format_text", "find": "paragraph", "bold": true }]),
            vec![Effect::FormatOn {
                output: None,
                part: DOCX_BODY,
                scope: Scope::Run,
                text: "Alpha paragraph one",
                property: "b",
                value: None,
                on: true,
            }],
        ),
        docx_refusal_on(
            "format_text",
            "no_property",
            DOCX_EDIT,
            json!([{ "op": "format_text", "find": "Alpha" }]),
            Reason::contains("format_text needs at least one of"),
        ),
        docx_refusal_on(
            "format_text",
            "size_out_of_span",
            DOCX_EDIT,
            json!([{ "op": "format_text", "find": "Alpha", "size": 1000 }]),
            Reason::contains("size must be"),
        ),
        // A formatting call rewrites the run holding the text, and a page break beside that text
        // goes with it.
        docx_edit_on(
            "format_text",
            "reaches_page_break",
            DOCX_BREAKS,
            json!([{ "op": "format_text", "find": "Eta break text", "bold": true }]),
            vec![Effect::FormatOn {
                output: None,
                part: DOCX_BODY,
                scope: Scope::Run,
                text: "Eta break text",
                property: "b",
                value: None,
                on: true,
            }],
        ),
        // Each paragraph property the request names, in the unit its attribute counts in.
        docx_edit_on(
            "format_paragraph",
            "indent_and_spacing",
            DOCX_EDIT,
            json!([
                { "op": "format_paragraph", "find": "Alpha", "indent_left": 20 },
                { "op": "format_paragraph", "find": "Beta", "indent_right": 10 },
                { "op": "format_paragraph", "find": "Gamma", "indent_first_line": -12 },
                { "op": "format_paragraph", "find": "Epsilon", "spacing_before": 6 },
                { "op": "format_paragraph", "find": "Zeta", "spacing_after": 8 },
                { "op": "format_paragraph", "find": "Kappa", "line_spacing": 14 },
            ]),
            vec![
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Alpha paragraph one",
                    property: "ind",
                    child: None,
                    attribute: "left",
                    value: "400",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Beta paragraph two",
                    property: "ind",
                    child: None,
                    attribute: "right",
                    value: "200",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Gamma",
                    property: "ind",
                    child: None,
                    attribute: "hanging",
                    value: "240",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Epsilon list item",
                    property: "spacing",
                    child: None,
                    attribute: "before",
                    value: "120",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Zeta",
                    property: "spacing",
                    child: None,
                    attribute: "after",
                    value: "160",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Kappa commented",
                    property: "spacing",
                    child: None,
                    attribute: "line",
                    value: "280",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Kappa commented",
                    property: "spacing",
                    child: None,
                    attribute: "lineRule",
                    value: "exact",
                },
            ],
        ),
        // A style the document defines is resolved against its styles part, not allocated.
        docx_edit_on(
            "format_paragraph",
            "style_defined",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "style": "Custom Body" }]),
            vec![Effect::ParagraphAttribute {
                output: None,
                part: DOCX_BODY,
                text: "Alpha paragraph one",
                property: "pStyle",
                child: None,
                attribute: "val",
                value: "CustomBody",
            }],
        ),
        // A built-in heading name the document does not define still resolves, and the heading it
        // makes is one the document's table of contents does not list.
        docx_edit_on(
            "format_paragraph",
            "style_builtin",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "style": "Heading 3" }]),
            vec![Effect::ParagraphAttribute {
                output: None,
                part: DOCX_BODY,
                text: "Alpha paragraph one",
                property: "pStyle",
                child: None,
                attribute: "val",
                value: "Heading3",
            }],
        ),
        docx_refusal_on(
            "format_paragraph",
            "style_character",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "style": "Emphasis" }]),
            Reason::contains("and paragraph formatting needs a paragraph style"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "style_unknown",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "style": "Nonexistent" }]),
            Reason::contains("the document defines no paragraph style named"),
        ),
        // A document with no styles part at all cannot resolve a name that is not a built-in.
        docx_refusal_on(
            "format_paragraph",
            "style_no_styles_part",
            DOCX_COLUMNS,
            json!([{ "op": "format_paragraph", "find": "Columns anchor", "style": "Nonexistent" }]),
            Reason::contains("the document defines no paragraph styles"),
        ),
        // A list the document has no definition of gets one, with fresh identifiers.
        docx_edit_on(
            "format_paragraph",
            "list_allocated",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "list": "number" }]),
            vec![
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Alpha paragraph one",
                    property: "numPr",
                    child: Some("ilvl"),
                    attribute: "val",
                    value: "0",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Alpha paragraph one",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "2",
                },
                Effect::ElementCount {
                    output: None,
                    part: "word/numbering.xml",
                    element: "w:abstractNum",
                    count: 2,
                },
            ],
        ),
        // A list at a level the document's own definition does not state.
        docx_edit_on(
            "format_paragraph",
            "list_level",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Beta", "list": "bullet", "level": 2 }]),
            vec![
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Beta paragraph two",
                    property: "numPr",
                    child: Some("ilvl"),
                    attribute: "val",
                    value: "2",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Beta paragraph two",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "2",
                },
            ],
        ),
        // Taking a list away cancels the numbering in place, so its level survives.
        docx_edit_on(
            "format_paragraph",
            "list_off",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Epsilon", "list": false }]),
            vec![
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Epsilon list item",
                    property: "numPr",
                    child: Some("numId"),
                    attribute: "val",
                    value: "0",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Epsilon list item",
                    property: "numPr",
                    child: Some("ilvl"),
                    attribute: "val",
                    value: "0",
                },
            ],
        ),
        // A paragraph numbering through its style is cancelled too, though it states no list.
        docx_edit_on(
            "format_paragraph",
            "list_off_style",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Sigma", "list": false }]),
            vec![Effect::ParagraphAttribute {
                output: None,
                part: DOCX_BODY,
                text: "Sigma styled list",
                property: "numPr",
                child: Some("numId"),
                attribute: "val",
                value: "0",
            }],
        ),
        docx_refusal_on(
            "format_paragraph",
            "level_without_list",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "level": 1 }]),
            Reason::contains("level needs a list to belong to"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "no_property",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha" }]),
            Reason::contains("format_paragraph needs at least one of"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "listed_heading",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Chapter one", "style": "Heading 2" }]),
            Reason::contains("is in a heading this document's table of contents lists"),
        ),
        // A paragraph added with no anchor goes to the end of the body, before its section.
        docx_edit_on(
            "add_paragraph",
            "body_end",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "Trailing paragraph" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Trailing paragraph",
                present: true,
            }],
        ),
        // A paragraph added after a heading takes the heading's style, which the table does not
        // list, and the answer says so.
        docx_edit_on(
            "add_paragraph",
            "after_heading",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "Chapter two", "after": "Chapter one" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Chapter two",
                present: true,
            }],
        ),
        // A paragraph added after a table cell's paragraph lands after the whole table.
        docx_edit_on(
            "add_paragraph",
            "after_table_cell",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "After the table", "after": "Cell A" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "After the table",
                present: true,
            }],
        ),
        // A paragraph added after a section-ending paragraph does not carry its section break.
        docx_edit_on(
            "add_paragraph",
            "after_section",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "Next section", "after": "Theta section" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Next section",
                present: true,
            }],
        ),
        docx_refusal_on(
            "add_paragraph",
            "after_text_box",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": "Iota text box" }]),
            Reason::contains("is inside a text box"),
        ),
        // A block op's anchor that only a peripheral part holds is named as that part's, with the
        // wording a block edit states.
        docx_refusal_on(
            "add_paragraph",
            "after_header",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": "Header text here" }]),
            Reason::contains("is not in the body — a table cell's own text is addressed"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "unknown_anchor",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": "Nowhere at all" }]),
            Reason::contains("is not in the body"),
        ),
        // A picture sized from the image, fitted whole into the page's text column.
        docx_edit_on(
            "add_image",
            "natural_size",
            DOCX_EDIT,
            json!([{ "op": "add_image", "after": "Alpha paragraph one", "image": "$in/picture.png" }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:drawing",
                    count: 2,
                },
                Effect::ImageParts {
                    output: None,
                    count: 2,
                },
            ],
        ),
        // A picture sized explicitly, in points.
        docx_edit_on(
            "add_image",
            "sized",
            DOCX_EDIT,
            json!([{ "op": "add_image", "after": "Alpha paragraph one", "image": "$in/picture.png", "width": 120, "height": 60 }]),
            vec![Effect::ElementCount {
                output: None,
                part: DOCX_BODY,
                element: "w:drawing",
                count: 2,
            }],
        ),
        // A picture whose box reaches past the page is reported rather than silently clipped.
        docx_edit_on(
            "add_image",
            "past_page",
            DOCX_EDIT,
            json!([{ "op": "add_image", "after": "Alpha paragraph one", "image": "$in/picture.png", "width": 5000, "height": 60 }]),
            vec![Effect::ElementCount {
                output: None,
                part: DOCX_BODY,
                element: "w:drawing",
                count: 2,
            }],
        ),
        docx_refusal_on(
            "add_image",
            "unknown_anchor",
            DOCX_EDIT,
            json!([{ "op": "add_image", "after": "Nowhere at all", "image": "$in/picture.png" }]),
            Reason::contains("is not in the body"),
        ),
        // A table placed after a named anchor.
        docx_edit_on(
            "add_table",
            "after_anchor",
            DOCX_EDIT,
            json!([{
                "op": "add_table",
                "after": "Alpha paragraph one",
                "headers": ["H1", "H2"],
                "rows": [["placed cell", "second"]],
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:tbl",
                    count: 2,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "placed cell",
                    present: true,
                },
            ],
        ),
        // A table anchored on a table cell's paragraph lands after the whole table.
        docx_edit_on(
            "add_table",
            "after_table_cell",
            DOCX_EDIT,
            json!([{
                "op": "add_table",
                "after": "Cell A",
                "headers": ["H1"],
                "rows": [["after table cell"]],
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: DOCX_BODY,
                    element: "w:tbl",
                    count: 2,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "after table cell",
                    present: true,
                },
            ],
        ),
        // A table at the writing action's own column bound is produced; one column past it is not.
        docx_edit_on(
            "add_table",
            "at_column_bound",
            DOCX_COLUMNS,
            json!([{
                "op": "add_table",
                "after": "Columns anchor",
                "rows": [vec!["bound"; 63]],
            }]),
            vec![Effect::ElementCount {
                output: None,
                part: DOCX_BODY,
                element: "w:gridCol",
                count: 126,
            }],
        ),
        docx_refusal_on(
            "add_table",
            "past_column_bound",
            DOCX_COLUMNS,
            json!([{
                "op": "add_table",
                "after": "Columns anchor",
                "rows": [vec!["bound"; 64]],
            }]),
            Reason::contains("a table may hold at most 63 columns"),
        ),
        // A fragment whose leading whitespace is the reader's indentation is named as such.
        docx_refusal_on(
            "replace_text",
            "leading_indent",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "  Alpha", "replace": "x" }]),
            Reason::contains("the fragment's leading whitespace"),
        ),
        // A peripheral part whose own tracked revision holds the fragment is named as revised.
        docx_refusal_on(
            "replace_text",
            "peripheral_revised",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Old comment words", "replace": "x" }]),
            Reason::contains("is not in the body"),
        ),
        // A find holding a tab the file keeps as markup of its own is refused with that reason.
        docx_refusal_on(
            "replace_text",
            "break_markup",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha\tparagraph", "replace": "x" }]),
            Reason::contains("the fragment holds a tab or a line break"),
        ),
        docx_refusal_on(
            "replace_text",
            "empty_find",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "", "replace": "x" }]),
            Reason::contains("find must not be empty"),
        ),
        docx_refusal_on(
            "insert_text",
            "empty_insert",
            DOCX_EDIT,
            json!([{ "op": "insert_text", "find": "Alpha", "insert": "" }]),
            Reason::contains("insert must not be empty"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "empty_after",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": "" }]),
            Reason::contains("after must not be empty"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "align_value",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "align": "middle" }]),
            Reason::contains("align must be"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "indent_out_of_span",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "indent_left": 5000 }]),
            Reason::contains("indent_left must be"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "list_value",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "list": "roman" }]),
            Reason::contains("list must be"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "level_out_of_span",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "list": "bullet", "level": 99 }]),
            Reason::contains("level must be a whole number from 0 to 8"),
        ),
        docx_refusal_on(
            "add_table",
            "empty_table",
            DOCX_EDIT,
            json!([{ "op": "add_table", "after": "Alpha paragraph one", "headers": [], "rows": [] }]),
            Reason::contains("a table needs at least one row or one heading"),
        ),
        docx_refusal_on(
            "add_table",
            "row_shape",
            DOCX_EDIT,
            json!([{ "op": "add_table", "after": "Alpha paragraph one", "rows": ["not a list"] }]),
            Reason::contains("every table row must be a list of cells"),
        ),
        docx_refusal_on(
            "add_table",
            "headers_shape",
            DOCX_EDIT,
            json!([{ "op": "add_table", "after": "Alpha paragraph one", "headers": "not a list" }]),
            Reason::contains("table headers must be a list of cells"),
        ),
        // A fragment matching several paragraphs is formatted in every one, and the answer says so.
        docx_edit_on(
            "format_paragraph",
            "every_match",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "paragraph", "indent_left": 20 }]),
            vec![Effect::ParagraphAttribute {
                output: None,
                part: DOCX_BODY,
                text: "Alpha paragraph one",
                property: "ind",
                child: None,
                attribute: "left",
                value: "400",
            }],
        ),
        // The markup an edit reached without naming it: a bookmark, a comment, a hyperlink, a
        // footnote reference, an endnote reference and an unaccepted tracked change.
        docx_edit_on(
            "remove_paragraph",
            "reaches_bookmark",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Nu bookmarked" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Nu bookmarked",
                present: false,
            }],
        ),
        docx_edit_on(
            "remove_paragraph",
            "reaches_comment",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Kappa commented" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Kappa commented",
                present: false,
            }],
        ),
        docx_edit_on(
            "remove_paragraph",
            "reaches_hyperlink",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Xi linked" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Xi linked",
                present: false,
            }],
        ),
        docx_edit_on(
            "remove_paragraph",
            "reaches_footnote",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Omicron noted" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Omicron noted",
                present: false,
            }],
        ),
        docx_edit_on(
            "remove_paragraph",
            "reaches_endnote",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Pi noted" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Pi noted",
                present: false,
            }],
        ),
        docx_refusal_on(
            "remove_paragraph",
            "reaches_revision",
            DOCX_EDIT,
            json!([{ "op": "remove_paragraph", "find": "Lambda inserted" }]),
            Reason::contains("the edit would land inside 1 unaccepted tracked change: insertion"),
        ),
        // Removing a paragraph whose paragraph-mark revisions sit outside the matched text is
        // still allowed; the note names the tracked change the removal went along with.
        docx_edit_on(
            "remove_paragraph",
            "reaches_paragraph_mark_revision",
            TRACKED_DOCX,
            json!([{ "op": "remove_paragraph", "find": "Paragraph mark revisions" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Paragraph mark revisions",
                present: false,
            }],
        ),
        // A removal takes the text box's own paragraph, section break and all, with the paragraph
        // that held it.
        docx_edit_on(
            "remove_paragraph",
            "reaches_section_break",
            DOCX_BREAKS,
            json!([{ "op": "remove_paragraph", "find": "Alpha box holder" }]),
            vec![
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Alpha box holder",
                    present: false,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Beta boxed",
                    present: false,
                },
            ],
        ),
        // A call holding two text edits: the second acts on the text the first wrote.
        docx_edit_on(
            "replace_text",
            "sequential",
            DOCX_EDIT,
            json!([
                { "op": "replace_text", "find": "Alpha", "replace": "First" },
                { "op": "replace_text", "find": "First", "replace": "Second" },
            ]),
            vec![
                Effect::Text {
                    output: None,
                    part: body,
                    text: "Second paragraph one",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: body,
                    text: "First",
                    present: false,
                },
            ],
        ),
        // The `rules.edit_text_max` cap, on each string an edit names.
        docx_refusal_on(
            "replace_text",
            "find_too_long",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": over_long(), "replace": "x" }]),
            Reason::contains("find must be at most 20000 characters"),
        ),
        docx_refusal_on(
            "replace_text",
            "replace_too_long",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": over_long() }]),
            Reason::contains("replace must be at most 20000 characters"),
        ),
        docx_refusal_on(
            "insert_text",
            "insert_too_long",
            DOCX_EDIT,
            json!([{ "op": "insert_text", "find": "Alpha", "insert": over_long() }]),
            Reason::contains("insert must be at most 20000 characters"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "text_too_long",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": over_long() }]),
            Reason::contains("text must be at most 20000 characters"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "after_too_long",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": over_long() }]),
            Reason::contains("after must be at most 20000 characters"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "style_too_long",
            DOCX_EDIT,
            json!([{ "op": "format_paragraph", "find": "Alpha", "style": over_long() }]),
            Reason::contains("style must be at most 20000 characters"),
        ),
        // The strict dialect: the alignment and the indent are written in its own spellings, and a
        // list at a level the part does not state gets a definition in that dialect.
        docx_edit_on(
            "format_paragraph",
            "strict_dialect",
            DOCX_STRICT,
            json!([{
                "op": "format_paragraph",
                "find": "Strict alpha",
                "align": "left",
                "indent_left": 20,
                "line_spacing": 14,
                "list": "bullet",
                "level": 1,
            }]),
            vec![
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Strict alpha",
                    property: "jc",
                    child: None,
                    attribute: "val",
                    value: "start",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Strict alpha",
                    property: "ind",
                    child: None,
                    attribute: "start",
                    value: "400",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Strict alpha",
                    property: "spacing",
                    child: None,
                    attribute: "line",
                    value: "280",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Strict alpha",
                    property: "spacing",
                    child: None,
                    attribute: "lineRule",
                    value: "exact",
                },
                Effect::ParagraphAttribute {
                    output: None,
                    part: DOCX_BODY,
                    text: "Strict alpha",
                    property: "numPr",
                    child: Some("ilvl"),
                    attribute: "val",
                    value: "1",
                },
            ],
        ),
        // A macro-enabled input is written with the extension it arrived with, and the signature it
        // carries no longer matches, which the answer says.
        docx_edit_on(
            "replace_text",
            "macro_output",
            DOCX_MACRO,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "Bravo" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Bravo paragraph one",
                present: true,
            }],
        ),
        // A document with revisions tracking switched on gets its change as plain content, and the
        // answer says so.
        docx_edit_on(
            "replace_text",
            "tracked_on",
            DOCX_REVISIONS,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "Bravo" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Bravo paragraph one",
                present: true,
            }],
        ),
        // The places a call writes into that a broken package does not let it read: each is refused
        // with the sentence naming the element, never spliced a second one into.
        docx_refusal_on(
            "format_paragraph",
            "properties_unclosed",
            DOCX_BROKEN,
            json!([{ "op": "format_paragraph", "find": "Alpha open properties", "align": "center" }]),
            Reason::contains("the part word/document.xml is not readable XML"),
        ),
        docx_refusal_on(
            "format_text",
            "run_properties_unclosed",
            DOCX_RUN_PROPERTIES_BROKEN,
            json!([{ "op": "format_text", "find": "Beta open run", "bold": true }]),
            Reason::contains("the part word/document.xml is not readable XML"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "numbering_root_unclosed",
            DOCX_NUMBERING_BROKEN,
            json!([{ "op": "format_paragraph", "find": "Gamma list target", "list": "bullet" }]),
            Reason::contains("the part word/numbering.xml is not readable XML"),
        ),
        docx_refusal_on(
            "format_paragraph",
            "numbering_root_missing",
            DOCX_NUMBERING_MISSING_ROOT,
            json!([{ "op": "format_paragraph", "find": "Gamma list target", "list": "bullet" }]),
            Reason::contains(
                "the document's numbering part cannot be written into: its <w:numbering> root is missing or never closed",
            ),
        ),
        docx_refusal_on(
            "format_text",
            "font_table_no_root",
            DOCX_FONT_TABLE_NO_ROOT,
            json!([{ "op": "format_text", "find": "Alpha", "font": "New Face" }]),
            Reason::contains(
                "the document's font table cannot be written into: it has no <fonts> root element",
            ),
        ),
        docx_refusal_on(
            "format_text",
            "font_table_bad_root",
            DOCX_FONT_TABLE_BAD_ROOT,
            json!([{ "op": "format_text", "find": "Alpha", "font": "New Face" }]),
            Reason::contains(
                "the document's font table cannot be written into: it has no <fonts> root element",
            ),
        ),
        docx_refusal_on(
            "add_paragraph",
            "notes_no_root",
            DOCX_NOTES_NO_ROOT,
            json!([{ "op": "add_paragraph", "text": "Note text", "story": { "kind": "footnote" } }]),
            Reason::contains(
                "the story part cannot be written into: it has no <footnotes> root element",
            ),
        ),
        // A document with no body: a paragraph has nothing to be appended to, and a block has
        // nothing to be placed after — the refusal names the block the caller asked for.
        docx_refusal_on(
            "add_paragraph",
            "no_body",
            DOCX_BODYLESS,
            json!([{ "op": "add_paragraph", "text": "Appended line" }]),
            Reason::contains("the body has no root element to add a paragraph to"),
        ),
        docx_refusal_on(
            "add_table",
            "no_body_anchor",
            DOCX_BODYLESS,
            json!([{ "op": "add_table", "after": "Anything", "headers": ["A"], "rows": [["1"]] }]),
            Reason::contains(
                "the body has no root element, so there is nothing to place an add_table after",
            ),
        ),
        // ── story, cell and occurrence selectors ────────────────────────────────────────────────
        docx_refusal_on(
            "replace_text",
            "story_kind",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "story": { "kind": "chapter" } }]),
            Reason::contains("story kind must be one of"),
        ),
        docx_refusal_on(
            "replace_text",
            "story_shape",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "story": "header" }]),
            Reason::contains("story must be an object carrying kind and, optionally, number"),
        ),
        docx_refusal_on(
            "replace_text",
            "story_number",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "story": { "kind": "header", "number": 0 } }]),
            Reason::contains("story number must be a whole number of at least 1"),
        ),
        docx_refusal_on(
            "replace_text",
            "story_missing",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "story": { "kind": "header", "number": 2 } }]),
            Reason::contains("there is no header story 2: the document has 1"),
        ),
        docx_refusal_on(
            "replace_text",
            "story_no_body",
            DOCX_BODYLESS,
            json!([{ "op": "replace_text", "find": "x", "replace": "y", "story": { "kind": "header" } }]),
            Reason::contains("the document has no body to attach a header to"),
        ),
        docx_refusal_on(
            "replace_text",
            "body_number",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "story": { "kind": "body", "number": 2 } }]),
            Reason::contains("the body story has no number other than 1"),
        ),
        docx_refusal_on(
            "replace_text",
            "cell_shape",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "cell": "A1" }]),
            Reason::contains("cell must be an object carrying table, row and column"),
        ),
        docx_refusal_on(
            "replace_text",
            "cell_number",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "cell": { "table": "one", "row": 1, "column": 1 } }]),
            Reason::contains("table must be a whole number of at least 1"),
        ),
        docx_refusal_on(
            "replace_text",
            "cell_outside",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "cell": { "table": 1, "row": 9, "column": 1 } }]),
            Reason::contains("table 1 has no cell at row 9, column 1"),
        ),
        docx_refusal_on(
            "replace_text",
            "cell_story",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Header text here", "replace": "x", "story": { "kind": "header" }, "cell": { "table": 1, "row": 1, "column": 1 } }]),
            Reason::contains("the named cell is not in the named story"),
        ),
        docx_refusal_on(
            "remove_comment",
            "comment_story",
            DOCX_EDIT,
            json!([{ "op": "remove_comment", "comment": 1, "story": { "kind": "header" } }]),
            Reason::contains("addresses comments across the whole document, not"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_cell",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "cell": { "table": 1, "row": 1, "column": 1 } }]),
            Reason::contains("addresses the document's sections, not a table cell"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_story",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "story": { "kind": "header" } }]),
            Reason::contains("addresses the document's body, not"),
        ),
        docx_refusal_on(
            "insert_table_row",
            "selector_cell",
            DOCX_EDIT,
            json!([{ "op": "insert_table_row", "table": 1, "row": 1, "cell": { "table": 1, "row": 1, "column": 1 } }]),
            Reason::contains("does not take a cell selector"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "selector_occurrence",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "occurrence": 1 }]),
            Reason::contains("does not take an occurrence selector"),
        ),
        docx_refusal_on(
            "replace_text",
            "occurrence_shape",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "occurrence": "first" }]),
            Reason::contains("occurrence must be a whole number of at least 1 or \"all\""),
        ),
        docx_refusal_on(
            "replace_text",
            "occurrence_absent",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "occurrence": 5 }]),
            Reason::contains("occurs 1 time, so occurrence 5 does not exist"),
        ),
        docx_refusal_on(
            "replace_text",
            "occurrence_outside_cell",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Alpha", "replace": "x", "occurrence": 1, "cell": { "table": 1, "row": 1, "column": 1 } }]),
            Reason::contains("\"Alpha\" occurrence 1 is in the body, outside the selected cell"),
        ),
        docx_refusal_on(
            "add_paragraph",
            "edited_block",
            DOCX_EDIT,
            json!([{ "op": "add_paragraph", "text": "x", "after": "Contents entry" }]),
            Reason::contains("the body's own paragraphs, a table cell's included"),
        ),
        docx_edit_on(
            "replace_text",
            "selector_changed_occurrence",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "paragraph", "replace": "section", "occurrence": 1 }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Alpha section one",
                present: true,
            }],
        ),
        docx_edit_on(
            "replace_text",
            "selector_changed_cell",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Header A", "replace": "Header Z", "cell": { "table": 1, "row": 1, "column": 1 } }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header Z",
                present: true,
            }],
        ),
        docx_edit_on(
            "replace_text",
            "selector_changed_story",
            DOCX_EDIT,
            json!([{ "op": "replace_text", "find": "Header text here", "replace": "Header changed", "story": { "kind": "header" } }]),
            vec![Effect::Text {
                output: None,
                part: Some("word/header1.xml"),
                text: "Header changed",
                present: true,
            }],
        ),
        // ── table structure ─────────────────────────────────────────────────────────────────────
        docx_refusal_on(
            "insert_table_row",
            "table_missing",
            DOCX_EDIT,
            json!([{ "op": "insert_table_row", "table": 9, "row": 1 }]),
            Reason::contains("there is no table 9: the document has 1 table"),
        ),
        docx_refusal_on(
            "insert_table_row",
            "table_row_missing",
            DOCX_EDIT,
            json!([{ "op": "insert_table_row", "table": 1, "row": 9 }]),
            Reason::contains("table 1 has no row 9: it has 2"),
        ),
        docx_refusal_on(
            "insert_table_column",
            "table_column_missing",
            DOCX_EDIT,
            json!([{ "op": "insert_table_column", "table": 1, "column": 9 }]),
            Reason::contains("table 1 has no column 9: it has 2"),
        ),
        docx_refusal_on(
            "merge_table_cells",
            "table_range_shape",
            DOCX_EDIT,
            json!([{ "op": "merge_table_cells", "table": 1, "from": "bad", "to": { "row": 1, "column": 2 } }]),
            Reason::contains("the merge must name from and to as"),
        ),
        docx_refusal_on(
            "merge_table_cells",
            "table_merge_reversed",
            DOCX_EDIT,
            json!([{ "op": "merge_table_cells", "table": 1, "from": { "row": 2, "column": 2 }, "to": { "row": 1, "column": 1 } }]),
            Reason::contains("the merge's first cell comes after its last"),
        ),
        docx_refusal_on(
            "merge_table_cells",
            "table_merge_single",
            DOCX_EDIT,
            json!([{ "op": "merge_table_cells", "table": 1, "from": { "row": 1, "column": 1 }, "to": { "row": 1, "column": 1 } }]),
            Reason::contains("a merge needs at least two cells"),
        ),
        docx_refusal_on(
            "split_table_cell",
            "table_split_unmerged",
            DOCX_EDIT,
            json!([{ "op": "split_table_cell", "table": 1, "row": 1, "column": 1 }]),
            Reason::contains("the cell at row 1, column 1 is not merged"),
        ),
        docx_refusal_on(
            "insert_table_column",
            "table_last_column",
            DOCX_COLUMNS,
            json!([{ "op": "insert_table_column", "table": 1, "column": 1 }]),
            Reason::contains("the table already has 63 columns"),
        ),
        docx_refusal_on(
            "insert_table_column",
            "column_width",
            DOCX_EDIT,
            json!([{ "op": "insert_table_column", "table": 1, "column": 1, "width": 0 }]),
            Reason::contains("column width must be greater than 0 and at most 20000 points"),
        ),
        docx_refusal_on(
            "insert_table_column",
            "table_column_span",
            DOCX_TABLE_EDGES,
            json!([{ "op": "insert_table_column", "table": 1, "column": 1 }]),
            Reason::contains("column 1 is inside a cell that spans more than one column"),
        ),
        docx_refusal_on(
            "insert_table_column",
            "table_column_merged",
            DOCX_TABLE_EDGES,
            json!([{ "op": "insert_table_column", "table": 2, "column": 1 }]),
            Reason::contains("column 1 is inside a merged cell"),
        ),
        docx_refusal_on(
            "merge_table_cells",
            "table_merge_overlap",
            DOCX_TABLE_EDGES,
            json!([{ "op": "merge_table_cells", "table": 1, "from": { "row": 1, "column": 1 }, "to": { "row": 1, "column": 2 } }]),
            Reason::contains("the merge overlaps a merge the table already states"),
        ),
        docx_refusal_on(
            "delete_table_row",
            "table_contents",
            DOCX_TABLE_EDGES,
            json!([{ "op": "delete_table_row", "table": 3, "row": 1 }]),
            Reason::contains("that would remove the document's table of contents"),
        ),
        docx_refusal_on(
            "delete_table_row",
            "table_toc_heading",
            DOCX_TABLE_EDGES,
            json!([{ "op": "delete_table_row", "table": 4, "row": 1 }]),
            Reason::contains("that would remove a heading the table of contents lists"),
        ),
        docx_refusal_on(
            "delete_table_row",
            "table_dangling",
            DOCX_TABLE_EDGES,
            json!([{ "op": "delete_table_row", "table": 5, "row": 1 }]),
            Reason::contains("that would remove a note the document still references"),
        ),
        docx_refusal_on(
            "delete_table_row",
            "table_empty_rows",
            DOCX_TABLE_EDGES,
            json!([{ "op": "delete_table_row", "table": 6, "row": 1 }]),
            Reason::contains("that would leave the table with no rows"),
        ),
        docx_refusal_on(
            "delete_table_column",
            "table_empty_columns",
            DOCX_TABLE_EDGES,
            json!([{ "op": "delete_table_column", "table": 7, "column": 1 }]),
            Reason::contains("that would leave the table with no columns"),
        ),
        docx_refusal_on(
            "insert_table_row",
            "table_story",
            DOCX_EDIT,
            json!([{ "op": "insert_table_row", "table": 1, "row": 1, "story": { "kind": "footnote" } }]),
            Reason::contains("table 1 is not in footnote 1"),
        ),
        // ── page setup ──────────────────────────────────────────────────────────────────────────
        docx_refusal_on(
            "page_setup",
            "page_shape",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "margins": "wide" }]),
            Reason::contains("margins must be an object"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_size",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "size": "Ledger" }]),
            Reason::contains("unknown paper size"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_size_shape",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "size": 5 }]),
            Reason::contains("size must be a paper name or an object carrying width and height"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_dimensions",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "size": { "width": 0, "height": 100 } }]),
            Reason::contains("page width and height must be positive numbers of points"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_orientation",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "orientation": "sideways" }]),
            Reason::contains("orientation must be portrait or landscape, got:"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_margin",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "margins": { "top": -1 } }]),
            Reason::contains("top margin must be a number between 0 and 14400 pt"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_unit",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "margins": { "unit": "furlong" } }]),
            Reason::contains("margin unit must be one of pt, in, cm, mm, twips, got:"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_columns",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "columns": 0 }]),
            Reason::contains("columns must be a whole number of at least 1"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_columns_max",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "columns": 1001 }]),
            Reason::contains("a section may state at most 1000 columns, got: 1001"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_start",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "start": "sideways" }]),
            Reason::contains("section start must be one of"),
        ),
        docx_refusal_on(
            "page_setup",
            "page_no_area",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "margins": { "left": 1000, "right": 1000 } }]),
            Reason::contains("the page size and margins leave no text area"),
        ),
        docx_refusal_on(
            "page_setup",
            "section_missing",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "section": 9 }]),
            Reason::contains("there is no section 9: the document has 2"),
        ),
        docx_refusal_on(
            "section_break",
            "section_break_after",
            DOCX_EDIT,
            json!([{ "op": "section_break", "after": "" }]),
            Reason::contains("a section break needs an after anchor in the document"),
        ),
        docx_refusal_on(
            "section_break",
            "section_break_table",
            DOCX_EDIT,
            json!([{ "op": "section_break", "after": "Cell A" }]),
            Reason::contains(
                "is inside a table: a section break after anchors in the document's own paragraphs",
            ),
        ),
        docx_refusal_on(
            "format_text",
            "font_control",
            DOCX_EDIT,
            json!([{ "op": "format_text", "find": "Alpha", "font": "A\u{0007}B" }]),
            Reason::contains("a font name must not contain control characters"),
        ),
        // ── pictures and anchors ────────────────────────────────────────────────────────────────
        docx_refusal_on(
            "anchor_image",
            "picture_missing",
            DOCX_EDIT,
            json!([{
                "op": "anchor_image",
                "picture": 9,
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains("there is no picture 9 in the body: it has 1 picture"),
        ),
        docx_refusal_on(
            "anchor_image",
            "picture_carrier",
            DOCX_UNSPLITTABLE_CARRIER,
            json!([{
                "op": "anchor_image",
                "picture": 1,
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains("picture 1 sits in a drawing whose markup cannot be rewritten safely"),
        ),
        docx_refusal_on(
            "anchor_image",
            "picture_outside_cell",
            DOCX_EDIT,
            json!([{
                "op": "anchor_image",
                "picture": 1,
                "cell": { "table": 1, "row": 1, "column": 1 },
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains("picture 1 is not inside the body, table 1, row 1, column 1"),
        ),
        docx_edit_on(
            "anchor_image",
            "picture_rect",
            DOCX_EDIT,
            json!([{
                "op": "anchor_image",
                "picture": 1,
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 10 },
                    "vertical": { "relative": "page", "offset": 20 },
                },
            }]),
            vec![Effect::PartAttribute {
                output: None,
                part: DOCX_BODY,
                element: "anchor",
                index: 0,
                attribute: "behindDoc",
                value: "0",
            }],
        ),
        docx_edit_on(
            "anchor_image",
            "anchor_unresolved",
            DOCX_EDIT,
            json!([{
                "op": "anchor_image",
                "picture": 1,
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "line", "offset": 0 },
                },
            }]),
            vec![Effect::PartAttribute {
                output: None,
                part: DOCX_BODY,
                element: "anchor",
                index: 0,
                attribute: "behindDoc",
                value: "0",
            }],
        ),
        docx_edit_on(
            "add_image",
            "anchor_in_cell",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Header A",
                "image": "$in/picture.png",
                "cell": { "table": 1, "row": 1, "column": 1 },
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            vec![Effect::PartAttribute {
                output: None,
                part: DOCX_BODY,
                element: "anchor",
                index: 0,
                attribute: "behindDoc",
                value: "0",
            }],
        ),
        docx_refusal_on(
            "add_image",
            "anchor_after",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains("an anchored picture needs an after paragraph to stand in"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_shape",
            DOCX_EDIT,
            json!([{ "op": "add_image", "after": "Alpha paragraph one", "image": "$in/picture.png", "anchor": "page" }]),
            Reason::contains("anchor must be an object"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_axis",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": "page",
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains(
                "the horizontal anchor must be an object carrying relative and offset",
            ),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_relative",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "nowhere", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains("the horizontal anchor must be relative to"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_offset",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": "ten" },
                    "vertical": { "relative": "page", "offset": 0 },
                },
            }]),
            Reason::contains(
                "the horizontal anchor offset must be a number of points between -14400 and 14400, got:",
            ),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_wrap",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "spiral",
                },
            }]),
            Reason::contains(
                "wrap must be one of none, square, tight, through, top_and_bottom, got:",
            ),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_side",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "square",
                    "side": "middle",
                },
            }]),
            Reason::contains("wrap side must be one of both_sides, left, right, largest, got:"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_side_unused",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "top_and_bottom",
                    "side": "left",
                },
            }]),
            Reason::contains("wrap top_and_bottom takes no side, got:"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_behind",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "none",
                },
            }]),
            Reason::contains("wrap none needs behind stated as true or false"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_behind_kind",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "none",
                    "behind": "yes",
                },
            }]),
            Reason::contains("behind must be true or false, got:"),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_distance",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "distance": { "left": -1 },
                },
            }]),
            Reason::contains(
                "text distance left must be a number of points between 0 and 14400, got:",
            ),
        ),
        docx_refusal_on(
            "add_image",
            "anchor_distance_shape",
            DOCX_EDIT,
            json!([{
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": "$in/picture.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "distance": "near",
                },
            }]),
            Reason::contains("distances must be an object naming left, right, top or bottom"),
        ),
        docx_refusal_on(
            "format_text",
            "font_theme",
            DOCX_EDIT,
            json!([{ "op": "format_text", "find": "Alpha", "font": "+mn-lt" }]),
            Reason::contains("a theme reference is not a font name"),
        ),
        // ── structural, page and section edits that succeed ─────────────────────────────────────
        docx_edit_on(
            "insert_table_row",
            "table_insert_row",
            DOCX_EDIT,
            json!([{ "op": "insert_table_row", "table": 1, "row": 1 }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header A",
                present: true,
            }],
        ),
        docx_edit_on(
            "delete_table_row",
            "table_delete_row",
            DOCX_EDIT,
            json!([{ "op": "delete_table_row", "table": 1, "row": 1 }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header A",
                present: false,
            }],
        ),
        docx_edit_on(
            "insert_table_column",
            "table_insert_column",
            DOCX_EDIT,
            json!([{ "op": "insert_table_column", "table": 1, "column": 1 }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Cell B",
                present: true,
            }],
        ),
        docx_edit_on(
            "delete_table_column",
            "table_delete_column",
            DOCX_EDIT,
            json!([{ "op": "delete_table_column", "table": 1, "column": 1 }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header A",
                present: false,
            }],
        ),
        docx_edit_on(
            "merge_table_cells",
            "table_merge",
            DOCX_EDIT,
            json!([{ "op": "merge_table_cells", "table": 1, "from": { "row": 1, "column": 1 }, "to": { "row": 1, "column": 2 } }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header B",
                present: true,
            }],
        ),
        docx_edit_on(
            "split_table_cell",
            "table_split",
            DOCX_EDIT,
            json!([
                { "op": "merge_table_cells", "table": 1, "from": { "row": 1, "column": 1 }, "to": { "row": 1, "column": 2 } },
                { "op": "split_table_cell", "table": 1, "row": 1, "column": 1 },
            ]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Header A",
                present: true,
            }],
        ),
        docx_edit_on(
            "page_setup",
            "page_setup",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "section": 1, "orientation": "landscape" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Alpha paragraph one",
                present: true,
            }],
        ),
        docx_edit_on(
            "section_break",
            "section_break",
            DOCX_EDIT,
            json!([{ "op": "section_break", "after": "Alpha paragraph one" }]),
            vec![Effect::Text {
                output: None,
                part: body,
                text: "Alpha paragraph one",
                present: true,
            }],
        ),
        // A top-level property the edit request does not apply is refused.
        declined(
            Family::Docx,
            "docx_edit",
            Some("replace_text"),
            inputs("replace_text", DOCX_EDIT),
            json!({
                "op": "docx_edit",
                "input": "$in/edit.docx",
                "edits": [{ "op": "replace_text", "find": "Alpha", "replace": "x" }],
                "output": "$out/edited.docx",
                "bogus": true,
            }),
            vec!["edited.docx"],
            Expect::Refused(Reason::contains("the edit request has no property bogus")),
        )
        .named("request_unknown_property"),
        docx_refusal_on(
            "page_setup",
            "margins_unknown_property",
            DOCX_EDIT,
            json!([{ "op": "page_setup", "margins": { "left": 1, "bogus": 2 } }]),
            Reason::contains("the margins has no property bogus"),
        ),
    ]
}

// ── xlsx_edit ─────────────────────────────────────────────────────────────────────────────────

/// A value with more digits than `0.00` shows, so the stored number and its format are told
/// apart; the digits are the case's own, not a mathematical constant.
#[expect(clippy::approx_constant)]
const XLSX_EDIT_NUMBER: f64 = 3.14159;

/// One workbook edit against `basic.xlsx` and whatever else the request names, written to
/// `$out/edited.xlsx`.
fn xlsx_edit(sub_operation: &'static str, edits: Value, effects: Vec<Effect>) -> Case {
    produced(
        Family::Xlsx,
        "xlsx_edit",
        Some(sub_operation),
        inputs(sub_operation, BASIC_XLSX),
        json!({
            "op": "xlsx_edit",
            "input": "$in/basic.xlsx",
            "edits": edits,
            "output": "$out/edited.xlsx",
        }),
        vec!["edited.xlsx"],
        effects,
    )
}

/// One workbook edit against `document`, named by `id` because its sub-operation already has a
/// case, and written to `$out/edited.xlsx` (or `.xlsm` for a macro-enabled input).
fn workbook_edit(
    sub_operation: &'static str,
    id: &'static str,
    document: Document,
    edits: Value,
    effects: Vec<Effect>,
) -> Case {
    let output = if document.name.ends_with(".xlsm") {
        "edited.xlsm"
    } else {
        "edited.xlsx"
    };
    produced(
        Family::Xlsx,
        "xlsx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        json!({
            "op": "xlsx_edit",
            "input": format!("$in/{}", document.name),
            "edits": edits,
            "output": format!("$out/{output}"),
        }),
        vec![output],
        effects,
    )
    .named(id)
}

/// One refused workbook edit: the request a `workbook_edit` would carry, with the reason the
/// engine must give.
fn workbook_refusal(
    sub_operation: &'static str,
    id: &'static str,
    document: Document,
    edits: Value,
    reason: Reason,
) -> Case {
    declined(
        Family::Xlsx,
        "xlsx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        json!({
            "op": "xlsx_edit",
            "input": format!("$in/{}", document.name),
            "edits": edits,
            "output": "$out/edited.xlsx",
        }),
        vec!["edited.xlsx"],
        Expect::Refused(reason),
    )
    .named(id)
}

fn xlsx_edit_cases() -> Vec<Case> {
    let long_target = format!("https://example.com/{}", "a".repeat(310));
    let nine_series = Value::Array((0..9).map(|_| json!({"values": [1]})).collect());
    let too_many_items = Value::Array((0..201).map(|index| json!(format!("v{index}"))).collect());
    vec![
        xlsx_edit(
            "set_cell",
            json!([{ "op": "set_cell", "sheet": "First", "cell": "C1", "value": "Set" }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "C1",
                value: Scalar::Text("Set"),
            }],
        ),
        xlsx_edit(
            "clear_cell",
            json!([{ "op": "clear_cell", "sheet": "First", "cell": "A2" }]),
            vec![Effect::CellAbsent {
                output: None,
                sheet: "First",
                cell: "A2",
            }],
        ),
        // The header row is already bold, so a range over it would be a change to nothing: the
        // data row is the range whose cells the call really re-formats. What the call writes is a
        // cell format for the range — one `<xf>` entry the workbook did not have — so the styles
        // part is what the effect reads; a cell's font id is an attribute of that entry, which the
        // cell-format effect resolves as a child element and so cannot read.
        xlsx_edit(
            "format_cells",
            json!([{ "op": "format_cells", "sheet": "First", "range": "A2:B2", "bold": true }]),
            vec![
                Effect::CellFormat {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    property: "b",
                    on: true,
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Alpha"),
                },
            ],
        ),
        // Row 2 is `A2 Alpha / B2 1`, so the insert moves that line down to row 3 and leaves an
        // empty row 2 behind.
        xlsx_edit(
            "insert_row",
            json!([{ "op": "insert_row", "sheet": "First", "row": 2 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A3",
                    value: Scalar::Text("Alpha"),
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                },
            ],
        ),
        // The delete takes row 2 (`Alpha`) and moves the line below it up into its place.
        xlsx_edit(
            "delete_row",
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Beta"),
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A3",
                },
            ],
        ),
        // A column is named by its letters, so the second one is `B`; the insert moves
        // `B1 Value` to `C1` and leaves the new column empty.
        xlsx_edit(
            "insert_column",
            json!([{ "op": "insert_column", "sheet": "First", "column": "B" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "C1",
                    value: Scalar::Text("Value"),
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "B1",
                },
            ],
        ),
        // Deleting column `B` takes `B2`'s value with it and leaves column `A` where it was.
        xlsx_edit(
            "delete_column",
            json!([{ "op": "delete_column", "sheet": "First", "column": "B" }]),
            vec![
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "B2",
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Alpha"),
                },
            ],
        ),
        xlsx_edit(
            "merge_cells",
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A7:B7" }]),
            vec![Effect::Merged {
                output: None,
                sheet: "First",
                range: "A7:B7",
                present: true,
            }],
        ),
        xlsx_edit(
            "unmerge_cells",
            json!([{ "op": "unmerge_cells", "sheet": "First", "range": "A5:B5" }]),
            vec![Effect::Merged {
                output: None,
                sheet: "First",
                range: "A5:B5",
                present: false,
            }],
        ),
        xlsx_edit(
            "add_sheet",
            json!([{ "op": "add_sheet", "name": "Third" }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["First", "Second", "Third"],
            }],
        ),
        xlsx_edit(
            "rename_sheet",
            json!([{ "op": "rename_sheet", "sheet": "Second", "name": "Renamed" }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["First", "Renamed"],
            }],
        ),
        xlsx_edit(
            "delete_sheet",
            json!([{ "op": "delete_sheet", "sheet": "Second" }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["First"],
            }],
        ),
        xlsx_edit(
            "move_sheet",
            json!([{ "op": "move_sheet", "sheet": "Second", "to": 1 }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["Second", "First"],
            }],
        ),
        xlsx_edit(
            "add_image",
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "D8",
                "image": "$in/picture.png",
                "width": 80,
                "height": 40,
            }]),
            vec![Effect::ImageParts {
                output: None,
                count: 1,
            }],
        ),
        // ── the deeper workbook surface ───────────────────────────────────────────────────────
        workbook_edit(
            "set_cell",
            "number",
            XLSX_EDIT,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "B4", "value": 42 }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "B4",
                value: Scalar::Number(42.0),
            }],
        ),
        workbook_edit(
            "set_cell",
            "boolean",
            XLSX_EDIT,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "C6", "value": true }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "C6",
                value: Scalar::Bool(true),
            }],
        ),
        workbook_edit(
            "set_cell",
            "formula",
            XLSX_EDIT,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "D2",
                "value": { "formula": "SUM(B2:B3)" },
            }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "D2",
                    value: Scalar::Formula("SUM(B2:B3)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "D2",
                    value: Scalar::Computed(3.0),
                },
            ],
        ),
        // A formula the engine cannot compute is written as the caller stated it, and the answer
        // names that the workbook asks for a recalculation.
        workbook_edit(
            "set_cell",
            "formula_uncomputed",
            XLSX_EDIT,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "D2",
                "value": { "formula": "CONVERT(1,2,3)" },
            }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "D2",
                value: Scalar::Formula("CONVERT(1,2,3)"),
            }],
        ),
        // A legacy array owns the rectangle the file declares, however wide it is: the refresh fills
        // the values the formula computes, writes `#N/A` into the surplus, and leaves the anchor's
        // own `ref` exactly as the file states it — so the formula reading the surplus cell answers
        // that error.
        workbook_edit(
            "set_cell",
            "computed_legacy_array_surplus",
            FORMULAS_DERIVED_XLSX,
            json!([{ "op": "set_cell", "sheet": "Array", "cell": "F1", "value": "Touched" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "F1",
                    value: Scalar::Text("Touched"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "O1",
                    value: Scalar::Formula("{7;8}"),
                },
                Effect::CellAttribute {
                    output: None,
                    sheet: "Array",
                    cell: "O1",
                    child: Some("f"),
                    attribute: "ref",
                    value: "O1:O3",
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "O2",
                    value: Scalar::Number(8.0),
                },
                Effect::CellAttribute {
                    output: None,
                    sheet: "Array",
                    cell: "O3",
                    child: None,
                    attribute: "t",
                    value: "e",
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "O3",
                    value: Scalar::Text("#N/A"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "P1",
                    value: Scalar::Formula("O3+1"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "P1",
                    value: Scalar::ComputedError("#N/A"),
                },
            ],
        ),
        // A dynamic array is marked by the cell metadata record its anchor names, and the refresh
        // neither drops that record nor leaves the file's wider claim in place: the anchor keeps its
        // `cm`, its `ref` states the range the result filled, and the cell the file claimed beyond
        // that range keeps the value the file states.
        workbook_edit(
            "set_cell",
            "computed_dynamic_marker_kept",
            FORMULAS_DERIVED_XLSX,
            json!([{ "op": "set_cell", "sheet": "Array", "cell": "F1", "value": "Touched" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "F1",
                    value: Scalar::Text("Touched"),
                },
                Effect::CellAttribute {
                    output: None,
                    sheet: "Array",
                    cell: "G1",
                    child: None,
                    attribute: "cm",
                    value: "1",
                },
                Effect::CellAttribute {
                    output: None,
                    sheet: "Array",
                    cell: "G1",
                    child: Some("f"),
                    attribute: "ref",
                    value: "G1:G2",
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "G1",
                    value: Scalar::Computed(1.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "G2",
                    value: Scalar::Number(2.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Array",
                    cell: "G3",
                    value: Scalar::Number(77.0),
                },
            ],
        ),
        workbook_edit(
            "set_cell",
            "number_format",
            XLSX_EDIT,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "B5",
                "value": XLSX_EDIT_NUMBER,
                "number_format": "0.00",
            }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B5",
                    value: Scalar::Number(XLSX_EDIT_NUMBER),
                },
                Effect::NumberFormat {
                    output: None,
                    sheet: "First",
                    cell: "B5",
                    code: "0.00",
                },
            ],
        ),
        workbook_edit(
            "set_cell",
            "chart_and_pivot_notes",
            XLSX_EDIT,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": "Changed" }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "A1",
                value: Scalar::Text("Changed"),
            }],
        ),
        workbook_edit(
            "clear_cell",
            "formula",
            XLSX_EDIT,
            json!([{ "op": "clear_cell", "sheet": "First", "cell": "B4" }]),
            vec![Effect::CellAbsent {
                output: None,
                sheet: "First",
                cell: "B4",
            }],
        ),
        workbook_edit(
            "format_cells",
            "number_format",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "range": "A2:B3",
                "number_format": "0.00",
            }]),
            vec![
                Effect::NumberFormat {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    code: "0.00",
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Alpha"),
                },
            ],
        ),
        workbook_edit(
            "format_cells",
            "column",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "column": "B",
                "width_chars": 20,
            }]),
            vec![Effect::ColumnWidth {
                output: None,
                sheet: "First",
                column: "B",
                width: 20.0,
            }],
        ),
        workbook_edit(
            "format_cells",
            "row",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "row": 2,
                "height_points": 30,
            }]),
            vec![Effect::RowHeight {
                output: None,
                sheet: "First",
                row: 2,
                height: 30.0,
            }],
        ),
        workbook_refusal(
            "format_cells",
            "column_range",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "range": "A:C",
                "bold": true,
            }]),
            // `A:C` splits into two ends, and `A` is not an A1 address, so the refusal is the
            // address sentence rather than the range-shape one.
            Reason::contains("must be an A1 address"),
        ),
        workbook_refusal(
            "format_cells",
            "too_many_cells",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "range": "A1:BZ1000",
                "bold": true,
            }]),
            Reason::contains("more than"),
        ),
        // A column shift over a self-closing empty cell: reading it as the start of the next
        // element would empty the row instead of moving what follows the deleted column.
        workbook_edit(
            "delete_column",
            "self_closing_cell",
            XLSX_SELF_CLOSING,
            json!([{ "op": "delete_column", "sheet": "First", "column": "A" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A1",
                    value: Scalar::Text("Keep"),
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                },
            ],
        ),
        // Two inserts in one call: the second must see the empty row the first wrote, not read it
        // as the start of the row beside it.
        workbook_edit(
            "insert_row",
            "two_in_one_call",
            XLSX_EDIT,
            json!([
                { "op": "insert_row", "sheet": "First", "row": 2 },
                { "op": "insert_row", "sheet": "First", "row": 2 },
            ]),
            vec![
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A3",
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A4",
                    value: Scalar::Text("Alpha"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A5",
                    value: Scalar::Text("Beta"),
                },
            ],
        ),
        // An insert undone by a delete: the sheet is what it was, first row included.
        workbook_edit(
            "insert_row",
            "then_delete",
            XLSX_EDIT,
            json!([
                { "op": "insert_row", "sheet": "First", "row": 1 },
                { "op": "delete_row", "sheet": "First", "row": 1 },
            ]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A1",
                    value: Scalar::Text("Title"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Alpha"),
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "formula_refreshed",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 3 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A4",
                    value: Scalar::Text("Beta"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B5",
                    value: Scalar::Formula("SUM(B2:B4)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B5",
                    value: Scalar::Computed(3.0),
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "First",
                    cell: "A3",
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "merge_moved",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 5 }]),
            vec![
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A6:B6",
                    present: true,
                },
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A5:B5",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "hyperlink_relationship_rewritten",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 2 }]),
            vec![
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/_rels/sheet1.xml.rels",
                    element: "Relationship",
                    index: 3,
                    attribute: "Target",
                    value: "xl/worksheets/#First!A3",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "hyperlink",
                    index: 2,
                    attribute: "ref",
                    value: "B11",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "sortState",
                    index: 0,
                    attribute: "ref",
                    value: "A3:B4",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "sqref",
                    index: 0,
                    text: "A3:A4",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "sqref",
                    index: 1,
                    text: "C3:C4",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "sqref",
                    index: 2,
                    text: "F3",
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/worksheets/sheet1.xml"),
                    text: "First!B3:B4",
                    present: true,
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "shared_drawing_shifted_once",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "Second", "row": 2 }]),
            vec![
                Effect::PartElementText {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    element: "row",
                    index: 0,
                    text: "10",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    element: "row",
                    index: 1,
                    text: "12",
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "shared_text_kept",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 3 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "D21",
                    value: Scalar::Formula("B2+B3"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "D23",
                    value: Scalar::Computed(5.0),
                },
            ],
        ),
        workbook_edit(
            "insert_row",
            "references_rewritten",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 3 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B5",
                    value: Scalar::Formula("SUM(B2:B4)"),
                },
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A6:B6",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart1.xml"),
                    text: "First!$B$2:$B$4",
                    present: true,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "table",
                    index: 0,
                    attribute: "ref",
                    value: "A2:B4",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    element: "row",
                    index: 0,
                    text: "10",
                },
            ],
        ),
        workbook_edit(
            "delete_row",
            "formula_refreshed",
            XLSX_EDIT,
            json!([{ "op": "delete_row", "sheet": "First", "row": 2 }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Beta"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B3",
                    value: Scalar::Formula("SUM(B2)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B3",
                    value: Scalar::Computed(2.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "C5",
                    value: Scalar::Formula("#REF!*2"),
                },
            ],
        ),
        workbook_edit(
            "insert_column",
            "merge_moved",
            XLSX_EDIT,
            json!([{ "op": "insert_column", "sheet": "First", "column": "B" }]),
            vec![
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A5:C5",
                    present: true,
                },
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A5:B5",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "delete_column",
            "formula_refreshed",
            XLSX_EDIT,
            json!([{ "op": "delete_column", "sheet": "First", "column": "A" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Number(1.0),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A4",
                    value: Scalar::Formula("SUM(A2:A3)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A4",
                    value: Scalar::Computed(3.0),
                },
                Effect::DefinedName {
                    output: None,
                    name: "Rate",
                    sheet: None,
                    text: "First!$A$1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "table",
                    index: 0,
                    attribute: "ref",
                    value: "A2:A3",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "tableColumns",
                    index: 0,
                    attribute: "count",
                    value: "1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "tableColumn",
                    index: 0,
                    attribute: "name",
                    value: "Value",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "calculatedColumnFormula",
                    index: 0,
                    text: "A2*2",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "hyperlink",
                    index: 0,
                    attribute: "location",
                    value: "#REF!",
                },
            ],
        ),
        workbook_edit(
            "merge_cells",
            "keeps_content",
            XLSX_EDIT,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A2:B2" }]),
            vec![
                Effect::Merged {
                    output: None,
                    sheet: "First",
                    range: "A2:B2",
                    present: true,
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Alpha"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B2",
                    value: Scalar::Number(1.0),
                },
            ],
        ),
        workbook_refusal(
            "merge_cells",
            "overlap",
            XLSX_EDIT,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A5:B6" }]),
            Reason::contains("overlaps A5:B5"),
        ),
        workbook_refusal(
            "merge_cells",
            "single_cell",
            XLSX_EDIT,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A9" }]),
            Reason::contains("needs at least two"),
        ),
        workbook_refusal(
            "merge_cells",
            "repeat",
            XLSX_EDIT,
            json!([
                { "op": "merge_cells", "sheet": "First", "range": "A9:B9" },
                { "op": "merge_cells", "sheet": "First", "range": "A9:B9" },
            ]),
            Reason::contains("already has"),
        ),
        workbook_refusal(
            "merge_cells",
            "unreadable",
            XLSX_BROKEN_MERGES,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A1:B1" }]),
            Reason::contains("the part xl/worksheets/sheet1.xml is not readable XML"),
        ),
        workbook_refusal(
            "merge_cells",
            "unreadable_ref",
            XLSX_BAD_MERGE_REF,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A1:B1" }]),
            Reason::contains("holds a merge whose range cannot be read"),
        ),
        workbook_refusal(
            "merge_cells",
            "unclosed_cell",
            XLSX_UNCLOSED_MERGE_CELL,
            json!([{ "op": "merge_cells", "sheet": "First", "range": "A1:B1" }]),
            Reason::contains("the part xl/worksheets/sheet1.xml is not readable XML"),
        ),
        workbook_refusal(
            "unmerge_cells",
            "not_merged",
            XLSX_EDIT,
            json!([{ "op": "unmerge_cells", "sheet": "First", "range": "C7:D7" }]),
            Reason::contains("is not a merge"),
        ),
        workbook_edit(
            "rename_sheet",
            "references_renamed",
            XLSX_EDIT,
            json!([{ "op": "rename_sheet", "sheet": "First", "name": "Start" }]),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Start", "Second", "Third"],
                },
                Effect::Cell {
                    output: None,
                    sheet: "Start",
                    cell: "C6",
                    value: Scalar::Formula("Start!B2*2"),
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart1.xml"),
                    text: "Start!$B$2:$B$3",
                    present: true,
                },
                Effect::DefinedName {
                    output: None,
                    name: "Rate",
                    sheet: None,
                    text: "Start!$B$1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "hyperlink",
                    index: 0,
                    attribute: "location",
                    value: "Start!A1",
                },
            ],
        ),
        workbook_edit(
            "delete_sheet",
            "parts_and_names",
            XLSX_EDIT,
            json!([{ "op": "delete_sheet", "sheet": "First" }]),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Second", "Third"],
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: true,
                },
                // The global name survives a sheet delete, and both scoped names move down with
                // the sheets they name: `Local` is scoped to `Second`, not to the deleted
                // `First`, so it stays with its sheet.
                Effect::DefinedNames {
                    output: None,
                    names: &[
                        "Rate",
                        "Local (sheet \"Second\")",
                        "ThirdName (sheet \"Third\")",
                    ],
                },
                Effect::DefinedName {
                    output: None,
                    name: "Rate",
                    sheet: None,
                    text: "#REF!",
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart1.xml"),
                    text: "#REF!",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    present: false,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "table",
                    index: 0,
                    attribute: "ref",
                    value: "#REF!",
                },
                Effect::PartElementText {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "calculatedColumnFormula",
                    index: 0,
                    text: "#REF!*2",
                },
            ],
        ),
        workbook_refusal(
            "delete_sheet",
            "only_sheet",
            XLSX_ONLY_SHEET,
            json!([{ "op": "delete_sheet", "sheet": "Only" }]),
            Reason::contains("only sheet"),
        ),
        // Deleting the sheet a scoped name belongs to drops that name and says so, while the
        // scoped name of another sheet survives and its own scope moves down with it.
        workbook_edit(
            "delete_sheet",
            "drops_scoped_names",
            XLSX_EDIT,
            json!([{ "op": "delete_sheet", "sheet": "Second" }]),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["First", "Third"],
                },
                Effect::DefinedNames {
                    output: None,
                    names: &[
                        "Rate",
                        "ThirdName (sheet \"Third\")",
                        "_xlnm.Print_Area (sheet \"First\")",
                    ],
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet2.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet3.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    present: true,
                },
            ],
        ),
        workbook_refusal(
            "delete_sheet",
            "last_visible",
            XLSX_ONE_VISIBLE,
            json!([{ "op": "delete_sheet", "sheet": "First" }]),
            Reason::contains("only visible sheet"),
        ),
        workbook_edit(
            "delete_sheet",
            "hidden_while_all_hidden",
            XLSX_ALL_HIDDEN,
            json!([{ "op": "delete_sheet", "sheet": "HiddenOne" }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["HiddenTwo"],
            }],
        ),
        workbook_edit(
            "move_sheet",
            "remaps",
            XLSX_EDIT,
            json!([{ "op": "move_sheet", "sheet": "Second", "to": 1 }]),
            vec![
                Effect::SheetNames {
                    output: None,
                    names: &["Second", "First", "Third"],
                },
                Effect::DefinedNames {
                    output: None,
                    names: &[
                        "Rate",
                        "Local (sheet \"Second\")",
                        "ThirdName (sheet \"Third\")",
                        "_xlnm.Print_Area (sheet \"First\")",
                    ],
                },
                // A move rewrites the sheet list, never a part name: the moved sheet keeps the
                // worksheet part it had.
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/sheet2.xml",
                    present: true,
                },
            ],
        ),
        workbook_refusal(
            "move_sheet",
            "same_position",
            XLSX_EDIT,
            json!([{ "op": "move_sheet", "sheet": "Second", "to": 2 }]),
            Reason::contains("already at position"),
        ),
        workbook_edit(
            "add_image",
            "existing_drawing",
            XLSX_EDIT,
            json!([{
                "op": "add_image",
                "sheet": "First",
                "cell": "E12",
                "image": "$in/picture.png",
                "width": 80,
                "height": 40,
            }]),
            vec![Effect::ImageParts {
                output: None,
                count: 2,
            }],
        ),
        workbook_edit(
            "add_sheet",
            "named",
            XLSX_EDIT,
            json!([{ "op": "add_sheet", "name": "Fourth" }]),
            vec![Effect::SheetNames {
                output: None,
                names: &["First", "Second", "Third", "Fourth"],
            }],
        ),
        workbook_edit(
            "set_cell",
            "macro_keeps_extension",
            XLSX_MACRO,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "B4", "value": 7 }]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "B4",
                value: Scalar::Number(7.0),
            }],
        ),
        workbook_refusal(
            "set_cell",
            "truncated_input",
            TRUNCATED_XLSX,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": 1 }]),
            // The sentence frames the ZIP library's message: the words are the engine's own, the
            // tail is whatever the library said, and the recorded value marks that tail as a
            // variable so another implementation's library may word it differently.
            Reason::template("truncated.xlsx is not a readable .xlsx package: {}"),
        ),
        // Every bound is counted in characters, the way the engine counts it: 7 000 three-byte
        // characters are 7 000 by that count and 21 000 in bytes, so a byte-counting port would
        // answer `got: 21000` where the engine says `got: 7000`.
        workbook_refusal(
            "set_cell",
            "text_counted_in_characters",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "B2",
                "value": 1,
                "number_format": "\u{6f22}".repeat(7000),
            }]),
            Reason::contains("a number format must be at most 200 characters, got: 7000"),
        ),
        // `rules.edit_text_max` and `rules.font_name_max` both count characters: 7 000
        // three-byte characters pass the first and fail the second, so the sentence names the font
        // bound, while a port counting bytes would refuse at the first with the text sentence.
        workbook_refusal(
            "format_cells",
            "text_counted_in_characters",
            BASIC_XLSX,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "range": "B2",
                "font": "\u{6f22}".repeat(7000),
            }]),
            Reason::contains("at most 31 characters, got: 7000"),
        ),
        // A self-closing empty cell beside one with text: a reader that lets the first swallow the
        // second deletes `B1` when it writes `A1`.
        workbook_edit(
            "set_cell",
            "self_closing_cell",
            XLSX_SELF_CLOSING,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": "Set" }]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A1",
                    value: Scalar::Text("Set"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "B1",
                    value: Scalar::Text("Keep"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "A2",
                    value: Scalar::Text("Second"),
                },
            ],
        ),
        workbook_refusal(
            "set_cell",
            "too_many_edits",
            XLSX_EDIT,
            Value::Array(
                (0..201)
                    .map(|index| {
                        json!({
                            "op": "set_cell",
                            "sheet": "First",
                            "cell": "A1",
                            "value": index,
                        })
                    })
                    .collect(),
            ),
            Reason::contains("at most"),
        ),
        // The value path does not count characters; the number-format path does, and it is the
        // one `rules.edit_text_max` bounds before anything is reserved.
        workbook_refusal(
            "set_cell",
            "text_too_long",
            XLSX_EDIT,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "D1",
                "value": 1,
                "number_format": "x".repeat(20_001),
            }]),
            Reason::contains("20000"),
        ),
        // A request naming a sheet the workbook does not have.
        workbook_refusal(
            "set_cell",
            "missing_sheet",
            XLSX_EDIT,
            json!([{ "op": "set_cell", "sheet": "Nope", "cell": "A1", "value": 1 }]),
            Reason::contains("there is no sheet named"),
        ),
        // A `set_cell` with no value: changing only the formatting is `format_cells`.
        workbook_refusal(
            "set_cell",
            "no_value",
            XLSX_EDIT,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1" }]),
            Reason::contains("set_cell needs a value"),
        ),
        // An object value that is not exactly a formula.
        workbook_refusal(
            "set_cell",
            "formula_shape",
            XLSX_EDIT,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "A1",
                "value": { "formula": "A1", "bold": true },
            }]),
            Reason::contains("an object value must be"),
        ),
        // A format naming two targets, one target too many.
        workbook_refusal(
            "format_cells",
            "two_targets",
            XLSX_EDIT,
            json!([{
                "op": "format_cells",
                "sheet": "First",
                "range": "A2:B2",
                "column": "B",
                "bold": true,
            }]),
            Reason::contains("names more than one target"),
        ),
        // A range target with nothing to apply.
        workbook_refusal(
            "format_cells",
            "no_property",
            XLSX_EDIT,
            json!([{ "op": "format_cells", "sheet": "First", "range": "A2:B2" }]),
            Reason::contains("names no property"),
        ),
        // A column target with no width, and one whose width is outside the rule.
        workbook_refusal(
            "format_cells",
            "column_no_width",
            XLSX_EDIT,
            json!([{ "op": "format_cells", "sheet": "First", "column": "B" }]),
            Reason::contains("names no width_chars"),
        ),
        workbook_refusal(
            "format_cells",
            "width_span",
            XLSX_EDIT,
            json!([{ "op": "format_cells", "sheet": "First", "column": "B", "width_chars": 300 }]),
            Reason::contains("width_chars must be"),
        ),
        // A row target with no height.
        workbook_refusal(
            "format_cells",
            "row_no_height",
            XLSX_EDIT,
            json!([{ "op": "format_cells", "sheet": "First", "row": 2 }]),
            Reason::contains("names no height_points"),
        ),
        // A name another sheet already holds, and a position past the sheet list.
        workbook_refusal(
            "add_sheet",
            "exists",
            XLSX_EDIT,
            json!([{ "op": "add_sheet", "name": "First" }]),
            Reason::contains("already exists"),
        ),
        workbook_refusal(
            "move_sheet",
            "no_position",
            XLSX_EDIT,
            json!([{ "op": "move_sheet", "sheet": "First", "to": 9 }]),
            Reason::contains("no position"),
        ),
        // An insert past the sheet's used range, and an unmerge on a sheet with no merges at all.
        workbook_refusal(
            "insert_row",
            "past_range",
            XLSX_EDIT,
            json!([{ "op": "insert_row", "sheet": "First", "row": 500 }]),
            Reason::contains("past the sheet's used range"),
        ),
        workbook_refusal(
            "unmerge_cells",
            "none",
            XLSX_ONLY_SHEET,
            json!([{ "op": "unmerge_cells", "sheet": "Only", "range": "A1:B1" }]),
            Reason::contains("it has none"),
        ),
        // A picture whose name claims PNG and whose bytes are not one.
        declined(
            Family::Xlsx,
            "xlsx_edit",
            Some("add_image"),
            vec![XLSX_EDIT, PICTURE_BROKEN_PNG],
            json!({
                "op": "xlsx_edit",
                "input": "$in/edit.xlsx",
                "edits": [{
                    "op": "add_image",
                    "sheet": "First",
                    "cell": "E12",
                    "image": "$in/broken.png",
                    "width": 80,
                    "height": 40,
                }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            Expect::Refused(Reason::contains("are not a whole PNG image")),
        )
        .named("broken_picture"),
        // The input is another family's package, though its name says nothing about it.
        workbook_refusal(
            "set_cell",
            "wrong_family",
            BASIC_DOCX,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": 1 }]),
            Reason::contains(
                "the input is really a .docx package, not the .xlsx one its name says \
                 — hint: use docx_edit to edit it",
            ),
        ),
        // A package that declares content types and no family part at all.
        workbook_refusal(
            "set_cell",
            "no_family_part",
            XLSX_NO_FAMILY,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": 1 }]),
            Reason::contains(
                "cannot edit no-family.xlsx: it holds no document, workbook or presentation \
                 part, so it is not a .xlsx package",
            ),
        ),
        // A package with no `[Content_Types].xml`, met by an edit that must declare a part in it.
        workbook_refusal(
            "add_sheet",
            "no_content_types",
            XLSX_NO_CONTENT_TYPES,
            json!([{ "op": "add_sheet", "name": "Third" }]),
            Reason::contains("cannot edit no-types.xlsx: it has no [Content_Types].xml part"),
        ),
        // The same package, met by a name the workbook already uses: the duplicate is refused
        // before the missing part is ever looked for, so the name is the sentence printed.
        workbook_refusal(
            "add_sheet",
            "duplicate_name_without_content_types",
            XLSX_NO_CONTENT_TYPES,
            json!([{ "op": "add_sheet", "name": "First" }]),
            Reason::contains("a sheet named \"First\" already exists"),
        ),
        // The same package, met by formatting rather than by a part being added: the styles path
        // asks for the content-type list before it declares the styles part, even one the
        // workbook already holds.
        workbook_refusal(
            "set_cell",
            "number_format_without_content_types",
            XLSX_NO_CONTENT_TYPES,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "A1",
                "value": 1,
                "number_format": "0.00",
            }]),
            Reason::contains("cannot edit no-types.xlsx: it has no [Content_Types].xml part"),
        ),
        // ── the reference carriers and defined names ───────────────────────────
        workbook_refusal(
            "delete_row",
            "cut_shared",
            XLSX_EDIT,
            json!([{ "op": "delete_row", "sheet": "First", "row": 21 }]),
            Reason::contains("would cut the shared or array formula"),
        ),
        workbook_edit(
            "delete_row",
            "table_gone",
            XLSX_EDIT,
            json!([
                { "op": "delete_row", "sheet": "First", "row": 3 },
                { "op": "delete_row", "sheet": "First", "row": 2 },
            ]),
            vec![Effect::PartAttribute {
                output: None,
                part: "xl/tables/table1.xml",
                element: "table",
                index: 0,
                attribute: "ref",
                value: "#REF!",
            }],
        ),
        workbook_edit(
            "delete_column",
            "rule_error",
            XLSX_EDIT,
            json!([{ "op": "delete_column", "sheet": "First", "column": "C" }]),
            vec![Effect::Text {
                output: None,
                part: Some("xl/worksheets/sheet1.xml"),
                text: "#REF!",
                present: true,
            }],
        ),
        workbook_edit(
            "delete_column",
            "table_column_removed",
            XLSX_EDIT,
            json!([{ "op": "delete_column", "sheet": "First", "column": "B" }]),
            vec![
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "table",
                    index: 0,
                    attribute: "ref",
                    value: "A2:A3",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "tableColumns",
                    index: 0,
                    attribute: "count",
                    value: "1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/tables/table1.xml",
                    element: "tableColumn",
                    index: 0,
                    attribute: "name",
                    value: "Alpha",
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart1.xml"),
                    text: "#REF!",
                    present: true,
                },
            ],
        ),
        workbook_edit(
            "delete_sheet",
            "name_scope_error",
            XLSX_EDIT,
            json!([
                {
                    "op": "define_name",
                    "name": "LocalFirst",
                    "sheet": "Second",
                    "reference": "First!$A$1",
                },
                { "op": "delete_sheet", "sheet": "First" },
            ]),
            vec![Effect::DefinedName {
                output: None,
                name: "LocalFirst",
                sheet: Some("Second"),
                text: "#REF!",
            }],
        ),
        workbook_edit(
            "insert_row",
            "three_dimensional_and_external",
            XLSX_EDIT,
            json!([
                { "op": "define_name", "name": "Span", "reference": "First:Third!$A$1" },
                {
                    "op": "define_name",
                    "name": "Ext",
                    "reference": "[Book.xlsx]First!$A$1",
                },
                { "op": "insert_row", "sheet": "First", "row": 2 },
            ]),
            vec![
                Effect::DefinedName {
                    output: None,
                    name: "Span",
                    sheet: None,
                    text: "First:Third!$A$1",
                },
                Effect::DefinedName {
                    output: None,
                    name: "Ext",
                    sheet: None,
                    text: "[Book.xlsx]First!$A$1",
                },
            ],
        ),
        workbook_edit(
            "delete_sheet",
            "other_sheet_formula",
            XLSX_EDIT,
            json!([
                {
                    "op": "set_cell",
                    "sheet": "Second",
                    "cell": "B2",
                    "value": { "formula": "=First!B2*2" },
                },
                { "op": "delete_sheet", "sheet": "First" },
            ]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "Second",
                    cell: "B2",
                    value: Scalar::Formula("#REF!*2"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Second",
                    cell: "B2",
                    value: Scalar::ComputedError("#REF!"),
                },
            ],
        ),
        workbook_edit(
            "delete_sheet",
            "other_sheet_scoped_name",
            XLSX_EDIT,
            json!([
                {
                    "op": "define_name",
                    "name": "LocalFirst",
                    "sheet": "First",
                    "reference": "First!$A$1",
                },
                {
                    "op": "set_cell",
                    "sheet": "Second",
                    "cell": "B2",
                    "value": { "formula": "=First!LocalFirst*2" },
                },
                { "op": "delete_sheet", "sheet": "First" },
            ]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "Second",
                    cell: "B2",
                    value: Scalar::Formula("#REF!*2"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "Second",
                    cell: "B2",
                    value: Scalar::ComputedError("#REF!"),
                },
            ],
        ),
        workbook_edit(
            "define_name",
            "create",
            XLSX_EDIT,
            json!([
                { "op": "define_name", "name": "Tax", "reference": "First!$B$2" },
                {
                    "op": "define_name",
                    "name": "LocalRate",
                    "sheet": "Second",
                    "reference": "Second!$A$1",
                },
            ]),
            vec![
                Effect::DefinedName {
                    output: None,
                    name: "Tax",
                    sheet: None,
                    text: "First!$B$2",
                },
                Effect::DefinedName {
                    output: None,
                    name: "LocalRate",
                    sheet: Some("Second"),
                    text: "Second!$A$1",
                },
            ],
        ),
        workbook_edit(
            "define_name",
            "shadow",
            XLSX_EDIT,
            json!([
                { "op": "define_name", "name": "Same", "reference": "First!$B$1" },
                {
                    "op": "define_name",
                    "name": "Same",
                    "sheet": "Second",
                    "reference": "Second!$A$1",
                },
            ]),
            vec![Effect::DefinedNames {
                output: None,
                names: &[
                    "Rate",
                    "Local (sheet \"Second\")",
                    "ThirdName (sheet \"Third\")",
                    "_xlnm.Print_Area (sheet \"First\")",
                    "Same",
                    "Same (sheet \"Second\")",
                ],
            }],
        ),
        workbook_refusal(
            "define_name",
            "bad_name",
            XLSX_EDIT,
            json!([{ "op": "define_name", "name": "A1", "reference": "First!$B$1" }]),
            Reason::contains("a defined name must start"),
        ),
        workbook_refusal(
            "define_name",
            "bad_reference",
            XLSX_EDIT,
            json!([{ "op": "define_name", "name": "Tax", "reference": "SUM(" }]),
            Reason::contains("reference must be formula text"),
        ),
        workbook_refusal(
            "define_name",
            "collision",
            XLSX_EDIT,
            json!([{ "op": "define_name", "name": "First", "reference": "First!$B$1" }]),
            Reason::contains("a defined name cannot be named \"First\""),
        ),
        workbook_refusal(
            "define_name",
            "missing_scope",
            XLSX_EDIT,
            json!([{
                "op": "define_name",
                "name": "Tax",
                "sheet": "Nope",
                "reference": "First!$B$1",
            }]),
            Reason::contains("there is no sheet named"),
        ),
        workbook_refusal(
            "rename_name",
            "missing",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Missing", "to": "Other" }]),
            Reason::contains("there is no defined name"),
        ),
        workbook_refusal(
            "rename_name",
            "missing_scoped",
            XLSX_EDIT,
            json!([{
                "op": "rename_name",
                "name": "Missing",
                "sheet": "Second",
                "to": "Other",
            }]),
            Reason::contains("on sheet \"Second\""),
        ),
        workbook_refusal(
            "rename_name",
            "missing_none",
            XLSX_ONLY_SHEET,
            json!([{ "op": "rename_name", "name": "Missing", "to": "Other" }]),
            Reason::contains("this workbook has none"),
        ),
        workbook_refusal(
            "rename_name",
            "function_collision",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "SUM" }]),
            Reason::contains("function name"),
        ),
        workbook_refusal(
            "rename_name",
            "sheet_collision",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "First" }]),
            Reason::contains("sheet name"),
        ),
        workbook_refusal(
            "rename_name",
            "column_collision",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "Alpha" }]),
            Reason::contains("structured-reference column"),
        ),
        workbook_refusal(
            "rename_name",
            "table_collision",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "Table1" }]),
            Reason::contains("table name"),
        ),
        workbook_refusal(
            "rename_name",
            "scope_collision",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "Local" }]),
            Reason::contains("another scope's name"),
        ),
        workbook_refusal(
            "rename_name",
            "same_scope_collision",
            XLSX_EDIT,
            json!([
                { "op": "define_name", "name": "Other", "reference": "First!$A$1" },
                { "op": "rename_name", "name": "Rate", "to": "Other" },
            ]),
            Reason::contains("same scope"),
        ),
        workbook_edit(
            "rename_name",
            "case_only",
            XLSX_EDIT,
            json!([{ "op": "rename_name", "name": "Rate", "to": "RATE" }]),
            vec![Effect::DefinedName {
                output: None,
                name: "RATE",
                sheet: None,
                text: "First!$B$1",
            }],
        ),
        workbook_refusal(
            "delete_name",
            "force_not_boolean",
            XLSX_EDIT,
            json!([{ "op": "delete_name", "name": "Rate", "force": "yes" }]),
            Reason::contains("force must be true or false"),
        ),
        workbook_edit(
            "rename_name",
            "propagates",
            XLSX_EDIT,
            json!([
                {
                    "op": "set_cell",
                    "sheet": "First",
                    "cell": "C7",
                    "value": { "formula": "=LEN(Rate)" },
                },
                { "op": "rename_name", "name": "Rate", "to": "Tax" },
            ]),
            vec![
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "C7",
                    value: Scalar::Formula("LEN(Tax)"),
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "C7",
                    value: Scalar::Computed(5.0),
                },
            ],
        ),
        workbook_edit(
            "rename_name",
            "propagates_three_dimensional",
            XLSX_EDIT,
            json!([
                {
                    "op": "set_cell",
                    "sheet": "First",
                    "cell": "C7",
                    "value": { "formula": "=SUM(First:Third!Rate)" },
                },
                { "op": "rename_name", "name": "Rate", "to": "Tax" },
            ]),
            vec![Effect::Cell {
                output: None,
                sheet: "First",
                cell: "C7",
                value: Scalar::Formula("SUM(First:Third!Tax)"),
            }],
        ),
        workbook_refusal(
            "delete_name",
            "in_use",
            XLSX_EDIT,
            json!([
                {
                    "op": "set_cell",
                    "sheet": "First",
                    "cell": "C7",
                    "value": { "formula": "=Rate" },
                },
                { "op": "delete_name", "name": "Rate" },
            ]),
            Reason::contains("used by"),
        ),
        workbook_refusal(
            "delete_name",
            "in_use_defined_name",
            XLSX_EDIT,
            json!([
                { "op": "define_name", "name": "Derived", "reference": "=Rate*2" },
                { "op": "delete_name", "name": "Rate" },
            ]),
            Reason::contains("the workbook's defined names"),
        ),
        workbook_edit(
            "delete_name",
            "forced",
            XLSX_EDIT,
            json!([
                {
                    "op": "set_cell",
                    "sheet": "First",
                    "cell": "C7",
                    "value": { "formula": "=Rate" },
                },
                { "op": "delete_name", "name": "Rate", "force": true },
            ]),
            vec![
                Effect::DefinedNames {
                    output: None,
                    names: &[
                        "Local (sheet \"Second\")",
                        "ThirdName (sheet \"Third\")",
                        "_xlnm.Print_Area (sheet \"First\")",
                    ],
                },
                Effect::Cell {
                    output: None,
                    sheet: "First",
                    cell: "C7",
                    value: Scalar::ComputedError("#NAME?"),
                },
            ],
        ),
        // ── page setup and print area ───────────────────────────────────────────────────────────
        workbook_edit(
            "set_print_area",
            "print_area",
            XLSX_EDIT,
            json!([{ "op": "set_print_area", "sheet": "First", "print_area": "A1:B2" }]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/workbook.xml",
                element: "definedName",
                count: 4,
            }],
        ),
        workbook_edit(
            "set_page_setup",
            "page_setup",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "paper_size": "A4", "orientation": "landscape" }]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "pageSetup",
                count: 1,
            }],
        ),
        workbook_refusal(
            "set_print_area",
            "print_area_shape",
            XLSX_EDIT,
            json!([{ "op": "set_print_area", "sheet": "First", "print_area": 42 }]),
            Reason::contains("print_area must be an A1:B2 range or a list of them"),
        ),
        workbook_refusal(
            "set_print_area",
            "print_area_empty",
            XLSX_EDIT,
            json!([{ "op": "set_print_area", "sheet": "First", "print_area": [] }]),
            Reason::contains("print_area must name at least one A1:B2 range, got:"),
        ),
        workbook_refusal(
            "set_print_area",
            "print_area_range",
            XLSX_EDIT,
            json!([{ "op": "set_print_area", "sheet": "First", "print_area": "First!not-a-range" }]),
            Reason::contains("print_area range must be an A1:B2 range on sheet \"First\", got:"),
        ),
        workbook_refusal(
            "set_print_area",
            "print_area_sheet",
            XLSX_EDIT,
            json!([{ "op": "set_print_area", "sheet": "First", "print_area": "Second!A1:B2" }]),
            Reason::contains("print_area must name cells on sheet \"First\", got:"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_fit",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "fit_to_width": 0 }]),
            Reason::contains(
                "fit_to_width and fit_to_height must be whole numbers between 1 and 32767, got:",
            ),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_fit_boolean",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "fit_to_page": "yes" }]),
            Reason::contains("fit_to_page must be true or false, got:"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_fit_combination",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "fit_to_width": 2, "fit_to_page": false }]),
            Reason::contains("fit_to_width and fit_to_height need fit_to_page on"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_margin",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "margins": { "left": -1 } }]),
            Reason::contains("left margin must be a number between 0 and 49 in, got:"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_margins_shape",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "margins": "narrow" }]),
            Reason::contains("margins must be an object naming sides"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_page_no_area",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "margins": { "left": 5, "right": 5 } }]),
            Reason::contains("the page size and margins leave no text area"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_page_orientation",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "orientation": "sideways" }]),
            Reason::contains("orientation must be portrait or landscape, got:"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_page_size",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "paper_size": "Ledger" }]),
            Reason::contains("unknown paper size"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_page_unit",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "margins": { "unit": "furlong" } }]),
            Reason::contains("margin unit must be one of pt, in, cm, mm, got:"),
        ),
        workbook_refusal(
            "set_page_setup",
            "sheet_scale",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "scale": 5 }]),
            Reason::contains("scale must be a whole percentage between 10 and 400, got:"),
        ),
        declined(
            Family::Xlsx,
            "xlsx_edit",
            Some("set_cell"),
            inputs("set_cell", XLSX_EDIT),
            json!({
                "op": "xlsx_edit",
                "input": "$in/edit.xlsx",
                "edits": [{ "op": "set_cell", "sheet": "First", "cell": "A1", "value": 1 }],
                "output": "$out/edited.xlsx",
                "bogus": true,
            }),
            vec!["edited.xlsx"],
            Expect::Refused(Reason::contains("the edit request has no property bogus")),
        )
        .named("request_unknown_property"),
        workbook_refusal(
            "set_page_setup",
            "margins_unknown_property",
            XLSX_EDIT,
            json!([{ "op": "set_page_setup", "sheet": "First", "margins": { "left": 1, "bogus": 2 } }]),
            Reason::contains("the margins has no property bogus"),
        ),
        xlsx_edit(
            "add_conditional_format",
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "comparison",
                "operator": "greaterThan",
                "operands": [1],
                "format": { "bold": true, "fill": "FFFF00" }
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "cfRule",
                    count: 1,
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/styles.xml",
                    element: "dxf",
                    count: 1,
                },
            ],
        ),
        xlsx_edit(
            "edit_conditional_format",
            json!([
                {
                    "op": "add_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "kind": "comparison",
                    "operator": "greaterThan",
                    "operands": [1]
                },
                {
                    "op": "edit_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "position": 1,
                    "kind": "comparison",
                    "operator": "lessThan",
                    "operands": [5]
                }
            ]),
            vec![Effect::PartAttribute {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "cfRule",
                index: 0,
                attribute: "operator",
                value: "lessThan",
            }],
        ),
        xlsx_edit(
            "remove_conditional_format",
            json!([
                {
                    "op": "add_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "kind": "duplicates"
                },
                {
                    "op": "remove_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "position": 1
                }
            ]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "cfRule",
                count: 0,
            }],
        ),
        xlsx_edit(
            "add_validation",
            json!([{
                "op": "add_validation",
                "sheet": "First",
                "range": "B2:B3",
                "type": "whole",
                "operator": "between",
                "operands": [1, 5],
                "allow_blank": true,
                "dropdown": false,
                "input_message": { "title": "Pick", "text": "one to five" },
                "alert": { "style": "stop", "title": "Bad", "message": "outside" }
            }]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "dataValidation",
                count: 1,
            }],
        ),
        xlsx_edit(
            "edit_validation",
            json!([
                {
                    "op": "add_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "type": "whole",
                    "operator": "between",
                    "operands": [1, 5]
                },
                {
                    "op": "edit_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "index": 1,
                    "type": "decimal",
                    "operator": "greaterThan",
                    "operands": [0]
                }
            ]),
            vec![Effect::PartAttribute {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "dataValidation",
                index: 0,
                attribute: "type",
                value: "decimal",
            }],
        ),
        xlsx_edit(
            "remove_validation",
            json!([
                {
                    "op": "add_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "type": "list",
                    "list": ["A", "B", "C"]
                },
                {
                    "op": "remove_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "index": 1
                }
            ]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "dataValidation",
                count: 0,
            }],
        ),
        xlsx_edit(
            "set_freeze",
            json!([{ "op": "set_freeze", "sheet": "First", "cell": "B2" }]),
            vec![
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "pane",
                    index: 0,
                    attribute: "state",
                    value: "frozen",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "pane",
                    index: 0,
                    attribute: "topLeftCell",
                    value: "B2",
                },
            ],
        ),
        xlsx_edit(
            "set_filter",
            json!([{
                "op": "set_filter",
                "sheet": "First",
                "range": "A1:B3",
                "criteria": [{ "column": "B", "values": ["1", "2"] }],
                "apply": true
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "autoFilter",
                    count: 1,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "autoFilter",
                    index: 0,
                    attribute: "ref",
                    value: "A1:B3",
                },
            ],
        ),
        xlsx_edit(
            "remove_filter",
            json!([
                { "op": "set_filter", "sheet": "First", "range": "A1:B3" },
                { "op": "remove_filter", "sheet": "First" }
            ]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "autoFilter",
                count: 0,
            }],
        ),
        xlsx_edit(
            "set_hidden",
            json!([{ "op": "set_hidden", "sheet": "First", "rows": [5], "columns": ["A"], "hidden": true }]),
            vec![
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "row",
                    index: 3,
                    attribute: "hidden",
                    value: "1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "col",
                    index: 0,
                    attribute: "hidden",
                    value: "1",
                },
            ],
        ),
        workbook_edit(
            "set_cell",
            "hyperlink",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "Site",
                "hyperlink": { "kind": "external", "target": "https://example.com", "tooltip": "Open" }
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/worksheets/sheet1.xml",
                    element: "hyperlink",
                    count: 1,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/_rels/sheet1.xml.rels",
                    present: true,
                },
            ],
        ),
        workbook_refusal(
            "set_cell",
            "protected",
            SHEET_FEATURES_XLSX,
            json!([{ "op": "set_cell", "sheet": "Protected", "cell": "A1", "value": 2 }]),
            Reason::contains("is protected and refuses content edits"),
        ),
        workbook_edit(
            "set_freeze",
            "protected_allowed",
            SHEET_FEATURES_XLSX,
            json!([{ "op": "set_freeze", "sheet": "Protected", "cell": "B2" }]),
            vec![Effect::PartAttribute {
                output: None,
                part: "xl/worksheets/sheet7.xml",
                element: "pane",
                index: 0,
                attribute: "state",
                value: "frozen",
            }],
        ),
        workbook_refusal(
            "remove_conditional_format",
            "conditional_position",
            BASIC_XLSX,
            json!([
                {
                    "op": "add_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "kind": "duplicates"
                },
                {
                    "op": "remove_conditional_format",
                    "sheet": "First",
                    "range": "B2:B3",
                    "position": 2
                }
            ]),
            Reason::contains("no conditional format rule 2 on B2:B3"),
        ),
        workbook_refusal(
            "remove_conditional_format",
            "conditional_position_shape",
            BASIC_XLSX,
            json!([{
                "op": "remove_conditional_format",
                "sheet": "First",
                "range": "B2:B3"
            }]),
            Reason::contains("position must be a whole number of at least 1, got: undefined"),
        ),
        workbook_refusal(
            "set_freeze",
            "foreign_sheet_root",
            XLSX_FOREIGN_SHEET_ROOT,
            json!([{ "op": "set_freeze", "sheet": "First", "cell": "B2" }]),
            Reason::contains(
                "the sheet part's <worksheet> root is missing or is not the root element",
            ),
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_kind",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "sideways"
            }]),
            Reason::contains("conditional format kind must be one of"),
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_operator",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "comparison",
                "operator": "near",
                "operands": [1]
            }]),
            Reason::contains("conditional format operator must be one of"),
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_criteria",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "comparison",
                "operator": "greaterThan",
                "operands": []
            }]),
            Reason::contains("the comparison conditional format needs"),
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_threshold",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "color_scale",
                "thresholds": [{ "type": "sideways" }, { "type": "max" }],
                "colors": ["FF0000", "00FF00"]
            }]),
            Reason::contains("a conditional format threshold must be one of"),
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_icon_set",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "icon_set",
                "icon_set": "3Starz",
                "thresholds": [
                    { "type": "percent", "value": 0 },
                    { "type": "percent", "value": 33 },
                    { "type": "percent", "value": 67 }
                ]
            }]),
            Reason::contains("icon set name must be one of"),
        ),
        workbook_edit(
            "add_conditional_format",
            "conditional_icon_set_extended",
            BASIC_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "First",
                "range": "B2:B3",
                "kind": "icon_set",
                "icon_set": "3Stars",
                "thresholds": [
                    { "type": "percent", "value": 0 },
                    { "type": "percent", "value": 33 },
                    { "type": "percent", "value": 67 }
                ]
            }]),
            vec![Effect::ElementCount {
                output: None,
                part: "xl/worksheets/sheet1.xml",
                element: "x14:iconSet",
                count: 1,
            }],
        ),
        workbook_refusal(
            "add_conditional_format",
            "conditional_limit",
            SHEET_BOUNDS_XLSX,
            json!([{
                "op": "add_conditional_format",
                "sheet": "Bounds",
                "range": "A1",
                "kind": "duplicates"
            }]),
            Reason::contains(
                "the sheet already states 1001 conditional format rule(s), at the 1000 one sheet may state",
            ),
        ),
        workbook_refusal(
            "remove_validation",
            "validation_index",
            BASIC_XLSX,
            json!([
                {
                    "op": "add_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "type": "whole",
                    "operator": "between",
                    "operands": [1, 5]
                },
                {
                    "op": "remove_validation",
                    "sheet": "First",
                    "range": "B2:B3",
                    "index": 2
                }
            ]),
            Reason::contains("no validation 2 on B2:B3"),
        ),
        workbook_refusal(
            "add_validation",
            "validation_type",
            BASIC_XLSX,
            json!([{
                "op": "add_validation",
                "sheet": "First",
                "range": "B2:B3",
                "type": "fancy"
            }]),
            Reason::contains("validation type must be one of"),
        ),
        workbook_refusal(
            "add_validation",
            "validation_operator",
            BASIC_XLSX,
            json!([{
                "op": "add_validation",
                "sheet": "First",
                "range": "B2:B3",
                "type": "whole",
                "operator": "near",
                "operands": [1]
            }]),
            Reason::contains("validation operator must be one of"),
        ),
        workbook_refusal(
            "add_validation",
            "validation_criteria",
            BASIC_XLSX,
            json!([{
                "op": "add_validation",
                "sheet": "First",
                "range": "B2:B3",
                "type": "list"
            }]),
            Reason::contains("a list validation needs"),
        ),
        workbook_refusal(
            "add_validation",
            "validation_limit",
            SHEET_BOUNDS_XLSX,
            json!([{
                "op": "add_validation",
                "sheet": "Bounds",
                "range": "A1",
                "type": "whole",
                "operator": "greaterThan",
                "operands": [0]
            }]),
            Reason::contains(
                "the sheet already states 1001 validation(s), at the 1000 one sheet may state",
            ),
        ),
        workbook_refusal(
            "set_hidden",
            "hidden_limit",
            SHEET_BOUNDS_XLSX,
            json!([{ "op": "set_hidden", "sheet": "Bounds", "rows": "1:1001", "hidden": true }]),
            Reason::contains("hiding 1001 rows passes the 1000 rows one edit may hide"),
        ),
        workbook_refusal(
            "set_hidden",
            "hidden_columns_limit",
            BASIC_XLSX,
            json!([{ "op": "set_hidden", "sheet": "First", "columns": "A:ALM", "hidden": true }]),
            Reason::contains("hiding 1001 columns passes the 1000 columns one edit may hide"),
        ),
        workbook_refusal(
            "set_hidden",
            "hide_all_rows",
            BASIC_XLSX,
            json!([{ "op": "set_hidden", "sheet": "First", "rows": "1:6", "hidden": true }]),
            Reason::contains("hiding these rows would leave every row of \"First\" hidden"),
        ),
        workbook_refusal(
            "set_hidden",
            "hidden_selection",
            BASIC_XLSX,
            json!([{ "op": "set_hidden", "sheet": "First", "hidden": true }]),
            Reason::contains("set_hidden needs rows or columns, got none"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_shape",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": "https://example.com"
            }]),
            Reason::contains("a hyperlink must be an object carrying kind and target"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_empty",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "external", "target": "" }
            }]),
            Reason::contains("a hyperlink target cannot be empty"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_control",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "external", "target": "https://exa\u{0001}mple.com" }
            }]),
            Reason::contains("a hyperlink target cannot carry a control character"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_external_slash",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "external", "target": "/tmp/site.html" }
            }]),
            Reason::contains(
                "an external hyperlink target cannot start with '/': that spelling is a file target",
            ),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_kind",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "ftp", "target": "example.com" }
            }]),
            Reason::contains("hyperlink kind must be external, file or location, got: ftp"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_long",
            BASIC_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "external", "target": long_target }
            }]),
            Reason::contains("a hyperlink target must be at most 300 characters"),
        ),
        workbook_refusal(
            "set_cell",
            "hyperlink_partial",
            SHEET_FEATURES_XLSX,
            json!([{
                "op": "set_cell",
                "sheet": "Rules",
                "cell": "F3",
                "value": "x",
                "hyperlink": { "kind": "external", "target": "https://example.com" }
            }]),
            Reason::contains("a hyperlink covering F3:G4 must name the whole range"),
        ),
        workbook_refusal(
            "set_cell",
            "range",
            BASIC_XLSX,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "A1:B2", "value": "x" }]),
            Reason::contains("set_cell names one cell; a range needs a hyperlink, got: A1:B2"),
        ),
        workbook_edit(
            "clear_cell",
            "hyperlink_split",
            SHEET_FEATURES_XLSX,
            json!([{ "op": "clear_cell", "sheet": "Rules", "cell": "F3" }]),
            vec![Effect::CellAbsent {
                output: None,
                sheet: "Rules",
                cell: "F3",
            }],
        ),
        workbook_refusal(
            "set_filter",
            "filter_shape",
            BASIC_XLSX,
            json!([{ "op": "set_filter", "sheet": "First" }]),
            Reason::contains("a filter needs a range or a table"),
        ),
        workbook_refusal(
            "set_filter",
            "filter_table_missing",
            BASIC_XLSX,
            json!([{ "op": "set_filter", "sheet": "First", "table": "Nope", "range": "A1:B3" }]),
            Reason::contains("no table on"),
        ),
        workbook_refusal(
            "set_filter",
            "filter_table_range",
            SHEET_FEATURES_XLSX,
            json!([{ "op": "set_filter", "sheet": "TableFilter", "table": "Table1", "range": "A1:B2" }]),
            Reason::contains("has the range"),
        ),
        workbook_refusal(
            "set_filter",
            "filter_column_outside",
            BASIC_XLSX,
            json!([{
                "op": "set_filter",
                "sheet": "First",
                "range": "A1:B3",
                "criteria": [{ "column": "Z", "values": ["a"] }]
            }]),
            Reason::contains("filter column Z is outside the range A1:B3"),
        ),
        workbook_refusal(
            "set_filter",
            "filter_criteria",
            BASIC_XLSX,
            json!([{
                "op": "set_filter",
                "sheet": "First",
                "range": "A1:B3",
                "criteria": [{ "column": "B", "bogus": 1 }]
            }]),
            Reason::contains("a filter criterion must be a value list"),
        ),
        workbook_refusal(
            "set_filter",
            "filter_duplicate_column",
            BASIC_XLSX,
            json!([{
                "op": "set_filter",
                "sheet": "First",
                "range": "A1:B3",
                "criteria": [
                    { "column": "A", "values": ["a"] },
                    { "column": "A", "values": ["b"] }
                ]
            }]),
            Reason::contains("filter column A appears more than once in the range A1:B3"),
        ),
        workbook_refusal(
            "set_freeze",
            "freeze_shape",
            BASIC_XLSX,
            json!([{ "op": "set_freeze", "sheet": "First" }]),
            Reason::contains("a freeze needs a cell, rows and columns, or split offsets"),
        ),
        workbook_edit(
            "insert_row",
            "split_pane",
            SHEET_FEATURES_XLSX,
            json!([{ "op": "insert_row", "sheet": "Split", "row": 1 }]),
            vec![Effect::Cell {
                output: None,
                sheet: "Split",
                cell: "A2",
                value: Scalar::Number(1.0),
            }],
        ),
        // ── charts ───────────────────────────────────────────────────────────────────────────
        xlsx_edit(
            "add_chart",
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "cell": "D2",
                "kind": "column",
                "title": "Sales",
                "legend": true,
                "range": "A1:B3",
                "header_row": true,
                "header_column": true,
            }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Sales"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: true,
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "tx",
                    formula: "First!$B$1",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "First!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "First!$B$2:$B$3",
                },
            ],
        ),
        xlsx_edit(
            "add_chart",
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "title": "Sales",
                "legend": false,
                "categories": ["Jan", "Feb"],
                "series": [
                    { "name": "Revenue", "values": [10, 20] },
                    { "name": "Cost", "values": [5, 15] }
                ],
            }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Sales"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: false,
                },
            ],
        )
        .named("explicit"),
        workbook_edit(
            "add_chart",
            "charts_edit",
            CHARTS_EDIT_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "Data",
                "cell": "B8",
                "kind": "column",
                "title": "Added",
                "name": "Added",
                "range": "A1:C4",
                "header_row": true,
                "header_column": true,
            }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    title: Some("Added"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    present: true,
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    series: 0,
                    role: "cat",
                    formula: "Data!$A$2:$A$4",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    series: 0,
                    role: "val",
                    formula: "Data!$B$2:$B$4",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart6.xml",
                    series: 1,
                    role: "val",
                    formula: "Data!$C$2:$C$4",
                },
            ],
        ),
        workbook_edit(
            "edit_chart",
            "range",
            CHARTS_EDIT_XLSX,
            json!([{
                "op": "edit_chart",
                "sheet": "Data",
                "chart": "Stacked",
                "range": "A1:C4",
                "header_row": true,
                "header_column": true,
            }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("stacked"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Stacked"),
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "Data!$A$2:$A$4",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "Data!$B$2:$B$4",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    series: 1,
                    role: "val",
                    formula: "Data!$C$2:$C$4",
                },
            ],
        ),
        workbook_edit(
            "edit_chart",
            "title_legend",
            CHARTS_EDIT_XLSX,
            json!([{
                "op": "edit_chart",
                "sheet": "Data",
                "chart": "Scatter",
                "title": "Trend",
                "legend": true,
            }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    kind: "scatter",
                    grouping: None,
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    title: Some("Trend"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    present: true,
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    series: 0,
                    role: "xVal",
                    formula: "Data!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    series: 0,
                    role: "yVal",
                    formula: "Data!$B$2:$B$3",
                },
            ],
        ),
        workbook_edit(
            "edit_chart",
            "kind",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "edit_chart", "sheet": "Data", "chart": "Stacked", "kind": "line" }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "line",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Stacked"),
                },
            ],
        ),
        workbook_edit(
            "edit_chart",
            "unresolved_reference",
            CHART_UNRESOLVED_XLSX,
            json!([{
                "op": "edit_chart",
                "sheet": "Data",
                "chart": "Defined",
                "kind": "line",
            }]),
            vec![Effect::ChartKind {
                output: None,
                part: "xl/charts/chart1.xml",
                kind: "line",
                grouping: Some("clustered"),
            }],
        ),
        workbook_edit(
            "edit_chart",
            "kind_bubble",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "edit_chart", "sheet": "Data", "chart": "Bubbles", "kind": "column" }]),
            vec![Effect::ChartKind {
                output: None,
                part: "xl/charts/chart3.xml",
                kind: "column",
                grouping: Some("clustered"),
            }],
        ),
        workbook_edit(
            "edit_chart",
            "kind_pie",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "edit_chart", "sheet": "Data", "chart": "Stacked", "kind": "pie" }]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "pie",
                    grouping: None,
                },
                Effect::ChartTitle {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    title: Some("Stacked"),
                },
            ],
        ),
        workbook_edit(
            "remove_chart",
            "broken",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "remove_chart", "sheet": "Data", "chart": "Broken" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart5.xml",
                    present: false,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/drawings/_rels/drawing1.xml.rels",
                    kind: "chart",
                    target: "xl/charts/chart5.xml",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "edit_chart",
            "hostile_namespace_title",
            CHART_MALFORMED_XLSX,
            json!([{
                "op": "edit_chart",
                "sheet": "Data",
                "chart": "Hostile",
                "title": "Renamed",
            }]),
            vec![
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart2.xml"),
                    text: "Renamed",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart2.xml"),
                    text: "Foreign",
                    present: true,
                },
                Effect::Text {
                    output: None,
                    part: Some("xl/charts/chart2.xml"),
                    text: "Old",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "remove_chart",
            "overlap_spans",
            CHART_MALFORMED_XLSX,
            json!([{ "op": "remove_chart", "sheet": "Data", "chart": 1 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: false,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/drawings/_rels/drawing1.xml.rels",
                    kind: "chart",
                    target: "xl/charts/chart1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    present: true,
                },
            ],
        ),
        workbook_edit(
            "remove_chart",
            "local_namespace_number",
            CHART_NAMED_XLSX,
            json!([{ "op": "remove_chart", "sheet": "Data", "chart": 2 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chartEx1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    present: true,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/drawings/_rels/drawing1.xml.rels",
                    kind: "/chartEx",
                    target: "xl/charts/chartEx1.xml",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "remove_chart",
            "shared_mirror",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "remove_chart", "sheet": "Mirror", "chart": 1 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/drawings/drawing2.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/worksheets/_rels/sheet2.xml.rels",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "remove_chart",
            "shared",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "remove_chart", "sheet": "Data", "chart": "Stacked" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: true,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/drawings/_rels/drawing1.xml.rels",
                    kind: "chart",
                    target: "xl/charts/chart1.xml",
                    present: false,
                },
                Effect::ChartKind {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("stacked"),
                },
            ],
        ),
        workbook_edit(
            "set_cell",
            "chart_note",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "set_cell", "sheet": "Data", "cell": "F1", "value": "Updated" }]),
            vec![Effect::Cell {
                output: None,
                sheet: "Data",
                cell: "F1",
                value: Scalar::Text("Updated"),
            }],
        ),
        // ── pivots ───────────────────────────────────────────────────────────────────────────
        workbook_edit(
            "add_pivot",
            "summary",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Data",
                "cell": "A7",
                "name": "Summary",
                "source": "A1:C5",
                "rows": ["Category"],
                "columns": ["Region"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }]),
            vec![
                Effect::PivotTable {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    name: "Summary",
                    location: "A7:D12",
                },
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition2.xml",
                    source: "Data!A1:C5",
                    record_count: 4,
                    fields: 3,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords2.xml",
                    count: 4,
                    first: &["Alpha", "East", "10"],
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/pivotTables/_rels/pivotTable2.xml.rels",
                    kind: "pivotCacheDefinition",
                    target: "xl/pivotCache/pivotCacheDefinition2.xml",
                    present: true,
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "shrink",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": [],
                "columns": [],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }]),
            vec![
                Effect::PivotTable {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    name: "SalesPivot",
                    location: "A3:A4",
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Report",
                    cell: "B5",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_source",
            PIVOT_EDIT_XLSX,
            json!([
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [{ "field": "Sales", "aggregation": "sum" }],
                },
                { "op": "insert_column", "sheet": "Data", "column": "B" },
            ]),
            vec![Effect::PivotCache {
                output: None,
                part: "xl/pivotCache/pivotCacheDefinition1.xml",
                source: "Data!A1:D5",
                record_count: 4,
                fields: 4,
            }],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_source_editable",
            PIVOT_EDIT_XLSX,
            json!([
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [{ "field": "Sales", "aggregation": "sum" }],
                },
                { "op": "insert_column", "sheet": "Data", "column": "B" },
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [{ "field": "Sales", "aggregation": "sum" }],
                },
            ]),
            vec![Effect::PivotCache {
                output: None,
                part: "xl/pivotCache/pivotCacheDefinition1.xml",
                source: "Data!A1:D5",
                record_count: 4,
                fields: 4,
            }],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_source_delete",
            PIVOT_EDIT_XLSX,
            json!([
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [{ "field": "Sales", "aggregation": "sum" }],
                },
                { "op": "delete_column", "sheet": "Data", "column": "B" },
            ]),
            vec![Effect::PivotCache {
                output: None,
                part: "xl/pivotCache/pivotCacheDefinition1.xml",
                source: "Data!A1:B5",
                record_count: 4,
                fields: 2,
            }],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_base_field",
            PIVOT_SHIFT_XLSX,
            json!([{ "op": "insert_column", "sheet": "Data", "column": "B" }]),
            vec![
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    source: "Data!A1:E5",
                    record_count: 4,
                    fields: 5,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    count: 4,
                    first: &["Alpha", "", "East", "Q1", "10"],
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    element: "cacheFields",
                    index: 0,
                    attribute: "count",
                    value: "5",
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "pivotField",
                    count: 5,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "fld",
                    value: "4",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "baseField",
                    value: "2",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "baseItem",
                    value: "1",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 1,
                    attribute: "fld",
                    value: "4",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 1,
                    attribute: "baseField",
                    value: "18446744073709551615",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 2,
                    attribute: "fld",
                    value: "18446744073709551615",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "pageField",
                    index: 0,
                    attribute: "fld",
                    value: "2",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "field",
                    index: 1,
                    attribute: "x",
                    value: "3",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pageField",
                    index: 0,
                    attribute: "fld",
                    value: "2",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "cleared_filter",
            PIVOT_SHIFT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "ClearPivot",
                "rows": ["Region"],
                "columns": ["Category"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
                "filters": ["Region"],
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "item",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "items",
                    count: 0,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pivotField",
                    index: 1,
                    attribute: "axis",
                    value: "axisRow",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pageField",
                    index: 0,
                    attribute: "fld",
                    value: "1",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "cleared_filter_axis",
            PIVOT_SHIFT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "ClearPivot",
                "rows": ["Region"],
                "columns": ["Category"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "item",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "items",
                    count: 0,
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pageField",
                    count: 0,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pivotField",
                    index: 0,
                    attribute: "axis",
                    value: "axisCol",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pivotField",
                    index: 1,
                    attribute: "axis",
                    value: "axisRow",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "field_count_mismatch",
            PIVOTS_XLSX,
            json!([{ "op": "insert_column", "sheet": "Data", "column": "B" }]),
            vec![
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition2.xml",
                    source: "Data!A1:E5",
                    record_count: 4,
                    fields: 3,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition2.xml",
                    element: "cacheFields",
                    index: 0,
                    attribute: "count",
                    value: "3",
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords2.xml",
                    count: 4,
                    first: &["Alpha", "East", "10"],
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "pageField",
                    index: 0,
                    attribute: "fld",
                    value: "0",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "fld",
                    value: "2",
                },
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    source: "Data!A1:D5",
                    record_count: 4,
                    fields: 4,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    count: 4,
                    first: &["Alpha", "", "East", "10"],
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "fld",
                    value: "3",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_base_field_removed",
            PIVOT_SHIFT_XLSX,
            json!([{ "op": "delete_column", "sheet": "Data", "column": "B" }]),
            vec![
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    source: "Data!A1:C5",
                    record_count: 4,
                    fields: 3,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    count: 4,
                    first: &["Alpha", "Q1", "10"],
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    element: "cacheFields",
                    index: 0,
                    attribute: "count",
                    value: "3",
                },
                Effect::ElementCount {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "pivotField",
                    count: 3,
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "fld",
                    value: "2",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "baseField",
                    value: "0",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 0,
                    attribute: "baseItem",
                    value: "0",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 1,
                    attribute: "fld",
                    value: "2",
                },
                Effect::PartAttribute {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    element: "dataField",
                    index: 1,
                    attribute: "baseField",
                    value: "18446744073709551615",
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_rows_insert",
            PIVOT_SHIFT_XLSX,
            json!([{ "op": "insert_row", "sheet": "Data", "row": 2 }]),
            vec![
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    source: "Data!A1:D6",
                    record_count: 5,
                    fields: 4,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    count: 5,
                    first: &["", "", "", ""],
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "shifted_rows_delete",
            PIVOT_SHIFT_XLSX,
            json!([{ "op": "delete_row", "sheet": "Data", "row": 2 }]),
            vec![
                Effect::PivotCache {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    source: "Data!A1:D4",
                    record_count: 3,
                    fields: 4,
                },
                Effect::PivotRecords {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    count: 3,
                    first: &["Beta", "West", "Q1", "20"],
                },
            ],
        ),
        workbook_edit(
            "edit_pivot",
            "recomputed",
            PIVOT_EDIT_XLSX,
            json!([
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [{ "field": "Sales", "aggregation": "sum" }],
                },
                { "op": "set_cell", "sheet": "Data", "cell": "C3", "value": 99 },
            ]),
            vec![Effect::Cell {
                output: None,
                sheet: "Report",
                cell: "C6",
                value: Scalar::Number(99.0),
            }],
        ),
        workbook_edit(
            "remove_pivot",
            "normal",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "remove_pivot", "sheet": "Report", "pivot": "SalesPivot" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotCache/pivotCacheRecords1.xml",
                    present: false,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/worksheets/_rels/sheet2.xml.rels",
                    kind: "pivotTable",
                    target: "xl/pivotTables/pivotTable1.xml",
                    present: false,
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Report",
                    cell: "A4",
                },
            ],
        ),
        workbook_edit(
            "remove_pivot",
            "unnamed_part",
            PIVOTS_XLSX,
            json!([{ "op": "remove_pivot", "sheet": "Report", "pivot": "pivotTable6" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable6.xml",
                    present: false,
                },
                Effect::Relationship {
                    output: None,
                    part: "xl/worksheets/_rels/sheet2.xml.rels",
                    kind: "pivotTable",
                    target: "xl/pivotTables/pivotTable6.xml",
                    present: false,
                },
            ],
        ),
        workbook_edit(
            "remove_pivot",
            "shared",
            PIVOTS_SHARED_XLSX,
            json!([{ "op": "remove_pivot", "sheet": "Report", "pivot": "Left" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotCache/pivotCacheDefinition1.xml",
                    present: true,
                },
                Effect::PivotTable {
                    output: None,
                    part: "xl/pivotTables/pivotTable2.xml",
                    name: "Right",
                    location: "G3:H7",
                },
            ],
        ),
        workbook_edit(
            "set_cell",
            "pivot_note",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "set_cell", "sheet": "Data", "cell": "E1", "value": "Updated" }]),
            vec![Effect::Cell {
                output: None,
                sheet: "Data",
                cell: "E1",
                value: Scalar::Text("Updated"),
            }],
        ),
        workbook_edit(
            "delete_sheet",
            "pivot_source",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "delete_sheet", "sheet": "Data" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/pivotTables/pivotTable1.xml",
                    present: false,
                },
                Effect::CellAbsent {
                    output: None,
                    sheet: "Report",
                    cell: "A4",
                },
            ],
        ),
        workbook_edit(
            "delete_sheet",
            "pivot_sheet",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "delete_sheet", "sheet": "Report" }]),
            vec![Effect::PartPresent {
                output: None,
                part: "xl/pivotTables/pivotTable1.xml",
                present: false,
            }],
        ),
        workbook_edit(
            "delete_sheet",
            "chart_sheet",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "delete_sheet", "sheet": "Data" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "xl/drawings/drawing1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart2.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "xl/charts/chart1.xml",
                    present: true,
                },
            ],
        ),
        // ── chart refusals ───────────────────────────────────────────────────────────────────
        workbook_refusal(
            "add_chart",
            "kind_missing",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("a chart needs a kind: the kinds are"),
        ),
        workbook_refusal(
            "add_chart",
            "kind_unknown",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": 5,
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("unknown chart kind"),
        ),
        workbook_refusal(
            "add_chart",
            "kind_out_of_scope",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "pie3d",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains(
                "is refused because it is a 3-D, stock, surface, pie-of-pie or extended kind",
            ),
        ),
        workbook_refusal(
            "add_chart",
            "kind_refused_unknown",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "bogus",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("is refused because the engine does not know it"),
        ),
        workbook_refusal(
            "add_chart",
            "grouping_unknown",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "grouping": "bogus",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("unknown chart grouping"),
        ),
        workbook_refusal(
            "add_chart",
            "grouping_refused",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "pie",
                "grouping": "stacked",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("does not take a grouping"),
        ),
        workbook_refusal(
            "edit_chart",
            "existing_kind",
            CHARTS_EDIT_XLSX,
            json!([{
                "op": "edit_chart",
                "sheet": "Data",
                "chart": "Legacy 3D",
                "kind": "line",
            }]),
            Reason::contains("which the engine cannot change"),
        ),
        workbook_refusal(
            "add_chart",
            "series_one",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "pie",
                "categories": ["Jan", "Feb"],
                "series": [{ "values": [1, 2] }, { "values": [3, 4] }],
            }]),
            Reason::contains("a pie chart takes one series, got 2"),
        ),
        workbook_refusal(
            "add_chart",
            "series_none",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan"],
                "series": [],
            }]),
            Reason::contains("a column chart needs at least one series"),
        ),
        workbook_refusal(
            "add_chart",
            "series_count",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan"],
                "series": nine_series,
            }]),
            Reason::contains("more than the 8 one chart may hold"),
        ),
        workbook_refusal(
            "add_chart",
            "points_count",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "range": "A1:B27",
                "header_row": true,
            }]),
            Reason::contains("more than the 25 one series may hold"),
        ),
        workbook_refusal(
            "add_chart",
            "parts_count",
            MANY_CHARTS_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "Data",
                "kind": "column",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("more than the 64 one package may hold"),
        ),
        workbook_refusal(
            "add_chart",
            "side_span",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "width": 0,
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("a chart's width and height must be"),
        ),
        workbook_refusal(
            "add_chart",
            "series_list",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan"],
                "series": "x",
            }]),
            Reason::contains("a chart's series must be a list"),
        ),
        workbook_refusal(
            "add_chart",
            "series_object",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan"],
                "series": [5],
            }]),
            Reason::contains("a chart's series 1 must be an object"),
        ),
        workbook_refusal(
            "add_chart",
            "role_missing",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "scatter",
                "series": [{ "values": [1, 2] }],
            }]),
            Reason::contains("states no x values"),
        ),
        workbook_refusal(
            "add_chart",
            "role_unexpected",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan"],
                "series": [{ "values": [1], "x": [2] }],
            }]),
            Reason::contains("which a column chart does not take"),
        ),
        workbook_refusal(
            "add_chart",
            "values_and_y",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "scatter",
                "series": [{ "values": [1], "y": [2], "x": [3] }],
            }]),
            Reason::contains("series 1 states both values and y"),
        ),
        workbook_refusal(
            "add_chart",
            "series_no_numeric",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "scatter",
                "series": [{ "x": ["a"], "values": ["b"] }],
            }]),
            Reason::contains("the scatter chart's series 1 holds no numeric values"),
        ),
        workbook_refusal(
            "add_chart",
            "series_length",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "categories": ["Jan", "Feb"],
                "series": [{ "values": [1, 2, 3] }],
            }]),
            Reason::contains("series 1: values has 3 points, while categories has 2"),
        ),
        workbook_refusal(
            "add_chart",
            "data_missing",
            BASIC_XLSX,
            json!([{ "op": "add_chart", "sheet": "First", "kind": "column" }]),
            Reason::contains("a chart needs a range or series and categories"),
        ),
        workbook_refusal(
            "add_chart",
            "data_both",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "range": "A1:B3",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("a chart is created from a range or from series, not both"),
        ),
        workbook_refusal(
            "add_chart",
            "range_empty",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "range": "A1:B1",
                "header_row": true,
            }]),
            Reason::contains("holds no data"),
        ),
        workbook_refusal(
            "add_chart",
            "range_bubble",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "bubble",
                "range": "A1:C3",
            }]),
            Reason::contains("needs two value columns per series after the categories"),
        ),
        workbook_refusal(
            "edit_chart",
            "missing",
            BASIC_XLSX,
            json!([{ "op": "edit_chart", "sheet": "First", "chart": 9, "title": "x" }]),
            Reason::contains("there is no chart #9 on sheet \"First\""),
        ),
        workbook_refusal(
            "add_chart",
            "name_duplicate",
            CHARTS_EDIT_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "Data",
                "kind": "column",
                "name": "Stacked",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("already exists in this document"),
        ),
        workbook_refusal(
            "add_chart",
            "name_empty",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "name": "",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("a chart name must not be empty"),
        ),
        workbook_refusal(
            "edit_chart",
            "whole_sheet",
            CHART_SHEET_XLSX,
            json!([{ "op": "edit_chart", "sheet": "Chart1", "chart": 1, "title": "x" }]),
            Reason::contains("is the chart sheet \"Chart1\""),
        ),
        workbook_refusal(
            "add_chart",
            "chart_sheet",
            CHART_SHEET_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "Chart1",
                "kind": "column",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("is a chart sheet, and this tool edits worksheets only"),
        ),
        workbook_refusal(
            "edit_chart",
            "unreadable",
            CHARTS_EDIT_XLSX,
            json!([{ "op": "edit_chart", "sheet": "Data", "chart": "Broken", "title": "x" }]),
            Reason::contains("cannot be read as a chart"),
        ),
        workbook_refusal(
            "add_chart",
            "headers_boolean",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "range": "A1:B3",
                "header_row": "yes",
            }]),
            Reason::contains("header_row and header_column must be true or false"),
        ),
        workbook_refusal(
            "add_chart",
            "legend_boolean",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "legend": "yes",
                "categories": ["Jan"],
                "series": [{ "values": [1] }],
            }]),
            Reason::contains("legend must be true or false"),
        ),
        workbook_refusal(
            "add_chart",
            "source_shape",
            BASIC_XLSX,
            json!([{
                "op": "add_chart",
                "sheet": "First",
                "kind": "column",
                "range": 5,
            }]),
            Reason::contains("range must be a list of values or an A1 range"),
        ),
        // ── pivot refusals ───────────────────────────────────────────────────────────────────
        workbook_refusal(
            "add_pivot",
            "source_missing",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("a pivot table needs a source range"),
        ),
        workbook_refusal(
            "add_pivot",
            "name_duplicate",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Data",
                "cell": "H1",
                "name": "SalesPivot",
                "source": "A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("already exists: the workbook has"),
        ),
        workbook_refusal(
            "add_pivot",
            "name_empty",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "name": "",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("a pivot table name must not be empty"),
        ),
        workbook_refusal(
            "add_pivot",
            "default_cell",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("a pivot table needs a cell to sit at"),
        ),
        workbook_refusal(
            "add_pivot",
            "field_unknown",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Data",
                "cell": "H1",
                "source": "A1:C5",
                "rows": ["Nope"],
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("has no field"),
        ),
        workbook_refusal(
            "add_pivot",
            "fields_none",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": [],
                "columns": [],
                "values": [],
            }]),
            Reason::contains("a pivot table needs at least one field in rows, columns or values"),
        ),
        workbook_refusal(
            "add_pivot",
            "name_missing_part",
            PIVOT_MALFORMED_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Other",
                "cell": "A3",
                "name": "pivotTable2",
                "source": "Data!A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }]),
            Reason::contains("already exists"),
        ),
        workbook_refusal(
            "add_pivot",
            "aggregation_unknown",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value", "aggregation": "bogus" }],
            }]),
            Reason::contains("unknown pivot aggregation"),
        ),
        workbook_refusal(
            "add_pivot",
            "value_shape",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [5],
            }]),
            Reason::contains("a pivot value needs a field and an aggregation"),
        ),
        workbook_refusal(
            "add_pivot",
            "filter_shape",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
                "filters": [5],
            }]),
            Reason::contains("a pivot filter must be a field name or a"),
        ),
        workbook_refusal(
            "add_pivot",
            "items_shape",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
                "filters": [{ "field": "Name", "items": "x" }],
            }]),
            Reason::contains("a pivot filter's items must be a list"),
        ),
        workbook_refusal(
            "add_pivot",
            "item_unknown",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Data",
                "cell": "H1",
                "source": "A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales" }],
                "filters": [{ "field": "Category", "items": ["Zeta"] }],
            }]),
            Reason::contains("has no value"),
        ),
        workbook_refusal(
            "add_pivot",
            "fields_max",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name", "Name", "Name", "Name", "Name", "Name", "Name", "Name", "Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("may state at most 8 fields"),
        ),
        workbook_refusal(
            "add_pivot",
            "tables_max",
            MANY_PIVOTS_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Data",
                "cell": "A10",
                "source": "A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("more than the 32 one package may hold"),
        ),
        workbook_refusal(
            "add_pivot",
            "records_max",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B10002",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("more than the 10000 one pivot may hold"),
        ),
        workbook_refusal(
            "add_pivot",
            "source_cells_max",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:XFD8",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
            }]),
            Reason::contains("covers 131072 cells, more than the 100000 one pivot may read"),
        ),
        workbook_refusal(
            "add_pivot",
            "selection_max",
            BASIC_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "First",
                "cell": "D1",
                "source": "A1:B3",
                "rows": ["Name"],
                "values": [{ "field": "Value" }],
                "filters": [{ "field": "Name", "items": too_many_items }],
            }]),
            Reason::contains("may select at most 200 items"),
        ),
        workbook_refusal(
            "add_pivot",
            "display_occupied",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "add_pivot",
                "sheet": "Report",
                "cell": "A1",
                "source": "Data!A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("cannot be created over"),
        ),
        workbook_refusal(
            "edit_pivot",
            "grow_occupied",
            PIVOT_EDIT_XLSX,
            json!([
                { "op": "set_cell", "sheet": "Report", "cell": "E3", "value": 1 },
                {
                    "op": "edit_pivot",
                    "sheet": "Report",
                    "pivot": "SalesPivot",
                    "rows": ["Category"],
                    "columns": ["Region"],
                    "values": [
                        { "field": "Sales", "aggregation": "sum" },
                        { "field": "Sales", "aggregation": "sum" }
                    ]
                }
            ]),
            Reason::contains("would grow its displayed area into"),
        ),
        workbook_refusal(
            "set_cell",
            "pivot_inside",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "set_cell", "sheet": "Report", "cell": "A4", "value": 99 }]),
            Reason::contains(
                "is inside the displayed area A3:D8 of the pivot table \"SalesPivot\"",
            ),
        ),
        workbook_refusal(
            "edit_pivot",
            "unsupported",
            PIVOTS_XLSX,
            json!([{ "op": "edit_pivot", "sheet": "Report", "pivot": "Unsupported" }]),
            Reason::contains("cannot change the pivot table \"Unsupported\": it carries"),
        ),
        workbook_refusal(
            "edit_pivot",
            "unreadable_part",
            PIVOTS_XLSX,
            json!([{ "op": "edit_pivot", "sheet": "Report", "pivot": "Malformed" }]),
            Reason::contains("a pivot table part that cannot be read"),
        ),
        workbook_refusal(
            "edit_pivot",
            "missing",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "edit_pivot", "sheet": "Report", "pivot": "Nope" }]),
            Reason::contains("there is no pivot table \"Nope\" on sheet \"Report\""),
        ),
        workbook_refusal(
            "edit_pivot",
            "item_ambiguous",
            PIVOT_AMBIGUOUS_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": ["Category"],
                "columns": ["Region"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
                "filters": [{
                    "field": "Category",
                    "items": [format!("{}…", "a".repeat(document_engine::vocabulary::vocabulary().limits.pivot_selection_item_chars_max - 1))],
                }],
            }]),
            Reason::contains("has more than one value shortened to"),
        ),
        workbook_refusal(
            "edit_pivot",
            "layout_missing",
            PIVOT_EDIT_XLSX,
            json!([{ "op": "edit_pivot", "sheet": "Report", "pivot": "SalesPivot" }]),
            Reason::contains("a pivot change states rows, columns and values"),
        ),
        workbook_refusal(
            "edit_pivot",
            "rows_list",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": "x",
                "columns": [],
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("rows must be a list of field names"),
        ),
        workbook_refusal(
            "edit_pivot",
            "columns_list",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": [],
                "columns": 5,
                "values": [{ "field": "Sales" }],
            }]),
            Reason::contains("columns must be a list of field names"),
        ),
        workbook_refusal(
            "edit_pivot",
            "values_list",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": [],
                "columns": [],
                "values": "x",
            }]),
            Reason::contains("values must be a list of field and aggregation objects"),
        ),
        workbook_refusal(
            "edit_pivot",
            "filters_list",
            PIVOT_EDIT_XLSX,
            json!([{
                "op": "edit_pivot",
                "sheet": "Report",
                "pivot": "SalesPivot",
                "rows": [],
                "columns": [],
                "values": [{ "field": "Sales" }],
                "filters": "x",
            }]),
            Reason::contains("filters must be a list"),
        ),
    ]
}

// ── pptx_edit ─────────────────────────────────────────────────────────────────────────────────

/// The first slide's own part, which the text, picture and table edits address.
const SLIDE_ONE: &str = "ppt/slides/slide1.xml";

fn pptx_edit_cases() -> Vec<Case> {
    vec![
        pptx_edit(
            "replace_text",
            None,
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Bravo body",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Alpha",
                    present: false,
                },
            ],
        ),
        pptx_edit(
            "remove_text",
            None,
            BASIC_PPTX,
            json!([{ "op": "remove_text", "slide": 2, "find": "Beta" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Beta",
                    present: false,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Second slide",
                    present: true,
                },
            ],
        ),
        // `bold` writes `b="1"` on the run's `<a:rPr>` and `align` writes `algn="ctr"` on the
        // paragraph's `<a:pPr>`. The formatting effect looks a run up by its WordprocessingML
        // name, so it cannot read a DrawingML part: the paragraph properties the call writes are
        // what the case can assert, and a copy of the input holds none.
        pptx_edit(
            "format_text",
            None,
            BASIC_PPTX,
            json!([{
                "op": "format_text",
                "slide": 1,
                "find": "Alpha",
                "bold": true,
                "align": "center",
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:pPr",
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Alpha body",
                    present: true,
                },
            ],
        ),
        pptx_edit(
            "add_paragraph",
            None,
            BASIC_PPTX,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added line" }]),
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "Added line",
                present: true,
            }],
        ),
        // Every text body of `basic.pptx` holds exactly one paragraph, and removing the last one
        // would leave a body the format does not allow: the line the removal takes is one the same
        // call adds first, so the body still has a paragraph afterwards.
        pptx_edit(
            "remove_paragraph",
            None,
            BASIC_PPTX,
            json!([
                { "op": "add_paragraph", "slide": 2, "text": "Kept line" },
                { "op": "remove_paragraph", "slide": 2, "find": "Beta body" },
            ]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Beta body",
                    present: false,
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "Kept line",
                    present: true,
                },
            ],
        ),
        pptx_edit(
            "add_image",
            None,
            BASIC_PPTX,
            json!([{
                "op": "add_image",
                "slide": 1,
                "image": "$in/picture.png",
                "width_fraction": 0.3,
            }]),
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        ),
        pptx_edit(
            "add_table",
            None,
            BASIC_PPTX,
            json!([{
                "op": "add_table",
                "slide": 1,
                "headers": ["A", "B"],
                "rows": [["1", "2"]],
            }]),
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "a:tbl",
                on: true,
            }],
        ),
        pptx_edit(
            "add_slide",
            None,
            BASIC_PPTX,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": ["x", "y"] }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 4,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["First slide", "Inserted", "Second slide", "Third slide"],
                },
                Effect::SlideText {
                    output: None,
                    slide: 2,
                    text: "x",
                    present: true,
                },
            ],
        ),
        // ── a new slide built on the deck's own layouts ───────────────────────────────────────
        // A layout named by `p:cSld/@name` frames and styles the placeholders the slide copies, so
        // the slide states neither, and the slide already there is untouched.
        pptx_edit(
            "add_slide",
            Some("layout_named"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": "Title Only", "title": "Only title" }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideLayout {
                    output: None,
                    slide: 2,
                    layout: "Title Only",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "title",
                    frame: None,
                    size_pt: None,
                    text: "Only title",
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Existing slide",
                    present: true,
                },
            ],
        ),
        // The same deck with the presentation's master list removed: `p:sldMasterIdLst` is optional,
        // so the deck is legal, and its layouts are still there in part-number order.
        pptx_edit(
            "add_slide",
            Some("unlisted_master"),
            PPTX_UNLISTED_MASTER,
            json!([{ "op": "add_slide", "after": 1, "layout": "Title Only", "title": "Only title" }]),
            vec![
                Effect::SlideLayout {
                    output: None,
                    slide: 2,
                    layout: "Title Only",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "title",
                    frame: None,
                    size_pt: None,
                    text: "Only title",
                },
            ],
        ),
        // No layout named: the deck's first layout of its first master, and the answer says which
        // one it took. Its content placeholder states no type, so the file spells it `idx 1`.
        pptx_edit(
            "add_slide",
            Some("layout_default"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": ["one", "two"] }]),
            vec![
                Effect::SlideLayout {
                    output: None,
                    slide: 2,
                    layout: "Title and Content",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "title",
                    frame: None,
                    size_pt: None,
                    text: "Inserted",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "object 1",
                    frame: None,
                    size_pt: None,
                    text: "one two",
                },
            ],
        ),
        // A layout named by its 1-based position among the deck's layouts.
        pptx_edit(
            "add_slide",
            Some("layout_position"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": 3 }]),
            vec![Effect::SlideLayout {
                output: None,
                slide: 2,
                layout: "Two Content",
            }],
        ),
        // A layout with more content placeholders than the bullets need: the bullets go in the
        // first and the second is instantiated empty, which the answer's note records.
        pptx_edit(
            "add_slide",
            Some("layout_spare"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": "Two Content", "bullets": ["one"] }]),
            vec![
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "object 1",
                    frame: None,
                    size_pt: None,
                    text: "one",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "object 2",
                    frame: None,
                    size_pt: None,
                    text: "",
                },
            ],
        ),
        // A layout that frames its title but states no placeholder bullets may go in: the call is
        // refused rather than dropping the bullets.
        pptx_refusal_on(
            "add_slide",
            "layout_no_body",
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": "Title Only", "bullets": ["one"] }]),
            Reason::contains(
                "layout \"Title Only\" has no placeholder that holds bullets: its placeholders are title",
            ),
        ),
        // An unknown name is refused with every layout the deck does list, so the caller can pick
        // one.
        pptx_refusal_on(
            "add_slide",
            "layout_unknown",
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": "Nope" }]),
            Reason::contains(
                "no layout named \"Nope\": this presentation has 1. Title and Content, 2. Title Only, 3. Two Content, 4. (no name), 5. Unframed Title",
            ),
        ),
        pptx_refusal_on(
            "add_slide",
            "layout_past",
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": 9 }]),
            Reason::contains("no layout 9: this presentation has 5 layout(s)"),
        ),
        // A layout the deck gives no name is addressed by its position, and the answer's own words
        // say it has none.
        pptx_edit(
            "add_slide",
            Some("layout_unnamed"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": 4, "title": "Unnamed layout" }]),
            vec![
                Effect::SlideLayout {
                    output: None,
                    slide: 2,
                    layout: "",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "title",
                    frame: None,
                    size_pt: None,
                    text: "Unnamed layout",
                },
            ],
        ),
        pptx_refusal_on(
            "add_slide",
            "layout_type",
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": true }]),
            Reason::contains("layout must be the name a layout states or its position, got: true"),
        ),
        // `basic.pptx`'s one layout states no placeholder at all, which is what every deck this
        // engine creates has, so the engine offers its own title and body, places both and says so.
        pptx_edit(
            "add_slide",
            Some("layout_places_itself"),
            BASIC_PPTX,
            json!([{ "op": "add_slide", "title": "Inserted", "bullets": ["one"] }]),
            vec![
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 4,
                    placeholder: "title",
                    frame: Some([365760, 274320, 8412480, 731520]),
                    size_pt: Some(28.0),
                    text: "Inserted",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 4,
                    placeholder: "body 1",
                    frame: Some([914400, 1285875, 7315200, 3086100]),
                    size_pt: None,
                    text: "one",
                },
            ],
        ),
        // A layout that styles its title but states no frame: the engine places the title in its own
        // frame, and the run states no size, so the layout's 30 pt is what the page shows.
        pptx_edit(
            "add_slide",
            Some("layout_unframed"),
            LAYOUT_DECK_PPTX,
            json!([{ "op": "add_slide", "after": 1, "layout": "Unframed Title", "title": "Styled by the layout" }]),
            vec![
                Effect::SlideLayout {
                    output: None,
                    slide: 2,
                    layout: "Unframed Title",
                },
                Effect::SlidePlaceholder {
                    output: None,
                    slide: 2,
                    placeholder: "title",
                    frame: Some([365760, 274320, 8412480, 731520]),
                    size_pt: None,
                    text: "Styled by the layout",
                },
            ],
        ),
        // ── a paragraph added to or removed from one table cell ───────────────────────────────
        // Row 2, cell 1 is the second row's first grid cell — `Cell D` — so the paragraph lands
        // there, and the cell's two paragraphs read back joined by a space.
        pptx_edit(
            "add_paragraph",
            Some("cell"),
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "table": 1, "row": 2, "cell": 1, "text": "Added" }]),
            vec![Effect::SlideCell {
                output: None,
                slide: 1,
                table: 1,
                row: 2,
                cell: 1,
                text: "Cell D Added",
            }],
        ),
        // A cell that loses its only paragraph keeps one empty one: the table still holds a cell a
        // reader may read.
        pptx_edit(
            "remove_paragraph",
            Some("cell"),
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "table": 1, "row": 1, "cell": 1, "find": "Cell B" }]),
            vec![Effect::SlideCell {
                output: None,
                slide: 1,
                table: 1,
                row: 1,
                cell: 1,
                text: "",
            }],
        ),
        // A slide holding two tables keeps both: the second table's cells are addressable, and its
        // text is the block the reading prints second.
        pptx_edit(
            "add_paragraph",
            Some("cell_second_table"),
            PPTX_TWO_TABLES,
            json!([{ "op": "add_paragraph", "slide": 1, "table": 2, "row": 2, "cell": 2, "text": "Added" }]),
            vec![Effect::SlideCell {
                output: None,
                slide: 1,
                table: 2,
                row: 2,
                cell: 2,
                text: "D2 Added",
            }],
        ),
        // A merge is addressed by the cell it starts in: the absorbed cell's own address names its
        // owner, so the paragraph lands there and the absorbed cell stays empty.
        pptx_edit(
            "add_paragraph",
            Some("cell_merged"),
            RICH_PPTX,
            json!([{ "op": "add_paragraph", "slide": 1, "table": 1, "row": 1, "cell": 2, "text": "Merged" }]),
            vec![
                Effect::SlideCell {
                    output: None,
                    slide: 1,
                    table: 1,
                    row: 1,
                    cell: 1,
                    text: "A1 Merged",
                },
                Effect::SlideCell {
                    output: None,
                    slide: 1,
                    table: 1,
                    row: 1,
                    cell: 2,
                    text: "",
                },
            ],
        ),
        // The address is the absorbed cell — row 1, cell 2 of the grid, the one `hMerge` hides —
        // because a merge is addressed by the cell it starts in: the removal reaches `R1C1`'s own
        // paragraph, which leaves the cell one empty one, and the row below is untouched.
        pptx_edit(
            "remove_paragraph",
            Some("cell_merged"),
            RICH_PPTX,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "A1", "table": 1, "row": 1, "cell": 2 }]),
            vec![
                Effect::SlideCell {
                    output: None,
                    slide: 1,
                    table: 1,
                    row: 1,
                    cell: 1,
                    text: "",
                },
                Effect::SlideCell {
                    output: None,
                    slide: 1,
                    table: 1,
                    row: 2,
                    cell: 1,
                    text: "A2",
                },
            ],
        ),
        // `after` names the slide's own text, so it cannot be given beside a cell's address.
        pptx_refusal_on(
            "add_paragraph",
            "cell_after",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added", "after": "Cell A", "table": 1, "row": 1, "cell": 1 }]),
            Reason::contains(
                "a cell is addressed by table, row and cell, and after names the slide's own text, so the two cannot be given together",
            ),
        ),
        pptx_refusal_on(
            "add_paragraph",
            "cell_partial",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added", "table": 1, "row": 1 }]),
            Reason::contains("a table cell is addressed by table, row and cell together"),
        ),
        pptx_refusal_on(
            "add_paragraph",
            "cell_no_table",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added", "table": 2, "row": 1, "cell": 1 }]),
            Reason::contains("no table 2: slide 1 has 1 table(s)"),
        ),
        pptx_refusal_on(
            "remove_paragraph",
            "cell_no_row",
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Cell B", "table": 1, "row": 3, "cell": 1 }]),
            Reason::contains("no row 3 in table 1: it has 2 row(s)"),
        ),
        pptx_refusal_on(
            "remove_paragraph",
            "cell_no_cell",
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Cell B", "table": 1, "row": 1, "cell": 9 }]),
            Reason::contains("no cell 9 in row 1 of table 1: it has 2 cell(s)"),
        ),
        // A cell address stated as a string names no cell, and the answer says so rather than
        // claiming the table has no such cell.
        pptx_refusal_on(
            "add_paragraph",
            "cell_not_whole",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added", "table": 1, "row": 1, "cell": "1" }]),
            Reason::contains(r#"cell must be a whole number, and "1" is not one"#),
        ),
        // A whole number the table does not hold is refused with the count it does hold, so a
        // negative cell states the range rather than claiming -1 is not a whole number.
        pptx_refusal_on(
            "add_paragraph",
            "cell_negative",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added", "table": 1, "row": 1, "cell": -1 }]),
            Reason::contains("no cell -1 in row 1 of table 1: it has 2 cell(s)"),
        ),
        // A find the addressed cell does not hold is refused with that cell's own address, since
        // the reasons a slide's miss gives name text the slide shows.
        pptx_refusal_on(
            "remove_paragraph",
            "cell_missing",
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Cell C", "table": 1, "row": 2, "cell": 1 }]),
            Reason::contains("the text \"Cell C\" is not in row 2, cell 1 of table 1 on slide 1"),
        ),
        pptx_edit(
            "delete_slide",
            None,
            BASIC_PPTX,
            json!([{ "op": "delete_slide", "slide": 2 }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["First slide", "Third slide"],
                },
            ],
        ),
        pptx_edit(
            "move_slide",
            None,
            BASIC_PPTX,
            json!([{ "op": "move_slide", "slide": 3, "to": 1 }]),
            vec![Effect::SlideTitles {
                output: None,
                titles: &["Third slide", "First slide", "Second slide"],
            }],
        ),
        pptx_edit(
            "duplicate_slide",
            None,
            BASIC_PPTX,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 4,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["First slide", "First slide", "Second slide", "Third slide"],
                },
            ],
        ),
        pptx_edit(
            "replace_notes",
            None,
            BASIC_PPTX,
            json!([{ "op": "replace_notes", "slide": 1, "find": "Note", "replace": "Replaced" }]),
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Replaced one",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Note one",
                    present: false,
                },
            ],
        ),
        pptx_edit(
            "remove_notes",
            None,
            BASIC_PPTX,
            json!([{ "op": "remove_notes", "slide": 1, "find": "Note one" }]),
            vec![Effect::NotesText {
                output: None,
                slide: 1,
                text: "Note one",
                present: false,
            }],
        ),
        pptx_edit(
            "add_notes",
            None,
            BASIC_PPTX,
            json!([{ "op": "add_notes", "slide": 2, "text": "Fresh notes" }]),
            vec![Effect::NotesText {
                output: None,
                slide: 2,
                text: "Fresh notes",
                present: true,
            }],
        ),
        declined(
            Family::Pptx,
            "pptx_edit",
            Some("replace_text"),
            inputs("replace_text", BASIC_PPTX),
            json!({
                "op": "pptx_edit",
                "input": "$in/basic.pptx",
                "edits": [{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "x" }],
                "output": "$out/edited.pptx",
                "bogus": true,
            }),
            vec!["edited.pptx"],
            Expect::Refused(Reason::contains("the edit request has no property bogus")),
        )
        .named("request_unknown_property"),
        pptx_edit(
            "add_chart",
            None,
            BASIC_PPTX,
            json!([{
                "op": "add_chart",
                "slide": 1,
                "kind": "column",
                "title": "Sales",
                "name": "Sales",
                "categories": ["Jan", "Feb"],
                "series": [{ "name": "Revenue", "values": [10, 20] }],
            }]),
            vec![
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "c:chart",
                    on: true,
                },
                Effect::ChartKind {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    kind: "column",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    title: Some("Sales"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: true,
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "Sheet1!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "Sheet1!$B$2:$B$3",
                },
            ],
        ),
        pptx_edit(
            "edit_chart",
            None,
            BASIC_PPTX,
            json!([
                {
                    "op": "add_chart",
                    "slide": 1,
                    "kind": "column",
                    "categories": ["Jan", "Feb"],
                    "series": [{ "name": "Revenue", "values": [10, 20] }],
                },
                {
                    "op": "edit_chart",
                    "slide": 1,
                    "chart": 1,
                    "kind": "line",
                    "title": "Updated",
                    "legend": false,
                    "categories": ["Mar", "Apr"],
                    "series": [{ "name": "Cost", "values": [30, 40] }],
                },
            ]),
            vec![
                Effect::ChartKind {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    kind: "line",
                    grouping: Some("clustered"),
                },
                Effect::ChartTitle {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    title: Some("Updated"),
                },
                Effect::ChartLegend {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: false,
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "cat",
                    formula: "Sheet1!$A$2:$A$3",
                },
                Effect::ChartRange {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    series: 0,
                    role: "val",
                    formula: "Sheet1!$B$2:$B$3",
                },
            ],
        ),
        pptx_refusal_on(
            "edit_chart",
            "combo_kind",
            PPTX_CHART_COMBO,
            json!([{ "op": "edit_chart", "slide": 1, "chart": 1, "kind": "line" }]),
            Reason::contains("combines several plots"),
        ),
        pptx_edit(
            "remove_chart",
            None,
            BASIC_PPTX,
            json!([
                {
                    "op": "add_chart",
                    "slide": 1,
                    "kind": "column",
                    "categories": ["Jan", "Feb"],
                    "series": [{ "name": "Revenue", "values": [10, 20] }],
                },
                { "op": "remove_chart", "slide": 1, "chart": 1 },
            ]),
            vec![
                Effect::SlideHas {
                    output: None,
                    slide: 1,
                    element: "c:chart",
                    on: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
                    present: false,
                },
            ],
        ),
        pptx_refusal_on(
            "add_chart",
            "no_shape_tree",
            PPTX_NO_SHAPE_TREE,
            json!([{
                "op": "add_chart",
                "slide": 1,
                "kind": "column",
                "categories": ["Jan", "Feb"],
                "series": [{ "name": "Revenue", "values": [10, 20] }],
            }]),
            Reason::contains("the slide has no shape tree to place a chart in"),
        ),
    ]
}

// ── pptx_edit: the paths that carry the risk ─────────────────────────────────────────────────

/// The request one presentation edit makes of `document`, and the output name it asks for: the
/// engine keeps the input's own extension, so a macro-enabled deck is written as `.pptm`.
fn pptx_request(document: Document, edits: Value) -> (Value, &'static str) {
    let output = if document.name.ends_with(".pptm") {
        "edited.pptm"
    } else {
        "edited.pptx"
    };
    (
        json!({
            "op": "pptx_edit",
            "input": format!("$in/{}", document.name),
            "edits": edits,
            "output": format!("$out/{output}"),
        }),
        output,
    )
}

/// One presentation edit against `document`, written to `$out/edited.<ext>`. `id` names the case
/// where its sub-operation already has one.
fn pptx_edit(
    sub_operation: &'static str,
    id: Option<&'static str>,
    document: Document,
    edits: Value,
    effects: Vec<Effect>,
) -> Case {
    let (request, output) = pptx_request(document, edits);
    let case = produced(
        Family::Pptx,
        "pptx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        request,
        vec![output],
        effects,
    );
    match id {
        Some(id) => case.named(id),
        None => case,
    }
}

/// One refused presentation edit: the request a [`pptx_edit`] would carry, with the reason the
/// engine must give.
fn pptx_refusal_on(
    sub_operation: &'static str,
    id: &'static str,
    document: Document,
    edits: Value,
    reason: Reason,
) -> Case {
    let (request, output) = pptx_request(document, edits);
    declined(
        Family::Pptx,
        "pptx_edit",
        Some(sub_operation),
        inputs(sub_operation, document),
        request,
        vec![output],
        Expect::Refused(reason),
    )
    .named(id)
}

/// The diagram text a reading showed for `diagram-media.pptx`'s first slide. A slide text op on a
/// deck with a diagram is never given without it: the request carries what the reader reported, so
/// a refusal can only name text a reading really showed.
fn diagram_text() -> Value {
    json!({ "ppt/slides/slide1.xml": ["North\nSouth"] })
}

/// `case` carrying `shown` — the diagram text a reading showed, keyed by slide part — in its
/// request. The engine was handed the deck's diagram text by its caller rather than deriving it, so
/// every case pairing a diagram-bearing deck with a slide-text operation states it.
fn with_diagram_text(mut case: Case, shown: Value) -> Case {
    case.request["diagram_text"] = shown;
    case
}

/// The 201 edits one call may not carry: each is one the deck could take, so the count is what a
/// refusal is about.
fn too_many_edits() -> Value {
    Value::Array(
        (0..201)
            .map(|_| json!({ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }))
            .collect(),
    )
}

/// The 101 bullets one slide may not hold.
fn too_many_bullets() -> Value {
    Value::Array((0..101).map(|_| json!("bullet")).collect())
}

fn pptx_edit_paths() -> Vec<Case> {
    vec![
        // ── a presentation that states no size ────────────────────────────────────────────────
        // Every placement is read against the 10in × 7½in size a presentation without a
        // `<p:sldSz>` is read at, and the same geometry a new slide's title is framed by.
        pptx_edit(
            "replace_text",
            Some("no_size"),
            PPTX_NO_SIZE,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Bravo body",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Alpha",
                    present: false,
                },
            ],
        ),
        pptx_edit(
            "add_table",
            Some("no_size"),
            PPTX_NO_SIZE,
            json!([{
                "op": "add_table",
                "slide": 1,
                "headers": ["A", "B"],
                "rows": [["1", "2"]],
            }]),
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "a:tbl",
                on: true,
            }],
        ),
        pptx_edit(
            "add_slide",
            Some("no_size"),
            PPTX_NO_SIZE,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": ["one"] }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 3,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["No size", "Inserted", "Second slide"],
                },
            ],
        ),
        // ── a deck with nothing to build a slide, a notes slide or a body on ──────────────────
        // A deck that carries no layout still takes a slide: the engine places the title and body
        // itself, and the answer says so rather than refusing.
        pptx_edit(
            "add_slide",
            Some("no_layout_fallback"),
            PPTX_NO_LAYOUT,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": ["one"] }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 3,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["No layout", "Inserted", "Second slide"],
                },
            ],
        ),
        // A layout the deck does not have is still refused: the deck carries none to name.
        pptx_refusal_on(
            "add_slide",
            "no_layout",
            PPTX_NO_LAYOUT,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "layout": "Title Only" }]),
            Reason::contains(
                "the presentation has no slide layout, so no layout can be named for the new slide",
            ),
        ),
        pptx_refusal_on(
            "add_notes",
            "no_notes_master",
            PPTX_NO_NOTES_MASTER,
            json!([{ "op": "add_notes", "slide": 1, "text": "Fresh notes" }]),
            Reason::contains(
                "the presentation has no notes master, so a notes slide cannot be created for it",
            ),
        ),
        // ── notes a slide declares and the package does not hold ──────────────────────────────
        pptx_refusal_on(
            "duplicate_slide",
            "missing_notes",
            PPTX_MISSING_NOTES,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            Reason::contains(
                "declares speaker notes (ppt/notesSlides/notesSlide1.xml) the presentation does not hold",
            ),
        ),
        // The part is created at the very name the slide already declares, so the relationship it
        // holds resolves again.
        pptx_edit(
            "add_notes",
            Some("missing_notes"),
            PPTX_MISSING_NOTES,
            json!([{ "op": "add_notes", "slide": 1, "text": "Fresh notes" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Fresh notes",
                    present: true,
                },
            ],
        ),
        // The only-slide check runs before the number is validated, so a slide the deck does not
        // have is still refused for the deck having no second slide to delete.
        pptx_refusal_on(
            "delete_slide",
            "only_slide",
            PPTX_MISSING_NOTES,
            json!([{ "op": "delete_slide", "slide": 99 }]),
            Reason::contains("the presentation's only slide cannot be deleted"),
        ),
        // ── a package without content types ───────────────────────────────────────────────────
        pptx_refusal_on(
            "replace_text",
            "no_content_types",
            PPTX_NO_CONTENT_TYPES,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            Reason::contains(
                "cannot edit no-content-types.pptx: it has no [Content_Types].xml part",
            ),
        ),
        // The content-types check comes before the edit count is bounded: a call of 201 edits is
        // refused for the part the package lacks, not for its length.
        pptx_refusal_on(
            "replace_text",
            "content_types_before_edits_max",
            PPTX_NO_CONTENT_TYPES,
            too_many_edits(),
            Reason::contains(
                "cannot edit no-content-types.pptx: it has no [Content_Types].xml part",
            ),
        ),
        // ── a slide list that disagrees with the reading ──────────────────────────────────────
        // A position is a slide's number only while the list is the numbering the reading shows:
        // four `<p:sldId>` entries with three inside the list are not.
        pptx_refusal_on(
            "move_slide",
            "list_disagrees",
            PPTX_LIST_DISAGREES,
            json!([{ "op": "move_slide", "slide": 1, "to": 2 }]),
            Reason::contains(
                "does not number its slides the way the reader shows them, so a slide cannot be moved",
            ),
        ),
        pptx_refusal_on(
            "duplicate_slide",
            "list_disagrees",
            PPTX_LIST_DISAGREES,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            Reason::contains(
                "does not number its slides the way the reader shows them, so a slide cannot be duplicated",
            ),
        ),
        pptx_refusal_on(
            "add_slide",
            "list_disagrees_after",
            PPTX_LIST_DISAGREES,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted" }]),
            Reason::contains(
                "a slide cannot be placed after slide 1: the presentation's slide list does not number its slides the way the reader shows them",
            ),
        ),
        // Appending needs no such proof: the new slide is the deck's last whichever numbering the
        // list is, so it goes at the list's end.
        pptx_edit(
            "add_slide",
            Some("list_disagrees_append"),
            PPTX_LIST_DISAGREES,
            json!([{ "op": "add_slide", "title": "Appended", "bullets": ["one"] }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides/slide5.xml",
                    present: true,
                },
                Effect::SlideCount {
                    output: None,
                    count: 5,
                },
            ],
        ),
        // The entry whose relationship resolves to the addressed slide goes, not the entry at the
        // position: the list holds another slide there.
        pptx_edit(
            "delete_slide",
            Some("list_disagrees"),
            PPTX_LIST_DISAGREES,
            json!([{ "op": "delete_slide", "slide": 2 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides/slide2.xml",
                    present: false,
                },
                Effect::SlideCount {
                    output: None,
                    count: 3,
                },
            ],
        ),
        // The fourth slide is numbered by the reading and named by no entry of the list.
        pptx_refusal_on(
            "delete_slide",
            "list_disagrees_unnamed",
            PPTX_LIST_DISAGREES,
            json!([{ "op": "delete_slide", "slide": 4 }]),
            Reason::contains(
                "slide 4 cannot be deleted: the presentation's slide list does not name it",
            ),
        ),
        // ── a slide list the reading and the writer both number by ────────────────────────────
        // The list names the third slide's part first, so slide 1 is "Third slide" and moving it
        // to the end leaves the parts in their file order.
        pptx_edit(
            "move_slide",
            Some("list_reordered"),
            PPTX_LIST_REORDERED,
            json!([{ "op": "move_slide", "slide": 1, "to": 3 }]),
            vec![Effect::SlideTitles {
                output: None,
                titles: &["First slide", "Second slide", "Third slide"],
            }],
        ),
        pptx_edit(
            "duplicate_slide",
            Some("list_reordered"),
            PPTX_LIST_REORDERED,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 4,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides/slide4.xml",
                    present: true,
                },
            ],
        ),
        // ── a presentation carrying a custom show and a section list ──────────────────────────
        // Neither list is a slide an edit addresses, so a deletion of another slide leaves both
        // exactly as they were — which the part-by-part comparison is what proves.
        pptx_edit(
            "delete_slide",
            Some("sections"),
            PPTX_SECTIONS,
            json!([{ "op": "delete_slide", "slide": 2 }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["First slide", "Third slide"],
                },
            ],
        ),
        pptx_edit(
            "replace_text",
            Some("sections"),
            PPTX_SECTIONS,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "Bravo body",
                present: true,
            }],
        ),
        // ── a macro-enabled deck ──────────────────────────────────────────────────────────────
        // The deck keeps its `.pptm` extension, and the new slide takes the ordinary slide content
        // type the engine declared for a part it wrote.
        pptx_edit(
            "add_slide",
            Some("macro"),
            PPTX_MACRO,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": ["one"] }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides/slide3.xml",
                    present: true,
                },
                Effect::SlideCount {
                    output: None,
                    count: 3,
                },
            ],
        ),
        pptx_edit(
            "replace_text",
            Some("macro"),
            PPTX_MACRO,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "Bravo body",
                present: true,
            }],
        ),
        // A notes part this call creates is declared with the plain notes content type, as the engine
        // declared a part the package did not already know — the macro-enabled flavour it wrote
        // its slides under was not copied onto a part it added.
        pptx_edit(
            "add_notes",
            Some("macro_new_part"),
            PPTX_MACRO,
            json!([{ "op": "add_notes", "slide": 1, "text": "Fresh notes" }]),
            vec![Effect::NotesText {
                output: None,
                slide: 1,
                text: "Fresh notes",
                present: true,
            }],
        ),
        // ── a signed package ──────────────────────────────────────────────────────────────────
        // The answer carries the one note a signed input is owed: the signature was carried through
        // unchanged while the parts it signs changed.
        pptx_edit(
            "replace_text",
            Some("signed"),
            PPTX_SIGNED,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }]),
            vec![Effect::SlideText {
                output: None,
                slide: 1,
                text: "Bravo body",
                present: true,
            }],
        ),
        // A format request that states the bold the run already carries writes the bytes the run
        // already has, so the file does not change and the signature is still the one it carried:
        // no note is raised. The fragment covers part of the run, so the answer still carries the
        // partial-run note — which is what tells this call from one that did nothing at all.
        pptx_edit(
            "format_text",
            Some("signed_unchanged"),
            PPTX_SIGNED,
            json!([{ "op": "format_text", "slide": 1, "find": "Al", "bold": true }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Alpha body",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "_xmlsignatures/sig1.xml",
                    present: true,
                },
            ],
        ),
        // ── the parts a slide's deletion leaves behind and a copy shares ──────────────────────
        // A deletion removes the slide, its relationships, its notes, its comments and its own
        // declarations — nothing a chart, a picture or a diagram lives in. The picture's part is
        // named by its content in the model, so the part-by-part comparison is what proves it
        // survived.
        pptx_edit(
            "delete_slide",
            Some("assets"),
            PPTX_ASSETS,
            json!([{ "op": "delete_slide", "slide": 1 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides/slide1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/comments/comment1.xml",
                    present: false,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/diagrams/data1.xml",
                    present: true,
                },
                Effect::SlideCount {
                    output: None,
                    count: 2,
                },
            ],
        ),
        // A copy carries the source's own notes and shares everything else the slide drew.
        pptx_edit(
            "duplicate_slide",
            Some("assets"),
            PPTX_ASSETS,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            vec![
                Effect::SlideCount {
                    output: None,
                    count: 4,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/notesSlides/notesSlide2.xml",
                    present: true,
                },
                Effect::PartPresent {
                    output: None,
                    part: "ppt/charts/chart1.xml",
                    present: true,
                },
                Effect::SlideHas {
                    output: None,
                    slide: 2,
                    element: "p:pic",
                    on: true,
                },
            ],
        ),
        // ── text across differently formatted runs ────────────────────────────────────────────
        // The replacement takes the formatting of the run it starts in, and the answer says so as a
        // loss: the record of the note is the transcript.
        pptx_edit(
            "replace_text",
            Some("formatting_loss"),
            PPTX_RUNS,
            json!([{ "op": "replace_text", "slide": 1, "find": "AlphaBeta", "replace": "X" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "XGamma",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "AlphaBeta",
                    present: false,
                },
            ],
        ),
        // A fragment inside one run spans no formatting, so nothing is lost.
        pptx_edit(
            "replace_text",
            Some("single_run"),
            PPTX_RUNS,
            json!([{ "op": "replace_text", "slide": 1, "find": "Beta", "replace": "Y" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "AlphaYGamma",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Beta",
                    present: false,
                },
            ],
        ),
        // A fragment covering part of a run formats the whole run, and an alignment is the whole
        // paragraph's: the answer carries both notes.
        pptx_edit(
            "format_text",
            Some("partial_run"),
            PPTX_RUNS,
            json!([{
                "op": "format_text",
                "slide": 1,
                "find": "Al",
                "bold": true,
                "align": "center",
            }]),
            vec![
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:pPr",
                    count: 1,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "AlphaBetaGamma",
                    present: true,
                },
            ],
        ),
        // ── paragraphs inside a table ─────────────────────────────────────────────────────────
        // A paragraph added to the slide's own text cannot be anchored on text a table holds; the
        // refusal names the cell's own address, which is what writes there.
        pptx_refusal_on(
            "add_paragraph",
            "in_table",
            PPTX_TABLE,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added line", "after": "Cell A" }]),
            Reason::contains(
                "the text \"Cell A\" is inside a table on slide 1: after names the slide's own text, so address the cell with table, row and cell",
            ),
        ),
        // A paragraph inside a cell is addressed like any other, as long as the cell keeps one.
        pptx_edit(
            "remove_paragraph",
            Some("table_cell"),
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Cell A2" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Cell A2",
                    present: false,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Cell A",
                    present: true,
                },
            ],
        ),
        // A shape's body may not lose its last paragraph: the body would be one no reader holds.
        pptx_refusal_on(
            "remove_paragraph",
            "shape_last",
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Body line" }]),
            Reason::contains(
                "removing \"Body line\" would leave a shape's text body with no paragraph — a text body must keep one",
            ),
        ),
        // A cell's last paragraph is blanked rather than removed, so the cell keeps one and the
        // table still holds every cell the format requires.
        pptx_edit(
            "remove_paragraph",
            Some("table_cell_last"),
            PPTX_TABLE,
            json!([{ "op": "remove_paragraph", "slide": 1, "find": "Cell B" }]),
            vec![
                Effect::SlideCell {
                    output: None,
                    slide: 1,
                    table: 1,
                    row: 1,
                    cell: 1,
                    text: "",
                },
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:p",
                    count: 7,
                },
                Effect::ElementCount {
                    output: None,
                    part: SLIDE_ONE,
                    element: "a:tc",
                    count: 4,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Cell B",
                    present: false,
                },
            ],
        ),
        // Every paragraph holding the fragment is rewritten, so the cell's second paragraph — which
        // holds "Cell A" inside "Cell A2" — is rewritten with the first.
        pptx_edit(
            "replace_text",
            Some("table_cell"),
            PPTX_TABLE,
            json!([{ "op": "replace_text", "slide": 1, "find": "Cell A", "replace": "Cell Z" }]),
            vec![
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Cell Z2",
                    present: true,
                },
                Effect::SlideText {
                    output: None,
                    slide: 1,
                    text: "Cell A",
                    present: false,
                },
            ],
        ),
        // ── shapes placed past the slide's edge ──────────────────────────────────────────────
        // A place the caller names verbatim may put the shape partly outside the slide; the answer
        // says so rather than reporting a plain success.
        pptx_edit(
            "add_image",
            Some("past_edge"),
            PPTX_BOXES,
            json!([{
                "op": "add_image",
                "slide": 1,
                "image": "$in/picture.png",
                "x_fraction": 1.0,
            }]),
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "p:pic",
                on: true,
            }],
        ),
        // The height the call names gives the table the width its own proportions ask for, which is
        // wider than the slide: the table's note is the answer's own record of it.
        pptx_edit(
            "add_table",
            Some("past_edge"),
            PPTX_BOXES,
            json!([{
                "op": "add_table",
                "slide": 1,
                "headers": ["A"],
                "rows": [["1"]],
                "height_fraction": 1.0,
            }]),
            vec![Effect::SlideHas {
                output: None,
                slide: 1,
                element: "a:tbl",
                on: true,
            }],
        ),
        // A fraction outside the rule's span is refused rather than clamped: the placement a
        // caller computed is not silently moved.
        pptx_refusal_on(
            "add_image",
            "fraction",
            PPTX_BOXES,
            json!([{
                "op": "add_image",
                "slide": 1,
                "image": "$in/picture.png",
                "x_fraction": 2.0,
            }]),
            Reason::contains("x_fraction must be between 0 and 1, got: 2"),
        ),
        // A find the slide's own speaker notes hold names them: the notes ops edit that text, a
        // slide text op does not.
        pptx_refusal_on(
            "replace_text",
            "notes_text",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "Note one", "replace": "Other" }]),
            Reason::contains(
                "the text \"Note one\" is in the speaker notes of slide 1, which a slide text op \
                 does not edit (replace_notes and remove_notes do)",
            ),
        ),
        // ── slides with no shape tree and no text body ───────────────────────────────────────
        pptx_refusal_on(
            "add_image",
            "no_shape_tree",
            PPTX_NO_SHAPE_TREE,
            json!([{
                "op": "add_image",
                "slide": 1,
                "image": "$in/picture.png",
            }]),
            Reason::contains("the slide has no shape tree to place an image in"),
        ),
        pptx_refusal_on(
            "add_table",
            "no_shape_tree",
            PPTX_NO_SHAPE_TREE,
            json!([{ "op": "add_table", "slide": 1, "headers": ["A"], "rows": [["1"]] }]),
            Reason::contains("the slide has no shape tree to place a table in"),
        ),
        // A slide whose shape tree holds only a table has no text body of its own to add to.
        pptx_refusal_on(
            "add_paragraph",
            "no_text_body",
            PPTX_NO_SHAPE_TREE,
            json!([{ "op": "add_paragraph", "slide": 2, "text": "Added line" }]),
            Reason::contains("the slide has no text body to add a paragraph to"),
        ),
        // ── notes without a body ─────────────────────────────────────────────────────────────
        pptx_refusal_on(
            "add_notes",
            "no_body",
            PPTX_NOTES_NO_BODY,
            json!([{ "op": "add_notes", "slide": 1, "text": "More notes" }]),
            Reason::contains("the notes of slide 1 have no body to add a paragraph to"),
        ),
        // ── a slide stored outside `ppt/slides/` ─────────────────────────────────────────────
        // A copy is written among the presentation's own slides, where the source's relationships
        // would not resolve, so it is refused rather than written.
        pptx_refusal_on(
            "duplicate_slide",
            "outside",
            PPTX_SLIDE_OUTSIDE,
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
            Reason::contains(
                "slide 1 is stored outside ppt/slides/, so a copy of it cannot be placed among the presentation's other slides",
            ),
        ),
        pptx_edit(
            "delete_slide",
            Some("outside"),
            PPTX_SLIDE_OUTSIDE,
            json!([{ "op": "delete_slide", "slide": 1 }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/slides2/slide1.xml",
                    present: false,
                },
                Effect::SlideCount {
                    output: None,
                    count: 1,
                },
                Effect::SlideTitles {
                    output: None,
                    titles: &["Second slide"],
                },
            ],
        ),
        // ── a slide entry naming a part the package does not hold ────────────────────────────
        pptx_refusal_on(
            "replace_text",
            "unreadable_slot",
            PPTX_BROKEN_SLOT,
            json!([{ "op": "replace_text", "slide": 2, "find": "Alpha", "replace": "Bravo" }]),
            Reason::contains("slide 2 could not be read"),
        ),
        // ── the text a slide does not hold ───────────────────────────────────────────────────
        // A fragment copied across two paragraphs is one the reading printed, not text the file
        // keeps as one paragraph.
        pptx_refusal_on(
            "replace_text",
            "across_paragraphs",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "First slide\nAlpha body", "replace": "x" }]),
            Reason::contains(
                "the text \"First slide\\nAlpha body\" is not on slide 1: the fragment reaches across a paragraph boundary, and a slide text op addresses one paragraph at a time",
            ),
        ),
        // The reading indents a block's text; the file holds no such space.
        pptx_refusal_on(
            "replace_text",
            "indent",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": " Alpha body", "replace": "x" }]),
            Reason::contains(
                "the text \" Alpha body\" is not on slide 1: the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for \"Alpha body\"",
            ),
        ),
        pptx_refusal_on(
            "replace_text",
            "label",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "Slide 1:", "replace": "x" }]),
            Reason::contains(
                "the text \"Slide 1:\" is not on slide 1: \"Slide 1:\" is a label the reader prints, not text on the slide",
            ),
        ),
        // A fragment the layout keeps is named as layout text rather than reported absent.
        pptx_refusal_on(
            "replace_text",
            "layout_text",
            LAYOUT_TEXT_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "Layout note", "replace": "x" }]),
            Reason::contains("layout or master text"),
        ),
        // A tab the reading shows is markup of its own in the file, never text a slide op addresses.
        pptx_refusal_on(
            "replace_text",
            "break",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "Alpha\tbody", "replace": "x" }]),
            Reason::contains(
                "the fragment holds a tab or a line break, and the file keeps it as markup of its own (<a:tab/>, <a:br/>) or as a paragraph of its own (<a:p>), not as text — name a fragment on one side of it",
            ),
        ),
        pptx_refusal_on(
            "replace_text",
            "empty_find",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 1, "find": "", "replace": "x" }]),
            Reason::contains("find must not be empty"),
        ),
        // ── the request's own bounds ─────────────────────────────────────────────────────────
        pptx_refusal_on(
            "add_paragraph",
            "empty_after",
            BASIC_PPTX,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added line", "after": "" }]),
            Reason::contains("after must not be empty"),
        ),
        pptx_refusal_on(
            "add_paragraph",
            "level",
            BASIC_PPTX,
            json!([{ "op": "add_paragraph", "slide": 1, "text": "Added line", "level": 9 }]),
            Reason::contains("level must be a whole number from 0 to 8, got: 9"),
        ),
        pptx_refusal_on(
            "format_text",
            "no_property",
            BASIC_PPTX,
            json!([{ "op": "format_text", "slide": 1, "find": "Alpha" }]),
            Reason::contains(
                "format_text needs at least one of bold, italic, underline, strike, size, color or align",
            ),
        ),
        pptx_refusal_on(
            "format_text",
            "size",
            BASIC_PPTX,
            json!([{ "op": "format_text", "slide": 1, "find": "Alpha", "size": 5000 }]),
            Reason::contains("size must be between 1 and 4000 points, got: 5000"),
        ),
        pptx_refusal_on(
            "format_text",
            "align",
            BASIC_PPTX,
            json!([{ "op": "format_text", "slide": 1, "find": "Alpha", "align": "middle" }]),
            Reason::contains("align must be left, center, right or justify, got: \"middle\""),
        ),
        pptx_refusal_on(
            "format_text",
            "color",
            BASIC_PPTX,
            json!([{ "op": "format_text", "slide": 1, "find": "Alpha", "color": "12" }]),
            Reason::contains("color must be 6 hex digits, with an optional leading \"#\", got: 12"),
        ),
        // `format_text` searches every paragraph on the slide, a table cell's included, so a cell
        // address would be answered with matches the caller did not scope: it is refused, and the
        // sentence names the two operations that do take one.
        pptx_refusal_on(
            "format_text",
            "cell_address",
            RICH_PPTX,
            json!([{ "op": "format_text", "slide": 1, "find": "A1", "bold": true, "table": 1, "row": 1, "cell": 1 }]),
            Reason::contains(
                "a table cell is addressed by add_paragraph and remove_paragraph; this operation addresses every match on the slide, table cells included",
            ),
        ),
        pptx_refusal_on(
            "add_slide",
            "bullets_many",
            BASIC_PPTX,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": too_many_bullets() }]),
            Reason::contains("a slide may hold at most 100 bullets, got: 101"),
        ),
        pptx_refusal_on(
            "add_slide",
            "bullets_not_list",
            BASIC_PPTX,
            json!([{ "op": "add_slide", "after": 1, "title": "Inserted", "bullets": "one" }]),
            Reason::contains("bullets must be a list"),
        ),
        pptx_refusal_on(
            "add_slide",
            "after_missing",
            BASIC_PPTX,
            json!([{ "op": "add_slide", "after": 99, "title": "Inserted" }]),
            Reason::contains("no slide 99: this presentation has 3 slide(s)"),
        ),
        // Appending is what reaches the missing list: a named position is refused earlier, for the
        // list that is there not being the numbering the reading shows.
        pptx_refusal_on(
            "add_slide",
            "no_slide_list",
            PPTX_NO_SLIDE_LIST,
            json!([{ "op": "add_slide", "title": "Inserted" }]),
            Reason::contains("the presentation has no slide list to add a slide to"),
        ),
        pptx_refusal_on(
            "replace_text",
            "no_slide",
            BASIC_PPTX,
            json!([{ "op": "replace_text", "slide": 99, "find": "Alpha", "replace": "Bravo" }]),
            Reason::contains("no slide 99: this presentation has 3 slide(s)"),
        ),
        pptx_refusal_on(
            "move_slide",
            "no_position",
            BASIC_PPTX,
            json!([{ "op": "move_slide", "slide": 1, "to": 99 }]),
            Reason::contains("no position 99: this presentation has 3 slide(s)"),
        ),
        pptx_refusal_on(
            "move_slide",
            "already_there",
            BASIC_PPTX,
            json!([{ "op": "move_slide", "slide": 2, "to": 2 }]),
            Reason::contains(
                "slide 2 is already at position 2 — moving it there would change nothing",
            ),
        ),
        pptx_refusal_on(
            "add_table",
            "empty",
            BASIC_PPTX,
            json!([{ "op": "add_table", "slide": 1 }]),
            Reason::contains(
                "the table states no rows and no headers — hint: give it at least one row or one header",
            ),
        ),
        pptx_refusal_on(
            "add_table",
            "rows_not_arrays",
            BASIC_PPTX,
            json!([{ "op": "add_table", "slide": 1, "rows": ["not an array"] }]),
            Reason::contains("a table's rows must be arrays of cells"),
        ),
        // ── the notes a slide does not hold ──────────────────────────────────────────────────
        pptx_refusal_on(
            "replace_notes",
            "no_notes",
            BASIC_PPTX,
            json!([{ "op": "replace_notes", "slide": 2, "find": "Note", "replace": "Replaced" }]),
            Reason::contains("slide 2 has no speaker notes to replace text in"),
        ),
        pptx_refusal_on(
            "remove_notes",
            "no_notes",
            BASIC_PPTX,
            json!([{ "op": "remove_notes", "slide": 2, "find": "Note" }]),
            Reason::contains("slide 2 has no speaker notes to remove text from"),
        ),
        // The notes are one paragraph per line, so a fragment copied across two of them reaches
        // across a paragraph boundary exactly as a slide's does.
        pptx_refusal_on(
            "replace_notes",
            "across",
            PPTX_NOTES_TWO,
            json!([{ "op": "replace_notes", "slide": 1, "find": "Note\none", "replace": "x" }]),
            Reason::contains(
                "the text \"Note\\none\" is not in the speaker notes of slide 1: the fragment reaches across a paragraph boundary, and a notes edit addresses one paragraph at a time",
            ),
        ),
        pptx_refusal_on(
            "replace_notes",
            "indent",
            BASIC_PPTX,
            json!([{ "op": "replace_notes", "slide": 1, "find": " Note one", "replace": "x" }]),
            Reason::contains(
                "the text \" Note one\" is not in the speaker notes of slide 1: the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for \"Note one\"",
            ),
        ),
        pptx_refusal_on(
            "replace_notes",
            "label",
            BASIC_PPTX,
            json!([{ "op": "replace_notes", "slide": 1, "find": "Slide 1 notes:", "replace": "x" }]),
            Reason::contains(
                "the text \"Slide 1 notes:\" is not in the speaker notes of slide 1: \"Slide 1 notes:\" is a label the reader prints, not text in the notes",
            ),
        ),
        // A slide that already holds notes gains the paragraph at the end of its notes body.
        pptx_edit(
            "add_notes",
            Some("existing_notes"),
            PPTX_NOTES_TWO,
            json!([{ "op": "add_notes", "slide": 1, "text": "Second note" }]),
            vec![
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Second note",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 1,
                    text: "Note",
                    present: true,
                },
            ],
        ),
        // A notes slide a deck's declared master is not the first one it holds: the part is wired to
        // the master the presentation names, which the part-by-part comparison proves.
        pptx_edit(
            "add_notes",
            Some("declared_master"),
            PPTX_TWO_NOTES_MASTERS,
            json!([{ "op": "add_notes", "slide": 2, "text": "Fresh notes" }]),
            vec![
                Effect::PartPresent {
                    output: None,
                    part: "ppt/notesSlides/notesSlide1.xml",
                    present: true,
                },
                Effect::NotesText {
                    output: None,
                    slide: 2,
                    text: "Fresh notes",
                    present: true,
                },
            ],
        ),
        // ── the text a diagram and a comment hold ────────────────────────────────────────────
        // A diagram's text is what a reading showed and no presentation edit changes, so a find of
        // it is refused for what it really is.
        with_diagram_text(
            pptx_refusal_on(
                "replace_text",
                "diagram",
                DIAGRAM_MEDIA_PPTX,
                json!([{ "op": "replace_text", "slide": 1, "find": "North", "replace": "South" }]),
                Reason::contains(
                    "the text \"North\" is inside a diagram on slide 1, whose text a presentation edit does not change",
                ),
            ),
            diagram_text(),
        ),
        // The same refusal on the deck whose first slide carries a chart, a picture and a comment
        // beside its diagram: the map is derived from the whole package and keyed by the part the
        // writer addressed, so a part it mis-keys would be missed here.
        with_diagram_text(
            pptx_refusal_on(
                "replace_text",
                "assets_diagram",
                PPTX_ASSETS,
                json!([{ "op": "replace_text", "slide": 1, "find": "Chart flow", "replace": "Flow" }]),
                Reason::contains(
                    "the text \"Chart flow\" is inside a diagram on slide 1, whose text a presentation edit does not change",
                ),
            ),
            json!({ "ppt/slides/slide1.xml": ["Chart flow"] }),
        ),
        // The copy is a new part with no diagram text of its own: the same find on it is a plain
        // miss rather than the diagram's own refusal.
        with_diagram_text(
            pptx_refusal_on(
                "duplicate_slide",
                "diagram_then_find",
                DIAGRAM_MEDIA_PPTX,
                json!([
                    { "op": "duplicate_slide", "slide": 1 },
                    { "op": "replace_text", "slide": 2, "find": "North", "replace": "South" },
                ]),
                Reason::contains("the text \"North\" is not on slide 2"),
            ),
            diagram_text(),
        ),
        // A comment's text is never named as the slide's, so a find of it is a plain miss.
        pptx_refusal_on(
            "replace_text",
            "comment",
            RICH_PPTX,
            json!([{ "op": "replace_text", "slide": 2, "find": "needs a citation", "replace": "x" }]),
            Reason::contains("the text \"needs a citation\" is not on slide 2"),
        ),
        // A slide text op on a deck with a diagram carries the diagram text even when its find is
        // the slide's own title.
        with_diagram_text(
            pptx_edit(
                "replace_text",
                Some("diagram_deck"),
                DIAGRAM_MEDIA_PPTX,
                json!([{ "op": "replace_text", "slide": 1, "find": "Diagram", "replace": "Flow" }]),
                vec![
                    Effect::SlideText {
                        output: None,
                        slide: 1,
                        text: "Flow",
                        present: true,
                    },
                    Effect::SlideText {
                        output: None,
                        slide: 1,
                        text: "Diagram",
                        present: false,
                    },
                ],
            ),
            diagram_text(),
        ),
    ]
}

// ── the PDF actions ───────────────────────────────────────────────────────────────────────────

fn pdf_cases() -> Vec<Case> {
    let mut cases = vec![
        produced(
            Family::Pdf,
            "pdf_merge",
            None,
            vec![MERGE_A_PDF, MERGE_B_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/a.pdf", "$in/b.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageText {
                    output: None,
                    page: 2,
                    text: "Page one text",
                },
            ],
        ),
        // Two outputs, so every effect names the part it reads.
        produced(
            Family::Pdf,
            "pdf_split",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_split",
                "input": "$in/basic.pdf",
                "groups": [[1], [2]],
                "outputs": ["$out/basic_part1.pdf", "$out/basic_part2.pdf"],
            }),
            vec!["basic_part1.pdf", "basic_part2.pdf"],
            vec![
                Effect::PageCount {
                    output: Some("basic_part1.pdf"),
                    count: 1,
                },
                Effect::PageText {
                    output: Some("basic_part1.pdf"),
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageCount {
                    output: Some("basic_part2.pdf"),
                    count: 1,
                },
                Effect::PageText {
                    output: Some("basic_part2.pdf"),
                    page: 0,
                    text: "Page two text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_split",
            Some("repeated_page"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_split",
                "input": "$in/basic.pdf",
                "groups": [[1, 1]],
                "outputs": ["$out/basic_part1.pdf"],
            }),
            vec!["basic_part1.pdf"],
            vec![
                Effect::PageCount {
                    output: Some("basic_part1.pdf"),
                    count: 2,
                },
                Effect::PageText {
                    output: Some("basic_part1.pdf"),
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageText {
                    output: Some("basic_part1.pdf"),
                    page: 1,
                    text: "Page one text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_rotate",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/basic.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 90,
                },
            ],
        ),
        // A hybrid file turned, not filled: pdf-lib is never asked for the form, so
        // the entry stays and the model records it. Only a fill drops it.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("hybrid_form"),
            vec![HYBRID_FORM_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/hybrid-form.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::FormXfa {
                    output: None,
                    present: true,
                },
            ],
        )
        .named("hybrid_form"),
        // An in-place action reads and writes one page object once per name, so the second read
        // sees the turn the first write left: both names show two quarter turns.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("repeated_page"),
            vec![REPEATED_PAGE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/repeated-page.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 180,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 180,
                },
            ],
        ),
        // The same double read through a crop: the second pass crops what the first left, so the
        // stored box is the crop of the crop.
        produced(
            Family::Pdf,
            "pdf_crop",
            Some("repeated_page"),
            vec![REPEATED_PAGE_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/repeated-page.pdf",
                "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
                "pages": "all",
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Crop,
                    value: [89.292, 505.134, 238.112, 715.6065],
                },
                Effect::PageBox {
                    output: None,
                    page: 1,
                    which: BoxKind::Crop,
                    value: [89.292, 505.134, 238.112, 715.6065],
                },
            ],
        ),
        // The same double read through a resize, on a page whose box it inherits and whose
        // annotation moves with the content: the second pass fits what the first left, so both
        // names end at the asked size with the annotation moved once.
        produced(
            Family::Pdf,
            "pdf_resize",
            Some("repeated_page"),
            vec![REPEATED_PAGE_ANNOTATED_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/repeated-page-annotated.pdf",
                "width": 300,
                "height": 300,
                "pages": "all",
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Media,
                    value: [0.0, 541.89, 300.0, 841.89],
                },
                Effect::PageBox {
                    output: None,
                    page: 1,
                    which: BoxKind::Media,
                    value: [0.0, 541.89, 300.0, 841.89],
                },
                Effect::PageAnnot {
                    output: None,
                    page: 0,
                    index: 0,
                    subtype: "Text",
                    rect: [61.7557, 559.7071, 65.3191, 563.2705],
                },
                Effect::PageAnnot {
                    output: None,
                    page: 1,
                    index: 0,
                    subtype: "Text",
                    rect: [61.7557, 559.7071, 65.3191, 563.2705],
                },
            ],
        ),
        // The area is a fraction of what the page shows, measured from the displayed top-left, so
        // on a page showing its whole A4 media box with no rotation the box is
        // `x0 = 0.1·595.28 = 59.528`, `x1 = (0.1+0.5)·595.28 = 357.168`,
        // `y1 = 841.89 − 0.1·841.89 = 757.701`, `y0 = 841.89 − 0.6·841.89 = 336.756`.
        produced(
            Family::Pdf,
            "pdf_crop",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/basic.pdf",
                "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![Effect::PageBox {
                output: None,
                page: 0,
                which: BoxKind::Crop,
                value: [59.528, 336.756, 357.168, 757.701],
            }],
        ),
        // The page keeps its proportions and is centred in the size asked for, so the new box is
        // 400×500 anchored at the top of the old one: `y0 = 841.89 − 500 = 341.89`.
        produced(
            Family::Pdf,
            "pdf_resize",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/basic.pdf",
                "width": 400,
                "height": 500,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Media,
                    value: [0.0, 341.89, 400.0, 841.89],
                },
                Effect::PageBox {
                    output: None,
                    page: 1,
                    which: BoxKind::Media,
                    value: [0.0, 0.0, 595.28, 841.89],
                },
            ],
        ),
        // The rotated fixture states its turn on the page tree, so every one of these cases proves
        // the inherited turn is resolved before anything is placed on the page.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("rotated_page"),
            vec![ROTATED_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/rotated.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![Effect::PageRotate {
                output: None,
                page: 0,
                degrees: 180,
            }],
        ),
        // A crop is a fraction of what the page SHOWS, measured from the displayed top-left: the
        // page is turned a quarter, so its displayed size is 841.89 by 595.28 and the user-space box
        // is the rectangle's four mapped corners.
        produced(
            Family::Pdf,
            "pdf_crop",
            Some("rotated_page"),
            vec![ROTATED_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/rotated.pdf",
                "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Crop,
                    value: [59.528, 84.189, 357.168, 505.134],
                },
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
            ],
        ),
        // A resize fits the displayed page into the asked size and centres it: on a quarter-turned
        // page the stored media box is the asked size with its sides swapped.
        produced(
            Family::Pdf,
            "pdf_resize",
            Some("rotated_page"),
            vec![ROTATED_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/rotated.pdf",
                "width": 400,
                "height": 500,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Media,
                    value: [0.0, 0.0, 500.0, 400.0],
                },
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
            ],
        ),
        // The rich document merged into the basic one: the pages and what sits on them come
        // across, and nothing of the source's catalog does.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("rich"),
            vec![RICH_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/rich.pdf", "$in/basic.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Rich page one",
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::PageText {
                    output: None,
                    page: 2,
                    text: "Page one text",
                },
            ],
        ),
        // In place, the same document keeps its description, its picture and its form: only the
        // turn changes.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("rich"),
            vec![RICH_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/rich.pdf",
                "degrees": 180,
                "pages": [1],
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 180,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 0,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Rich page one",
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "Rich document",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_crop",
            Some("rich"),
            vec![RICH_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/rich.pdf",
                "area": { "x": 0, "y": 0, "width": 0.5, "height": 0.5 },
                "pages": [2],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 1,
                    which: BoxKind::Crop,
                    value: [0.0, 420.945, 297.64, 841.89],
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Rich page two",
                },
                Effect::Info {
                    output: None,
                    key: "author",
                    value: "Ada",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_resize",
            Some("rich"),
            vec![RICH_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/rich.pdf",
                "width": 400,
                "height": 400,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Media,
                    value: [0.0, 441.89, 400.0, 841.89],
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Rich page one",
                },
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::Info {
                    output: None,
                    key: "subject",
                    value: "Everything it holds",
                },
            ],
        ),
        // An annotation with no geometry cannot follow the content: the answer says so, once, for
        // the pages it happened on.
        produced(
            Family::Pdf,
            "pdf_resize",
            Some("no_geometry"),
            vec![NO_GEOMETRY_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/no-geometry.pdf",
                "width": 400,
                "height": 500,
                "pages": "all",
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![Effect::PageBox {
                output: None,
                page: 0,
                which: BoxKind::Media,
                value: [0.0, 341.89, 400.0, 841.89],
            }],
        ),
        // Two distinct documents, so the order the pages land in is judged rather than assumed.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("order"),
            vec![MERGE_A_PDF, MERGE_C_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/a.pdf", "$in/c.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 3,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageText {
                    output: None,
                    page: 2,
                    text: "Third document text",
                },
            ],
        ),
        // One input is not refused: the crate adds no minimum of its own. The rich document is the
        // one to merge alone, because a copy of it would still carry the description a merge drops —
        // merging the basic document alone produces the very file a copy is, so that case could not
        // tell a merge from a copy.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("one_input"),
            vec![RICH_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/rich.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Rich page one",
                },
                // A merge builds a fresh description: the source's title is not carried, and an
                // absent field reads as the empty string.
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "",
                },
            ],
        ),
        // No input at all is not refused either: a document with no page takes the one the writer
        // gives a document it builds with none.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("no_inputs"),
            vec![],
            json!({
                "op": "pdf_merge",
                "inputs": [],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 1,
                },
                Effect::PageBox {
                    output: None,
                    page: 0,
                    which: BoxKind::Media,
                    value: [0.0, 0.0, 595.28, 841.89],
                },
            ],
        ),
        // A description passed to each action: a fresh document starts with the caller's, an edit
        // keeps the file's own and adds the caller's.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("described"),
            vec![MERGE_A_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/a.pdf"],
                "metadata": {
                    "title": "Merged title",
                    "author": "Ada",
                    "subject": "Two pages",
                    "keywords": "one, two",
                },
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "Merged title",
                },
                Effect::Info {
                    output: None,
                    key: "author",
                    value: "Ada",
                },
                Effect::Info {
                    output: None,
                    key: "subject",
                    value: "Two pages",
                },
                Effect::Info {
                    output: None,
                    key: "keywords",
                    value: "one, two",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_split",
            Some("described"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_split",
                "input": "$in/basic.pdf",
                "groups": [[1], [2]],
                "metadata": { "title": "Split title" },
                "outputs": ["$out/basic_part1.pdf", "$out/basic_part2.pdf"],
            }),
            vec!["basic_part1.pdf", "basic_part2.pdf"],
            vec![
                Effect::Info {
                    output: Some("basic_part1.pdf"),
                    key: "title",
                    value: "Split title",
                },
                Effect::Info {
                    output: Some("basic_part2.pdf"),
                    key: "title",
                    value: "Split title",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("described"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/basic.pdf",
                "degrees": 90,
                "pages": [1],
                "metadata": { "title": "Turned" },
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::Info {
                    output: None,
                    key: "title",
                    value: "Turned",
                },
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_crop",
            Some("described"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/basic.pdf",
                "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "metadata": { "author": "Ada" },
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![Effect::Info {
                output: None,
                key: "author",
                value: "Ada",
            }],
        ),
        produced(
            Family::Pdf,
            "pdf_resize",
            Some("described"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/basic.pdf",
                "width": 400,
                "height": 500,
                "pages": [1],
                "metadata": { "subject": "Fitted" },
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![Effect::Info {
                output: None,
                key: "subject",
                value: "Fitted",
            }],
        ),
        produced(
            Family::Pdf,
            "pdf_text",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Stamped",
                "pages": [1],
                "x": 100,
                "y": 200,
                "size": 24,
                "color": "FF0000",
                "rotate": 0,
                "stamp": false,
                "output": "$out/stamped.pdf",
            }),
            vec!["stamped.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Stamped",
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_image",
            None,
            vec![PICTURE_PDF, PICTURE_JPEG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.jpg",
                "pages": [1],
                "x": 50,
                "y": 50,
                "width": 100,
                "height": 50,
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![Effect::PageImages {
                output: None,
                page: 0,
                count: 2,
            }],
        ),
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("keep_fields"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": {
                    "name": "Ada",
                    "agree": true,
                    "choice": "two",
                    "colour": "green",
                },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "Ada",
                },
                // A checked box's value is the name of the appearance state it took, which is the
                // one the file declares for a checked box.
                Effect::FormValue {
                    output: None,
                    field: "agree",
                    value: "Yes",
                },
                Effect::FormState {
                    output: None,
                    field: "agree",
                    state: "Yes",
                },
                Effect::FormValue {
                    output: None,
                    field: "choice",
                    value: "two",
                },
                Effect::FormState {
                    output: None,
                    field: "choice",
                    state: "two",
                },
                Effect::FormValue {
                    output: None,
                    field: "colour",
                    value: "green",
                },
                // What the appearance draws is the value, read through the font the file states.
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "Ada",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "colour",
                    text: "green",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("flatten"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": {
                    "name": "Ada",
                    "agree": true,
                    "choice": "two",
                    "colour": "green",
                },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormFlattened { output: None },
                // A flatten paints each widget's appearance as a form XObject rather than merely
                // dropping the fields: five widgets, one form each.
                Effect::PageForms {
                    output: None,
                    page: 0,
                    count: 5,
                },
                // The drawn text is what a flattened form is judged by.
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "Ada",
                },
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "green",
                },
            ],
        ),
        // `flatten` is read for JavaScript truth, so an empty list flattens as `true` does.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("flatten"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": {
                    "name": "Ada",
                    "agree": true,
                    "choice": "two",
                    "colour": "green",
                },
                "flatten": [],
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormFlattened { output: None },
                Effect::PageForms {
                    output: None,
                    page: 0,
                    count: 5,
                },
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "Ada",
                },
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "green",
                },
            ],
        )
        .named("flatten_empty_list"),
        // ── drawing text into a page ────────────────────────────────────────────────────────────
        produced(
            Family::Pdf,
            "pdf_text",
            Some("stamp"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "AVATAR",
                "pages": [1],
                "x": 100,
                "y": 200,
                "size": 24,
                "color": "FF0000",
                "rotate": 0,
                "stamp": true,
                "output": "$out/stamped.pdf",
            }),
            vec!["stamped.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "AVATAR",
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        )
        .named("stamp"),
        // A flag is read for JavaScript truth, so an empty list is a stamp as much as `true` is: a
        // port that tested for content, or for identity with `true`, would draw no border.
        produced(
            Family::Pdf,
            "pdf_text",
            Some("stamp"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "AVATAR",
                "pages": [1],
                "x": 100,
                "y": 200,
                "size": 24,
                "color": "FF0000",
                "rotate": 0,
                "stamp": [],
                "output": "$out/stamped.pdf",
            }),
            vec!["stamped.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "AVATAR",
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        )
        .named("stamp_empty_list"),
        produced(
            Family::Pdf,
            "pdf_text",
            Some("defaults"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Привет Ω",
                "pages": [1],
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            vec![Effect::PageText {
                output: None,
                page: 0,
                text: "Привет Ω",
            }],
        )
        .named("defaults"),
        // No other case draws a run at a non-zero turn, so this is what exercises the model's
        // rotation field: a comparison nobody exercises is not a comparison.
        produced(
            Family::Pdf,
            "pdf_text",
            Some("turned"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Turned",
                "pages": [1],
                "x": 100,
                "y": 200,
                "size": 18,
                "rotate": 45,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            vec![Effect::PageText {
                output: None,
                page: 0,
                text: "Turned",
            }],
        )
        .named("turned"),
        // A Latin run with a Georgian letter between its halves: the letter is drawn from the face
        // the crate carries for Georgian, in its own run, so the page reads as the document wrote it
        // rather than as the two Latin runs the writer's own face alone could draw. Both faces are
        // the crate's own, so the transcript is the same on every machine.
        produced(
            Family::Pdf,
            "pdf_text",
            Some("carried_face"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "AB\u{10d0}CD",
                "pages": [1],
                "x": 100,
                "y": 200,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            vec![
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "AB",
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "\u{10d0}",
                },
            ],
        )
        .named("carried_face"),
        produced(
            Family::Pdf,
            "pdf_text",
            Some("off_page"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Off the page",
                "pages": [1],
                "x": -100,
                "y": 100,
                "size": 24,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            vec![Effect::PageText {
                output: None,
                page: 0,
                text: "Off the page",
            }],
        )
        .named("off_page"),
        produced(
            Family::Pdf,
            "pdf_text",
            Some("described"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Hello",
                "pages": [1],
                "x": 100,
                "y": 200,
                "metadata": {
                    "title": "Stamped",
                    "author": "Ada",
                    "subject": "Text",
                    "keywords": "stamp",
                },
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            vec![
                Effect::Info { output: None, key: "title", value: "Stamped" },
                Effect::Info { output: None, key: "author", value: "Ada" },
                Effect::Info { output: None, key: "subject", value: "Text" },
                Effect::Info { output: None, key: "keywords", value: "stamp" },
            ],
        )
        .named("described"),
        declined(
            Family::Pdf,
            "pdf_text",
            Some("size"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Hello",
                "pages": [1],
                "size": 0,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            Expect::Refused(Reason::contains(
                "\"size\" must be greater than 0 and at most 20000 points, got 0",
            )),
        )
        .named("refused_size"),
        declined(
            Family::Pdf,
            "pdf_text",
            Some("color"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Hello",
                "pages": [1],
                "color": "red",
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            Expect::Refused(Reason::contains(
                "color must be 6 hex digits, with an optional leading \"#\", got: red",
            )),
        )
        .named("refused_color"),
        declined(
            Family::Pdf,
            "pdf_text",
            Some("opacity"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Hello",
                "pages": [1],
                "opacity": 0,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            Expect::Refused(Reason::contains(
                "\"opacity\" must be greater than 0 and at most 1, got: 0",
            )),
        )
        .named("refused_opacity"),
        declined(
            Family::Pdf,
            "pdf_text",
            Some("point"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_text",
                "input": "$in/basic.pdf",
                "text": "Hello",
                "pages": [1],
                "x": 20001,
                "output": "$out/text.pdf",
            }),
            vec!["text.pdf"],
            Expect::Refused(Reason::contains(
                "\"x\" must be within ±20000 points, got 20001",
            )),
        )
        .named("refused_point"),
        // ── placing a picture ───────────────────────────────────────────────────────────────────
        produced(
            Family::Pdf,
            "pdf_image",
            Some("png_fitted"),
            vec![PICTURE_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![Effect::PageImages {
                output: None,
                page: 0,
                count: 2,
            }],
        )
        .named("png_fitted"),
        // The same picture with one byte of its image chunk's checksum flipped: the engine's
        // decoder never checks one, so the writer embeds it rather than refusing a damaged file.
        produced(
            Family::Pdf,
            "pdf_image",
            Some("stale_crc"),
            vec![PICTURE_PDF, PICTURE_STALE_CRC_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/stale-crc.png",
                "pages": [1],
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![Effect::PageImages {
                output: None,
                page: 0,
                count: 2,
            }],
        )
        .named("stale_crc"),
        produced(
            Family::Pdf,
            "pdf_image",
            Some("png_sized"),
            vec![PICTURE_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "x": 50,
                "y": 50,
                "width": 120,
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 2,
                },
                Effect::ImagePlacement {
                    output: None,
                    page: 0,
                    index: 1,
                    matrix: [120.0, 0.0, 0.0, 60.0, 50.0, 50.0],
                },
            ],
        )
        .named("png_sized"),
        produced(
            Family::Pdf,
            "pdf_image",
            Some("turned"),
            vec![ROTATED_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/rotated.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![
                Effect::PageImages {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::ImagePlacement {
                    output: None,
                    page: 0,
                    index: 0,
                    matrix: [0.0, 3.0, -1.5, 0.0, 57.5, 56.0],
                },
            ],
        )
        .named("turned"),
        produced(
            Family::Pdf,
            "pdf_image",
            Some("off_page"),
            vec![PICTURE_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "x": -50,
                "y": 50,
                "width": 120,
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![Effect::PageImages {
                output: None,
                page: 0,
                count: 2,
            }],
        )
        .named("off_page"),
        produced(
            Family::Pdf,
            "pdf_image",
            Some("described"),
            vec![PICTURE_PDF, PICTURE_JPEG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.jpg",
                "pages": [1],
                "width": 100,
                "height": 50,
                "metadata": { "title": "Placed", "author": "Ada" },
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            vec![
                Effect::Info { output: None, key: "title", value: "Placed" },
                Effect::Info { output: None, key: "author", value: "Ada" },
            ],
        )
        .named("described"),
        declined(
            Family::Pdf,
            "pdf_image",
            Some("webp"),
            vec![PICTURE_PDF, PICTURE_WEBP],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.webp",
                "pages": [1],
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            Expect::Refused(Reason::contains(
                "a PDF cannot embed picture.webp: a PDF holds a picture as PNG or JPEG — convert the WebP picture first",
            )),
        )
        .named("refused_webp"),
        declined(
            Family::Pdf,
            "pdf_image",
            Some("broken_png"),
            vec![PICTURE_PDF, PICTURE_BROKEN_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/broken.png",
                "pages": [1],
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            Expect::Refused(Reason::contains(
                "cannot embed broken.png as a PNG image: the file's bytes are not a whole PNG image",
            )),
        )
        .named("refused_broken_png"),
        declined(
            Family::Pdf,
            "pdf_image",
            Some("side"),
            vec![PICTURE_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "width": 0,
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            Expect::Refused(Reason::contains(
                "an image's width and height must be greater than 0 and at most 20000 points, got: 0",
            )),
        )
        .named("refused_side"),
        declined(
            Family::Pdf,
            "pdf_image",
            Some("implied_side"),
            vec![PICTURE_PDF, PICTURE_PNG],
            json!({
                "op": "pdf_image",
                "input": "$in/picture.pdf",
                "image": "$in/picture.png",
                "pages": [1],
                "height": 20000,
                "output": "$out/drawn.pdf",
            }),
            vec!["drawn.pdf"],
            Expect::Refused(Reason::contains(
                "an image's width implied by its height must be greater than 0 and at most 20000 points, got: 40000",
            )),
        )
        .named("refused_implied_side"),
        // ── filling a form ──────────────────────────────────────────────────────────────────────
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("greek"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "name": "Привет Ω" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue { output: None, field: "name", value: "Привет Ω" },
                Effect::FormAppearance { output: None, field: "name", text: "Привет Ω" },
            ],
        )
        .named("greek"),
        // A Latin value with a Georgian letter in it, which the engine's own face cannot draw: the
        // value is drawn in the face the crate carries for Georgian, and the appearance the fill
        // regenerates draws it too. Both faces are the crate's own, so the transcript is the same on
        // every machine.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("carried_face"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "name": "Hello \u{10d0}" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "Hello \u{10d0}",
                },
                // The appearance draws the Latin and the Georgian letter in two faces, so the
                // transcript states them as two runs: each is drawn, in the face that carries it.
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "Hello ",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "\u{10d0}",
                },
            ],
        )
        .named("carried_face"),
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("buttons"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "agree": false, "choice": "one" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue { output: None, field: "agree", value: "Off" },
                Effect::FormState { output: None, field: "agree", state: "Off" },
                Effect::FormValue { output: None, field: "choice", value: "one" },
                Effect::FormState { output: None, field: "choice", state: "one" },
            ],
        )
        .named("buttons"),
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("flatten_greek"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": {
                    "name": "Привет Ω",
                    "agree": true,
                    "choice": "two",
                    "colour": "green",
                },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormFlattened { output: None },
                Effect::PageForms { output: None, page: 0, count: 5 },
                Effect::PageAppearanceText { output: None, page: 0, text: "Привет Ω" },
            ],
        )
        .named("flatten_greek"),
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("described"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "metadata": { "title": "Filled", "subject": "Form" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::Info { output: None, key: "title", value: "Filled" },
                Effect::Info { output: None, key: "subject", value: "Form" },
            ],
        )
        .named("described"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("missing_field"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "nope": "x" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "no such form field: nope; this document has: name (text), agree (checkbox), \
                 choice (radio; options: one, two), colour (choice; options: red, green, blue)",
            )),
        )
        .named("refused_missing_field"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("unfillable"),
            vec![PUSHBUTTON_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/pushbutton-form.pdf",
                "values": { "button": "x" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "form field \"button\" cannot take a value — it is not a fillable field; \
                 this document has: no fillable fields",
            )),
        )
        .named("refused_unfillable"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("option"),
            vec![OPTION_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/option-form.pdf",
                "values": { "fruit": "plum" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "form field \"fruit\" takes one of: apple, pear; got: plum",
            )),
        )
        .named("refused_option"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("no_choice"),
            vec![EMPTY_CHOICE_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/empty-choice-form.pdf",
                "values": { "fruit": "apple" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "form field \"fruit\" offers no choice to select; this document has: note (text)",
            )),
        )
        .named("refused_no_choice"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("checkbox_state"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "agree": "Yes" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "form field \"agree\" is a checkbox and takes true or false, got: \"Yes\"",
            )),
        )
        .named("refused_checkbox_state"),
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("structure"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "name": { "first": "Ada" } },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "the value for \"name\" must be text, a number or a boolean, not a structure",
            )),
        )
        .named("refused_structure"),
        // The value map is absent: the walk faults on `undefined`, so the class is the engine's own
        // and nothing is written.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("values"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("no_values"),
        // A value map with no entries — a number or a boolean — produces the form unchanged: the
        // runtime's own `Object.entries` visits nothing, so nothing is checked or filled.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("values"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": 5,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::PageCount {
                output: None,
                count: 1,
            }],
        )
        .named("scalar"),
        // A string is indexed like a map: its entries are its code units, so the first name is "0",
        // which no form holds. The refusal is the field lookup's own.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("values"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": "Ada",
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                "no such form field: 0; this document has: name (text), agree (checkbox), \
                 choice (radio; options: one, two), colour (choice; options: red, green, blue)",
            )),
        )
        .named("string"),
        // A list is indexed the same way, and a structure among its entries is refused by that
        // index before any field is looked up.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("values"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": [{ "first": "Ada" }],
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains(
                r#"the value for "0" must be text, a number or a boolean, not a structure"#,
            )),
        )
        .named("list"),
        // ── the shapes a fill's appearance lays out ──────────────────────────────────────────────
        // A multi-line field wraps its value at the size the writer's fitter chooses: the
        // appearance is an array of runs, so the split itself is part of the record.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("multiline"),
            vec![MULTILINE_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/multiline-form.pdf",
                "values": { "name": "the quick brown fox jumps over the lazy dog" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "the quick brown fox jumps over the lazy dog",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "the quick brown",
                },
            ],
        )
        .named("multiline"),
        // A single-line field merges its value's line breaks: the whole value is drawn on one line.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("newline"),
            vec![FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/form.pdf",
                "values": { "name": "line one\nline two" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::FormAppearance {
                output: None,
                field: "name",
                text: "line one line two",
            }],
        )
        .named("newline"),
        // A text field whose normal appearance is a state dictionary rather than a stream: the
        // engine regenerates it, so the value is what the appearance draws.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("state_appearance"),
            vec![STATE_APPEARANCE_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/state-appearance-form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::FormAppearance {
                output: None,
                field: "name",
                text: "Ada",
            }],
        )
        .named("state_appearance"),
        // The same field stating a 9-point size: the value wraps where that size puts it, which is
        // a different split from the fitted one.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("stated_size"),
            vec![STATED_SIZE_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/stated-size-form.pdf",
                "values": { "name": "the quick brown fox jumps over the lazy dog" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::FormAppearance {
                output: None,
                field: "name",
                text: "the quick brown fox",
            }],
        )
        .named("stated_size"),
        // A value past the field's own `/MaxLen`: pdf-lib's own failure, in its own words.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("max_length"),
            vec![MAX_LENGTH_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/max-length-form.pdf",
                "values": { "name": "longer" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::contains(
                "Attempted to set text with length=6 for TextField with maxLength=3 and name=name",
            )),
        )
        .named("refused_max_length"),
        // A combed field draws one character per cell: the appearance is one run per character,
        // not the value as one line.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("combed"),
            vec![COMBED_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/combed-form.pdf",
                "values": { "name": "abc" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "abc",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "c",
                },
            ],
        )
        .named("combed"),
        // A combed value wider than its `/MaxLen` cells: the engine's own layout failure, in
        // its own words, raised while the call regenerates the field's appearance.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("combed_overflow"),
            vec![COMBED_OVERFLOW_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/combed-overflow-form.pdf",
                "values": { "other": "ok" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::contains(
                "Failed to layout combed text as lineLength=4 is greater than cellCount=3",
            )),
        )
        .named("refused_combed_overflow"),
        // A push button's caption is drawn into its appearance on every fill.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("pushbutton"),
            vec![PUSHBUTTON_CAPTION_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/pushbutton-caption-form.pdf",
                "values": { "name": "Ada" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "Ada",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "send",
                    text: "Send",
                },
            ],
        )
        .named("pushbutton_caption"),
        // An option list's appearance draws every option it offers, not only the selected one.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("option_list"),
            vec![OPTION_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/option-form.pdf",
                "values": { "fruit": "pear" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "fruit",
                    value: "pear",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "fruit",
                    text: "apple",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "fruit",
                    text: "pear",
                },
            ],
        )
        .named("option_list"),
        // An option list whose `/Opt` entries are `[value, display]` pairs: the appearance lists
        // each pair's display name, not the value the fill was given.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("paired_options"),
            vec![PAIRED_OPTIONS_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/paired-options-form.pdf",
                "values": { "choice": "Two" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "choice",
                    value: "Two",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "choice",
                    text: "One",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "choice",
                    text: "Two",
                },
            ],
        )
        .named("paired_options"),
        // A pair whose second entry is a number rather than text: pdf-lib faults while it reads
        // the options, so the sentence is its own and the case asserts the class alone.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("broken_pair_options"),
            vec![BROKEN_PAIR_OPTIONS_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/broken-pair-options-form.pdf",
                "values": { "choice": "two" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // A radio group whose `/Opt` entries are pairs: pdf-lib's export-value reader takes
        // only top-level strings, so the group offers no option to select and the fill is refused.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("paired_radio"),
            vec![PAIRED_RADIO_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/paired-radio-form.pdf",
                "values": { "choice": "One" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::contains("offers no choice to select")),
        ),
        // A widget that states no rectangle: pdf-lib reads it before it lays the value out, so
        // the fill faults and leaves nothing behind.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("rectless"),
            vec![RECTLESS_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/rectless-form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // The same shape for a button: its appearance provider reads the rectangle before it draws
        // the mark, so setting the box faults rather than drawing one in a box the file never
        // stated.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("rectless_button"),
            vec![RECTLESS_BUTTON_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/rectless-button-form.pdf",
                "values": { "agree": true },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // A button that carries an appearance but no rectangle is not regenerated, so the fault is
        // the flatten's own rectangle read rather than the fill's.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("rectless_flatten"),
            vec![RECTLESS_FLAT_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/rectless-flat-form.pdf",
                "values": { "name": "Ada" },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // A signature field's appearance is never regenerated, so the flatten's own appearance read
        // is what faults: a widget it cannot resolve is not one it skips.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("signature"),
            vec![SIGNATURE_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/signature-form.pdf",
                "values": { "name": "Ada" },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // A field listed as an annotation beside the widget it owns is removed from the list as
        // well, so a flattened page lists neither.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("listed_field"),
            vec![LISTED_FIELD_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/listed-field-form.pdf",
                "values": { "name": "Ada" },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::PageForms {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "Ada",
                },
            ],
        )
        .named("listed_field"),
        // A widget whose `/P` names an object that is not a page: the page it is painted on is the
        // one whose annotations list it, as the engine's own fallback finds it.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("misplaced"),
            vec![MISPLACED_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/misplaced-form.pdf",
                "values": { "name": "Ada" },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::PageForms {
                    output: None,
                    page: 0,
                    count: 1,
                },
                Effect::PageAppearanceText {
                    output: None,
                    page: 0,
                    text: "Ada",
                },
            ],
        )
        .named("misplaced"),
        // A radio group's `/Opt` names the option; the state its widget shows is the on-state at
        // the same index, and `/V` names that state rather than the export value.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("radio_options"),
            vec![RADIO_OPTIONS_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/radio-options-form.pdf",
                "values": { "choice": "Two" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "choice",
                    value: "1",
                },
                Effect::FormState {
                    output: None,
                    field: "choice",
                    state: "1",
                },
            ],
        )
        .named("radio_options"),
        // The export value that outruns the group's on-states: the engine refuses it with
        // pdf-lib's own message, and nothing is written.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("radio_outrun"),
            vec![RADIO_OUTRUN_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/radio-outrun-form.pdf",
                "values": { "choice": "Three" },
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            Expect::Refused(Reason::template(
                "form field \"choice\" cannot take \"Three\": {}",
            )),
        )
        .named("refused_radio_outrun"),
        // ── a form that also names an XFA entry ─────────────────────────────────────────────────
        // A hybrid file carries both ordinary fields and an XFA packet, and a viewer that prefers
        // the packet shows the packet's own form. pdf-lib drops the form's `/XFA`
        // entry when it is asked for the form — before any value is written — so the produced file
        // no longer names the entry and the filled fields are what a viewer shows. The entry is
        // what decides this, not the packet's bytes, which pdf-lib leaves in the file.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("hybrid"),
            vec![HYBRID_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/hybrid-form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "Ada",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "Ada",
                },
                Effect::FormXfa {
                    output: None,
                    present: false,
                },
            ],
        )
        .named("hybrid"),
        // The same hybrid shape with its `/AcroForm` written in the catalog rather than as an object
        // of its own: the entry goes from the dictionary the catalog holds.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("hybrid_direct_form"),
            vec![HYBRID_DIRECT_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/hybrid-direct-form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormValue {
                    output: None,
                    field: "name",
                    value: "Ada",
                },
                Effect::FormAppearance {
                    output: None,
                    field: "name",
                    text: "Ada",
                },
                Effect::FormXfa {
                    output: None,
                    present: false,
                },
            ],
        )
        .named("hybrid_direct_form"),
        // The removal is pdf-lib's side effect of asking for the form, not of writing a value:
        // an empty value map produces the form unchanged, and the entry still goes.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("hybrid_empty_values"),
            vec![HYBRID_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/hybrid-form.pdf",
                "values": {},
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::FormXfa {
                output: None,
                present: false,
            }],
        )
        .named("hybrid_empty_values"),
        // A scalar `values` is answered by producing the form unchanged, and the entry still goes:
        // pdf-lib drops it before any value is applied.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("hybrid_scalar_values"),
            vec![HYBRID_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/hybrid-form.pdf",
                "values": 5,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![Effect::FormXfa {
                output: None,
                present: false,
            }],
        )
        .named("hybrid_scalar_values"),
        // Flattening the hybrid form also leaves no entry named: the AcroForm stays, without fields
        // and without the entry.
        produced(
            Family::Pdf,
            "pdf_form_fill",
            Some("hybrid_flatten"),
            vec![HYBRID_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/hybrid-form.pdf",
                "values": { "name": "Ada" },
                "flatten": true,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            vec![
                Effect::FormFlattened { output: None },
                Effect::FormXfa {
                    output: None,
                    present: false,
                },
            ],
        )
        .named("hybrid_flatten"),
    ];
    // A file whose body is intact and whose index is not: the reader never consults the index, so
    // all five actions answer from the body alone, and the produced file must hold both pages.
    cases.extend(damaged_page_actions("shifted_index", DAMAGED_SHIFTED_PDF));
    cases.extend(damaged_page_actions("absent_index", DAMAGED_NO_INDEX_PDF));
    cases.extend(damaged_page_actions("misplaced_index", DAMAGED_POINTER_PDF));
    // A stream whose stated length is not its own is recovered from its own end marker, on the path
    // that copies what a page reaches and on the path that rewrites every object of the file.
    cases.extend(length_damaged_page_actions(
        "short_length",
        DAMAGED_LENGTH_SHORT_PDF,
    ));
    cases.extend(length_damaged_page_actions(
        "long_length",
        DAMAGED_LENGTH_LONG_PDF,
    ));
    cases.extend(length_damaged_page_actions(
        "absent_length",
        DAMAGED_LENGTH_ABSENT_PDF,
    ));
    // Twelve streams whose stated lengths all miss their end markers: the recovery looks at the place
    // a length names rather than reading the distance to it, so all twelve are recovered.
    cases.push(produced(
        Family::Pdf,
        "pdf_merge",
        Some("long_length_many"),
        vec![DAMAGED_LENGTH_LONG_MANY_PDF, BASIC_PDF],
        json!({
            "op": "pdf_merge",
            "inputs": ["$in/damaged-length-long-many.pdf", "$in/basic.pdf"],
            "output": "$out/merged.pdf",
        }),
        vec!["merged.pdf"],
        vec![
            Effect::PageCount {
                output: None,
                count: 3,
            },
            Effect::PageText {
                output: None,
                page: 0,
                text: "Line 12",
            },
            Effect::PageText {
                output: None,
                page: 1,
                text: "Page one text",
            },
        ],
    ));
    cases.extend([
        // The trailer names a font as its root: the catalog is recovered from the body.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("root_recovered"),
            vec![DAMAGED_ROOT_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/damaged-root.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
            ],
        ),
        // The trailer names the first of the file's two catalogs and the second names a page of its
        // own: the root the file states is the one the engine reads.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("two_catalogs"),
            vec![TWO_CATALOGS_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/two-catalogs.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // An incremental save left the index pointing at the first definition of page one's content.
        // The last definition in the body wins, so the produced page draws the revised text and not
        // the text the index still names.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("last_definition"),
            vec![DAMAGED_INCREMENTAL_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/damaged-incremental.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Revised text",
                },
            ],
        ),
        // A modern file: its objects live in an object stream and its index is a cross-reference
        // stream. A misplaced pointer, an index stream that is gone and a container whose own length
        // is wrong are all recovered from the body.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("object_stream_misplaced_index"),
            vec![DAMAGED_OBJECT_STREAM_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/damaged-object-stream.pdf", "$in/basic.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("index_stream_absent"),
            vec![DAMAGED_INDEX_STREAM_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/damaged-index-stream.pdf", "$in/basic.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream_wrong_length"),
            vec![DAMAGED_OBJECT_STREAM_LENGTH_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/damaged-object-stream-length.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
            ],
        ),
        // A container that decodes to far more than the file that holds it: the engine reads and
        // merges it, so the decode ceiling is the container's own bytes rather than a share of the
        // file's.
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("object_stream_inflated"),
            vec![OBJECT_STREAM_INFLATED_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/object-stream-inflated.pdf", "$in/basic.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // The same modern shape with nothing damaged: it answers exactly as it does today.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream"),
            vec![OBJECT_STREAM_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/object-stream.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![Effect::PageRotate {
                output: None,
                page: 1,
                degrees: 90,
            }],
        ),
        // The same shape whose container is ASCII-hex encoded: the hand-rolled decoder the engine's
        // library has and lopdf does not, judged by the gate rather than only by a unit test.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream_ascii_hex"),
            vec![OBJECT_STREAM_ASCII_HEX_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/object-stream-ascii-hex.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // The same shape whose container states `LZWDecode`, whose table grows a code early; the
        // filler past the last body takes the code width past nine bits, so the table's growth is
        // exercised rather than only its literals.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream_lzw"),
            vec![OBJECT_STREAM_LZW_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/object-stream-lzw.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // The same file whose container states a `/Predictor` the engine never applies — its decoder
        // reads `/EarlyChange` alone — so the objects it holds are read from the bytes the filter
        // states.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream_lzw_predictor"),
            vec![OBJECT_STREAM_LZW_PREDICTOR_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/object-stream-lzw-predictor.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // A container whose own bytes stop short of its end marker: the decoder reads the
        // runs it holds, so the objects inside it are found and the file is edited. A stage that cannot
        // be read past — a Flate stream whose last block is cut — is carried instead, and the file
        // refused, which is the answer the two sides give a container whose objects are lost.
        produced(
            Family::Pdf,
            "pdf_rotate",
            Some("object_stream_truncated_run_length"),
            vec![OBJECT_STREAM_TRUNCATED_RUN_LENGTH_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/object-stream-truncated-run-length.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 90,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("object_stream_truncated_flate"),
            vec![OBJECT_STREAM_TRUNCATED_FLATE_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/object-stream-truncated-flate.pdf", "$in/basic.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 4,
                },
                Effect::PageText {
                    output: None,
                    page: 1,
                    text: "Page two text",
                },
            ],
        ),
        // A null description is the engine's own fault on the two fresh-document paths a page
        // action has, exactly as on `create`: its applier reads a field of the value it is handed.
        // The six actions that load an input normalise a null away first, which is why the guard
        // cannot reach them.
        declined(
            Family::Pdf,
            "pdf_merge",
            None,
            vec![MERGE_A_PDF, MERGE_B_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/a.pdf", "$in/b.pdf"],
                "metadata": null,
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("metadata_null"),
        declined(
            Family::Pdf,
            "pdf_split",
            None,
            vec![BASIC_PDF],
            json!({
                "op": "pdf_split",
                "input": "$in/basic.pdf",
                "groups": [[1], [2]],
                "metadata": null,
                "outputs": ["$out/basic_part1.pdf", "$out/basic_part2.pdf"],
            }),
            vec!["basic_part1.pdf", "basic_part2.pdf"],
            Expect::Failed(Reason::third_party()),
        )
        .named("metadata_null"),
    ]);
    cases
}

/// The two paths a wrong-length stream takes: a merge copies what a page reaches, and a rotation
/// rewrites every object of the file, so both must carry the bytes the body holds.
fn length_damaged_page_actions(sub_operation: &'static str, document: Document) -> Vec<Case> {
    vec![
        damaged_merge(sub_operation, document, 2, Some("Page one text")),
        damaged_rotate(
            sub_operation,
            document,
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
            ],
        ),
    ]
}

/// A rotation of every page of `document`, judged by `effects`: the path that rewrites every object of
/// the file, so a stream the body holds must survive it.
fn damaged_rotate(sub_operation: &'static str, document: Document, effects: Vec<Effect>) -> Case {
    produced(
        Family::Pdf,
        "pdf_rotate",
        Some(sub_operation),
        vec![document],
        json!({
            "op": "pdf_rotate",
            "input": format!("$in/{}", document.name),
            "degrees": 90,
            "pages": "all",
            "output": "$out/rotated.pdf",
        }),
        vec!["rotated.pdf"],
        effects,
    )
}

/// A merge of `document` beside the clean file, which must hold `pages` of the damaged document and
/// the clean file's two: a file merely copied is not what the operation promises. `own` is the text
/// the damaged document's first page draws, when it draws one.
fn damaged_merge(
    sub_operation: &'static str,
    document: Document,
    pages: usize,
    own: Option<&'static str>,
) -> Case {
    let mut effects = vec![Effect::PageCount {
        output: None,
        count: pages + 2,
    }];
    effects.extend(own.map(|text| Effect::PageText {
        output: None,
        page: 0,
        text,
    }));
    effects.push(Effect::PageText {
        output: None,
        page: pages,
        text: "Page one text",
    });
    produced(
        Family::Pdf,
        "pdf_merge",
        Some(sub_operation),
        vec![document, BASIC_PDF],
        json!({
            "op": "pdf_merge",
            "inputs": [format!("$in/{}", document.name), "$in/basic.pdf"],
            "output": "$out/merged.pdf",
        }),
        vec!["merged.pdf"],
        effects,
    )
}

/// The five page actions on one document whose body is intact and whose index is not. Each must
/// produce the file the engine produces from the same body, with the same answer: the same two
/// pages, the same content and the same boxes.
fn damaged_page_actions(sub_operation: &'static str, document: Document) -> Vec<Case> {
    let input = format!("$in/{}", document.name);
    vec![
        // The merge names the damaged file beside a clean one, so the produced document holds four
        // pages: a file merely copied is not what the operation promises.
        damaged_merge(sub_operation, document, 2, Some("Page one text")),
        produced(
            Family::Pdf,
            "pdf_split",
            Some(sub_operation),
            vec![document],
            json!({
                "op": "pdf_split",
                "input": input,
                "groups": [[1], [2]],
                "outputs": ["$out/damaged_part1.pdf", "$out/damaged_part2.pdf"],
            }),
            vec!["damaged_part1.pdf", "damaged_part2.pdf"],
            vec![
                Effect::PageCount {
                    output: Some("damaged_part1.pdf"),
                    count: 1,
                },
                Effect::PageText {
                    output: Some("damaged_part1.pdf"),
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageText {
                    output: Some("damaged_part2.pdf"),
                    page: 0,
                    text: "Page two text",
                },
            ],
        ),
        damaged_rotate(
            sub_operation,
            document,
            vec![
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 90,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 90,
                },
            ],
        ),
        produced(
            Family::Pdf,
            "pdf_crop",
            Some(sub_operation),
            vec![document],
            json!({
                "op": "pdf_crop",
                "input": input,
                "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            vec![Effect::PageBox {
                output: None,
                page: 0,
                which: BoxKind::Crop,
                value: [59.528, 336.756, 357.168, 757.701],
            }],
        ),
        produced(
            Family::Pdf,
            "pdf_resize",
            Some(sub_operation),
            vec![document],
            json!({
                "op": "pdf_resize",
                "input": input,
                "width": 400,
                "height": 500,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            vec![Effect::PageBox {
                output: None,
                page: 0,
                which: BoxKind::Media,
                value: [0.0, 341.89, 400.0, 841.89],
            }],
        ),
    ]
}

// ── the inputs the engine reads and edits ──────────────────────────────────────────────────

/// The damaged files the engine reads and edits: an object whose body does not parse, a reference a
/// copied page reaches that the source does not hold, a page whose `/Contents` is not a stream, a
/// container whose own bytes stop short of their end, a page tree that names a node twice, and a
/// file at or past each bound the engine keeps. Each is produced here, with the effects the
/// operation promises, because a refusal would be a verdict that fails. The shapes the engine
/// declines as well are stated beside them, with the sentence the engine prints.
fn damaged_input_cases() -> Vec<Case> {
    // Every produced case whose operation can turn a page turns it, because a no-op engine that copies
    // its input leaves the turn out: a count or a text alone would pass an engine that produced the
    // file unchanged. A merge cannot turn one, so it declares the page count and the text instead.
    let turn = |pages: usize| -> Vec<Effect> {
        (0..pages)
            .map(|page| Effect::PageRotate {
                output: None,
                page,
                degrees: 90,
            })
            .collect()
    };
    vec![
        // An object whose body does not parse: the bytes it states are written back by an in-place
        // action and copied by a merge, so nothing the file held is lost and the answer is produced.
        damaged_rotate("body_unparsable", BODY_UNPARSABLE_PDF, turn(2)),
        damaged_merge(
            "body_unparsable",
            BODY_UNPARSABLE_PDF,
            2,
            Some("Page one text"),
        ),
        // The same when the object is a page: the reader's walk keeps only the kids that are a page
        // and passes over the one it carried, so the file is produced with the page it does hold — and
        // the page it holds is the one that turns, which a file merely copied would not show.
        damaged_rotate("page_unparsable", PAGE_UNPARSABLE_PDF, turn(1)),
        produced(
            Family::Pdf,
            "pdf_merge",
            Some("page_unparsable"),
            vec![PAGE_UNPARSABLE_PDF, BASIC_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": [
                    format!("$in/{}", PAGE_UNPARSABLE_PDF.name),
                    "$in/basic.pdf",
                ],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            vec![
                Effect::PageCount {
                    output: None,
                    count: 3,
                },
                Effect::PageText {
                    output: None,
                    page: 0,
                    text: "Page one text",
                },
                Effect::PageText {
                    output: None,
                    page: 2,
                    text: "Page two text",
                },
            ],
        ),
        // A page tree that names one node twice: the reader's walk visits it twice, so the page under
        // it is turned twice, and this engine walks it the same way rather than refusing the diamond.
        damaged_rotate(
            "page_tree_named_twice",
            PAGE_TREE_NAMED_TWICE_PDF,
            vec![
                Effect::PageCount {
                    output: None,
                    count: 2,
                },
                Effect::PageRotate {
                    output: None,
                    page: 0,
                    degrees: 180,
                },
                Effect::PageRotate {
                    output: None,
                    page: 1,
                    degrees: 180,
                },
            ],
        ),
        // A page dictionary the tree names itself rather than a reference to: the reader's walk took
        // it for a page and then had no reference to build one from, so the file is refused.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("page_dictionary_inline"),
            vec![PAGE_DICTIONARY_INLINE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/page-dictionary-inline.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains(
                "cannot read page-dictionary-inline.pdf as a PDF",
            )),
        ),
        // A page tree that names itself: the reader's `traverse` recursed until the stack ran out,
        // and its load turned that into the refusal the engine prints, so the file is refused.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("page_tree_names_itself"),
            vec![PAGE_TREE_NAMES_ITSELF_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/page-tree-names-itself.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains(
                "cannot read page-tree-names-itself.pdf as a PDF",
            )),
        ),
        // A page-tree root that states no `/Type /Pages`: the engine builds a page tree only for a
        // dictionary that says it is one, so its walk has no `traverse` to call and the load refuses
        // the file — and so does the engine.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("page_tree_root_without_type"),
            vec![PAGE_TREE_ROOT_WITHOUT_TYPE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/page-tree-root-without-type.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains(
                "cannot read page-tree-root-without-type.pdf as a PDF",
            )),
        ),
        // A catalog that states no `/Type`: the engine builds a catalog only for a dictionary that
        // says it is one, so its load refuses the file, and so does the engine.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("catalog_without_type"),
            vec![CATALOG_WITHOUT_TYPE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/catalog-without-type.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains(
                "cannot read catalog-without-type.pdf as a PDF",
            )),
        ),
        // A reference a copied page reaches that the source does not hold: the reference is carried
        // dangling, so the merge produces a file exactly as broken as its input, and so does a turn.
        damaged_merge(
            "dangling_reference",
            DANGLING_REFERENCE_PDF,
            2,
            Some("Page one text"),
        ),
        damaged_rotate("dangling_reference", DANGLING_REFERENCE_PDF, turn(2)),
        // A page whose `/Contents` is a dictionary or names itself: every action that does not append
        // to the content carries it. The dictionary shape is witnessed by its turn and by the resize
        // that faults on it: a merge of it is not a case here, because the canonical model's
        // page-stream reader follows a dictionary to the next `stream` keyword in the file, which an
        // uncompressed object model places after it — so the two sides' produced files differ only in
        // what the model reads.
        damaged_rotate("contents_dictionary", CONTENTS_DICTIONARY_PDF, turn(1)),
        damaged_rotate("contents_self", CONTENTS_SELF_PDF, turn(1)),
        // This one holds a single page, and that page draws nothing (its content is itself), so the
        // merge's first page carries no text and the clean file's first page follows it.
        damaged_merge("contents_self", CONTENTS_SELF_PDF, 1, None),
        // A container that decodes to eighty mebibytes, an object numbered a million and one, a page
        // tree two hundred nodes deep and an object nested past the scan's own depth bound: each is a
        // shape the engine answers. The first is named for the cost it
        // exercises rather than for the ceiling: a container at the ceiling would decode past what
        // any recorded case holds, so the ceiling's witness is the crate's own test with the bound
        // injected.
        damaged_rotate(
            "container_decoding_eighty_mib",
            OBJECT_STREAM_DECODING_EIGHTY_MIB_PDF,
            turn(2),
        ),
        damaged_rotate(
            "object_numbered_past_a_million",
            OBJECT_NUMBERED_PAST_A_MILLION_PDF,
            turn(2),
        ),
        damaged_rotate("page_tree_deep", PAGE_TREE_DEEP_PDF, turn(1)),
        // A page object stated at a generation past 65535 and named the same way: the engine holds the
        // pair the file states and gives the object a number of the document's own at generation zero,
        // with every reference to it following.
        damaged_rotate(
            "generation_out_of_range",
            GENERATION_OUT_OF_RANGE_PDF,
            turn(1),
        ),
        damaged_rotate(
            "object_nested_past_the_bound",
            OBJECT_NESTED_PAST_THE_BOUND_PDF,
            turn(2),
        ),
        // A container whose every entry states the same offset: the engine parses the entry per
        // offset the file states and produces, so the page is turned and nothing is lost.
        damaged_rotate(
            "object_stream_one_offset",
            OBJECT_STREAM_ONE_OFFSET_PDF,
            turn(1),
        ),
        // A page-tree entry stated as a reference that names a reference: the reader's typed lookup
        // takes one step, finds a reference rather than the node or array it needs, and the load
        // refuses the file — and so does the engine.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("page_tree_kids_by_reference"),
            vec![PAGE_TREE_KIDS_BY_REFERENCE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/page-tree-kids-by-reference.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("cannot read")),
        ),
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("page_tree_root_by_reference"),
            vec![PAGE_TREE_ROOT_BY_REFERENCE_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/page-tree-root-by-reference.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("cannot read")),
        ),
        // The two shapes pdf-lib faults on: an action that appends to a page's
        // content asks a `/Contents` that is a dictionary, or that names itself, for `push`. The
        // engine answers as pdf-lib does, which is the one place these files' answers differ.
        declined(
            Family::Pdf,
            "pdf_resize",
            Some("contents_dictionary"),
            vec![CONTENTS_DICTIONARY_PDF],
            json!({
                "op": "pdf_resize",
                "input": format!("$in/{}", CONTENTS_DICTIONARY_PDF.name),
                "width": 400,
                "height": 500,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        // A `/MediaBox` stated as a reference that names a reference: the engine's own type check
        // faults inside the resize, and the engine faults as it does.
        declined(
            Family::Pdf,
            "pdf_resize",
            Some("media_box_by_reference"),
            vec![MEDIA_BOX_BY_REFERENCE_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/media-box-by-reference.pdf",
                "width": 400,
                "height": 500,
                "pages": "all",
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
        declined(
            Family::Pdf,
            "pdf_text",
            Some("contents_self"),
            vec![CONTENTS_SELF_PDF],
            json!({
                "op": "pdf_text",
                "input": format!("$in/{}", CONTENTS_SELF_PDF.name),
                "pages": [1],
                "text": "stamp",
                "output": "$out/stamped.pdf",
            }),
            vec!["stamped.pdf"],
            Expect::Failed(Reason::third_party()),
        ),
    ]
}

// ── the failure side ──────────────────────────────────────────────────────────────────────────

fn failure_cases() -> Vec<Case> {
    vec![
        // A fragment the body does not hold: the caller's miss, named as such.
        declined(
            Family::Docx,
            "docx_edit",
            Some("replace_text_missing"),
            vec![BASIC_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/basic.docx",
                "edits": [{ "op": "replace_text", "find": "Not in this document at all", "replace": "x" }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            Expect::Refused(Reason::contains("is not in the body")),
        ),
        // A rotation the writer cannot take, refused in the request's own terms.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("degrees_not_a_quarter_turn"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/basic.pdf",
                "degrees": 45,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("must be a multiple of 90")),
        ),
        // A file that is a PDF by its magic bytes alone: the engine named it rather than letting
        // pdf-lib's own text surface.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("unreadable_input"),
            vec![TRUNCATED_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/truncated.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("do not form a PDF this tool can read")),
        ),
        // A file whose body itself is cut: nothing can account for the objects that are gone, so the
        // refusal is the engine's own rather than a recovered file that lost pages.
        declined(
            Family::Pdf,
            "pdf_merge",
            Some("body_damaged"),
            vec![DAMAGED_BODY_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/damaged-body.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            Expect::Refused(Reason::contains("do not form a PDF this tool can read")),
        ),
        // An index entry that starts with a digit and then states something else: the engine's own
        // parse throws on it although the body is intact, so this file is refused, not recovered.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("index_syntax_broken"),
            vec![DAMAGED_INDEX_SYNTAX_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/damaged-index-syntax.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("do not form a PDF this tool can read")),
        ),
        // A file that says it needs a password and whose index is damaged: the entry the file still
        // carries decides, so it answers as encrypted and is not processed.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("encrypted_damaged_index"),
            vec![DAMAGED_ENCRYPTED_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/damaged-encrypted.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("is password-protected")),
        ),
        // The three shapes a crop's area is refused for, in the order the engine checks them.
        declined(
            Family::Pdf,
            "pdf_crop",
            Some("area_shape"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/basic.pdf",
                "area": 5,
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            Expect::Refused(Reason::contains(
                "must be an object of x, y, width and height",
            )),
        ),
        declined(
            Family::Pdf,
            "pdf_crop",
            Some("area_side"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/basic.pdf",
                "area": { "x": 2, "y": 0, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            Expect::Refused(Reason::contains(
                "\"area.x\" must be between 0 and 1 of the page",
            )),
        ),
        declined(
            Family::Pdf,
            "pdf_crop",
            Some("area_inside"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/basic.pdf",
                "area": { "x": 0.8, "y": 0.8, "width": 0.5, "height": 0.5 },
                "pages": [1],
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            Expect::Refused(Reason::contains(
                "must lie inside the page and be non-degenerate",
            )),
        ),
        // A side a resize cannot fit a page into.
        declined(
            Family::Pdf,
            "pdf_resize",
            Some("side"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/basic.pdf",
                "width": 0,
                "height": 500,
                "pages": [1],
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            Expect::Refused(Reason::contains(
                "\"width\" must be greater than 0 and at most 20000 points",
            )),
        ),
        // A description value that is not text: the engine refuses it before it reads the file.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("metadata_not_text"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/basic.pdf",
                "degrees": 90,
                "pages": "all",
                "metadata": { "title": 5 },
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("\"title\" must be text")),
        ),
        // A file carrying an encryption dictionary is refused whatever it would open with: the
        // engine names it rather than letting pdf-lib's own message surface.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("encrypted"),
            vec![ENCRYPTED_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/encrypted.pdf",
                "degrees": 90,
                "pages": "all",
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains(
                "is password-protected — the tool cannot open an encrypted PDF",
            )),
        ),
        // A page with no visible area: nothing to crop, nothing to fit.
        declined(
            Family::Pdf,
            "pdf_crop",
            Some("no_visible_area"),
            vec![DEGENERATE_PAGE_PDF],
            json!({
                "op": "pdf_crop",
                "input": "$in/degenerate-page.pdf",
                "area": { "x": 0, "y": 0, "width": 1, "height": 1 },
                "pages": "all",
                "output": "$out/cropped.pdf",
            }),
            vec!["cropped.pdf"],
            Expect::Refused(Reason::contains("page 1 has no visible area to crop")),
        ),
        declined(
            Family::Pdf,
            "pdf_resize",
            Some("no_visible_area"),
            vec![DEGENERATE_PAGE_PDF],
            json!({
                "op": "pdf_resize",
                "input": "$in/degenerate-page.pdf",
                "width": 400,
                "height": 500,
                "pages": "all",
                "output": "$out/resized.pdf",
            }),
            vec!["resized.pdf"],
            Expect::Refused(Reason::contains("page 1 has no visible area to resize")),
        ),
        // A page the document does not have, named by the sentence the engine uses rather than
        // pdf-lib's own message.
        declined(
            Family::Pdf,
            "pdf_rotate",
            Some("no_page"),
            vec![BASIC_PDF],
            json!({
                "op": "pdf_rotate",
                "input": "$in/basic.pdf",
                "degrees": 90,
                "pages": [5],
                "output": "$out/rotated.pdf",
            }),
            vec!["rotated.pdf"],
            Expect::Refused(Reason::contains("no page 5: this document has 2 page(s)")),
        ),
        // A merge input that is a PDF by its magic bytes alone.
        declined(
            Family::Pdf,
            "pdf_merge",
            Some("unreadable_input"),
            vec![TRUNCATED_PDF],
            json!({
                "op": "pdf_merge",
                "inputs": ["$in/truncated.pdf"],
                "output": "$out/merged.pdf",
            }),
            vec!["merged.pdf"],
            Expect::Refused(Reason::contains("cannot read truncated.pdf as a PDF")),
        ),
        // A request the engine accepts and cannot carry out: the catalog names an `/AcroForm` that
        // is not a dictionary, which pdf-lib refuses.
        declined(
            Family::Pdf,
            "pdf_form_fill",
            Some("broken_form"),
            vec![BROKEN_FORM_PDF],
            json!({
                "op": "pdf_form_fill",
                "input": "$in/broken-form.pdf",
                "values": { "name": "Ada" },
                "flatten": false,
                "output": "$out/filled.pdf",
            }),
            vec!["filled.pdf"],
            // The sentence is pdf-lib's alone, so the case asserts the failure's class and that
            // nothing was written, not pdf-lib's wording.
            Expect::Failed(Reason::third_party()),
        ),
    ]
}

// ── description, comments and revisions ─────────────────────────────────────────────────────────
/// The description, comment and revision sub-operations and the marks they raise.
fn description_comment_revision_cases() -> Vec<Case> {
    let text = |part: &'static str, text: &'static str, present: bool| Effect::Text {
        output: None,
        part: Some(part),
        text,
        present,
    };
    let part = |part: &'static str, present: bool| Effect::PartPresent {
        output: None,
        part,
        present,
    };
    vec![
        produced(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": {
                    "title": "Stated title",
                    "subject": "Stated subject",
                    "author": "Anna Petrova",
                    "keywords": "one, two",
                    "category": "Report",
                    "comment": "A note",
                    "last_modified_by": "Ivan Petrov",
                    "created": "2024-01-02T03:04:05Z",
                    "modified": "2024-01-03T04:05:06Z",
                },
                "output": "$out/described.docx",
            }),
            vec!["described.docx"],
            vec![
                text("docProps/core.xml", "Stated title", true),
                text("docProps/core.xml", "Stated subject", true),
                text("docProps/core.xml", "Anna Petrova", true),
                text("docProps/core.xml", "one, two", true),
                text("docProps/core.xml", "Report", true),
                text("docProps/core.xml", "A note", true),
                text("docProps/core.xml", "Ivan Petrov", true),
            ],
        )
        .named("metadata"),
        produced(
            Family::Xlsx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "xlsx",
                "sheets": [{ "name": "Data", "rows": [["x"]] }],
                "metadata": { "title": "Workbook title", "author": "Anna Petrova" },
                "output": "$out/described.xlsx",
            }),
            vec!["described.xlsx"],
            vec![
                text("docProps/core.xml", "Workbook title", true),
                text("docProps/core.xml", "Anna Petrova", true),
            ],
        )
        .named("metadata"),
        produced(
            Family::Pptx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "pptx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "title": "Deck title", "category": "Review" },
                "output": "$out/described.pptx",
            }),
            vec!["described.pptx"],
            vec![
                text("docProps/core.xml", "Deck title", true),
                text("docProps/core.xml", "Review", true),
            ],
        )
        .named("metadata"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "creator": "X" },
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "\"creator\" is not a property an Office document states",
            )),
        )
        .named("metadata_creator"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "title": 5 },
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains("\"title\" must be text")),
        )
        .named("metadata_not_text"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": "not an object",
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "metadata must be an object of document properties",
            )),
        )
        .named("metadata_non_object"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "created": "2024-01-02" },
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "\"created\" must be a date in the form",
            )),
        )
        .named("metadata_bad_date"),
        declined(
            Family::Docx,
            "create",
            None,
            Vec::new(),
            json!({
                "op": "create",
                "format": "docx",
                "content": [{ "type": "paragraph", "text": "Body" }],
                "metadata": { "title": "x".repeat(4097) },
                "output": "$out/refused.docx",
            }),
            vec!["refused.docx"],
            Expect::Refused(Reason::contains(
                "\"title\" is longer than 4096 characters",
            )),
        )
        .named("metadata_too_long"),
        produced(
            Family::Docx,
            "docx_edit",
            None,
            vec![DESCRIBED_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/described.docx",
                "edits": [],
                "metadata": {
                    "title": "Changed title",
                    "category": "",
                    "modified": "2025-02-03T04:05:06Z",
                },
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("docProps/core.xml", "Changed title", true),
                text("docProps/core.xml", "Report", false),
            ],
        )
        .named("metadata"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            None,
            vec![BASIC_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/basic.xlsx",
                "edits": [],
                "metadata": { "title": "Added title" },
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![
                part("docProps/core.xml", true),
                text("docProps/core.xml", "Added title", true),
            ],
        )
        .named("metadata"),
        produced(
            Family::Pptx,
            "pptx_edit",
            None,
            vec![BASIC_PPTX],
            json!({
                "op": "pptx_edit",
                "input": "$in/basic.pptx",
                "edits": [],
                "metadata": { "title": "Added deck title" },
                "output": "$out/edited.pptx",
            }),
            vec!["edited.pptx"],
            vec![
                part("docProps/core.xml", true),
                text("docProps/core.xml", "Added deck title", true),
            ],
        )
        .named("metadata"),
        produced(
            Family::Docx,
            "fill_template",
            None,
            vec![FILL_PARTS_DOCX],
            json!({
                "op": "fill_template",
                "template": "$in/fill-parts.docx",
                "format": "docx",
                "values": { "main": "Body", "core": "Core value" },
                "metadata": { "category": "Request category" },
                "output": "$out/filled.docx",
            }),
            vec!["filled.docx"],
            vec![
                text("docProps/core.xml", "Core value", true),
                text("docProps/core.xml", "Request category", true),
            ],
        )
        .named("metadata"),
        // ── comments ────────────────────────────────────────────────────────────────────────────
        produced(
            Family::Docx,
            "docx_edit",
            Some("add_comment"),
            vec![BASIC_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/basic.docx",
                "edits": [{
                    "op": "add_comment",
                    "find": "Alpha",
                    "text": "Note one",
                    "author": "Anna Petrova",
                    "initials": "AP",
                    "date": "2026-01-01T00:00:00Z",
                }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/comments.xml", "Note one", true),
                Effect::PartAttribute {
                    output: None,
                    part: "word/comments.xml",
                    element: "comment",
                    index: 0,
                    attribute: "author",
                    value: "Anna Petrova",
                },
                part("word/commentsExtended.xml", true),
                part("word/commentsIds.xml", true),
                part("word/people.xml", true),
                Effect::ElementCount {
                    output: None,
                    part: "word/document.xml",
                    element: "w:commentRangeStart",
                    count: 1,
                },
            ],
        )
        .named("basic"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("add_comment"),
            vec![COMMENT_THREAD_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/comment-thread.docx",
                "edits": [{
                    "op": "add_comment",
                    "reply_to": 1,
                    "text": "Another reply",
                    "author": "Ivan Petrov",
                }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/comments.xml", "Another reply", true),
                Effect::ElementCount {
                    output: None,
                    part: "word/commentsExtended.xml",
                    element: "w15:commentEx",
                    count: 4,
                },
            ],
        )
        .named("reply"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("edit_comment"),
            vec![COMMENT_THREAD_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/comment-thread.docx",
                "edits": [{ "op": "edit_comment", "comment": 1, "text": "Edited note" }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/comments.xml", "Edited note", true),
                text("word/comments.xml", "Needs a citation", false),
            ],
        )
        .named("edit"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("remove_comment"),
            vec![COMMENT_THREAD_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/comment-thread.docx",
                "edits": [{ "op": "remove_comment", "comment": 1 }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/comments.xml", "Needs a citation", false),
                text("word/comments.xml", "Agreed, I will add one", false),
                text("word/comments.xml", "Unanchored note", true),
            ],
        )
        .named("remove"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("add_comment"),
            vec![TRACKED_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/tracked.docx",
                "edits": [{
                    "op": "add_comment",
                    "find": "added words",
                    "text": "On a revision",
                    "author": "Anna Petrova",
                }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![text("word/comments.xml", "On a revision", true)],
        )
        .named("anchored_in_revision"),
        docx_refusal_on(
            "add_comment",
            "empty_text",
            BASIC_DOCX,
            json!([{ "op": "add_comment", "find": "Alpha", "text": "" }]),
            Reason::contains("comment text must not be empty"),
        ),
        docx_refusal_on(
            "add_comment",
            "text_too_long",
            BASIC_DOCX,
            json!([{ "op": "add_comment", "find": "Alpha", "text": "x".repeat(32_768) }]),
            Reason::contains("a comment's text is longer than 32767 characters"),
        ),
        docx_refusal_on(
            "edit_comment",
            "missing",
            BASIC_DOCX,
            json!([{ "op": "edit_comment", "comment": 1, "text": "x" }]),
            Reason::contains("no comment 1: the document has 0 comments"),
        ),
        docx_refusal_on(
            "edit_comment",
            "no_fields",
            BASIC_DOCX,
            json!([{ "op": "edit_comment", "comment": 1 }]),
            Reason::contains("a comment edit must state text, author, initials or date"),
        ),
        declined(
            Family::Docx,
            "docx_edit",
            Some("add_comment"),
            vec![BASIC_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/basic.docx",
                "edits": Value::Array(
                    (0..101)
                        .map(|_| json!({ "op": "add_comment", "find": "Alpha", "text": "x" }))
                        .collect(),
                ),
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            Expect::Refused(Reason::contains("at most 100 comments, got: 101")),
        )
        .named("too_many"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            Some("add_comment"),
            vec![BASIC_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/basic.xlsx",
                "edits": [{
                    "op": "add_comment",
                    "cell": "A1",
                    "text": "Cell note",
                    "author": "Anna Petrova",
                    "date": "2026-01-01T00:00:00Z",
                }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![
                text("xl/threadedComments/threadedComment1.xml", "Cell note", true),
                part("xl/comments1.xml", true),
                part("xl/drawings/vmlDrawing1.vml", true),
                part("xl/persons/person.xml", true),
            ],
        )
        .named("basic"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            Some("add_comment"),
            vec![COMMENT_CELL_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/comment-cell.xlsx",
                "edits": [{
                    "op": "add_comment",
                    "cell": "B3",
                    "reply_to": 1,
                    "text": "Reply note",
                    "author": "Anna Petrova",
                }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![text(
                "xl/threadedComments/threadedComment1.xml",
                "Reply note",
                true,
            )],
        )
        .named("reply"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            Some("edit_comment"),
            vec![COMMENT_CELL_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/comment-cell.xlsx",
                "edits": [{ "op": "edit_comment", "cell": "B2", "comment": 1, "text": "Edited legacy" }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![
                text("xl/comments1.xml", "Edited legacy", true),
                text("xl/comments1.xml", "Legacy comment on B2", false),
            ],
        )
        .named("edit"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            Some("remove_comment"),
            vec![COMMENT_CELL_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/comment-cell.xlsx",
                "edits": [{ "op": "remove_comment", "cell": "B3", "comment": 1 }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![text(
                "xl/threadedComments/threadedComment1.xml",
                "Threaded comment on B3",
                false,
            )],
        )
        .named("remove"),
        produced(
            Family::Xlsx,
            "xlsx_edit",
            Some("edit_comment"),
            vec![COMMENT_CELL_XLSX],
            json!({
                "op": "xlsx_edit",
                "input": "$in/comment-cell.xlsx",
                "edits": [{
                    "op": "edit_comment",
                    "cell": "B2",
                    "comment": 1,
                    "date": "2026-01-01T00:00:00Z",
                }],
                "output": "$out/edited.xlsx",
            }),
            vec!["edited.xlsx"],
            vec![text(
                "xl/threadedComments/threadedComment1.xml",
                "Legacy comment on B2",
                true,
            )],
        )
        .named("upgrade"),
        workbook_refusal(
            "edit_comment",
            "missing",
            BASIC_XLSX,
            json!([{ "op": "edit_comment", "cell": "A1", "comment": 1, "text": "x" }]),
            Reason::contains("no comment 1 on A1: the cell has 0 comments"),
        ),
        workbook_refusal(
            "edit_comment",
            "initials_only",
            COMMENT_CELL_XLSX,
            json!([{ "op": "edit_comment", "cell": "B2", "comment": 1, "initials": "AB" }]),
            Reason::contains("a workbook comment does not store initials"),
        ),
        workbook_refusal(
            "insert_row",
            "shared_comments",
            SHARED_COMMENTS_XLSX,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
            Reason::contains("the shift cannot move the shared part xl/comments1.xml"),
        ),
        produced(
            Family::Pptx,
            "pptx_edit",
            Some("add_comment"),
            vec![BASIC_PPTX],
            json!({
                "op": "pptx_edit",
                "input": "$in/basic.pptx",
                "edits": [{
                    "op": "add_comment",
                    "slide": 1,
                    "text": "Deck note",
                    "author": "Anna Petrova",
                    "initials": "AP",
                    "x_fraction": 0.5,
                    "y_fraction": 0.5,
                }],
                "output": "$out/edited.pptx",
            }),
            vec!["edited.pptx"],
            vec![
                text("ppt/comments/modernComment_1.xml", "Deck note", true),
                part("ppt/authors.xml", true),
            ],
        )
        .named("basic"),
        pptx_refusal_on(
            "add_comment",
            "initials_without_author",
            BASIC_PPTX,
            json!([{ "op": "add_comment", "slide": 1, "text": "Deck note", "initials": "AP", "x_fraction": 0.5, "y_fraction": 0.5 }]),
            Reason::contains("a deck comment's initials need an author"),
        ),
        produced(
            Family::Pptx,
            "pptx_edit",
            Some("add_comment"),
            vec![COMMENT_SLIDE_PPTX],
            json!({
                "op": "pptx_edit",
                "input": "$in/comment-slide.pptx",
                "edits": [{
                    "op": "add_comment",
                    "slide": 1,
                    "reply_to": 2,
                    "text": "Reply note",
                    "author": "Ivan Petrov",
                }],
                "output": "$out/edited.pptx",
            }),
            vec!["edited.pptx"],
            vec![text("ppt/comments/modernComment_1.xml", "Reply note", true)],
        )
        .named("reply"),
        produced(
            Family::Pptx,
            "pptx_edit",
            Some("edit_comment"),
            vec![COMMENT_SLIDE_PPTX],
            json!({
                "op": "pptx_edit",
                "input": "$in/comment-slide.pptx",
                "edits": [{ "op": "edit_comment", "slide": 1, "comment": 1, "text": "Edited legacy" }],
                "output": "$out/edited.pptx",
            }),
            vec!["edited.pptx"],
            vec![
                text("ppt/comments/comment1.xml", "Edited legacy", true),
                text("ppt/comments/comment1.xml", "Needs a shorter title", false),
            ],
        )
        .named("edit"),
        produced(
            Family::Pptx,
            "pptx_edit",
            Some("remove_comment"),
            vec![COMMENT_SLIDE_PPTX],
            json!({
                "op": "pptx_edit",
                "input": "$in/comment-slide.pptx",
                "edits": [{ "op": "remove_comment", "slide": 1, "comment": 1 }],
                "output": "$out/edited.pptx",
            }),
            vec!["edited.pptx"],
            vec![text("ppt/comments/comment1.xml", "Needs a shorter title", false)],
        )
        .named("remove"),
        pptx_refusal_on(
            "edit_comment",
            "missing",
            BASIC_PPTX,
            json!([{ "op": "edit_comment", "slide": 1, "comment": 9, "text": "x" }]),
            Reason::contains("no comment 9 on slide 1: the slide has 0 comments"),
        ),
        // ── revisions ───────────────────────────────────────────────────────────────────────────
        produced(
            Family::Docx,
            "docx_edit",
            Some("accept_revisions"),
            vec![TRACKED_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/tracked.docx",
                "edits": [{ "op": "accept_revisions" }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/document.xml", "added words", true),
                text("word/document.xml", "removed words", false),
                text("word/document.xml", "moved here", true),
                text("word/document.xml", "moved away", false),
            ],
        )
        .named("all"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("reject_revisions"),
            vec![TRACKED_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/tracked.docx",
                "edits": [{ "op": "reject_revisions" }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/document.xml", "added words", false),
                text("word/document.xml", "removed words", true),
                text("word/document.xml", "moved here", false),
                text("word/document.xml", "moved away", true),
            ],
        )
        .named("all"),
        produced(
            Family::Docx,
            "docx_edit",
            Some("reject_revisions"),
            vec![TRACKED_DOCX],
            json!({
                "op": "docx_edit",
                "input": "$in/tracked.docx",
                "edits": [{ "op": "reject_revisions", "revisions": [3] }],
                "output": "$out/edited.docx",
            }),
            vec!["edited.docx"],
            vec![
                text("word/document.xml", "added words", false),
                text("word/document.xml", "removed words", true),
            ],
        )
        .named("selective"),
        docx_refusal_on(
            "accept_revisions",
            "missing",
            TRACKED_DOCX,
            json!([{ "op": "accept_revisions", "revisions": [99] }]),
            Reason::contains("no revision 99: the body has"),
        ),
        docx_refusal_on(
            "accept_revisions",
            "bad_selection",
            TRACKED_DOCX,
            json!([{ "op": "accept_revisions", "revisions": ["x"] }]),
            Reason::contains("revisions must be a list of positive whole numbers, got:"),
        ),
        docx_refusal_on(
            "accept_revisions",
            "empty_selection",
            TRACKED_DOCX,
            json!([{ "op": "accept_revisions", "revisions": [] }]),
            Reason::contains(
                "revisions must name at least one revision; omit it to resolve every revision",
            ),
        ),
        docx_refusal_on(
            "replace_text",
            "inside_revision",
            TRACKED_DOCX,
            json!([{ "op": "replace_text", "find": "added words", "replace": "changed" }]),
            Reason::contains(
                "the edit would land inside 1 unaccepted tracked change: insertion",
            ),
        ),
    ]
}

/// Every writer case, in a stable order: by family, then operation, then sub-operation.
#[must_use]
pub fn all() -> Vec<Case> {
    let mut cases = Vec::new();
    cases.extend(create_cases());
    cases.extend(xlsx_create_cases());
    cases.extend(fill_template_cases());
    cases.extend(docx_edit_cases());
    cases.extend(xlsx_edit_cases());
    cases.extend(pptx_edit_cases());
    cases.extend(pptx_edit_paths());
    cases.extend(pdf_cases());
    cases.extend(damaged_input_cases());
    cases.extend(failure_cases());
    cases.extend(description_comment_revision_cases());
    cases
}
