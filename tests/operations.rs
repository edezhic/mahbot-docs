//! Every (operation, family) pair the engine accepts, carried the whole way: a request built from
//! the crate's own fixtures, `operation::execute`, and the file it wrote read back by the crate's
//! own reader.
//!
//! The pair list is `operation::accepted_pairs()`, the statement the dispatch itself reads, so a
//! pair added to the engine joins this test the moment it joins the dispatch: nothing here names a
//! pair the engine does not carry out, and no pair is left without a witness. The crate's other
//! tests reach a produced file only through the operations they were written for; this drives every
//! pair, through the one entry point a caller uses.
//!
//! What each pair is held to is the same four things: the call produced a file and refused nothing;
//! every file it named exists and holds bytes; a second identical call into the same destination
//! refuses as the caller's fault rather than overwriting; and the produced file is what the crate
//! says it is — the family's own kind, and a reading with text in it.

use document_engine::operation::{Destination, Request, accepted_pairs, execute};
use document_engine::reading::{Kind, Reading, detect, read};
use document_engine::test_support::documents::{
    BASIC_DOCX, BASIC_PDF, BASIC_PPTX, BASIC_XLSX, DOCX_BODY_UNCLOSED, DOCX_MALFORMED_PART,
    DOCX_MATH_STORY, DOCX_PREFIX_CONVENTIONAL, DOCX_PREFIX_RENAMED, DOCX_PREFIX_STRICT,
    DOCX_UNDECODABLE_DECLARATION, DOCX_UNRELATED_UNSAFE, FORM_PDF, MERGE_A_PDF, MERGE_B_PDF,
    PICTURE_JPEG, PICTURE_PDF, PPTX_PREFIX_RENAMED, TEMPLATE_DOCX, TEMPLATE_PPTX, TEMPLATE_XLSX,
    XLSX_PREFIX_RENAMED,
};
use document_engine::test_support::{Document, build};
use document_engine::vocabulary::{Family, vocabulary};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// A fresh directory for one test's files.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// A fresh directory with its `in` and `out` folders made.
fn workspace() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let directory = scratch();
    let inputs = directory.path().join("in");
    let out = directory.path().join("out");
    std::fs::create_dir_all(&inputs).expect("the input directory");
    std::fs::create_dir_all(&out).expect("the output directory");
    (directory, inputs, out)
}

/// A request with `operation`, its values object and the destination under `out`.
fn request_with(operation: &str, values: Value, out: &Path, base_name: &str) -> Request {
    Request {
        operation: operation.to_string(),
        values: values.as_object().cloned().expect("a request object"),
        destination: Destination {
            directory: out.to_path_buf(),
            base_name: base_name.to_string(),
        },
    }
}

/// Write `document` into `directory` and answer its path as the request states it.
fn fixture(directory: &Path, document: Document) -> String {
    let path = directory.join(document.name);
    std::fs::write(&path, (document.build)()).expect("the fixture is written");
    path.to_string_lossy().into_owned()
}

/// `bytes` as a ZIP package without `dropped`, every other part carried byte for byte.
fn without_part(bytes: &[u8], dropped: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a ZIP archive");
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).expect("an entry");
            let name = file.name().expect("a part name").into_owned();
            if name == dropped {
                continue;
            }
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut data).expect("the entry bytes");
            writer.start_file(name, options).expect("a part name");
            std::io::Write::write_all(&mut writer, &data).expect("the part bytes");
        }
        writer.finish().expect("the archive closes");
    }
    out.into_inner()
}

/// The `Kind` a produced file of `family` must be detected as.
const fn kind_of(family: Family) -> Kind {
    match family {
        Family::Docx => Kind::Docx,
        Family::Xlsx => Kind::Xlsx,
        Family::Pptx => Kind::Pptx,
        Family::Pdf => Kind::Pdf,
    }
}

/// The values of the smallest request that carries `(operation, family)` out, with the inputs it
/// names written into `inputs`.
///
/// Each shape is the one the recorded comparison drives for the pair, cut to the fewest blocks,
/// edits and pages that still reach the operation's own work: a created document of one or two
/// blocks, an edit that replaces one word, a PDF action on the two-page fixture.
fn values(operation: &str, family: Family, inputs: &Path) -> Map<String, Value> {
    let values = match (operation, family) {
        ("create", Family::Docx) => json!({
            "format": "docx",
            "content": [
                { "type": "heading", "level": 1, "text": "Report title" },
                { "type": "paragraph", "text": "Body text here." },
            ],
        }),
        ("create", Family::Xlsx) => json!({
            "format": "xlsx",
            "sheets": [{ "name": "Data", "rows": [["Name", "Value"], ["Alpha", 1]] }],
        }),
        ("create", Family::Pptx) => json!({
            "format": "pptx",
            "content": [
                { "type": "heading", "level": 1, "text": "Deck title" },
                { "type": "paragraph", "text": "First body" },
            ],
        }),
        ("create", Family::Pdf) => json!({
            "format": "pdf",
            "content": [{ "type": "paragraph", "text": "A body paragraph long enough to be read." }],
        }),
        ("fill_template", Family::Docx) => json!({
            "template": fixture(inputs, TEMPLATE_DOCX),
            "format": "docx",
            "values": { "name": "Ada", "city": "Minsk" },
        }),
        ("fill_template", Family::Xlsx) => json!({
            "template": fixture(inputs, TEMPLATE_XLSX),
            "format": "xlsx",
            "values": { "name": "Ada", "city": "Minsk" },
        }),
        ("fill_template", Family::Pptx) => json!({
            "template": fixture(inputs, TEMPLATE_PPTX),
            "format": "pptx",
            "values": { "name": "Ada" },
        }),
        ("docx_edit", Family::Docx) => json!({
            "input": fixture(inputs, BASIC_DOCX),
            "edits": [{ "op": "replace_text", "find": "Beta", "replace": "Bravo" }],
        }),
        ("xlsx_edit", Family::Xlsx) => json!({
            "input": fixture(inputs, BASIC_XLSX),
            "edits": [{ "op": "set_cell", "sheet": "First", "cell": "C1", "value": "Set" }],
        }),
        ("pptx_edit", Family::Pptx) => json!({
            "input": fixture(inputs, BASIC_PPTX),
            "edits": [{ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }],
        }),
        ("pdf_merge", Family::Pdf) => json!({
            "inputs": [fixture(inputs, MERGE_A_PDF), fixture(inputs, MERGE_B_PDF)],
        }),
        ("pdf_split", Family::Pdf) => json!({
            "input": fixture(inputs, BASIC_PDF),
            "groups": [[1], [2]],
        }),
        ("pdf_rotate", Family::Pdf) => json!({
            "input": fixture(inputs, BASIC_PDF),
            "degrees": 90,
            "pages": "all",
        }),
        ("pdf_crop", Family::Pdf) => json!({
            "input": fixture(inputs, BASIC_PDF),
            "area": { "x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5 },
            "pages": "all",
        }),
        ("pdf_resize", Family::Pdf) => json!({
            "input": fixture(inputs, BASIC_PDF),
            "width": 300,
            "height": 300,
            "pages": "all",
        }),
        ("pdf_text", Family::Pdf) => json!({
            "input": fixture(inputs, BASIC_PDF),
            "text": "Stamped",
            "pages": [1],
            "x": 100,
            "y": 200,
            "size": 24,
        }),
        ("pdf_image", Family::Pdf) => json!({
            "input": fixture(inputs, PICTURE_PDF),
            "image": fixture(inputs, PICTURE_JPEG),
            "pages": [1],
            "x": 50,
            "y": 50,
            "width": 100,
            "height": 50,
        }),
        ("pdf_form_fill", Family::Pdf) => json!({
            "input": fixture(inputs, FORM_PDF),
            "values": { "name": "Ada", "agree": true, "choice": "two", "colour": "green" },
            "flatten": false,
        }),
        _ => panic!("no request is stated for {operation}/{family:?}"),
    };
    values.as_object().cloned().expect("a request object")
}

/// The request one pair's smallest call makes, writing into `output`.
fn request(operation: &str, family: Family, inputs: &Path, output: &Path) -> Request {
    Request {
        operation: operation.to_string(),
        values: values(operation, family, inputs),
        destination: Destination {
            directory: output.to_path_buf(),
            base_name: "produced".to_string(),
        },
    }
}

/// Read `path` back as a document of `kind`, and answer the text it showed.
fn read_back(path: &Path, kind: Kind) -> String {
    let shown = path.display().to_string();
    assert_eq!(
        detect(path, &shown).expect("detect"),
        kind,
        "the produced file is not the kind the pair's family names"
    );
    let out = path.parent().expect("a directory").join("read");
    match read(path, &shown, &out) {
        Reading::Text {
            text, page_text, ..
        } => {
            assert!(
                page_text,
                "the produced file read back with no text of its own"
            );
            assert!(
                !text.trim().is_empty(),
                "the produced file read back as empty text"
            );
            text
        }
        other => panic!("the produced file could not be read: {other:?}"),
    }
}

/// Carry one pair out in `case`: build the request, run it, hold the answer to the four things, and
/// read the produced files back.
fn drive(operation: &str, family: Family, case: &Path) {
    let inputs = case.join("in");
    let output = case.join("out");
    std::fs::create_dir_all(&inputs).expect("the input directory");
    std::fs::create_dir_all(&output).expect("the output directory");
    let request = request(operation, family, &inputs, &output);
    let pair = format!("{operation}/{}", family.as_str());

    let outcome = execute(&request);
    assert_eq!(
        outcome.failure, None,
        "{pair} refused a request the engine accepts: {:?}",
        outcome.failure
    );
    assert!(!outcome.outputs.is_empty(), "{pair} produced no file");
    for path in &outcome.outputs {
        let bytes = std::fs::read(path).unwrap_or_else(|error| {
            panic!("{pair} named {} and wrote nothing: {error}", path.display())
        });
        assert!(
            !bytes.is_empty(),
            "{pair} wrote an empty {}",
            path.display()
        );
        read_back(path, kind_of(family));
    }

    // The engine never overwrites: the same call into the same destination is the caller's to fix,
    // whichever operation made the first one.
    let again = execute(&request);
    let failure = again
        .failure
        .unwrap_or_else(|| panic!("{pair} overwrote its own output"));
    assert!(
        failure.is_usage(),
        "{pair} refused its own second call as the engine's fault: {failure:?}"
    );
    assert_eq!(
        again.outputs,
        Vec::<PathBuf>::new(),
        "{pair} named a file it did not write"
    );
}

#[test]
fn every_accepted_pair_produces_a_file_that_reads_back() {
    let directory = scratch();
    // The loop is the whole statement: `accepted_pairs` is the dispatch's own list, so a pair that
    // is accepted and not driven cannot exist.
    for (operation, family) in accepted_pairs() {
        let case = directory
            .path()
            .join(format!("{operation}-{}", family.as_str()));
        drive(operation, family, &case);
    }
}

#[test]
fn a_find_aimed_at_an_equation_s_own_text_outside_the_body_is_refused_as_one() {
    // An equation's own text is not text an edit addresses, wherever the equation stands: the
    // reading prints it as the equation it states, so a find of its characters names the equation
    // rather than reporting the text absent. A header's radical and a footnote's fraction are the
    // two carriers outside the body, and neither part's own text holds the character found.
    let (_directory, inputs, out) = workspace();
    let input = fixture(&inputs, DOCX_MATH_STORY);
    for (find, story, label) in [("h", "header", "header 1"), ("b", "footnote", "footnote 1")] {
        let request = request_with(
            "docx_edit",
            json!({
                "input": input,
                "edits": [{
                    "op": "replace_text",
                    "story": { "kind": story },
                    "find": find,
                    "replace": "x",
                }],
            }),
            &out,
            &format!("produced-{find}"),
        );
        let failure = execute(&request).failure.expect("the find is refused");
        assert!(failure.is_usage(), "{find}: {failure:?}");
        let quoted = serde_json::to_string(find).expect("a quoted find");
        assert_eq!(
            failure.reason,
            vocabulary().marks.format(
                "edit_docx_find_equation",
                &[("find", &quoted), ("story", label)],
            ),
            "`{find}` is refused as the equation's own text"
        );
    }
}

#[test]
fn an_operation_on_a_malformed_body_names_the_part_and_the_fault() {
    // The body's end tags do not match, it stops with its elements still open, or it states a
    // declaration that cannot be decoded: the fill and the edit both refuse the package with the
    // part and the fault, rather than writing an unreadable file or failing to find the text.
    let (_directory, inputs, out) = workspace();
    for document in [
        DOCX_MALFORMED_PART,
        DOCX_BODY_UNCLOSED,
        DOCX_UNDECODABLE_DECLARATION,
    ] {
        let path = fixture(&inputs, document);
        for (operation, values) in [
            (
                "fill_template",
                json!({ "template": path, "format": "docx", "values": {} }),
            ),
            (
                "docx_edit",
                json!({
                    "input": path,
                    "edits": [{ "op": "replace_text", "find": "Cut", "replace": "Whole" }],
                }),
            ),
        ] {
            let request = request_with(
                operation,
                values,
                &out,
                &format!("{operation}-{}", document.name),
            );
            let failure = execute(&request).failure.expect("a refusal");
            assert_eq!(failure.class, "usage", "{}: {failure:?}", document.name);
            assert!(
                failure.reason.contains("word/document.xml"),
                "{}: {}",
                document.name,
                failure.reason
            );
            assert!(
                failure.reason.contains("not readable XML"),
                "{}: {}",
                document.name,
                failure.reason
            );
        }
    }
}

#[test]
fn a_part_the_writer_cannot_rewrite_is_refused_with_its_reason() {
    // The body binds the conventional `w` prefix to a namespace the engine does not know: rewriting
    // it to the engine's spelling would change what its names mean, so the edit refuses it and says
    // which part and why.
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("rebound.docx");
    std::fs::write(&path, build::docx_rebound_prefix()).expect("the fixture is written");
    let request = request_with(
        "docx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{ "op": "replace_text", "find": "Text", "replace": "Other" }],
        }),
        &out,
        "rebound",
    );
    let failure = execute(&request).failure.expect("a refusal");
    assert_eq!(failure.class, "usage", "{failure:?}");
    assert!(
        failure.reason.contains("word/document.xml"),
        "{}",
        failure.reason
    );
    assert!(failure.reason.contains("urn:other"), "{}", failure.reason);
}

#[test]
fn an_edit_does_not_refuse_an_unrelated_part_it_cannot_rewrite() {
    // The theme part binds the conventional `w` prefix to a namespace the engine does not know, so
    // it cannot be rewritten safely; the edit names only the body, which it never reads, and still
    // runs.
    let (directory, inputs, out) = workspace();
    let path = fixture(&inputs, DOCX_UNRELATED_UNSAFE);
    let request = request_with(
        "docx_edit",
        json!({
            "input": path,
            "edits": [{ "op": "replace_text", "find": "Alpha paragraph one", "replace": "Changed" }],
        }),
        &out,
        "unrelated",
    );
    let outcome = execute(&request);
    assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    let output = out.join("unrelated.docx");
    let Reading::Text { text, .. } = read(&output, "unrelated.docx", directory.path()) else {
        panic!("the edited document is read");
    };
    assert!(text.contains("Changed"), "{text:?}");
}

#[test]
fn a_renamed_prefix_is_followed_in_a_qualified_attribute_value() {
    // The body binds the Word vocabulary to `q` and states an MCE attribute naming `q:p`; rewriting
    // the part renames the declaration and the element, so the value must follow it or it names a
    // prefix the rewritten part declares nowhere.
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("qname.docx");
    std::fs::write(&path, build::docx_prefix_renamed_qname()).expect("the fixture is written");
    let request = request_with(
        "docx_edit",
        json!({
            "input": path,
            "edits": [{ "op": "replace_text", "find": "Second paragraph", "replace": "Changed" }],
        }),
        &out,
        "qname",
    );
    let outcome = execute(&request);
    assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    let written = std::fs::read(out.join("qname.docx")).expect("the output");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(written)).expect("a ZIP archive");
    let mut body = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("word/document.xml").expect("the body"),
        &mut body,
    )
    .expect("the body is text");
    assert!(
        body.contains(r#"mc:ProcessContent="w:p""#),
        "the qualified value follows the renamed prefix: {body}"
    );
    assert!(
        !body.contains(r#"mc:ProcessContent="q:p""#),
        "the old prefix is not left dangling: {body}"
    );
}

#[test]
fn a_refusal_cannot_be_written_into_by_the_document_it_names() {
    // A namespace declaration's value is the document's own bytes, and XML lets an attribute value
    // hold a line break and — in a document no parser validates — a terminal escape. A refusal that
    // printed one unchanged would span lines and drive the terminal that showed it, so the value is
    // folded before it joins the sentence, whichever mark prints it.
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("hostile.docx");
    std::fs::write(&path, build::docx_hostile_namespace()).expect("the fixture is written");
    let request = request_with(
        "docx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{ "op": "replace_text", "find": "Text", "replace": "Other" }],
        }),
        &out,
        "hostile",
    );
    let failure = execute(&request).failure.expect("a refusal");
    assert!(
        failure.reason.contains("urn:other"),
        "the namespace is still named: {}",
        failure.reason
    );
    assert_eq!(
        failure.reason.lines().count(),
        1,
        "the refusal is one line: {:?}",
        failure.reason
    );
    assert!(
        !failure.reason.chars().any(char::is_control),
        "no control character reaches the sentence: {:?}",
        failure.reason
    );
}

#[test]
fn a_package_whose_prefixes_are_renamed_or_strict_can_be_edited() {
    // The text a reading shows is the text an edit finds, whatever prefix the package binds its
    // namespace to: every part is rewritten to the engine's spelling on the way in, so a deck's
    // slide and a workbook's sheet are addressed by the words a reading prints, as a body is. The
    // strict spelling keeps the conventional prefix while changing the namespace, so it is edited
    // beside the transitional one rather than trusted to look the same. The workbook's cell is one
    // the sheet does not hold at all, so there the edit is witnessed by the value arriving.
    let (_directory, inputs, out) = workspace();
    for (operation, kind, conventional, document, edit, replacement, original) in [
        (
            "docx_edit",
            Kind::Docx,
            DOCX_PREFIX_CONVENTIONAL,
            DOCX_PREFIX_RENAMED,
            json!({
                "op": "replace_text",
                "find": "Second paragraph",
                "replace": "Changed paragraph",
            }),
            "Changed paragraph",
            Some("Second paragraph"),
        ),
        (
            "docx_edit",
            Kind::Docx,
            DOCX_PREFIX_CONVENTIONAL,
            DOCX_PREFIX_STRICT,
            json!({
                "op": "replace_text",
                "find": "Second paragraph",
                "replace": "Strict paragraph",
            }),
            "Strict paragraph",
            Some("Second paragraph"),
        ),
        (
            "pptx_edit",
            Kind::Pptx,
            BASIC_PPTX,
            PPTX_PREFIX_RENAMED,
            json!({
                "op": "replace_text",
                "slide": 1,
                "find": "Alpha body",
                "replace": "Changed body",
            }),
            "Changed body",
            Some("Alpha body"),
        ),
        (
            "xlsx_edit",
            Kind::Xlsx,
            BASIC_XLSX,
            XLSX_PREFIX_RENAMED,
            json!({ "op": "set_cell", "sheet": "First", "cell": "C1", "value": "Set" }),
            "Set",
            None,
        ),
    ] {
        assert!(
            (document.build)() != (conventional.build)(),
            "{} is the bytes of {}: a twin spelled the same proves nothing",
            document.name,
            conventional.name
        );
        let request = request_with(
            operation,
            json!({
                "input": fixture(&inputs, document),
                "edits": [edit],
            }),
            &out,
            &format!("produced-{}", document.name),
        );
        let outcome = execute(&request);
        assert_eq!(
            outcome.failure, None,
            "{}: {:?}",
            document.name, outcome.failure
        );
        let produced = outcome.outputs.first().expect("the produced file");
        let text = read_back(produced, kind);
        assert!(text.contains(replacement), "{}: {text}", document.name);
        if let Some(original) = original {
            assert!(!text.contains(original), "{}: {text}", document.name);
        }
    }
}

#[test]
fn a_malformed_touched_part_is_refused_with_its_part_and_fault() {
    let (_directory, inputs, out) = workspace();
    let cases: Vec<(&str, Vec<u8>, serde_json::Value, &str)> = vec![
        (
            "bare-amp.docx",
            build::docx_body_bare_amp(),
            json!({
                "input": "",
                "edits": [{ "op": "replace_text", "find": "a", "replace": "b" }],
            }),
            "word/document.xml",
        ),
        (
            "invalid-utf8.docx",
            build::docx_undecodable_run(),
            json!({
                "input": "",
                "edits": [{ "op": "replace_text", "find": "Kept", "replace": "Other" }],
            }),
            "word/document.xml",
        ),
        (
            "styles.xlsx",
            build::xlsx_malformed_styles(),
            json!({
                "input": "",
                "edits": [{ "op": "format_cells", "sheet": "First", "range": "A2:B2", "bold": true }],
            }),
            "xl/styles.xml",
        ),
        (
            "styles.docx",
            build::docx_malformed_styles(),
            json!({
                "input": "",
                "edits": [{ "op": "format_paragraph", "find": "Beta paragraph two", "style": "Heading1" }],
            }),
            "word/styles.xml",
        ),
    ];
    for (name, bytes, mut values, part) in cases {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let operation = if name.ends_with(".xlsx") {
            "xlsx_edit"
        } else {
            "docx_edit"
        };
        values["input"] = json!(path.to_string_lossy());
        let request = request_with(operation, values, &out, name);
        let failure = execute(&request).failure.expect("a refusal");
        assert_eq!(failure.class, "usage", "{name}: {failure:?}");
        assert!(failure.reason.contains(part), "{name}: {}", failure.reason);
        assert!(
            failure.reason.contains("not readable XML"),
            "{name}: {}",
            failure.reason
        );
    }
}

#[test]
fn malformed_pivot_parts_do_not_abort_an_unrelated_sheet_edit() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("pivot-malformed.xlsx");
    std::fs::write(&path, build::xlsx_pivot_malformed_parts()).expect("the fixture is written");
    for (index, edit) in [
        json!({ "op": "insert_column", "sheet": "Data", "column": "B" }),
        json!({ "op": "rename_sheet", "sheet": "Other", "name": "Renamed" }),
        json!({ "op": "delete_sheet", "sheet": "Other" }),
    ]
    .into_iter()
    .enumerate()
    {
        let request = request_with(
            "xlsx_edit",
            json!({ "input": path.to_string_lossy(), "edits": [edit] }),
            &out,
            &format!("edited-{index}"),
        );
        let outcome = execute(&request);
        assert_eq!(outcome.failure, None, "{outcome:?}");
        assert!(outcome.outputs.first().is_some_and(|path| path.exists()));
    }
}

#[test]
fn a_new_pivot_skips_a_part_number_a_dangling_relationship_names() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("pivot-malformed.xlsx");
    std::fs::write(&path, build::xlsx_pivot_malformed_parts()).expect("the fixture is written");
    let request = request_with(
        "xlsx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{
                "op": "add_pivot",
                "sheet": "Other",
                "cell": "A3",
                "source": "Data!A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }],
        }),
        &out,
        "pivot-generated",
    );
    let outcome = execute(&request);
    assert_eq!(outcome.failure, None, "{outcome:?}");
    let produced = outcome.outputs.first().expect("the produced file");
    let bytes = std::fs::read(produced).expect("the output");
    let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a ZIP archive");
    for part in [
        "xl/pivotTables/pivotTable3.xml",
        "xl/pivotCache/pivotCacheDefinition3.xml",
        "xl/pivotCache/pivotCacheRecords3.xml",
    ] {
        assert!(
            archive.file_names().flatten().any(|name| name == part),
            "{part}"
        );
    }
}

#[test]
fn a_new_chart_skips_a_part_number_a_dangling_relationship_names() {
    let (_directory, inputs, out) = workspace();
    for (name, bytes, operation, edit, chart_part) in [
        (
            "chart-dangling.xlsx",
            build::xlsx_chart_dangling_relationship(),
            "xlsx_edit",
            json!({
                "op": "add_chart",
                "sheet": "Data",
                "cell": "E1",
                "kind": "column",
                "categories": ["Alpha", "Beta"],
                "series": [{ "name": "Sales", "values": [10, 20] }],
            }),
            "xl/charts/chart2.xml",
        ),
        (
            "chart-dangling.pptx",
            build::pptx_chart_dangling_relationship(),
            "pptx_edit",
            json!({
                "op": "add_chart",
                "slide": 1,
                "kind": "column",
                "categories": ["Alpha", "Beta"],
                "series": [{ "name": "Sales", "values": [10, 20] }],
            }),
            "ppt/charts/chart2.xml",
        ),
    ] {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let request = request_with(
            operation,
            json!({ "input": path.to_string_lossy(), "edits": [edit] }),
            &out,
            name,
        );
        let outcome = execute(&request);
        assert_eq!(outcome.failure, None, "{name}: {outcome:?}");
        let produced = outcome.outputs.first().expect("the produced file");
        let bytes = std::fs::read(produced).expect("the output");
        let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a ZIP archive");
        assert!(
            archive
                .file_names()
                .flatten()
                .any(|part| part == chart_part),
            "{name}: {chart_part}"
        );
    }
}

#[test]
fn a_new_pivot_skips_every_dangling_part_target() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("pivot-dangling.xlsx");
    std::fs::write(&path, build::xlsx_pivot_dangling_targets()).expect("the fixture is written");
    let request = request_with(
        "xlsx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{
                "op": "add_pivot",
                "sheet": "Other",
                "cell": "A3",
                "source": "Data!A1:C5",
                "rows": ["Category"],
                "values": [{ "field": "Sales", "aggregation": "sum" }],
            }],
        }),
        &out,
        "pivot-dangling",
    );
    let outcome = execute(&request);
    assert_eq!(outcome.failure, None, "{outcome:?}");
    let produced = outcome.outputs.first().expect("the produced file");
    let bytes = std::fs::read(produced).expect("the output");
    let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a ZIP archive");
    for part in [
        "xl/pivotTables/pivotTable7.xml",
        "xl/pivotCache/pivotCacheDefinition7.xml",
        "xl/pivotCache/pivotCacheRecords7.xml",
    ] {
        assert!(
            archive.file_names().flatten().any(|name| name == part),
            "{part}"
        );
    }
}

#[test]
fn a_row_shift_leaves_record_count_alone_without_a_records_part() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("pivot-no-records.xlsx");
    let bytes = without_part(
        &build::xlsx_pivot_shift(),
        "xl/pivotCache/pivotCacheRecords1.xml",
    );
    std::fs::write(&path, bytes).expect("the fixture is written");
    let request = request_with(
        "xlsx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{ "op": "insert_row", "sheet": "Data", "row": 2 }],
        }),
        &out,
        "pivot-no-records",
    );
    let outcome = execute(&request);
    assert_eq!(outcome.failure, None, "{outcome:?}");
    let produced = outcome.outputs.first().expect("the produced file");
    let bytes = std::fs::read(produced).expect("the output");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a ZIP archive");
    let mut cache = String::new();
    std::io::Read::read_to_string(
        &mut archive
            .by_name("xl/pivotCache/pivotCacheDefinition1.xml")
            .expect("the cache definition"),
        &mut cache,
    )
    .expect("the cache text");
    assert!(cache.contains(r#"recordCount="4""#), "{cache}");
}

#[test]
fn a_miss_is_not_reworded_by_an_untouched_malformed_or_unsafe_header() {
    let (_directory, inputs, out) = workspace();
    for (name, bytes) in [
        ("malformed-header.docx", build::docx_malformed_header()),
        ("unsafe-header.docx", build::docx_unsafe_header()),
    ] {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let request = request_with(
            "docx_edit",
            json!({
                "input": path.to_string_lossy(),
                "edits": [{ "op": "replace_text", "find": "Absent phrase", "replace": "x" }],
            }),
            &out,
            name,
        );
        let failure = execute(&request).failure.expect("a refusal");
        assert_eq!(failure.class, "usage", "{name}: {failure:?}");
        assert!(
            failure.reason.contains("not in the body"),
            "{name}: {}",
            failure.reason
        );
        assert!(
            !failure.reason.contains("not readable XML") && !failure.reason.contains("header1.xml"),
            "{name}: {}",
            failure.reason
        );
    }
}

#[test]
fn fill_canonicalises_a_relationship_named_shared_string_table() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("shared-named.xlsx");
    std::fs::write(&path, build::xlsx_fill_shared_named()).expect("the fixture is written");
    let request = request_with(
        "fill_template",
        json!({ "template": path.to_string_lossy(), "format": "xlsx", "values": {} }),
        &out,
        "shared-named",
    );
    let outcome = execute(&request);
    assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    let written = std::fs::read(out.join("shared-named.xlsx")).expect("the output");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(written)).expect("a ZIP archive");
    let mut shared = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/strings.xml").expect("the table"),
        &mut shared,
    )
    .expect("the table is text");
    assert!(shared.contains("<sst "), "{shared}");
    assert!(!shared.contains("<x:sst"), "{shared}");
}

#[test]
fn fill_refuses_a_malformed_relationship_named_shared_string_table() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("shared-named.xlsx");
    std::fs::write(&path, build::xlsx_malformed_shared_named()).expect("the fixture is written");
    let request = request_with(
        "fill_template",
        json!({ "template": path.to_string_lossy(), "format": "xlsx", "values": {} }),
        &out,
        "shared-named",
    );
    let failure = execute(&request).failure.expect("a refusal");
    assert_eq!(failure.class, "usage", "{failure:?}");
    assert!(
        failure.reason.contains("xl/strings.xml"),
        "{}",
        failure.reason
    );
    assert!(
        failure.reason.contains("not readable XML"),
        "{}",
        failure.reason
    );
}

#[test]
fn fill_refuses_a_malformed_part_it_renders() {
    let (_directory, inputs, out) = workspace();
    for (name, bytes, format, part) in [
        (
            "bare-amp.docx",
            build::docx_body_bare_amp(),
            "docx",
            "word/document.xml",
        ),
        (
            "second-sheet.xlsx",
            build::xlsx_malformed_second_sheet(),
            "xlsx",
            "xl/worksheets/sheet2.xml",
        ),
        (
            "other-worksheet.xlsx",
            build::xlsx_malformed_other_worksheet(),
            "xlsx",
            "xl/worksheets/other.xml",
        ),
    ] {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let request = request_with(
            "fill_template",
            json!({
                "template": path.to_string_lossy(),
                "format": format,
                "values": {},
            }),
            &out,
            name,
        );
        let failure = execute(&request).failure.expect("a refusal");
        assert_eq!(failure.class, "usage", "{name}: {failure:?}");
        assert!(failure.reason.contains(part), "{name}: {}", failure.reason);
        assert!(
            failure.reason.contains("not readable XML"),
            "{name}: {}",
            failure.reason
        );
    }
}

#[test]
fn duplicating_a_slide_refuses_one_it_cannot_read_back() {
    let (_directory, inputs, out) = workspace();
    for (name, bytes, slide, part) in [
        (
            "invalid-utf8.pptx",
            build::pptx_undecodable_run(),
            1,
            "ppt/slides/slide1.xml",
        ),
        (
            "malformed-second.pptx",
            build::pptx_malformed_second_slide(),
            2,
            "ppt/slides/slide2.xml",
        ),
    ] {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let request = request_with(
            "pptx_edit",
            json!({
                "input": path.to_string_lossy(),
                "edits": [{ "op": "duplicate_slide", "slide": slide }],
            }),
            &out,
            name,
        );
        let failure = execute(&request).failure.expect("a refusal");
        assert_eq!(failure.class, "usage", "{name}: {failure:?}");
        assert!(failure.reason.contains(part), "{name}: {}", failure.reason);
        assert!(
            failure.reason.contains("not readable XML"),
            "{name}: {}",
            failure.reason
        );
    }
}

#[test]
fn a_slide_find_in_a_layouts_diagram_text_names_the_layout() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("layout-text.pptx");
    std::fs::write(&path, build::pptx_layout_text_deck()).expect("the fixture is written");
    for find in ["Layout diagram", "Hidden layout text"] {
        let request = request_with(
            "pptx_edit",
            json!({
                "input": path.to_string_lossy(),
                "edits": [{ "op": "replace_text", "slide": 1, "find": find, "replace": "x" }],
            }),
            &out,
            "layout-text",
        );
        let failure = execute(&request).failure.expect("a refusal");
        assert!(
            failure.reason.contains("layout or master text"),
            "{find}: {}",
            failure.reason
        );
    }
}

#[test]
fn a_slide_find_copied_from_a_layout_label_names_the_label() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("layout-text.pptx");
    std::fs::write(&path, build::pptx_layout_text_deck()).expect("the fixture is written");
    for find in [
        "diagram text",
        "Table 1",
        "master shapes hidden",
        "Layout 1",
        "Content",
    ] {
        let request = request_with(
            "pptx_edit",
            json!({
                "input": path.to_string_lossy(),
                "edits": [{ "op": "replace_text", "slide": 1, "find": find, "replace": "x" }],
            }),
            &out,
            "layout-label",
        );
        let failure = execute(&request).failure.expect("a refusal");
        assert!(
            failure.reason.contains("label the reader prints"),
            "{find}: {}",
            failure.reason
        );
    }
}

#[test]
fn a_slide_find_between_two_layout_field_marks_names_layout_text() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("layout-two-fields.pptx");
    std::fs::write(&path, build::pptx_layout_two_fields()).expect("the fixture is written");
    let request = request_with(
        "pptx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{ "op": "replace_text", "slide": 1, "find": "Between the fields", "replace": "x" }],
        }),
        &out,
        "layout-two-fields",
    );
    let failure = execute(&request).failure.expect("a refusal");
    assert!(
        failure.reason.contains("layout or master text"),
        "{}",
        failure.reason
    );
}

#[test]
fn a_slide_find_in_a_layout_table_cell_names_layout_text() {
    let (_directory, inputs, out) = workspace();
    let path = inputs.join("layout-text.pptx");
    std::fs::write(&path, build::pptx_layout_text_deck()).expect("the fixture is written");
    let request = request_with(
        "pptx_edit",
        json!({
            "input": path.to_string_lossy(),
            "edits": [{ "op": "replace_text", "slide": 1, "find": "A1", "replace": "x" }],
        }),
        &out,
        "layout-cell",
    );
    let failure = execute(&request).failure.expect("a refusal");
    assert!(
        failure.reason.contains("layout or master text"),
        "{}",
        failure.reason
    );
}
#[test]
fn an_edit_is_not_refused_for_a_part_it_only_peeks_at_or_never_touches() {
    let (_directory, inputs, out) = workspace();
    for (name, bytes, operation, edit) in [
        (
            "second-sheet.xlsx",
            build::xlsx_malformed_second_sheet(),
            "xlsx_edit",
            json!({ "op": "set_cell", "sheet": "First", "cell": "C1", "value": "Set" }),
        ),
        (
            "second-slide.pptx",
            build::pptx_malformed_second_slide(),
            "pptx_edit",
            json!({ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }),
        ),
        (
            "unsafe-presentation.pptx",
            build::pptx_unsafe_presentation(),
            "pptx_edit",
            json!({ "op": "replace_text", "slide": 1, "find": "Alpha", "replace": "Bravo" }),
        ),
    ] {
        let path = inputs.join(name);
        std::fs::write(&path, bytes).expect("the fixture is written");
        let request = request_with(
            operation,
            json!({
                "input": path.to_string_lossy(),
                "edits": [edit],
            }),
            &out,
            name,
        );
        let outcome = execute(&request);
        assert_eq!(outcome.failure, None, "{name}: {:?}", outcome.failure);
        assert_eq!(outcome.outputs.len(), 1, "{name}");
    }
}
