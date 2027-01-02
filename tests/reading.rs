//! The reading surface, exercised through its public entry points: whole-file, content-first
//! detection; the one page-to-picture render; the pictures a reading writes; and the answers each
//! failure takes.

#[expect(
    dead_code,
    reason = "the shared helper module is larger than this target's use of it"
)]
mod common;
use document_engine::reading::{Kind, Reading, RenderError, detect, read, render_page};
use document_engine::test_support::{Document, Faces, build, documents};
use document_engine::vocabulary::vocabulary;
use sha2::{Digest as _, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A minimal one-page PDF: a catalog, a page tree and a page drawing a `width` × `height` rectangle.
fn page_pdf(width: u32, height: u32) -> Vec<u8> {
    let content = format!("0 0 1 rg 0 0 {width} {height} re f");
    let mut pdf = build::PdfObjects::default();
    let catalog = pdf.reserve();
    let pages = pdf.reserve();
    let page = pdf.reserve();
    let stream = pdf.stream("", content.as_bytes());
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox [0 0 {width} {height}] /Contents {stream} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    pdf.set(&catalog, format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A one-page PDF whose only font is a simple face named `family`, embedding no program, drawing one
/// character with it.
fn simple_font_pdf(family: &str, text: &str) -> Vec<u8> {
    let mut pdf = build::PdfObjects::default();
    let font = pdf.push(format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /{family} /Encoding /WinAnsiEncoding >>"
    ));
    let content = pdf.stream(
        "",
        format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET").as_bytes(),
    );
    let pages = pdf.reserve();
    let page = pdf.reserve();
    pdf.set(
        &page,
        format!(
            "<< /Type /Page /Parent {pages} /MediaBox [0 0 300 300] \
             /Resources << /Font << /F1 {font} >> >> /Contents {content} >>"
        ),
    );
    pdf.set(
        &pages,
        format!("<< /Type /Pages /Kids [{page}] /Count 1 >>"),
    );
    let catalog = pdf.push(format!("<< /Type /Catalog /Pages {pages} >>"));
    pdf.finish(&catalog, "")
}

/// A fresh directory for one test's inputs.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// Write `bytes` into `dir` under `name` and answer the path.
fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write the input");
    path
}

/// Write one corpus document into `dir` under its own name.
fn document_in(dir: &Path, document: Document) -> PathBuf {
    write(dir, document.name, &(document.build)())
}

/// The lowercase hexadecimal digest of `bytes`.
fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn detection_is_content_first_and_whole_file() {
    let dir = scratch();
    let dir = dir.path();

    // A real PDF under a name that claims a Word document: the bytes win.
    let pdf = write(dir, "renamed.docx", &build::pdf_basic());
    assert_eq!(detect(&pdf, "renamed.docx").expect("detect"), Kind::Pdf);

    // A real workbook under a name that claims a Word document: the package's entries win.
    let workbook = write(dir, "workbook.docx", &build::claims_docx());
    assert_eq!(
        detect(&workbook, "workbook.docx").expect("detect"),
        Kind::Xlsx
    );

    // A real Word package under a name that claims a PDF: the entries win over both names.
    let word = write(dir, "renamed.pdf", &build::renamed_docx());
    assert_eq!(detect(&word, "renamed.pdf").expect("detect"), Kind::Docx);

    // A ZIP that is no Office package, under a name that claims no family.
    let archive = write(dir, "archive.zip", &build::plain_archive());
    assert_eq!(
        detect(&archive, "archive.zip").expect("detect"),
        Kind::Unsupported
    );

    // The same archive under a `.docx` name: the converter's verdict is a corrupt `.docx`.
    let claimed = write(dir, "archive.docx", &build::plain_archive());
    assert_eq!(
        detect(&claimed, "archive.docx").expect("detect"),
        Kind::Docx
    );

    // Plain text, binary bytes and an empty file.
    let plain = write(dir, "plain.txt", b"just words\n");
    assert_eq!(
        detect(&plain, "plain.txt").expect("detect"),
        Kind::PlainText
    );
    let binary = write(dir, "bytes.bin", &[0, 1, 2, 3]);
    assert_eq!(
        detect(&binary, "bytes.bin").expect("detect"),
        Kind::Unsupported
    );
    let empty = write(dir, "empty.md", b"");
    assert_eq!(detect(&empty, "empty.md").expect("detect"), Kind::PlainText);

    // The decision is over the whole file: a NUL after a full head of ASCII is not text, even
    // though a prefix-only peek would have routed it as text.
    let head = vocabulary().reading.head_sniff_bytes;
    let mut bytes = vec![b'a'; head];
    bytes.push(0);
    bytes.extend_from_slice(b"tail");
    let hidden = write(dir, "hidden.bin", &bytes);
    assert_eq!(
        detect(&hidden, "hidden.bin").expect("detect"),
        Kind::Unsupported
    );
}

#[test]
fn an_encrypted_package_is_encrypted() {
    let dir = scratch();
    let path = write(dir.path(), "secret.docx", &build::encrypted_package());
    assert_eq!(
        detect(&path, "secret.docx").expect("detect"),
        Kind::Encrypted
    );
    assert_eq!(
        read(&path, "secret.docx", dir.path()),
        Reading::Unreadable {
            reason: vocabulary()
                .marks
                .get("reason_password_protected")
                .to_string(),
        }
    );
}

#[test]
fn detection_and_reading_agree_on_the_same_bytes() {
    let dir = scratch();
    let cases = [
        documents::BASIC_PDF,
        documents::BASIC_DOCX,
        documents::BASIC_XLSX,
        documents::BASIC_PPTX,
        documents::LEGACY_DOC,
        documents::LEGACY_XLS,
        documents::LEGACY_PPT,
        documents::PLAIN_TEXT,
        documents::BINARY,
        documents::EMPTY_FILE,
        documents::PLAIN_ARCHIVE,
        documents::RENAMED_PDF,
        documents::CLAIMS_DOCX,
        documents::PACKAGE_BIN,
        documents::SECRET_DOCX,
    ];
    for document in cases {
        let path = document_in(dir.path(), document);
        let kind = detect(&path, document.name).expect("detect");
        let reading = read(&path, document.name, dir.path());
        match (kind, reading) {
            (
                Kind::Pdf
                | Kind::Docx
                | Kind::Xlsx
                | Kind::Pptx
                | Kind::LegacyDoc
                | Kind::LegacyXls
                | Kind::LegacyPpt
                | Kind::PlainText,
                Reading::Text { .. },
            ) => {}
            (Kind::Unsupported, Reading::Unsupported) => {}
            (Kind::Encrypted, Reading::Unreadable { reason }) => assert_eq!(
                reason,
                vocabulary()
                    .marks
                    .get("reason_password_protected")
                    .to_string(),
                "{} is encrypted",
                document.name
            ),
            (Kind::Unreadable, Reading::Unreadable { reason }) => assert_eq!(
                reason,
                vocabulary()
                    .marks
                    .get("reason_could_not_be_read")
                    .to_string(),
                "{} could not be read",
                document.name
            ),
            (kind, other) => panic!("{} is {kind:?} but reads as {other:?}", document.name),
        }
    }
}

#[test]
fn no_input_size_bound_applies() {
    let dir = scratch();
    let bytes = build::pdf_over_fifty_megabytes();
    assert!(
        bytes.len() as u64 > vocabulary().reading.file_max_bytes,
        "the fixture is over the vocabulary's input bound"
    );
    let path = write(dir.path(), "over.pdf", &bytes);
    assert_eq!(detect(&path, "over.pdf").expect("detect"), Kind::Pdf);
    match read(&path, "over.pdf", dir.path()) {
        Reading::Text {
            text, page_text, ..
        } => {
            assert!(page_text, "the page produced text of its own");
            assert!(
                text.contains("just over the"),
                "the page's own text is returned: {text:?}"
            );
        }
        other => panic!("a file over the input bound is still read, got {other:?}"),
    }
    let picture =
        render_page(&path, 1, 100, 1.0).expect("a page over the input bound still renders");
    assert!(picture.width > 0 && picture.height > 0);
}

#[test]
fn the_page_size_and_scale_are_honoured() {
    let dir = scratch();
    let path = write(dir.path(), "wide.pdf", &page_pdf(2_000, 1_000));
    // The page's own long side is 2000 points. The requested 400 is below 2.0 × 2000, so the
    // scale is 400 / 2000 = 0.2 and the picture is 400 × 200, exactly.
    let picture = render_page(&path, 1, 400, 2.0).expect("render");
    assert_eq!((picture.width, picture.height), (400, 200));
    assert_eq!(picture.rgba.len(), 400 * 200 * 4);
}

#[test]
fn a_request_above_the_raster_ceiling_is_honoured() {
    let dir = scratch();
    let path = write(dir.path(), "wide.pdf", &page_pdf(2_000, 1_000));
    let ceiling = vocabulary().reading.raster_long_side_max_px;
    let requested = ceiling + 2_048;
    let picture = render_page(&path, 1, requested, 3.0).expect("render");
    assert!(requested > ceiling);
    assert_eq!(
        picture.width, requested,
        "the requested long side is honoured, not clamped to {ceiling}"
    );
    // scale = 4096 / 2000 = 2.048; height = floor(1000 × 2.048) = 2048.
    assert_eq!(picture.height, 2_048);
}

/// Where `needle` is delivered in `text`, insisting that it is delivered at all.
fn delivered_at(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("{needle:?} is delivered: {text:?}"))
}

/// Assert a two-column fixture is delivered title first, then the left column down, then the right
/// column down, then its note.
fn assert_two_columns_read_in_order(text: &str) {
    assert!(
        delivered_at(text, "This title") < delivered_at(text, "the left column reads line 1"),
        "the full-width title is read before the columns: {text:?}"
    );
    assert!(
        delivered_at(text, "the left column reads line 1")
            < delivered_at(text, "the left column reads line 6"),
        "the left column runs down the page a person sees: {text:?}"
    );
    assert!(
        delivered_at(text, "the left column reads line 6")
            < delivered_at(text, "the right column reads line 1"),
        "the left column is read whole before the right one starts: {text:?}"
    );
    assert!(
        delivered_at(text, "the right column reads line 1")
            < delivered_at(text, "the right column reads line 6"),
        "the right column runs down it too: {text:?}"
    );
    assert!(
        delivered_at(text, "the right column reads line 6")
            < delivered_at(text, "A note below both columns"),
        "the note is read after the columns: {text:?}"
    );
}

#[test]
fn a_page_whose_words_were_all_drawn_twice_is_still_a_text_page() {
    // The floor that decides whether a page needs a picture of itself is measured on what the page
    // shows, duplicates included: a page whose words are short only because each was drawn twice is
    // a text page, not a picture.
    let dir = scratch();
    let path = write(dir.path(), "twice.pdf", &build::pdf_duplicate_draw());
    let Reading::Text { text, images, .. } = read(&path, "twice.pdf", dir.path()) else {
        panic!("expected a text reading");
    };
    assert_eq!(
        text.matches("Short text.").count(),
        1,
        "the line drawn twice in the same place is delivered once: {text:?}"
    );
    assert!(
        images.is_empty(),
        "the page is delivered as text, not as a picture of itself: {images:?}"
    );
}

#[test]
fn a_page_turned_half_reads_column_by_column() {
    // A half turn mirrors both axes, so the page's own coordinates put its first column on the
    // right: read as a person sees it, the columns still run left to right, and the lines down.
    let dir = scratch();
    let path = write(
        dir.path(),
        "half.pdf",
        &build::pdf_half_turned_two_columns(),
    );
    let Reading::Text { text, .. } = read(&path, "half.pdf", dir.path()) else {
        panic!("expected a text reading");
    };
    assert_two_columns_read_in_order(&text);
}

#[test]
fn a_page_turned_three_quarters_reads_column_by_column() {
    // The other quarter turn draws the page's lines down its own page, so the two axes of the
    // display are the page's own in the opposite way: the columns still run left to right for a
    // person, and the lines down.
    let dir = scratch();
    let path = write(
        dir.path(),
        "three-quarters.pdf",
        &build::pdf_three_quarter_turned_two_columns(),
    );
    let Reading::Text { text, .. } = read(&path, "three-quarters.pdf", dir.path()) else {
        panic!("expected a text reading");
    };
    assert_two_columns_read_in_order(&text);
}

#[test]
fn a_two_column_page_under_a_long_abstract_reads_column_by_column() {
    // The abstract and the footnote each run over the gutter for several lines. They are no
    // column's lines, so they do not close it: the columns still read one after the other, with the
    // abstract first and the footnote last.
    let dir = scratch();
    let path = write(
        dir.path(),
        "abstract.pdf",
        &build::pdf_two_columns_with_abstract(),
    );
    let Reading::Text { text, .. } = read(&path, "abstract.pdf", dir.path()) else {
        panic!("expected a text reading");
    };
    assert!(
        delivered_at(&text, "This abstract runs across") < delivered_at(&text, "the left column"),
        "the abstract is read before the columns: {text:?}"
    );
    assert!(
        delivered_at(&text, "the left column reads line 6")
            < delivered_at(&text, "the right column reads line 1"),
        "the left column is read whole before the right one starts: {text:?}"
    );
    assert!(
        delivered_at(&text, "the right column reads line 6")
            < delivered_at(&text, "A footnote under both columns"),
        "the footnote is read after the columns: {text:?}"
    );
}

#[test]
fn a_page_past_the_order_buffer_keeps_the_order_it_arrived_in() {
    // The page holds more characters than the reconstruction buffers, so nothing is kept and its text
    // is the pass's own: the right column's first line before the left column's second, which is the
    // arrival order and not the one the page would read in under the buffer's own bound.
    let dir = scratch();
    let path = write(
        dir.path(),
        "long.pdf",
        &build::pdf_page_past_the_order_buffer(),
    );
    let Reading::Text { text, images, .. } = read(&path, "long.pdf", dir.path()) else {
        panic!("expected a text reading");
    };
    assert_eq!(
        text.matches("L249").count(),
        1,
        "every line of the left column is delivered: {text:?}"
    );
    assert_eq!(
        text.matches("R249").count(),
        1,
        "every line of the right column is delivered: {text:?}"
    );
    assert!(
        delivered_at(&text, "R000") < delivered_at(&text, "L001"),
        "the page keeps the order it arrived in: {text:?}"
    );
    assert!(
        images.is_empty(),
        "the page is text, not a picture: {images:?}"
    );
}

#[test]
fn a_page_whose_pass_failed_part_way_is_not_reordered() {
    // The pass produced both columns' lines and then failed, so the page is delivered as a picture of
    // itself and its text is what the pass gave it: the right column's first line before the left
    // column's second, which is the arrival order, not the column-by-column order it would read in.
    let dir = scratch();
    let path = write(
        dir.path(),
        "partial-columns.pdf",
        &build::pdf_partial_two_columns(),
    );
    let Reading::Text {
        text,
        images,
        notes,
        ..
    } = read(&path, "partial-columns.pdf", dir.path())
    else {
        panic!("expected a text reading");
    };
    assert!(
        delivered_at(&text, "the left column reads line 1")
            < delivered_at(&text, "the right column reads line 1"),
        "the first row is delivered in the order the content stream states it: {text:?}"
    );
    assert!(
        delivered_at(&text, "the right column reads line 1")
            < delivered_at(&text, "the left column reads line 2"),
        "the failed page keeps the order it arrived in: {text:?}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("could not be read in full")),
        "the page is reported as this reader's failure: {notes:?}"
    );
    assert!(
        !images.is_empty(),
        "the page is delivered as a picture of itself: {images:?}"
    );
}

#[test]
fn a_page_that_draws_one_code_twice_renders_both_of_them() {
    // The reading's own raster goes through the same survey and plan the render arm does, so a code
    // drawn twice is drawn at both positions here too: the record keeps one index for it, and the plan
    // draws that index at every position the page reaches it from. `font::pdf::draw`'s own test pins
    // the record's half of that — the code is charged once and its statement is kept.
    let dir = scratch();
    let path = write(
        dir.path(),
        "repeated.pdf",
        &build::pdf_one_code_drawn_twice(),
    );
    let picture = render_page(&path, 1, 600, 2.0).expect("render");
    // The first code is the Latin one, drawn at `x` 72 and `x` 96: two blocks of ink with a gap
    // between them, wherever the machine's face puts the glyph inside its advance. One block would be
    // the code drawn once. The page draws a second code twice as well, further right; the machine may
    // or may not hold a face for it, so only the Latin pair is counted.
    let width = usize::try_from(picture.width).expect("a width");
    let within = width * 134 / 595;
    let inked: Vec<bool> = (0..within)
        .map(|column| {
            (0..picture.height).any(|row| {
                let column = u32::try_from(column).expect("a column");
                let at = usize::try_from(row * picture.width + column).expect("a pixel") * 4;
                let pixel = &picture.rgba[at..at + 4];
                pixel[0] < 200 || pixel[1] < 200 || pixel[2] < 200
            })
        })
        .collect();
    let runs = inked
        .split(|inked| !*inked)
        .filter(|run| !run.is_empty())
        .count();
    assert_eq!(
        runs, 2,
        "the repeated code is drawn at both positions, not once"
    );
}

#[test]
fn a_page_pictures_limit_is_stated_in_the_reading() {
    // The reading's raster goes through the same survey and plan the render arm does, and the lines
    // the picture raises reach the reading: a map that states no character for the codes its page
    // draws is named beside the picture rather than dropped with it.
    let dir = scratch();
    let path = write(
        dir.path(),
        "silent-map.pdf",
        &build::pdf_map_that_states_no_character_for_its_codes(),
    );
    let Reading::Text { notes, images, .. } = read(&path, "silent-map.pdf", dir.path()) else {
        panic!("the file reads");
    };
    assert_eq!(
        images.len(),
        1,
        "the page has no text layer, so it is rasterised"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("SongtiSC-Regular") && note.contains("character map")),
        "the picture's limit is stated in the reading: {notes:?}"
    );
}

#[test]
fn a_page_pictures_note_reaches_the_reading() {
    // The reading's raster goes through the same survey and plan the render arm does, and the note
    // the plan raises — one glyph standing for the statements several codes make — reaches the
    // reading's notes. The page's text is too short to keep, so it is rasterised and its picture is
    // what says the codes share one glyph.
    let dir = scratch();
    let path = write(
        dir.path(),
        "shared.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1, 2], &[Some("A"), Some("B")]),
    );
    let Reading::Text { notes, images, .. } = read(&path, "shared.pdf", dir.path()) else {
        panic!("the file reads");
    };
    assert_eq!(images.len(), 1, "the page is rasterised");
    assert!(
        notes
            .iter()
            .any(|note| note.contains("FixtureShared") && note.contains("A, B")),
        "the picture's note reaches the reading: {notes:?}"
    );
}

#[test]
fn a_page_pictures_undrawn_characters_are_counted_in_the_reading() {
    // A character no face holds is drawn as a box by the picture, and the reading states once, for
    // the document, how many characters no face holds. U+10FFFE is a noncharacter, so no conformant
    // face maps it; the page's single character is too short to keep, so it is rasterised.
    let dir = scratch();
    let path = write(
        dir.path(),
        "undrawn.pdf",
        &build::pdf_codes_sharing_one_glyph(&[1], &[Some("\u{10FFFE}")]),
    );
    let Reading::Text { notes, images, .. } = read(&path, "undrawn.pdf", dir.path()) else {
        panic!("the file reads");
    };
    assert_eq!(images.len(), 1, "the page is rasterised");
    assert!(
        notes
            .iter()
            .any(|note| note.contains("1 character") && note.contains("no face holds")),
        "the character no face holds is counted in the reading: {notes:?}"
    );
    let boxed = vocabulary()
        .marks
        .format("render_face_boxes", &[("count", "1"), ("s", "")]);
    assert!(
        notes.contains(&boxed),
        "the rasterised page carries the note the renderer's page carries: {notes:?}"
    );
}

#[test]
fn a_page_picture_names_the_face_a_simple_font_asked_for() {
    // A page whose only font is a simple face the set has no answer for, drawn once: the page's text
    // is too short to keep, so it is rasterised, and the reading's notes carry the sentence the
    // renderer's page carries about the face the file names.
    let dir = scratch();
    let path = write(
        dir.path(),
        "widget.pdf",
        &simple_font_pdf("Widget-Regular", "A"),
    );
    let Reading::Text { notes, images, .. } = read(&path, "widget.pdf", dir.path()) else {
        panic!("the file reads");
    };
    assert_eq!(images.len(), 1, "the page is rasterised");
    let standard = vocabulary()
        .marks
        .format("render_face_standard", &[("named", "Widget-Regular")]);
    assert!(
        notes.contains(&standard),
        "the reading names the face the set has no answer for: {notes:?}"
    );
    let document_engine::render::Rendered::Pages {
        notes: rendered, ..
    } = document_engine::render::render(&path, "widget.pdf", Faces::system())
    else {
        panic!("the file renders");
    };
    let mut expected = rendered;
    expected.push(
        vocabulary()
            .marks
            .format("note_page_picture", &[("n", "1")]),
    );
    assert_eq!(
        notes, expected,
        "the reading carries the sentences the renderer's page carries, then says the page was delivered as a picture"
    );
}

#[test]
fn a_page_kept_as_text_names_no_face() {
    // A page whose text is kept as text rasterises nothing: the reading says nothing about the face
    // the file names, because no picture was drawn in any face.
    let dir = scratch();
    let path = write(
        dir.path(),
        "words.pdf",
        &simple_font_pdf("Widget-Regular", "A line of text that is kept"),
    );
    let Reading::Text { notes, images, .. } = read(&path, "words.pdf", dir.path()) else {
        panic!("the file reads");
    };
    assert!(
        images.is_empty(),
        "the page has usable text, so it is not rasterised"
    );
    assert!(
        notes.is_empty(),
        "no picture was drawn in any face: {notes:?}"
    );
}

#[test]
fn a_picture_that_is_not_delivered_names_no_face() {
    // The page cannot be written, so the reader delivers no picture: the faces its picture would
    // have been drawn in do not reach the answer.
    let dir = scratch();
    let path = write(
        dir.path(),
        "widget.pdf",
        &simple_font_pdf("Widget-Regular", "A"),
    );
    let blocked = write(dir.path(), "blocked", b"not a directory");
    let Reading::Text { faces, images, .. } = read(&path, "widget.pdf", &blocked) else {
        panic!("the file reads");
    };
    assert!(images.is_empty(), "the picture is not delivered");
    assert!(
        faces.is_empty(),
        "no picture was delivered in any face: {faces:?}"
    );
}

#[test]
fn a_degenerate_page_size_is_refused() {
    let dir = scratch();
    let path = write(dir.path(), "page.pdf", &page_pdf(200, 100));
    for (long_side, scale) in [(0, 1.0), (100, 0.0), (100, -1.0), (100, f32::NAN)] {
        assert_eq!(
            render_page(&path, 1, long_side, scale),
            Err(RenderError::InvalidSize),
            "{long_side}x{scale}"
        );
    }
}

#[test]
fn a_password_protected_pdf_needs_its_password() {
    let dir = scratch();
    let path = write(dir.path(), "secret.pdf", &build::pdf_encrypted());
    assert_eq!(detect(&path, "secret.pdf").expect("detect"), Kind::Pdf);
    assert_eq!(
        render_page(&path, 1, 100, 1.0),
        Err(RenderError::PasswordProtected)
    );
    assert_eq!(
        read(&path, "secret.pdf", dir.path()),
        Reading::Unreadable {
            reason: vocabulary()
                .marks
                .get("reason_password_protected")
                .to_string(),
        }
    );
}

#[test]
fn bytes_that_are_no_pdf_are_refused() {
    let dir = scratch();
    let path = write(dir.path(), "bytes.bin", b"not a pdf");
    assert_eq!(render_page(&path, 1, 100, 1.0), Err(RenderError::NotPdf));
}

#[test]
fn a_page_past_the_end_names_the_count() {
    let dir = scratch();
    let path = write(dir.path(), "page.pdf", &page_pdf(200, 100));
    assert_eq!(
        render_page(&path, 2, 100, 1.0),
        Err(RenderError::NoSuchPage { pages: 1 })
    );
    assert_eq!(
        render_page(&path, 0, 100, 1.0),
        Err(RenderError::NoSuchPage { pages: 1 })
    );
}

#[test]
fn every_picture_is_returned_with_its_digest() {
    let dir = scratch();
    let out = dir.path().join("out");
    let document = documents::MANY_PICTURES_DOCX;
    let path = document_in(dir.path(), document);
    let images = match read(&path, document.name, &out) {
        Reading::Text { images, .. } => images,
        other => panic!("a Word document with pictures reads as text, got {other:?}"),
    };
    let cap = vocabulary().reading.max_pictures;
    assert!(
        images.len() > cap,
        "all {} pictures are returned, not the caller's cap of {cap}",
        images.len()
    );
    assert_eq!(images.len(), 8, "the fixture holds eight pictures");
    let mut names = BTreeSet::new();
    for image in &images {
        assert!(
            names.insert(image.name.clone()),
            "{} is returned twice",
            image.name
        );
        let bytes = std::fs::read(out.join(&image.name))
            .unwrap_or_else(|e| panic!("{} is under the caller's out_dir: {e}", image.name));
        assert_eq!(image.len, bytes.len() as u64, "{}'s length", image.name);
        assert_eq!(image.sha256, hex(&bytes), "{}'s digest", image.name);
    }
}

#[test]
fn a_reading_never_overwrites_the_file_it_reads() {
    let dir = scratch();
    let document = documents::MANY_PICTURES_DOCX;
    // The input is named exactly like the first picture the reading produces.
    let input = write(dir.path(), "image1.png", &(document.build)());
    let before = std::fs::read(&input).expect("the input");
    let images = match read(&input, "image1.png", dir.path()) {
        Reading::Text { images, .. } => images,
        other => panic!(
            "a Word package named like its own picture still reads as a document, got {other:?}"
        ),
    };
    assert_eq!(
        std::fs::read(&input).expect("the input after the reading"),
        before,
        "the file being read is unchanged"
    );
    assert_eq!(images.len(), 8);
    assert!(
        !images.iter().any(|image| image.name == "image1.png"),
        "the input's own name is not reused"
    );
    assert!(
        images.iter().any(|image| image.name == "image1_2.png"),
        "the colliding picture is suffixed"
    );
    assert!(dir.path().join("image1_2.png").exists());
    assert!(dir.path().join("image2.png").exists());
}

#[test]
fn a_pdf_reading_never_overwrites_its_input_as_an_embedded_image() {
    let dir = scratch();
    let document = documents::PICTURE_PDF;
    // The input is named exactly like the page's first embedded image.
    let input = write(dir.path(), "page_1_img_0.jpg", &(document.build)());
    let before = std::fs::read(&input).expect("the input");
    let images = match read(&input, "page_1_img_0.jpg", dir.path()) {
        Reading::Text { images, .. } => images,
        other => panic!("a PDF named like its own image still reads, got {other:?}"),
    };
    assert_eq!(
        std::fs::read(&input).expect("the input after the reading"),
        before,
        "the file being read is unchanged"
    );
    assert!(
        images
            .iter()
            .any(|image| image.name == "page_1_img_0_2.jpg"),
        "the colliding image is suffixed: {images:?}"
    );
    assert!(dir.path().join("page_1_img_0_2.jpg").exists());
}

#[test]
fn a_pdf_reading_never_overwrites_its_input_as_a_page_raster() {
    let dir = scratch();
    // A page with no text layer is rasterized.
    let input = write(dir.path(), "page_1.jpg", &page_pdf(120, 80));
    let before = std::fs::read(&input).expect("the input");
    let images = match read(&input, "page_1.jpg", dir.path()) {
        Reading::Text { images, .. } => images,
        other => panic!("a PDF named like its own raster still reads, got {other:?}"),
    };
    assert_eq!(
        std::fs::read(&input).expect("the input after the reading"),
        before,
        "the file being read is unchanged"
    );
    assert!(
        images.iter().any(|image| image.name == "page_1_2.jpg"),
        "the colliding raster is suffixed: {images:?}"
    );
    assert!(dir.path().join("page_1_2.jpg").exists());
}

#[cfg(unix)]
#[test]
fn a_hard_link_to_the_input_is_not_overwritten() {
    let dir = scratch();
    let document = documents::PICTURE_PDF;
    let input = write(dir.path(), "picture.pdf", &(document.build)());
    // A second name for the very same file, under the name the reading would write: the inode,
    // not the path, is what tells the two apart.
    let link = dir.path().join("page_1_img_0.jpg");
    std::fs::hard_link(&input, &link).expect("a hard link to the input");
    let before = std::fs::read(&input).expect("the input");
    let images = match read(&input, "picture.pdf", dir.path()) {
        Reading::Text { images, .. } => images,
        other => panic!("a PDF with a hard-linked image name still reads, got {other:?}"),
    };
    assert_eq!(
        std::fs::read(&input).expect("the input after the reading"),
        before,
        "the file being read is unchanged"
    );
    assert_eq!(
        std::fs::read(&link).expect("the link after the reading"),
        before,
        "a hard link to the input keeps the input's bytes"
    );
    assert!(
        images
            .iter()
            .any(|image| image.name == "page_1_img_0_2.jpg"),
        "the colliding image is suffixed: {images:?}"
    );
}

#[test]
fn a_reading_is_the_same_twice() {
    let dir = scratch();
    let document = documents::MANY_PICTURES_DOCX;
    let path = document_in(dir.path(), document);
    let first = read(&path, document.name, &dir.path().join("first"));
    let second = read(&path, document.name, &dir.path().join("second"));
    assert_eq!(
        first, second,
        "a reading is a function of the bytes and the name, not the output directory"
    );
}

#[test]
fn plain_text_is_returned_as_it_is() {
    let dir = scratch();
    let path = write(dir.path(), "note.txt", b"hello\n");
    assert_eq!(
        read(&path, "note.txt", dir.path()),
        Reading::Text {
            text: "hello\n".to_string(),
            images: Vec::new(),
            notes: Vec::new(),
            unshown: Vec::new(),
            all_page_text_lost: false,
            page_text: true,
            // A plain text file draws no page, so no picture of it was drawn in any face.
            faces: Vec::new(),
        }
    );
}

#[test]
fn unsupported_bytes_are_a_reading_the_engine_declines() {
    let dir = scratch();
    let path = write(dir.path(), "bytes.bin", &[0, 1, 2, 3]);
    assert_eq!(read(&path, "bytes.bin", dir.path()), Reading::Unsupported);
}

#[test]
fn a_directory_is_not_a_document() {
    let dir = scratch();
    assert!(detect(dir.path(), "dir").is_err());
    assert_eq!(
        read(dir.path(), "dir", dir.path()),
        Reading::Unreadable {
            reason: vocabulary()
                .marks
                .get("reason_could_not_be_read")
                .to_string(),
        }
    );
    assert_eq!(render_page(dir.path(), 1, 100, 1.0), Err(RenderError::Io));
}

#[test]
fn every_family_answers_its_own_corrupt_verdict() {
    let dir = scratch();
    let dir = dir.path();
    // A package with no central directory is still the family its name claims, and a legacy
    // container whose stream is not its format is that family's corruption.
    for (name, build, key) in [
        (
            "truncated.docx",
            build::truncated_docx as fn() -> Vec<u8>,
            "reason_corrupt_or_unsupported",
        ),
        (
            "truncated.xlsx",
            build::truncated_xlsx,
            "reason_corrupt_or_unsupported",
        ),
        (
            "truncated.pptx",
            build::truncated_pptx,
            "reason_corrupt_or_unsupported",
        ),
        (
            "legacy-corrupt.doc",
            build::legacy_doc_corrupt,
            "reason_corrupt_or_unreadable",
        ),
        (
            "legacy-corrupt.xls",
            build::legacy_xls_corrupt,
            "reason_corrupt_or_unreadable",
        ),
        (
            "legacy-corrupt.ppt",
            build::legacy_ppt_corrupt,
            "reason_corrupt_or_unreadable",
        ),
    ] {
        let path = write(dir, name, &build());
        let extension = name.rsplit('.').next().expect("a name with an extension");
        assert_eq!(
            read(&path, name, dir),
            Reading::Unreadable {
                reason: vocabulary().marks.format(key, &[("extension", extension)]),
            },
            "`{name}` must answer its family's corrupt verdict"
        );
    }
}

#[test]
fn a_picture_larger_than_sixty_four_megabytes_is_returned_whole() {
    let dir = scratch();
    let document = documents::LARGE_IMAGE_PDF;
    let path = document_in(dir.path(), document);
    match read(&path, document.name, dir.path()) {
        Reading::Text { images, .. } => {
            assert_eq!(images.len(), 1, "the one embedded picture: {images:?}");
            assert!(
                images[0].len > 64 * 1024 * 1024,
                "the picture is recorded by its whole bytes, not a marker: {} bytes",
                images[0].len
            );
        }
        other => panic!("the large picture still reads, got {other:?}"),
    }
}

#[test]
fn an_equation_is_read_wherever_the_document_puts_it() {
    // A header, a footnote and a table cell carry an equation of their own: the reading prints what
    // each says, in the mark that tells an agent an equation is there.
    let dir = scratch();
    let story = document_in(dir.path(), documents::DOCX_MATH_STORY);
    let Reading::Text { text, .. } = read(&story, "math-story.docx", dir.path()) else {
        panic!("the document reads");
    };
    assert!(
        text.contains(r"[equation: \sqrt{h}]"),
        "the header's radical: {text:?}"
    );
    assert!(
        text.contains(r"[equation: \frac{a}{b}]"),
        "the footnote's fraction: {text:?}"
    );

    let deck = document_in(dir.path(), documents::PPTX_MATH);
    let Reading::Text { text, .. } = read(&deck, "math.pptx", dir.path()) else {
        panic!("the deck reads");
    };
    assert!(
        text.contains(r"[equation: \frac{t}{2}]"),
        "the table cell's fraction: {text:?}"
    );
    assert!(
        text.contains("The value [equation: x+1]"),
        "an inline equation stands where it sits, a space from the word before it: {text:?}"
    );
    // A choice that prints something is the branch the page draws: the later choice beside it and
    // the fallback under both are not page text.
    assert!(text.contains("first branch"), "{text:?}");
    assert!(
        !text.contains("second branch") && !text.contains("spare branch"),
        "the branch the page never draws is not read: {text:?}"
    );
}

/// One corpus document's reading text, requiring a reading that reads it.
fn reading_text_of(directory: &Path, document: Document) -> String {
    let path = document_in(directory, document);
    match read(&path, document.name, directory) {
        Reading::Text { text, .. } => text,
        Reading::Unreadable { reason } => panic!("{}: {reason}", document.name),
        Reading::Unsupported => panic!("{}: unsupported", document.name),
    }
}

#[test]
fn a_word_symbol_code_reads_through_the_legacy_table() {
    let dir = scratch();
    let body = concat!(
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F0FF"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:char="F0FE"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="2611"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Apple Symbols" w:char="F0FC"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:sym w:font="Wingdings"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr><w:t>ü</w:t></w:r></w:p>"#,
    );
    let path = write(dir.path(), "symbols.docx", &build::docx_fill_body(body));
    let Reading::Text { text, .. } = read(&path, "symbols.docx", dir.path()) else {
        panic!("a Word document with symbol runs reads");
    };
    assert!(
        text.contains('\u{1F5F9}'),
        "Wingdings F0FE draws its character: {text:?}"
    );
    assert!(
        text.contains('\u{2713}'),
        "Wingdings F0FC draws its character: {text:?}"
    );
    assert!(
        text.contains("[symbol Wingdings F0FF]"),
        "an unknown slot is bracketed: {text:?}"
    );
    assert!(
        text.contains("[symbol ? F0FE]"),
        "a symbol with no face names ?: {text:?}"
    );
    assert!(
        text.contains('\u{2611}'),
        "a code outside the slot domain is an ordinary character: {text:?}"
    );
    assert!(
        text.contains("[symbol Apple Symbols F0FC]"),
        "an unknown face is bracketed: {text:?}"
    );
    assert!(
        text.contains("[symbol Wingdings ?]"),
        "a missing code is bracketed with ?: {text:?}"
    );
    assert_eq!(
        text.lines().rev().find(|line| !line.trim().is_empty()),
        Some("\u{2713}"),
        "a run naming a symbol face through rFonts maps its slot to the check: {text:?}"
    );
}

#[test]
fn a_long_symbol_face_name_is_bounded_in_the_mark() {
    let dir = scratch();
    let face = "W".repeat(400);
    let body = format!(r#"<w:p><w:r><w:sym w:font="{face}" w:char="F0FE"/></w:r></w:p>"#);
    let path = write(dir.path(), "long-face.docx", &build::docx_fill_body(&body));
    let Reading::Text { text, .. } = read(&path, "long-face.docx", dir.path()) else {
        panic!("a document with a long symbol face reads");
    };
    assert!(
        text.contains('…') && text.contains("F0FE") && text.chars().count() < face.chars().count(),
        "the unknown symbol mark bounds the document's face name: {text:?}"
    );
}

#[test]
fn an_excel_symbol_font_cell_with_a_matching_hyperlink_caption_names_no_caption() {
    let dir = scratch();
    let styles = concat!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts><font><name val="Wingdings"/></font></fonts>"#,
        r#"<cellXfs><xf numFmtId="0" fontId="0"/></cellXfs></styleSheet>"#,
    );
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ü</t></is></c></row>"#,
        r#"</sheetData><hyperlinks><hyperlink ref="A1" location="Sheet2!A1" display="ü"/>"#,
        r#"</hyperlinks></worksheet>"#,
    );
    let path = write(
        dir.path(),
        "symbol-link.xlsx",
        &common::xlsx_package(sheet, Some(styles)),
    );
    let Reading::Text { text, .. } = read(&path, "symbol-link.xlsx", dir.path()) else {
        panic!("a workbook with a symbol cell and a link reads");
    };
    assert!(
        text.contains("A1: \u{2713}") && text.contains("Sheet2!A1"),
        "the cell maps and its link names the target: {text:?}"
    );
    assert!(
        !text.contains("ü -> Sheet2!A1"),
        "a caption matching the cell's raw text is not named again: {text:?}"
    );
}

#[test]
fn a_powerpoint_symbol_run_reads_through_the_legacy_table() {
    let dir = scratch();
    let slide = format!(
        concat!(
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<p:cSld><p:spTree><p:sp><p:txBody>"#,
            r#"<a:p><a:r><a:rPr><a:sym typeface="Wingdings"/></a:rPr><a:t>ü</a:t></a:r></a:p>"#,
            r#"<a:p><a:r><a:rPr><a:sym typeface="Wingdings"/></a:rPr><a:t>{}</a:t></a:r></a:p>"#,
            r#"<a:p><a:r><a:rPr><a:sym/></a:rPr><a:t>ü</a:t></a:r></a:p>"#,
            r#"</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
        ),
        '\u{F0FF}'
    );
    let path = write(dir.path(), "symbols.pptx", &common::pptx_package(&slide));
    let Reading::Text { text, .. } = read(&path, "symbols.pptx", dir.path()) else {
        panic!("a deck with symbol runs reads");
    };
    assert!(
        text.contains('\u{2713}'),
        "a slot code maps through the face: {text:?}"
    );
    assert!(
        text.contains("[symbol Wingdings F0FF]"),
        "an unknown slot is bracketed: {text:?}"
    );
    assert!(
        text.contains("[symbol ? 00FC]"),
        "a symbol with no face names ?: {text:?}"
    );
}

#[test]
fn an_excel_symbol_font_maps_the_cells_text() {
    let dir = scratch();
    let styles = concat!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts><font><name val="Calibri"/></font><font><name val="Wingdings"/></font></fonts>"#,
        r#"<cellStyleXfs><xf numFmtId="0" fontId="1"/></cellStyleXfs>"#,
        r#"<cellXfs><xf numFmtId="0" fontId="0" xfId="0" applyFont="0"/></cellXfs></styleSheet>"#,
    );
    let sheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" s="0" t="inlineStr"><is><t>ü</t></is></c>"#,
        r#"<c r="B1" s="0"><f>CHAR(252)</f></c>"#,
        r#"</row></sheetData></worksheet>"#,
    );
    let path = write(
        dir.path(),
        "symbols.xlsx",
        &common::xlsx_package(sheet, Some(styles)),
    );
    let Reading::Text { text, .. } = read(&path, "symbols.xlsx", dir.path()) else {
        panic!("a workbook with a symbol font reads");
    };
    assert!(
        text.contains("A1: \u{2713}"),
        "a stored inline string maps through the font: {text:?}"
    );
    assert!(
        text.contains("B1: \u{2713}"),
        "a computed formula display maps through the font: {text:?}"
    );
}

#[test]
fn a_package_is_read_by_its_namespaces_not_its_prefixes() {
    // The same document with its prefixes renamed, with no prefix at all, and in the strict
    // spelling: all read the conventional twin's text.
    let dir = scratch();
    let conventional = reading_text_of(dir.path(), documents::DOCX_PREFIX_CONVENTIONAL);
    let conventional_bytes = (documents::DOCX_PREFIX_CONVENTIONAL.build)();
    for document in [
        documents::DOCX_PREFIX_RENAMED,
        documents::DOCX_PREFIX_DEFAULT,
        documents::DOCX_PREFIX_STRICT,
    ] {
        assert!(
            (document.build)() != conventional_bytes,
            "{} is the bytes of the conventional twin: a twin spelled the same proves nothing",
            document.name
        );
        assert_eq!(
            reading_text_of(dir.path(), document),
            conventional,
            "{}",
            document.name
        );
    }
    // The deck and the workbook the same rule covers: a re-prefixed package reads as the twin it was
    // built from.
    for (twin, renamed) in [
        (documents::BASIC_PPTX, documents::PPTX_PREFIX_RENAMED),
        (documents::BASIC_XLSX, documents::XLSX_PREFIX_RENAMED),
    ] {
        assert!(
            (renamed.build)() != (twin.build)(),
            "{} is the bytes of {}: a twin spelled the same proves nothing",
            renamed.name,
            twin.name
        );
        assert_eq!(
            reading_text_of(dir.path(), renamed),
            reading_text_of(dir.path(), twin),
            "{}",
            renamed.name
        );
    }
}

#[test]
fn a_part_cut_short_delivers_what_it_states() {
    // The one rule `support::xml_cut_short` states: a part cut short delivers what it states. The
    // loss named beside what stands is `a_part_cut_short_is_named_by_the_reading_and_the_page`'s.
    let dir = scratch();
    // Per document, the text that stands: a slide's words, and a sheet's name with a cell of its
    // own, because a worksheet's part states both.
    for (document, stands) in [
        (documents::PPTX_CUT_SLIDE, &["Alpha body"][..]),
        (documents::XLSX_CUT_SHEET, &["First", "Alpha"][..]),
    ] {
        let path = document_in(dir.path(), document);
        let Reading::Text { text, .. } = read(&path, document.name, dir.path()) else {
            panic!("{}: the part states text", document.name);
        };
        for stands in stands {
            assert!(text.contains(stands), "{}: {text:?}", document.name);
        }
    }
}

#[test]
fn a_foreign_namespace_is_carried_not_refused() {
    let dir = scratch();
    let conventional = reading_text_of(dir.path(), documents::DOCX_PREFIX_CONVENTIONAL);
    let foreign = reading_text_of(dir.path(), documents::DOCX_FOREIGN_NAMESPACE);
    assert_eq!(foreign, conventional);
}

#[test]
fn a_body_in_no_namespace_is_carried_not_refused() {
    // A part that declares no namespace names nothing the engine recognises, so the reading answers
    // a document holding no words — the answer an empty body gives, never one that could not be read.
    let dir = scratch();
    let document = documents::DOCX_NO_NAMESPACE;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, .. } = read(&path, document.name, dir.path()) else {
        panic!("a body in no namespace is carried, not refused");
    };
    assert_eq!(text, "", "no name in the part is one the engine recognises");
}

#[test]
fn a_paragraph_in_no_namespace_does_not_corrupt_the_recognised_one() {
    // The bare `<p>` and the `<y:p>` under a prefix the part never binds are both content the walk
    // does not recognise; the `w:` paragraph beside them is read as the document's own prose.
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::DOCX_NO_NAMESPACE_PARAGRAPH);
    assert_eq!(text.trim(), "kept", "{text:?}");
    assert!(!text.contains("dropped"), "{text:?}");
}

#[test]
fn a_formula_in_a_re_prefixed_sheet_is_computed() {
    // The formula pass finds a formula element by its namespace, so a sheet that spells
    // spreadsheetml with another prefix is computed as a conventional one is: the cell reads the
    // value the engine computed, and the file's own stale value is named beside it.
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::XLSX_PREFIXED_FORMULA);
    assert!(text.contains("B1: 4"), "the computed value: {text:?}");
    assert!(
        text.contains("99"),
        "the file's own value is named: {text:?}"
    );
}

#[test]
fn a_foreign_element_in_a_slide_or_a_sheet_is_not_read_as_content() {
    // A paragraph in a slide and a cell in a sheet, both in a namespace the engine does not know:
    // the page view carries neither as its own content, so neither is read as one.
    let dir = scratch();
    assert_eq!(
        reading_text_of(dir.path(), documents::PPTX_FOREIGN_NAMESPACE),
        reading_text_of(dir.path(), documents::BASIC_PPTX),
        "a foreign paragraph in a slide is not the slide's text"
    );
    assert_eq!(
        reading_text_of(dir.path(), documents::XLSX_FOREIGN_NAMESPACE),
        reading_text_of(dir.path(), documents::BASIC_XLSX),
        "a foreign cell in a sheet is not the sheet's data"
    );
}

#[test]
fn a_malformed_part_is_refused_with_its_name_and_fault() {
    let dir = scratch();
    let document = documents::DOCX_MALFORMED_PART;
    let path = document_in(dir.path(), document);
    let Reading::Unreadable { reason } = read(&path, document.name, dir.path()) else {
        panic!("a malformed body part is refused");
    };
    assert!(reason.contains("word/document.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

#[test]
fn a_part_nested_past_the_bound_is_read_down_to_it_and_named() {
    // A body nesting past the bound is one the page view draws down to the bound and names; the
    // reading answers the same document the same way rather than as a file it could not read.
    let dir = scratch();
    let document = documents::DOCX_DEEP_PART;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a document whose body nests past the bound is read down to it");
    };
    assert!(
        text.contains("shallow"),
        "the text above the bound: {text:?}"
    );
    let named = vocabulary().marks.format(
        "part_too_deep",
        &[
            ("name", "word/document.xml"),
            (
                "max",
                &vocabulary().limits.xml_element_depth_max.to_string(),
            ),
        ],
    );
    assert!(notes.contains(&named), "{notes:?}");
}

#[test]
fn a_sheet_at_the_depth_bound_is_read_and_one_past_it_names_the_part() {
    let dir = scratch();
    let at_bound = documents::DEPTH_BOUND_XLSX;
    let path = document_in(dir.path(), at_bound);
    let Reading::Text { text, notes, .. } = read(&path, at_bound.name, dir.path()) else {
        panic!("a sheet nested to the depth bound is read");
    };
    assert!(text.contains("A1: 7"), "the cell above the bound: {text:?}");
    let named = vocabulary().marks.format(
        "part_too_deep",
        &[
            ("name", "xl/worksheets/sheet1.xml"),
            (
                "max",
                &vocabulary().limits.xml_element_depth_max.to_string(),
            ),
        ],
    );
    assert!(!notes.contains(&named), "{notes:?}");
    let past = documents::DEPTH_PAST_XLSX;
    let path = document_in(dir.path(), past);
    let Reading::Text { text, notes, .. } = read(&path, past.name, dir.path()) else {
        panic!("a sheet nested past the bound is read down to it");
    };
    assert!(text.contains("A1: 7"), "the cell above the bound: {text:?}");
    assert!(notes.contains(&named), "{notes:?}");
}

/// The notes of a reading whose document is delivered as text, asserting one names `part` and the
/// fault a malformed part states.
fn assert_part_malformed(document: Document, part: &str) {
    let dir = scratch();
    let path = document_in(dir.path(), document);
    let Reading::Text { notes, .. } = read(&path, document.name, dir.path()) else {
        panic!(
            "{}: a document with one malformed part is still read",
            document.name
        );
    };
    assert!(
        notes
            .iter()
            .any(|note| note.contains(part) && note.contains("not readable XML")),
        "{}: no note names {part} and its fault: {notes:?}",
        document.name
    );
}

#[test]
fn a_declaration_the_reader_cannot_decode_is_refused_with_its_part_and_fault() {
    // A namespace declaration whose value is an entity XML does not define leaves the part's scope
    // unknown, so no name below it can be resolved: the part is named with the fault rather than
    // read as one holding nothing.
    let dir = scratch();
    let document = documents::DOCX_UNDECODABLE_DECLARATION;
    let path = document_in(dir.path(), document);
    let Reading::Unreadable { reason } = read(&path, document.name, dir.path()) else {
        panic!("a body part whose declaration cannot be decoded is refused");
    };
    assert!(reason.contains("word/document.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

#[test]
fn a_chunk_that_is_not_valid_utf8_costs_only_itself() {
    // The reader consumes a text chunk before it decodes it, so the walk resumes past the hole: the
    // words on both sides are delivered, and the part names the chunk it lost.
    let dir = scratch();
    let document = documents::DOCX_UNDECODABLE_RUN;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a body holding one undecodable chunk is still read");
    };
    assert!(text.contains("Kept"), "the word before the hole: {text:?}");
    assert!(text.contains("words"), "the word after it: {text:?}");
    let lost = vocabulary()
        .marks
        .format("part_lost_chunk", &[("name", "word/document.xml")]);
    assert!(
        notes.contains(&lost),
        "the hole is named with the part: {notes:?}"
    );
}

#[test]
fn a_slide_holding_one_undecodable_chunk_costs_only_that_chunk() {
    // The same recovery on a deck's slide part: the words around the hole are delivered and the
    // slide part names the chunk, so one bad byte does not cost the slide its text.
    let dir = scratch();
    let document = documents::PPTX_UNDECODABLE_RUN;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a slide holding one undecodable chunk is still read");
    };
    assert!(text.contains("Kept"), "the word before the hole: {text:?}");
    assert!(text.contains("words"), "the word after it: {text:?}");
    let lost = vocabulary()
        .marks
        .format("part_lost_chunk", &[("name", "ppt/slides/slide1.xml")]);
    assert!(
        notes.contains(&lost),
        "the hole is named with the part: {notes:?}"
    );
}

#[test]
fn a_malformed_slide_is_named_with_its_part_and_fault() {
    assert_part_malformed(documents::PPTX_MALFORMED_SLIDE, "ppt/slides/slide1.xml");
}

#[test]
fn a_malformed_sheet_is_named_with_its_part_and_fault() {
    assert_part_malformed(documents::XLSX_MALFORMED_SHEET, "xl/worksheets/sheet1.xml");
}

#[test]
fn a_malformed_workbook_is_refused_with_its_part_and_fault() {
    let dir = scratch();
    let document = documents::XLSX_MALFORMED_WORKBOOK;
    let path = document_in(dir.path(), document);
    let Reading::Unreadable { reason } = read(&path, document.name, dir.path()) else {
        panic!("a malformed workbook part is refused");
    };
    assert!(reason.contains("xl/workbook.xml"), "{reason}");
    assert!(reason.contains("not readable XML"), "{reason}");
}

#[test]
fn a_cut_shared_string_table_keeps_the_strings_it_reached() {
    // The table stops inside its second string: the first is read and the cell that reaches past
    // the cut is counted as lost, rather than the whole table being named malformed.
    let dir = scratch();
    let document = documents::XLSX_CUT_SHARED_STRINGS;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a workbook with a cut table is still read");
    };
    assert!(
        text.contains("kept"),
        "the string before the cut is read: {text:?}"
    );
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "xl/sharedStrings.xml")]);
    assert!(
        notes.contains(&cut),
        "the cut is named with the part: {notes:?}"
    );
    let malformed = vocabulary().marks.format(
        "part_malformed",
        &[("name", "xl/sharedStrings.xml"), ("reason", "")],
    );
    assert!(
        !notes.iter().any(|note| note.starts_with(&malformed)),
        "a cut is not named malformed: {notes:?}"
    );
}

#[test]
fn a_cut_relationship_list_delivers_the_parts_it_reached_and_names_the_loss() {
    // The workbook's own list stops inside its last tag, after the entry naming its sheet at a part
    // no conventional name reaches: what the list states is delivered and the cut is named with the
    // part, rather than the list being thrown away and the sheet lost for a part the package states.
    let dir = scratch();
    let document = documents::CUT_RELATIONSHIPS_XLSX;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a workbook with one cut list is still read");
    };
    assert!(
        text.contains("Kept"),
        "the sheet the list named before the cut is read: {text:?}"
    );
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "xl/_rels/workbook.xml.rels")]);
    assert!(notes.contains(&cut), "{notes:?}");
}

#[test]
fn a_cut_relationship_list_in_a_deck_states_its_layouts_and_names_the_cut() {
    // The deck's own list stops inside its last tag, after the entry naming its master: the layout
    // the master lists is still read, and the cut is named with the part rather than reported as a
    // part that is not readable XML.
    let dir = scratch();
    let document = documents::PPTX_CUT_RELATIONSHIPS;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a deck with one cut list is still read");
    };
    assert!(
        text.contains("Title Only"),
        "the layout the cut list's master names is read: {text:?}"
    );
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "ppt/_rels/presentation.xml.rels")]);
    assert!(notes.contains(&cut), "{notes:?}");
    assert!(
        !notes.iter().any(|line| line.contains("not readable XML")),
        "a cut part is not a part that is not readable XML: {notes:?}"
    );
}

#[test]
fn a_cut_comments_part_delivers_its_entries_and_names_the_cut() {
    // A comments part cut inside its last tag states the entries before the cut: both the reading
    // and the page view deliver them and name the part cut, rather than dropping the part whole for
    // a generic slide or sheet sentence.
    let dir = scratch();
    for (document, part, entry) in [
        (
            documents::XLSX_COMMENTS_CUT,
            "xl/comments1.xml",
            "legacy one",
        ),
        (
            documents::XLSX_THREADED_COMMENTS_CUT,
            "xl/threadedComments/threadedComment1.xml",
            "threaded one",
        ),
        (
            documents::PPTX_COMMENTS_CUT,
            "ppt/comments/comment1.xml",
            "Needs a shorter title",
        ),
    ] {
        let path = document_in(dir.path(), document);
        let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
            panic!("{}: a cut comments part is still read", document.name);
        };
        assert!(text.contains(entry), "{}: {text:?}", document.name);
        let cut = vocabulary().marks.format("part_cut", &[("name", part)]);
        assert!(
            notes.contains(&cut),
            "{}: the cut is named with its part: {notes:?}",
            document.name
        );
    }
}

#[test]
fn an_unreadable_author_registry_is_named_with_its_part() {
    let dir = scratch();
    for (document, part) in [
        (documents::XLSX_PERSONS_UNREADABLE, "xl/persons/person.xml"),
        (documents::PPTX_AUTHORS_UNREADABLE, "ppt/commentAuthors.xml"),
    ] {
        let path = document_in(dir.path(), document);
        let Reading::Text { notes, .. } = read(&path, document.name, dir.path()) else {
            panic!("{}: the document is still read", document.name);
        };
        let line = vocabulary()
            .marks
            .format("part_unreadable", &[("name", part)]);
        assert!(
            notes.contains(&line),
            "{}: the unreadable registry is named: {notes:?}",
            document.name
        );
    }
}

#[test]
fn styles_and_shared_strings_cut_before_their_root_are_named_with_their_part() {
    let dir = scratch();
    for (document, part) in [
        (documents::XLSX_STYLES_ROOT_CUT, "xl/styles.xml"),
        (
            documents::XLSX_SHARED_STRINGS_ROOT_CUT,
            "xl/sharedStrings.xml",
        ),
    ] {
        let path = document_in(dir.path(), document);
        let Reading::Text { notes, .. } = read(&path, document.name, dir.path()) else {
            panic!("{}: the workbook is still read", document.name);
        };
        let cut = vocabulary().marks.format("part_cut", &[("name", part)]);
        assert!(
            notes.contains(&cut),
            "{}: the cut is named with its part: {notes:?}",
            document.name
        );
    }
}

#[test]
fn a_cut_diagram_part_and_its_cached_drawing_are_named_with_their_part() {
    let dir = scratch();
    let document = documents::PPTX_DIAGRAM_CUT;
    let path = document_in(dir.path(), document);
    let Reading::Text { text, notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a deck with a cut diagram is still read");
    };
    assert!(text.contains("North"), "the diagram text reached: {text:?}");
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "ppt/diagrams/data1.xml")]);
    assert!(notes.contains(&cut), "{notes:?}");

    let document = documents::PPTX_DIAGRAM_DRAWING_CUT;
    let path = document_in(dir.path(), document);
    let Reading::Text { notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a deck with a cut cached drawing is still read");
    };
    let cut = vocabulary()
        .marks
        .format("part_cut", &[("name", "ppt/diagrams/drawing1.xml")]);
    assert!(notes.contains(&cut), "{notes:?}");
}

#[test]
fn a_decks_layout_and_master_text_is_read_once_before_its_slides() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::LAYOUT_TEXT_PPTX);
    assert!(text.contains("Master:\n  Master note"), "{text}");
    assert!(
        text.contains("Layout 1: Content:\n  [field slidenum]7"),
        "{text}"
    );
    assert!(text.contains("Layout note"), "{text}");
    assert!(text.contains("Table 1: 2 rows, 2 columns"), "{text}");
    assert!(
        text.contains("(diagram text)\n    Layout diagram"),
        "{text}"
    );
    assert!(
        !text.contains("Click to add title") && !text.contains("Click to add footer"),
        "placeholder prompt text is not text: {text}"
    );
    assert!(
        text.contains("Layout 2: Hidden Master:\n  (master shapes hidden)"),
        "{text}"
    );
    assert!(text.contains("(slide number from the layout)"), "{text}");
    assert!(text.contains("(field from the layout)"), "{text}");
    assert!(
        text.contains("Slide 2:\n  (layout 2) Hidden Master\n  (master shapes hidden)"),
        "{text}"
    );
    assert!(
        text.contains("(drawing text)\n    Vector on slide"),
        "{text}"
    );
}

#[test]
fn a_deck_whose_only_text_is_a_field_has_text() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::FIELD_ONLY_PPTX);
    assert!(text.contains("[field slidenum]3"), "{text}");
    assert!(!text.contains("(no text)"), "{text}");
}

#[test]
fn a_workbook_reads_shapes_vector_drawings_and_diagrams_in_drawing_order() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::SHAPES_XLSX);
    assert!(text.contains("Shape at B2: Anchored shape"), "{text}");
    assert!(text.contains("Shape at C1: Group one"), "{text}");
    assert!(text.contains("Shape at D4: Connector"), "{text}");
    assert!(
        text.contains("Shape (unanchored): Floating shape"),
        "{text}"
    );
    assert!(
        text.contains("Shape at E2: Caption [field slidenum]4"),
        "{text}"
    );
    assert!(
        text.contains("(drawing text)\n    Vector in sheet"),
        "{text}"
    );
    assert!(text.contains("(diagram text)\n    Sheet diagram"), "{text}");
    assert!(
        text.contains("Sheet \"OnlyShapes\":\n  Shape (unanchored): Only shape"),
        "{text}"
    );
    assert!(
        !text.contains("Sheet \"OnlyShapes\": (no values)"),
        "{text}"
    );
}

#[test]
fn a_drawings_text_is_read_in_a_word_document_where_it_sits() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::DIAGRAM_STORIES_DOCX);
    assert!(
        text.contains("Before diagram\n(diagram text)\n  Body diagram\nAfter diagram"),
        "{text}"
    );
    assert!(
        text.contains("Header before\n  (diagram text)\n    Header diagram"),
        "{text}"
    );
    assert!(
        text.contains("Footnote text\n  (diagram text)\n    Footnote diagram"),
        "{text}"
    );
}

#[test]
fn a_vector_drawings_visible_text_is_read_and_its_metadata_title_is_not() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::VECTOR_DRAWING_DOCX);
    assert!(text.contains("(drawing text)\n  SVG label"), "{text}");
    assert!(text.contains("(drawing text)\n  EMF label"), "{text}");
    assert!(text.contains("(drawing text)\n  WMF label"), "{text}");
    assert!(
        !text.contains("Metadata title") && !text.contains("Metadata description"),
        "{text}"
    );
}

#[test]
fn a_vector_drawing_that_fails_and_an_unreadable_drawing_are_named_and_counted() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::FAILED_VECTOR_DOCX);
    let Reading::Text { notes, unshown, .. } =
        read(&path, documents::FAILED_VECTOR_DOCX.name, dir.path())
    else {
        panic!("the document is still read");
    };
    assert!(
        notes.iter().any(|line| line.contains("word/media/bad.emf")),
        "{notes:?}"
    );
    assert_eq!(unshown, ["1 embedded drawing(s) not shown"]);

    let path = document_in(dir.path(), documents::BROKEN_DRAWING_XLSX);
    let Reading::Text { notes, unshown, .. } =
        read(&path, documents::BROKEN_DRAWING_XLSX.name, dir.path())
    else {
        panic!("the workbook is still read");
    };
    assert!(
        notes
            .iter()
            .any(|line| line.contains("xl/drawings/drawing1.xml")),
        "{notes:?}"
    );
    assert_eq!(unshown, ["1 embedded drawing(s) not shown"]);
}

#[test]
fn hidden_text_comes_from_every_source_with_the_style_toggle_and_one_region() {
    let dir = scratch();
    let text = reading_text_of(dir.path(), documents::HIDDEN_STYLES_DOCX);
    assert_eq!(
        text,
        "[hidden]Default hidden[/hidden]\n\
         Style visible\n\
         [hidden]Paragraph hidden[/hidden]\n\
         [hidden]Character hidden[/hidden]\n\
         before [hidden]one two[/hidden] after"
    );
}

#[test]
fn a_chart_relationship_list_that_cannot_be_read_is_named_by_the_census() {
    let dir = scratch();
    let document = documents::DOCX_CHART_RELS_MALFORMED;
    let path = document_in(dir.path(), document);
    let Reading::Text { notes, .. } = read(&path, document.name, dir.path()) else {
        panic!("a document with a chart relationship fault is still read");
    };
    assert!(
        notes.iter().any(|line| {
            line.contains("word/charts/_rels/chart1.xml.rels") && line.contains("not readable XML")
        }),
        "the census names the relationship list and its fault: {notes:?}"
    );
}

#[test]
fn a_delivered_picture_is_what_a_reader_sees() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::CROPPED_PICTURE_DOCX);
    let Reading::Text {
        text,
        images,
        notes,
        ..
    } = read(&path, "cropped-picture.docx", dir.path())
    else {
        panic!("the cropped-picture document reads");
    };
    let names: Vec<&str> = images.iter().map(|image| image.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "image1.png",
            "image1_2.png",
            "image1_3.png",
            "image1_4.png",
            "image1_5.png",
            "image2.png",
        ],
        "one picture per distinct visible result, then the unreferenced media part"
    );
    assert!(text.contains("Pictures:"), "{text}");
    assert!(
        text.contains(
            "image1.png: body, position 1; extent 120 x 60 pt; crop 25% left, 0% top, 0% right, 0% bottom; rotation 90 degrees; flip horizontal"
        ),
        "{text}"
    );
    assert!(
        text.contains("image1.png: body, position 2;"),
        "the same visible result shares one picture: {text}"
    );
    assert!(
        text.contains("image1_5.png: body, position 6; extent 72 x 36 pt; crop 50% left"),
        "the VML crop is applied: {text}"
    );
    assert!(
        text.contains("image2.png: no place"),
        "an unreferenced part belongs to no place: {text}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("its crop could not be applied")),
        "a crop that cannot be applied is named: {notes:?}"
    );
    let sizes: Vec<(u32, u32)> = images
        .iter()
        .map(|image| {
            let picture = image::open(dir.path().join(&image.name)).expect("decode");
            (picture.width(), picture.height())
        })
        .collect();
    assert_eq!(sizes[0], (2, 3), "cropped and rotated");
    assert_eq!(sizes[1], (3, 2), "flipped vertically only");
    assert_eq!(sizes[2], (3, 2), "flipped both ways");
    assert_eq!(sizes[3], (4, 2), "the impossible crop is delivered as held");
    assert_eq!(sizes[4], (2, 2), "the VML crop");
}

#[test]
fn a_chart_states_numbers_first_and_names_its_references() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::PERCENTAGE_CHART_DOCX);
    let Reading::Text { text, .. } = read(&path, "percentage-chart.docx", dir.path()) else {
        panic!("the percentage-chart document reads");
    };
    assert!(
        text.contains("Series \"Share\": Q1: 0.25 (25.0%), Q2: 0.5 (50.00%); values: Sheet1!$B$2:$B$3; categories: Sheet1!$A$2:$A$3; name: Sheet1!$B$1"),
        "{text}"
    );
    assert!(text.contains("x values: Sheet1!$C$2:$C$3"), "{text}");
    assert!(text.contains("sizes: Sheet1!$E$2:$E$3"), "{text}");
    assert!(
        text.contains("the values shown are the last values the chart used"),
        "{text}"
    );
}

#[test]
fn an_extended_chart_reads_recorded_layout_facts_and_values() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::EXTENDED_CHART_DOCX);
    let Reading::Text { text, .. } = read(&path, "extended-chart.docx", dir.path()) else {
        panic!("the extended-chart document reads");
    };
    for expected in [
        "Chart 1 (histogram chart):",
        "Chart 2 (waterfall chart):",
        "Chart 3 (box-and-whisker chart):",
        "Chart 4 (Pareto line chart):",
        "Chart 5 (funnel chart):",
        "Chart 6 (treemap chart):",
        "Chart 7 (sunburst chart):",
        "Chart 8 (line chart):",
        "Chart 9 (scatter chart):",
        "Chart 10 (bubble chart):",
        "Chart 11 (bar chart):",
        "Chart 12 (stacked column chart):",
        "Chart 13:",
        "Chart 14 (histogram chart):",
        "Levels: 2",
        "Binning: bin count 5, closed on the left, underflow automatic, overflow automatic",
        "Subtotals: 1, 3",
        "Quartile method: inclusive",
        "Binning: bin size 10, closed on the right, underflow 0, overflow 100",
        "Series \"Series\":",
        "name: Data!$B$1",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}

#[test]
fn a_reference_into_another_workbook_names_it_and_says_it_is_not_read() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::EXTERNAL_CHART_DOCX);
    let Reading::Text { text, unshown, .. } = read(&path, "external-chart.docx", dir.path()) else {
        panic!("the external-chart document reads");
    };
    assert!(
        text.contains("values: Budget.xlsx: Sheet1!$B$2:$B$3"),
        "{text}"
    );
    assert!(
        text.contains("the values live in Budget.xlsx, a workbook this reading does not read"),
        "{text}"
    );
    assert!(
        text.contains("values: Data.xlsx: Sheet1!$C$2:$C$3"),
        "a workbook the package carries is named as that workbook: {text}"
    );
    assert!(
        !unshown
            .iter()
            .any(|line| line.contains("chart(s) not shown")),
        "a described chart is not counted unshown: {unshown:?}"
    );
}

#[test]
fn an_indexed_external_reference_names_the_linked_workbook() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::EXTERNAL_CHART_XLSX);
    let Reading::Text { text, .. } = read(&path, "external-chart.xlsx", dir.path()) else {
        panic!("the external-chart workbook reads");
    };
    assert!(
        text.contains("values: Budget Plan.xlsx: Sheet1!$B$2:$B$3"),
        "{text}"
    );
    assert!(
        text.contains("name: Budget Plan.xlsx: Sheet1!$B$1"),
        "{text}"
    );
    assert!(
        text.contains("the values live in Budget Plan.xlsx, a workbook this reading does not read"),
        "{text}"
    );
}

#[test]
fn a_pdf_picture_is_the_visible_part_and_an_unpainted_image_is_still_delivered() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::IMAGE_EDGES_PDF);
    let Reading::Text {
        text,
        images,
        notes,
        ..
    } = read(&path, "image-edges.pdf", dir.path())
    else {
        panic!("the image-edges PDF reads");
    };
    assert!(
        text.contains("page_1_img_0.jpg: page 1, position 1; clipped to the visible area"),
        "{text}"
    );
    assert!(
        text.contains("page_1_img_1.jpg: page 1, position 2; not drawn on the page"),
        "an image painted wholly outside the page is not drawn: {text}"
    );
    assert!(
        text.contains("page_1_img_2.jpg: page 1, position 3; not drawn on the page"),
        "{text}"
    );
    let clipped = image::open(dir.path().join("page_1_img_0.jpg")).expect("decode");
    assert_eq!((clipped.width(), clipped.height()), (3, 2));
    for name in ["page_1_img_1.jpg", "page_1_img_2.jpg"] {
        let whole = image::open(dir.path().join(name)).expect("decode");
        assert_eq!((whole.width(), whole.height()), (4, 2));
    }
    assert_eq!(images.len(), 3);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_placed_picture_states_its_family_place_extent_and_order() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::PLACED_PICTURE_PPTX);
    let Reading::Text { text, .. } = read(&path, "placed-picture.pptx", dir.path()) else {
        panic!("the placed-picture deck reads");
    };
    assert!(
        text.contains("image1.png: slide 1, position 1; extent 72 x 36 pt"),
        "{text}"
    );
    assert!(text.contains("image1.png: slide 1, position 2;"), "{text}");
    assert!(
        text.contains("image1.png: slide 1 notes, position 1;"),
        "a notes-slide picture names its own slide and position: {text}"
    );
    assert!(
        text.contains("image1_2.png: slide 2, position 1; extent 72 x 36 pt; crop 50% left"),
        "{text}"
    );
    assert!(text.contains("image2.png: no place"), "{text}");

    let dir = scratch();
    let path = document_in(dir.path(), documents::PLACED_PICTURE_XLSX);
    let Reading::Text { text, .. } = read(&path, "placed-picture.xlsx", dir.path()) else {
        panic!("the placed-picture workbook reads");
    };
    assert!(
        text.contains("image1.png: sheet \"Data\", cells A1:C4; extent A1:C4; crop 25% left"),
        "{text}"
    );
    assert!(
        text.contains("image1_2.png: sheet \"Data\", cell D1; extent 72 x 36 pt"),
        "{text}"
    );
    assert!(
        text.contains("image1_2.png: sheet \"Data\", absolute position; extent 36 x 18 pt"),
        "{text}"
    );
    assert!(
        text.contains("Embedded object (Word.Document.12) at A1"),
        "{text}"
    );
    assert!(
        text.contains("Embedded object (Excel.Sheet.12)"),
        "a self-closing object is named where it sits: {text}"
    );
}

#[test]
fn an_embedded_object_is_named_where_it_sits() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::PLACED_OBJECT_DOCX);
    let Reading::Text {
        text,
        images,
        unshown,
        ..
    } = read(&path, "placed-object.docx", dir.path())
    else {
        panic!("the placed-object document reads");
    };
    for expected in [
        "Embedded object (Excel.Sheet.12)",
        "Embedded object (application/vnd.openxmlformats-officedocument.spreadsheetml.sheet)",
        "Embedded object (ActiveX control)",
        "Embedded object (embedded part)",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
    assert_eq!(
        images.len(),
        1,
        "the preview is delivered as an ordinary picture"
    );
    assert!(
        text.contains("image1.png: body, position 1; extent 72 x 36 pt; crop 25% left"),
        "{text}"
    );
    assert!(
        unshown.is_empty(),
        "every embedded object is named where it sits: {unshown:?}"
    );
}

#[test]
fn a_workbook_cell_states_its_number_first_like_a_chart() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::PERCENTAGE_CELL_XLSX);
    let Reading::Text { text, .. } = read(&path, "percentage-cell.xlsx", dir.path()) else {
        panic!("the percentage-cell workbook reads");
    };
    assert!(text.contains("A1: 0.25 (25.00%)"), "{text}");
}

#[test]
fn the_crop_decode_cap_names_its_skip_reason() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::CROP_CAP_DOCX);
    let Reading::Text { notes, images, .. } = read(&path, "crop-cap.docx", dir.path()) else {
        panic!("the crop-cap document reads");
    };
    let max = vocabulary().reading.crop_decode_max;
    let name = &images.last().expect("the capped picture is delivered").name;
    let expected = vocabulary().marks.format(
        "note_crop_decode_capped",
        &[("name", name), ("max", &max.to_string())],
    );
    assert!(notes.iter().any(|note| note == &expected), "{notes:?}");
}

#[test]
fn a_document_delivers_its_own_description_leading_the_reading() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::DESCRIBED_DOCX);
    let Reading::Text {
        text, page_text, ..
    } = read(&path, "described.docx", dir.path())
    else {
        panic!("the described document reads");
    };
    assert!(text.starts_with("Description:\n"), "{text}");
    for entry in [
        "title: Described title",
        "subject: Described subject",
        "author: Anna Petrova",
        "keywords: one, two",
        "category: Report",
        "comment: A note about the document",
        "last_modified_by: Ivan Petrov",
        "created: 2024-01-02T03:04:05Z",
        "modified: 2024-01-03T04:05:06Z",
    ] {
        assert!(text.contains(entry), "{entry} missing from {text}");
    }
    assert!(text.contains("Described body"), "{text}");
    assert!(page_text);
}

#[test]
fn a_description_is_not_page_text() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::DESCRIPTION_ONLY_DOCX);
    let Reading::Text {
        text, page_text, ..
    } = read(&path, "description-only.docx", dir.path())
    else {
        panic!("the description-only document reads");
    };
    assert!(text.starts_with("Description:\n"), "{text}");
    assert!(!page_text, "a description is not page text: {text}");
}

#[test]
fn a_workbook_delivers_threaded_replies_under_their_comment() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::COMMENT_CELL_XLSX);
    let Reading::Text { text, .. } = read(&path, "comment-cell.xlsx", dir.path()) else {
        panic!("the commented workbook reads");
    };
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let root = lines
        .iter()
        .position(|line| *line == "B3 comment (Ivan Petrov): Threaded comment on B3")
        .unwrap_or_else(|| panic!("the root comment is printed: {text}"));
    assert_eq!(
        lines[root + 1],
        "B3 reply to comment 1 (Anna Petrova): A reply on B3"
    );
    assert_eq!(lines[root + 2], "B3 reply to comment 1: An anonymous reply");
}

#[test]
fn a_deck_delivers_modern_replies_under_their_comment() {
    let dir = scratch();
    let path = document_in(dir.path(), documents::COMMENT_SLIDE_PPTX);
    let Reading::Text { text, .. } = read(&path, "comment-slide.pptx", dir.path()) else {
        panic!("the commented deck reads");
    };
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let root = lines
        .iter()
        .position(|line| *line == "Anna Petrova: Modern comment")
        .unwrap_or_else(|| panic!("the modern comment is printed: {text}"));
    assert_eq!(lines[root + 1], "Ivan Petrov: Agreed (reply to comment 2)");
    assert_eq!(lines[root + 2], "No author reply (reply to comment 2)");
}
