//! The record's equality, and the digests it rests on: what a run must reproduce, and what it must
//! not.
//!
//! These are the record's invariants, so they are tested without the reference: a record entry is
//! compared page by page within the tolerance the record states, an entry whose engine output
//! changed is stale, an entry the corpus no longer declares is stale, an identity produced under
//! another version, locale, paper, tolerance or font set refuses rather than judging a page, and a
//! kept document that is not the one its entry describes refuses when the record is read.

use crate::oracle::RE_RECORD_TOLERANCE_PT;
use crate::oracle::canonical;
use crate::oracle::corpus;
use crate::oracle::record::{
    BlankPageRecord, DocumentRecord, DrawnFace, EngineFontIdentity, FaceReport, FontIdentity,
    Identity, Invocation, LineRecord, PageRecord, Pages, Paper, PictureRecord, Produced, Record,
    ReferenceIdentity, Source, Visibility,
};

/// A document record holding one page of the stated size and text.
fn document(size: (f64, f64), lines: &[&str], source: &str) -> DocumentRecord {
    DocumentRecord {
        shape: String::new(),
        id: "docx/sample".to_string(),
        format: "docx".to_string(),
        direct: false,
        chain: Vec::new(),
        source: Source {
            digest: source.to_string(),
            metadata_excluded: vec!["the two dcterms dates".to_string()],
        },
        produced: Produced {
            filter: "writer_pdf_Export".to_string(),
            metadata_excluded: vec!["the document dates".to_string()],
            digest: "sha256-produced".to_string(),
        },
        pages: Pages {
            blank: Vec::<BlankPageRecord>::new(),
            pages: vec![PageRecord {
                page: 1,
                width_pt: size.0,
                height_pt: size.1,
                kind: None,
                chart_frame: None,
                faces: vec!["LiberationSerif".to_string()],
                lines: lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| LineRecord {
                        text: (*line).to_string(),
                        runs: vec![crate::oracle::record::RunRecord {
                            text: (*line).to_string(),
                            face: "LiberationSerif".to_string(),
                        }],
                        x_pt: 72.0,
                        y_pt: 100.0 + index as f64 * 12.0,
                        size_pt: 10.0,
                        colour: [0, 0, 0],
                        width_pt: 0.0,
                        order: 0,
                    })
                    .collect(),
                pictures: Vec::<PictureRecord>::new(),
                fills: Vec::new(),
                paths: Vec::new(),
            }],
        },
        cells: None,
        faces: FaceReport {
            named: Vec::new(),
            default: Some("Times New Roman".to_string()),
            used: vec!["LiberationSerif".to_string()],
            metric_compatible: Vec::new(),
            not_metric_compatible: Vec::new(),
            without_metric_substitute: Vec::new(),
        },
        engine_faces: Vec::new(),
        engine_computed: Vec::new(),
        not_shown: Vec::new(),
    }
}

/// An identity stating the reference, the locale, the paper and one face.
fn identity(version: &str, locale: &str, paper: (f64, f64), face: &str) -> Identity {
    Identity {
        schema: crate::oracle::record::SCHEMA,
        recorded_by: "page-oracle 0.1.0".to_string(),
        page_text_extractor: crate::oracle::page_text_extractor(),
        comparison: crate::oracle::comparison(),
        line_band_pt: document_engine::vocabulary::vocabulary()
            .render
            .line_band_pt,
        line_gap_pt: document_engine::vocabulary::vocabulary().render.line_gap_pt,
        min_picture_pt: document_engine::vocabulary::vocabulary()
            .render
            .min_picture_pt,
        reference: ReferenceIdentity {
            program: "LibreOffice".to_string(),
            version: version.to_string(),
            build: "build".to_string(),
            installation: "/Applications/LibreOffice.app".to_string(),
            launcher: "/Applications/LibreOffice.app/Contents/MacOS/soffice".to_string(),
        },
        invocation: Invocation {
            arguments: vec!["--headless".to_string()],
            filters: [("docx".to_string(), "writer_pdf_Export".to_string())]
                .into_iter()
                .collect(),
            recalculation: "always".to_string(),
        },
        locale: locale.to_string(),
        paper: Paper {
            width_pt: paper.0,
            height_pt: paper.1,
            observed_from: "xlsx/workbook".to_string(),
        },
        re_record_tolerance_pt: RE_RECORD_TOLERANCE_PT,
        fonts: FontIdentity {
            config_digest: "sha256-config".to_string(),
            directories: vec!["/System/Library/Fonts".to_string()],
            visibility: Visibility {
                probe_face: "Helvetica".to_string(),
                used_families: vec!["Helvetica".to_string()],
            },
            faces: vec![crate::oracle::record::FaceIdentity {
                face: "LiberationSerif".to_string(),
                family: "Liberation Serif".to_string(),
                file: "/fonts/LiberationSerif.ttf".to_string(),
                digest: face.to_string(),
            }],
        },
        engine_fonts: EngineFontIdentity {
            digest: "sha256-set".to_string(),
            faces: Vec::new(),
        },
    }
}

#[test]
fn a_page_that_moved_within_the_tolerance_is_the_same_page() {
    let recorded = document((595.304, 841.89), &["text"], "sha256-source");
    let moved = document(
        (
            595.304 + RE_RECORD_TOLERANCE_PT / 2.0,
            841.89 - RE_RECORD_TOLERANCE_PT / 2.0,
        ),
        &["text"],
        "sha256-source",
    );
    assert!(
        recorded
            .differences(&moved, RE_RECORD_TOLERANCE_PT)
            .is_empty()
    );
}

#[test]
fn a_page_that_moved_past_the_tolerance_is_another_page() {
    let recorded = document((595.304, 841.89), &["text"], "sha256-source");
    let moved = document(
        (595.304 + RE_RECORD_TOLERANCE_PT * 2.0, 841.89),
        &["text"],
        "sha256-source",
    );
    let differences = recorded.differences(&moved, RE_RECORD_TOLERANCE_PT);
    assert_eq!(differences.len(), 1);
    assert!(differences[0].contains("page 1 is now"), "{differences:?}");
}

#[test]
fn the_tolerance_the_comparison_uses_is_the_one_it_is_given() {
    let recorded = document((595.304, 841.89), &["text"], "sha256-source");
    let moved = document(
        (595.304 + RE_RECORD_TOLERANCE_PT * 2.0, 841.89),
        &["text"],
        "sha256-source",
    );
    assert!(
        recorded
            .differences(&moved, RE_RECORD_TOLERANCE_PT * 4.0)
            .is_empty()
    );
}

#[test]
fn a_changed_line_is_a_changed_page() {
    let recorded = document((595.304, 841.89), &["one", "two"], "sha256-source");
    let moved = document((595.304, 841.89), &["one", "two words"], "sha256-source");
    let differences = recorded.differences(&moved, RE_RECORD_TOLERANCE_PT);
    assert_eq!(differences, ["page 1's text or its position has changed"]);
}

#[test]
fn a_page_that_is_empty_for_another_reason_names_the_reason() {
    let mut recorded = document((595.304, 841.89), &["text"], "sha256-source");
    recorded.pages.blank = vec![BlankPageRecord {
        page: 1,
        reason: "two consecutive page breaks".to_string(),
    }];
    let mut current = recorded.clone();
    current.pages.blank[0].reason = "one page break and an empty paragraph".to_string();
    let differences = recorded.differences(&current, RE_RECORD_TOLERANCE_PT);
    assert_eq!(
        differences,
        [
            "page 1 is empty for another reason now: one page break and an empty paragraph (the record states two consecutive page breaks)"
        ]
    );
    // The pages themselves are unchanged, so the reason is the only difference named.
    let mut other_page = recorded.clone();
    other_page.pages.blank[0].page = 2;
    let differences = recorded.differences(&other_page, RE_RECORD_TOLERANCE_PT);
    assert_eq!(
        differences,
        ["the pages that carry no ink are now 2 (the record states 1)"]
    );
}

#[test]
fn an_engine_output_that_changed_makes_the_entry_stale() {
    let recorded = document((595.304, 841.89), &["text"], "sha256-before");
    let current = document((595.304, 841.89), &["text"], "sha256-after");
    let differences = recorded.differences(&current, RE_RECORD_TOLERANCE_PT);
    assert_eq!(differences.len(), 1);
    assert!(differences[0].contains("sha256-before"), "{differences:?}");
    assert!(differences[0].contains("sha256-after"), "{differences:?}");
}

#[test]
fn an_entry_the_corpus_no_longer_declares_is_stale() {
    let record = Record {
        identity: identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face"),
        documents: [(
            "docx/sample".to_string(),
            document((1.0, 1.0), &[], "sha256"),
        )]
        .into_iter()
        .collect(),
        refused: [(
            "docx/refused".to_string(),
            "the entry is not usable".to_string(),
        )]
        .into_iter()
        .collect(),
    };
    assert_eq!(
        record.stale(&["docx/sample"]),
        ["docx/refused".to_string()].to_vec()
    );
    assert_eq!(
        record.stale(&["docx/other"]),
        ["docx/refused".to_string(), "docx/sample".to_string()].to_vec()
    );
    assert_eq!(
        record.stale(&["docx/sample", "docx/refused"]),
        Vec::<String>::new()
    );
}

#[test]
fn an_identity_that_differs_in_any_compared_part_refuses() {
    let recorded = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
    assert!(recorded.differences(&recorded).is_empty());
    for (current, expected) in [
        (
            identity("26.8.2.2", "en-GB", (612.0, 792.0), "sha256-face"),
            "the locale is",
        ),
        (
            identity("26.8.2.2", "en-US", (595.304, 841.89), "sha256-face"),
            "the default paper is",
        ),
        (
            identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-other"),
            "the face LiberationSerif is now",
        ),
        (
            {
                let mut other = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
                other.recorded_by = "page-oracle 0.2.0".to_string();
                other
            },
            "the record was written by page-oracle 0.1.0 and this run is page-oracle 0.2.0",
        ),
        (
            {
                let mut other = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
                other.page_text_extractor = "page-oracle positions 2".to_string();
                other
            },
            "the page text was read by page-oracle positions 2",
        ),
        (
            {
                let mut other = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
                other.re_record_tolerance_pt = RE_RECORD_TOLERANCE_PT * 2.0;
                other
            },
            "the re-record tolerance is",
        ),
    ] {
        let differences = recorded.differences(&current);
        assert!(
            differences.iter().any(|line| line.contains(expected)),
            "{expected:?} is missing from {differences:?}"
        );
    }
}

#[test]
fn an_identity_whose_comparison_digest_differs_refuses() {
    let recorded = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
    let mut current = recorded.clone();
    current.comparison = "page-oracle comparison 1 (0000000000000000)".to_string();
    let differences = recorded.differences(&current);
    assert!(
        differences
            .iter()
            .any(|line| line.contains("the comparison was made by")),
        "{differences:?}"
    );
}

#[test]
fn a_document_whose_parts_differ_only_in_the_writer_s_dates_has_one_digest() {
    let earlier = package(&[
        ("word/document.xml", "<w:document/>"),
        (
            "docProps/core.xml",
            "<cp:coreProperties><dcterms:created xsi:type=\"dcterms:W3CDTF\">2026-11-16T07:01:30Z</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">2026-11-16T07:01:30Z</dcterms:modified><cp:revision>1</cp:revision></cp:coreProperties>",
        ),
    ]);
    let later = package(&[
        ("word/document.xml", "<w:document/>"),
        (
            "docProps/core.xml",
            "<cp:coreProperties><dcterms:created xsi:type=\"dcterms:W3CDTF\">2027-01-02T09:11:12Z</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">2027-01-02T09:11:12Z</dcterms:modified><cp:revision>1</cp:revision></cp:coreProperties>",
        ),
    ]);
    assert_eq!(
        canonical::document_digest(&earlier).unwrap(),
        canonical::document_digest(&later).unwrap()
    );
}

#[test]
fn a_document_whose_parts_differ_in_anything_else_has_another_digest() {
    let one = package(&[("word/document.xml", "<w:document/>")]);
    let other = package(&[("word/document.xml", "<w:document><w:body/></w:document>")]);
    assert_ne!(
        canonical::document_digest(&one).unwrap(),
        canonical::document_digest(&other).unwrap()
    );
    // A part's name is part of the digest, so a document that moved a part is another document.
    let moved = package(&[("word/other.xml", "<w:document/>")]);
    assert_ne!(
        canonical::document_digest(&one).unwrap(),
        canonical::document_digest(&moved).unwrap()
    );
}

/// A ZIP archive holding `parts`, as the writer writes one.
fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write as _;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, body) in parts {
        writer.start_file(*name, options).expect("a part");
        writer.write_all(body.as_bytes()).expect("a part's bytes");
    }
    writer.finish().expect("an archive").into_inner()
}

/// A PDF holding one page with `text`, as the reference produces one.
fn pdf(text: &str) -> Vec<u8> {
    use lopdf::{Dictionary, Document, Object, Stream, dictionary};
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let font = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources = document.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font },
    });
    let content = document.add_object(Stream::new(
        Dictionary::new(),
        format!("BT /F1 12 Tf 10 10 Td ({text}) Tj ET").into_bytes(),
    ));
    let page = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Resources" => resources,
        "Contents" => content,
        "MediaBox" => vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(595),
            Object::Integer(842),
        ],
    });
    document.set_object(
        pages_id,
        dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page)],
            "Count" => 1,
        },
    );
    let catalog = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("a sample PDF");
    bytes
}

/// A PDF holding one page with an image drawn at a known box, as the reference places one.
fn pdf_with_image() -> Vec<u8> {
    pdf_with_image_content(b"q 100 0 0 50 72 700 cm /Im1 Do Q")
}

/// A PDF with the sample image drawn by `content`.
fn pdf_with_image_content(content: &[u8]) -> Vec<u8> {
    use lopdf::{Dictionary, Document, Object, Stream, dictionary};
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let image = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 4,
            "Height" => 4,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
        },
        vec![0_u8; 4 * 4 * 3],
    ));
    let resources = document.add_object(dictionary! {
        "XObject" => dictionary! { "Im1" => image },
    });
    let content = document.add_object(Stream::new(Dictionary::new(), content.to_vec()));
    let page = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Resources" => resources,
        "Contents" => content,
        "MediaBox" => vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(595),
            Object::Integer(842),
        ],
    });
    document.set_object(
        pages_id,
        dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page)],
            "Count" => 1,
        },
    );
    let catalog = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("a sample PDF");
    bytes
}

#[test]
fn a_shown_string_is_recorded_where_its_text_matrix_puts_it() {
    let pages = crate::oracle::pages::describe(&pdf("Hi"))
        .expect("a sample PDF must be described")
        .pages;
    assert_eq!(
        pages[0].lines,
        [LineRecord {
            text: "Hi".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "Hi".to_string(),
                face: "Helvetica".to_string(),
            }],
            x_pt: 10.0,
            y_pt: 832.0,
            size_pt: 12.0,
            colour: [0, 0, 0],
            width_pt: 12.0,
            order: 0,
        }]
    );
    assert!(pages[0].pictures.is_empty());
}

#[test]
fn a_drawn_image_is_recorded_at_the_box_the_transform_gives_it() {
    let pages = crate::oracle::pages::describe(&pdf_with_image())
        .expect("a sample PDF must be described")
        .pages;
    assert!(pages[0].lines.is_empty());
    assert_eq!(
        pages[0].pictures,
        [PictureRecord {
            x_pt: 72.0,
            y_pt: 92.0,
            width_pt: 100.0,
            height_pt: 50.0,
            rotation_deg: 0.0,
            flip_h: false,
            flip_v: false,
            order: 0,
        }]
    );
}

#[test]
fn a_turned_and_mirrored_image_records_its_placement() {
    let turned = crate::oracle::pages::describe(&pdf_with_image_content(
        b"q 0 100 -50 0 100 700 cm /Im1 Do Q",
    ))
    .expect("a sample PDF must be described");
    let picture = &turned.pages[0].pictures[0];
    assert!((picture.rotation_deg - 270.0).abs() < 0.001, "{picture:?}");
    assert!(!picture.flip_h && !picture.flip_v, "{picture:?}");

    let mirrored = crate::oracle::pages::describe(&pdf_with_image_content(
        b"q -100 0 0 50 200 700 cm /Im1 Do Q",
    ))
    .expect("a sample PDF must be described");
    let picture = &mirrored.pages[0].pictures[0];
    assert!((picture.rotation_deg - 180.0).abs() < 0.001, "{picture:?}");
    assert!(!picture.flip_h && picture.flip_v, "{picture:?}");
}

/// A directory under the operating system's temporary area, removed when it drops.
fn area(name: &str) -> crate::oracle::TempArea {
    crate::oracle::TempArea::new(name).expect("a temporary area")
}

/// Write a one-entry record under `root` whose kept document is `pdf`, and answer with its entry.
fn write_record(root: &std::path::Path, pdf: &[u8]) -> DocumentRecord {
    // The committed record's own font set, so a synthetic record states one without repeating how
    // the configuration is generated from the directories.
    let committed = crate::oracle::run::record_root();
    let identity_json: serde_json::Value = serde_json::from_slice(
        &std::fs::read(committed.join("identity.json")).expect("a committed identity"),
    )
    .expect("a committed identity");
    let fonts =
        std::fs::read_to_string(committed.join("fonts.conf")).expect("a committed configuration");
    let mut identity = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
    identity.fonts.directories = identity_json["fonts"]["directories"]
        .as_array()
        .expect("the committed directories")
        .iter()
        .map(|directory| directory.as_str().expect("a directory").to_string())
        .collect();
    identity.fonts.config_digest = canonical::digest(fonts.as_bytes());
    let described = crate::oracle::pages::describe(pdf).expect("a sample PDF's pages");
    let mut document = document((595.0, 842.0), &["text"], "sha256-source");
    document.pages.pages = described.pages;
    document.pages.blank = described
        .blank
        .into_iter()
        .map(|page| BlankPageRecord {
            page,
            reason: "declared by the test".to_string(),
        })
        .collect();
    document.faces.used = crate::oracle::equivalence::used_faces(&document.pages.pages);
    document.produced.digest = canonical::pdf_digest(pdf).expect("a sample PDF's digest");
    identity.fonts.faces = document
        .faces
        .used
        .iter()
        .map(|face| crate::oracle::record::FaceIdentity {
            face: face.clone(),
            family: face.clone(),
            file: format!("/fonts/{face}.ttf"),
            digest: "sha256-face".to_string(),
        })
        .collect();
    let document = document.with_shape();
    let entry = root.join(document.directory());
    std::fs::create_dir_all(&entry).expect("an entry directory");
    std::fs::write(
        root.join("identity.json"),
        serde_json::to_vec_pretty(&identity).expect("an identity"),
    )
    .expect("an identity");
    std::fs::write(root.join("fonts.conf"), fonts).expect("a font configuration");
    std::fs::write(
        entry.join("document.json"),
        serde_json::to_vec_pretty(&document).expect("an entry"),
    )
    .expect("an entry");
    std::fs::write(entry.join("produced.pdf"), pdf).expect("a kept document");
    document
}

#[test]
fn a_record_whose_kept_document_is_not_the_one_it_states_refuses_that_document() {
    let area = area("kept");
    write_record(area.path(), &pdf("first"));
    assert!(
        Record::load(area.path()).is_ok(),
        "a record holding the document it states must be readable"
    );
    std::fs::write(
        area.path().join("documents/docx/sample/produced.pdf"),
        pdf("replaced"),
    )
    .expect("a replaced document");
    let record = Record::load(area.path()).expect("a per-document problem must not fail the read");
    assert!(
        record.documents.is_empty(),
        "the refused entry is not usable"
    );
    let message = record
        .refused("docx/sample")
        .expect("a replaced kept document must be refused");
    assert!(message.contains("is now"), "{message}");
    assert!(message.contains("produced.pdf"), "{message}");
}

#[test]
fn a_record_whose_font_configuration_is_not_the_one_it_states_refuses() {
    let area = area("fonts");
    write_record(area.path(), &pdf("first"));
    std::fs::write(
        area.path().join("fonts.conf"),
        "<fontconfig>\n  <dir>/fonts</dir>\n</fontconfig>\n",
    )
    .expect("another configuration");
    let message = Record::load(area.path()).expect_err("another configuration must be refused");
    assert!(message.contains("fonts.conf"), "{message}");
}

#[test]
fn a_record_whose_directories_are_not_the_ones_its_configuration_names_refuses() {
    let area = area("directories");
    write_record(area.path(), &pdf("first"));
    let text = std::fs::read_to_string(area.path().join("identity.json")).expect("an identity");
    let mut identity: serde_json::Value = serde_json::from_str(&text).expect("an identity");
    identity["fonts"]["directories"] = serde_json::json!(["/somewhere/else"]);
    std::fs::write(
        area.path().join("identity.json"),
        serde_json::to_vec_pretty(&identity).expect("an identity"),
    )
    .expect("an identity");
    let message = Record::load(area.path())
        .expect_err("a directory list its own configuration does not name must be refused");
    assert!(
        message.contains("directories identity.json states"),
        "{message}"
    );
    assert!(message.contains("`record` mode"), "{message}");
}

#[test]
fn a_record_entry_whose_directory_is_not_its_id_refuses() {
    let area = area("id");
    let mut document = write_record(area.path(), &pdf("first"));
    document.id = "docx/other".to_string();
    std::fs::write(
        area.path().join("documents/docx/sample/document.json"),
        serde_json::to_vec_pretty(&document).expect("an entry"),
    )
    .expect("an entry");
    let record = Record::load(area.path()).expect("a per-document problem must not fail the read");
    assert!(
        record.documents.is_empty(),
        "the refused entry is not usable"
    );
    let message = record
        .refused("docx/sample")
        .expect("a misplaced entry must be refused");
    assert!(message.contains("docx/other"), "{message}");
    assert!(message.contains("docx/sample"), "{message}");
}

#[test]
fn the_committed_record_covers_every_declared_document() {
    let record = Record::load(&crate::oracle::run::record_root())
        .expect("the committed record must be readable, with every kept document as stated");
    let declared: Vec<&str> = corpus::documents()
        .iter()
        .map(|document| document.id)
        .collect();
    assert_eq!(record.documents.len(), declared.len());
    assert_eq!(record.stale(&declared), Vec::<String>::new());
    for document in corpus::documents() {
        let entry = record
            .documents
            .get(document.id)
            .unwrap_or_else(|| panic!("the record holds no entry for {}", document.id));
        assert_eq!(entry.format, document.format.name());
        // Everything the corpus declares is compared with what the record states, so a change to a
        // declaration cannot leave the committed record describing the old one.
        assert_eq!(
            entry
                .pages
                .blank
                .iter()
                .map(|blank| (blank.page, blank.reason.as_str()))
                .collect::<Vec<_>>(),
            document
                .blank
                .iter()
                .map(|blank| (blank.page, blank.reason))
                .collect::<Vec<_>>(),
            "{}",
            document.id
        );
        assert_eq!(entry.not_shown, document.not_shown, "{}", document.id);
        assert_eq!(
            entry.engine_computed, document.engine_computed,
            "{}",
            document.id
        );
        // The recorded prose is the canonical model's own words: a wording change there must fail
        // here, not leave the record quietly describing something else.
        assert_eq!(
            entry.source.metadata_excluded,
            canonical::DOCUMENT_METADATA_EXCLUDED
        );
        assert_eq!(
            entry.produced.metadata_excluded,
            canonical::PDF_METADATA_EXCLUDED
        );
    }
}

/// Whether a document's chain holds a contents block.
fn has_contents(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(object) => {
            object.get("type").and_then(serde_json::Value::as_str) == Some("contents")
                || object.values().any(has_contents)
        }
        serde_json::Value::Array(array) => array.iter().any(has_contents),
        _ => false,
    }
}

#[test]
fn a_document_s_declarations_are_borne_out_by_its_pages() {
    // A declaration says what the reference's export left out. Two of them are visible in the record
    // itself, so a re-record cannot drift from them: a document holds a replacement character exactly
    // when it declares a glyph loss — the export lost the text, or the face it substituted had no
    // glyph — and holds a contents block exactly when it declares the reference leaves its numbers
    // cached.
    let record = Record::load(&crate::oracle::run::record_root())
        .expect("the committed record must be readable");
    for document in corpus::documents() {
        let entry = &record.documents[document.id];
        let replacement = entry
            .pages
            .pages
            .iter()
            .any(|page| page.lines.iter().any(|line| line.text.contains('\u{FFFD}')));
        let declares_lossy = document.not_shown.contains(&corpus::EXPORT_TEXT_LOSSY)
            || document.not_shown.contains(&corpus::SUBSTITUTED_NO_GLYPH);
        assert_eq!(
            replacement,
            declares_lossy,
            "{}: the record's pages {} a replacement character and the document {} a glyph loss",
            document.id,
            if replacement { "hold" } else { "hold no" },
            if declares_lossy {
                "declares"
            } else {
                "declares no"
            },
        );
        let contents = entry.chain.iter().any(|step| has_contents(&step.values));
        let declares_contents = document
            .not_shown
            .contains(&corpus::CONTENTS_NUMBERS_NOT_SHOWN);
        assert_eq!(
            contents,
            declares_contents,
            "{}: the document {} a contents block and {} the reference leaves its numbers cached",
            document.id,
            if contents { "holds" } else { "holds no" },
            if declares_contents {
                "declares"
            } else {
                "does not declare"
            },
        );
    }
}

#[test]
fn the_committed_record_is_bound_to_the_engine_output() {
    // The corpus builders need no reference: a writer change that the kept pages still describe is
    // caught here, in `cargo test`, and not only on a machine that has LibreOffice.
    let record = Record::load(&crate::oracle::run::record_root())
        .expect("the committed record must be readable");
    let area = area("engine");
    let assets = crate::oracle::chain::Assets::write(
        &area.path().join("assets"),
        crate::oracle::corpus::ASSETS,
    )
    .expect("the generated assets");
    for document in corpus::documents() {
        let built = crate::oracle::engine::build(document, &area.path().join("corpus"), &assets)
            .unwrap_or_else(|error| panic!("{}: {error}", document.id));
        let entry = &record.documents[document.id];
        assert_eq!(entry.source.digest, built.digest, "{}", document.id);
        assert_eq!(entry.chain, built.chain, "{}", document.id);
    }
}

#[test]
fn a_core_part_that_is_not_utf8_is_refused() {
    use std::io::Write as _;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("word/document.xml", options).unwrap();
    writer.write_all(b"<w:document/>").unwrap();
    writer.start_file("docProps/core.xml", options).unwrap();
    writer.write_all(&[0xff, 0xfe, 0x00]).unwrap();
    let package = writer.finish().unwrap().into_inner();
    let message = canonical::document_digest(&package)
        .expect_err("a core part that is not text must be refused");
    assert!(message.contains("not UTF-8"), "{message}");
}

#[test]
fn a_record_of_another_shape_refuses() {
    let area = area("shape");
    write_record(area.path(), &pdf("first"));
    let text = std::fs::read_to_string(area.path().join("identity.json")).expect("an identity");
    let mut identity: serde_json::Value = serde_json::from_str(&text).expect("an identity");
    identity["schema"] = serde_json::json!(1);
    std::fs::write(
        area.path().join("identity.json"),
        serde_json::to_vec_pretty(&identity).expect("an identity"),
    )
    .expect("an identity");
    let message = Record::load(area.path()).expect_err("another shape must be refused");
    assert!(message.contains("shape is 1"), "{message}");
    assert!(message.contains("`record` mode"), "{message}");
}

#[test]
fn a_record_entry_that_does_not_describe_its_kept_document_refuses() {
    let area = area("description");
    let mut document = write_record(area.path(), &pdf("first"));
    document.pages.pages[0].lines = vec![LineRecord {
        text: "another line".to_string(),
        runs: vec![crate::oracle::record::RunRecord {
            text: "another line".to_string(),
            face: "Helvetica".to_string(),
        }],
        x_pt: 72.0,
        y_pt: 100.0,
        size_pt: 10.0,
        colour: [0, 0, 0],
        width_pt: 0.0,
        order: 0,
    }];
    std::fs::write(
        area.path().join("documents/docx/sample/document.json"),
        serde_json::to_vec_pretty(&document).expect("an entry"),
    )
    .expect("an entry");
    let record = Record::load(area.path()).expect("a per-document problem must not fail the read");
    assert!(
        record.documents.is_empty(),
        "the refused entry is not usable"
    );
    let message = record
        .refused("docx/sample")
        .expect("an entry that is not what the file shows must be refused");
    assert!(
        message.contains("does not describe the kept document"),
        "{message}"
    );
    assert!(
        message.contains("page 1's text or its position has changed"),
        "{message}"
    );
}

#[test]
fn a_re_record_that_changes_no_description_keeps_the_kept_document() {
    let area = area("keep");
    let first = write_record(area.path(), &pdf("first"));
    let kept = area.path().join(first.directory()).join("produced.pdf");
    let before = std::fs::read(&kept).expect("a kept document");
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");

    // The same description with other bytes: the kept document is the artefact the description
    // binds, and the exporter stamps its own dates into it, so it stays.
    let mut other = before.clone();
    other.extend_from_slice(b"\n% appended outside the object graph");
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[(first.clone(), other.clone())],
    )
    .expect("a write");
    assert_eq!(
        std::fs::read(&kept).expect("a kept document"),
        before,
        "an unchanged description keeps the kept bytes"
    );

    // A kept document that no longer matches its entry is not kept: the recording repairs it.
    std::fs::write(&kept, b"not a PDF").expect("a corrupted kept document");
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[(first.clone(), other.clone())],
    )
    .expect("a write");
    assert_eq!(
        std::fs::read(&kept).expect("a kept document"),
        other,
        "a corrupted kept document is rewritten"
    );

    // A changed description is written whole, and its document with it.
    let mut changed = first;
    changed.pages.pages[0].lines = vec![LineRecord {
        text: "another line".to_string(),
        runs: vec![crate::oracle::record::RunRecord {
            text: "another line".to_string(),
            face: "LiberationSerif".to_string(),
        }],
        x_pt: 72.0,
        y_pt: 100.0,
        size_pt: 10.0,
        colour: [0, 0, 0],
        width_pt: 0.0,
        order: 0,
    }];
    let replacement = pdf("second");
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[(changed, replacement.clone())],
    )
    .expect("a write");
    assert_eq!(
        std::fs::read(&kept).expect("a kept document"),
        replacement,
        "a changed description rewrites the kept document"
    );
}

#[test]
fn a_kept_document_its_entry_no_longer_describes_is_not_kept() {
    let area = area("keep-description");
    let first = write_record(area.path(), &pdf("first"));
    let directory = area.path().join(first.directory());
    let kept = directory.join("produced.pdf");
    let before = std::fs::read(&kept).expect("a kept document");
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");

    // An entry edited to name another page's text keeps the file's digest, so the digest check
    // cannot see it: only re-describing the kept document can, and the file is rewritten because of
    // it.
    let mut edited = first;
    edited.pages.pages[0].lines = vec![LineRecord {
        text: "another line".to_string(),
        runs: vec![crate::oracle::record::RunRecord {
            text: "another line".to_string(),
            face: "LiberationSerif".to_string(),
        }],
        x_pt: 72.0,
        y_pt: 100.0,
        size_pt: 10.0,
        colour: [0, 0, 0],
        width_pt: 0.0,
        order: 0,
    }];
    std::fs::write(
        directory.join("document.json"),
        serde_json::to_vec_pretty(&edited).expect("an entry"),
    )
    .expect("an entry");
    let mut replacement = before.clone();
    replacement.extend_from_slice(b"\n% rewritten outside the object graph");
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[(edited, replacement.clone())],
    )
    .expect("a write");
    assert_eq!(
        std::fs::read(&kept).expect("a kept document"),
        replacement,
        "a kept document its entry does not describe is rewritten"
    );
}

#[test]
fn the_recorder_refuses_without_the_opt_in() {
    // `--ignored` reaches every hidden mode, so reaching the recorder must not be the same as
    // meaning it: a routine `cargo test -- --ignored` would otherwise rewrite the committed record.
    // The guard is a pure function of the arguments and the permission, so the refusal is proved
    // without a survey and without touching the record.
    let arguments = ["--record".to_string()];
    let message =
        crate::oracle::modes::record::start(&arguments, false).expect_err("the recorder refuses");
    assert!(
        message.contains("refusing to rewrite the committed record"),
        "the refusal says what is missing: {message}"
    );
    assert!(
        crate::oracle::modes::record::start(&arguments, true).is_ok(),
        "the opt-in means it"
    );
    // Verification needs no opt-in.
    assert!(crate::oracle::modes::record::start(&[], false).is_ok());
}

#[test]
fn a_shape_mismatch_refuses_only_that_document_and_the_rest_load() {
    let area = area("shape-one");
    let first = write_record(area.path(), &pdf("first"));
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");
    let mut second = first.clone();
    second.id = "docx/other".to_string();
    let second = second.with_shape();
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[
            (first.clone(), pdf("first")),
            (second.clone(), pdf("first")),
        ],
    )
    .expect("a two-document record");

    let path = area.path().join("documents/docx/sample/document.json");
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("an entry")).expect("an entry");
    value["unexpected"] = serde_json::json!(1);
    std::fs::write(&path, serde_json::to_vec_pretty(&value).expect("an entry")).expect("an entry");

    let record =
        Record::load(area.path()).expect("a per-document shape mismatch must not fail the read");
    assert_eq!(
        record.documents.get("docx/other"),
        Some(&second),
        "the other document still loads"
    );
    assert!(!record.documents.contains_key("docx/sample"));
    let message = record
        .refused("docx/sample")
        .expect("the changed document is refused");
    assert!(message.contains("states shape"), "{message}");
    assert!(message.contains("shape is"), "{message}");
    assert!(
        record.stale(&["docx/sample", "docx/other"]).is_empty(),
        "a refused entry is not stale"
    );
}

#[test]
fn a_document_whose_fields_were_added_or_removed_is_refused() {
    let area = area("fields");
    write_record(area.path(), &pdf("first"));
    let path = area.path().join("documents/docx/sample/document.json");
    let original = std::fs::read_to_string(&path).expect("an entry");

    let added = {
        let mut value: serde_json::Value = serde_json::from_str(&original).expect("an entry");
        value["unexpected"] = serde_json::json!(1);
        value
    };
    std::fs::write(&path, serde_json::to_vec_pretty(&added).expect("an entry")).expect("an entry");
    let record = Record::load(area.path()).expect("the rest of the record reads");
    let message = record
        .refused("docx/sample")
        .expect("an added field is refused");
    assert!(message.contains("states shape"), "{message}");
    assert!(message.contains("its content's shape is"), "{message}");

    let mut reserialised = added.clone();
    let shape = crate::oracle::record::shape_digest(&reserialised);
    reserialised["shape"] = serde_json::json!(shape);
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&reserialised).expect("an entry"),
    )
    .expect("an entry");
    let record = Record::load(area.path()).expect("the rest of the record reads");
    let message = record
        .refused("docx/sample")
        .expect("a field serde ignores is refused");
    assert!(message.contains(&shape), "{message}");
    assert!(message.contains("reads as shape"), "{message}");

    let mut removed: serde_json::Value = serde_json::from_str(&original).expect("an entry");
    removed
        .as_object_mut()
        .expect("an object")
        .remove("not_shown");
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&removed).expect("an entry"),
    )
    .expect("an entry");
    let record = Record::load(area.path()).expect("the rest of the record reads");
    let message = record
        .refused("docx/sample")
        .expect("a removed field is refused");
    assert!(message.contains("states shape"), "{message}");
    assert!(message.contains("its content's shape is"), "{message}");
}

#[test]
fn a_written_record_stamps_a_shape_that_reads_back() {
    let area = area("shape-write");
    let first = write_record(area.path(), &pdf("first"));
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");
    let mut unshaped = first.clone();
    unshaped.shape.clear();
    Record::write(area.path(), &identity, &fonts, &[(unshaped, pdf("first"))]).expect("a write");
    let record = Record::load(area.path()).expect("the written shape reads back");
    let entry = record
        .documents
        .get("docx/sample")
        .expect("the written entry loads");
    assert!(!entry.shape.is_empty());
    assert_eq!(entry.shape, entry.with_shape().shape);
}

#[test]
fn the_recorder_accepts_repeated_documents_and_refuses_an_unknown_one() {
    let arguments: Vec<String> = [
        "--record",
        "--document",
        "docx/report",
        "--document",
        "xlsx/workbook",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let (recording, _, documents) = crate::oracle::modes::record::start(&arguments, true)
        .expect("the arguments are valid")
        .expect("not help");
    assert!(recording);
    assert_eq!(documents, ["docx/report", "xlsx/workbook"]);

    let unknown: Vec<String> = ["--record", "--document", "docx/missing"]
        .into_iter()
        .map(String::from)
        .collect();
    let message = crate::oracle::modes::record::start(&unknown, true)
        .expect_err("an unknown document is refused");
    assert!(message.contains("docx/missing"), "{message}");
    let without_record: Vec<String> = ["--document", "docx/report"]
        .into_iter()
        .map(String::from)
        .collect();
    let message = crate::oracle::modes::record::start(&without_record, true)
        .expect_err("--document without --record is refused");
    assert!(message.contains("--record"), "{message}");
}

#[test]
fn a_partial_record_refuses_an_ambient_difference_before_surveying() {
    let area = area("partial-ambient");
    write_record(area.path(), &pdf("first"));
    let path = area.path().join("identity.json");
    let mut identity: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("an identity"))
            .expect("an identity");
    identity["comparison"] = serde_json::json!("page-oracle comparison 1 (0000000000000000)");
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&identity).expect("an identity"),
    )
    .expect("an identity");
    let mut out = Vec::new();
    let error = match crate::oracle::run::record_subset(
        area.path(),
        &["docx/report".to_string()],
        &mut out,
    ) {
        Err(error) => error,
        Ok(_) => panic!("a changed comparison must refuse a partial record"),
    };
    assert!(error.contains("the comparison was made by"), "{error}");
    assert!(error.contains("full re-record"), "{error}");
}

#[test]
fn a_partial_record_refuses_a_stale_record_before_surveying() {
    let area = area("partial-stale");
    write_record(area.path(), &pdf("first"));
    let path = area.path().join("identity.json");
    let mut identity: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("an identity"))
            .expect("an identity");
    let ambient = crate::oracle::run::ambient();
    identity["recorded_by"] = serde_json::json!(ambient.recorded_by);
    identity["page_text_extractor"] = serde_json::json!(ambient.page_text_extractor);
    identity["comparison"] = serde_json::json!(ambient.comparison);
    identity["line_band_pt"] = serde_json::json!(ambient.line_band_pt);
    identity["line_gap_pt"] = serde_json::json!(ambient.line_gap_pt);
    identity["min_picture_pt"] = serde_json::json!(ambient.min_picture_pt);
    identity["invocation"] = serde_json::to_value(&ambient.invocation).expect("an invocation");
    identity["locale"] = serde_json::json!(ambient.locale);
    identity["re_record_tolerance_pt"] = serde_json::json!(ambient.re_record_tolerance_pt);
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&identity).expect("an identity"),
    )
    .expect("an identity");
    let mut out = Vec::new();
    let error = match crate::oracle::run::record_subset(
        area.path(),
        &["docx/report".to_string()],
        &mut out,
    ) {
        Err(error) => error,
        Ok(_) => panic!("a stale entry must refuse a partial record"),
    };
    assert!(error.contains("docx/sample"), "{error}");
    assert!(error.contains("full re-record"), "{error}");
}

#[test]
fn aggregate_recomputation_uses_new_and_old_records() {
    let recorded = identity("26.8.2.2", "en-US", (612.0, 792.0), "sha256-face");
    let visibility = recorded.fonts.visibility.clone();
    let mut workbook = document((595.0, 842.0), &["text"], "sha256-old");
    workbook.id = corpus::WORKBOOK.id.to_string();
    workbook.faces.used = vec!["OldFace".to_string()];
    workbook.engine_faces = vec![DrawnFace {
        face: "Engine".to_string(),
        digest: "sha256-engine".to_string(),
    }];
    let mut fresh = document((595.0, 842.0), &["text"], "sha256-new");
    fresh.id = "docx/report".to_string();
    fresh.faces.used = vec!["NewFace".to_string()];
    fresh.engine_faces = vec![
        DrawnFace {
            face: "Engine".to_string(),
            digest: "sha256-engine".to_string(),
        },
        DrawnFace {
            face: "Other".to_string(),
            digest: "sha256-other".to_string(),
        },
    ];
    let documents: std::collections::BTreeMap<String, DocumentRecord> = [
        (workbook.id.clone(), workbook.clone()),
        (fresh.id.clone(), fresh.clone()),
    ]
    .into_iter()
    .collect();
    let aggregates = crate::oracle::run::aggregates(&documents).expect("a mixed record aggregates");
    assert_eq!(aggregates.paper.width_pt, 595.0);
    assert_eq!(aggregates.paper.height_pt, 842.0);
    assert_eq!(aggregates.used_faces, ["NewFace", "OldFace"]);
    assert_eq!(
        aggregates.engine_faces,
        [
            DrawnFace {
                face: "Engine".to_string(),
                digest: "sha256-engine".to_string(),
            },
            DrawnFace {
                face: "Other".to_string(),
                digest: "sha256-other".to_string(),
            },
        ]
    );

    let mut without_workbook = documents.clone();
    without_workbook.remove(corpus::WORKBOOK.id);
    let error = crate::oracle::run::aggregates(&without_workbook)
        .expect_err("the workbook is needed for the paper");
    assert!(error.contains(corpus::WORKBOOK.id), "{error}");

    let mut without_engine = documents.clone();
    without_engine
        .get_mut("docx/report")
        .expect("the fresh document")
        .engine_faces
        .clear();
    let aggregates = crate::oracle::run::aggregates(&without_engine)
        .expect("an empty engine face list is a real value");
    assert_eq!(
        aggregates.engine_faces,
        [DrawnFace {
            face: "Engine".to_string(),
            digest: "sha256-engine".to_string(),
        }]
    );

    let mut changed_visibility = visibility;
    changed_visibility.used_families = vec!["Other".to_string()];
    let differences =
        crate::oracle::run::visibility_differences(&recorded.fonts.visibility, &changed_visibility);
    assert!(
        differences
            .iter()
            .any(|difference| difference.contains("the visibility probe changed")),
        "{differences:?}"
    );
}

fn source_names(
    root: &std::path::Path,
    discover: fn(&std::path::Path) -> Result<Vec<std::path::PathBuf>, String>,
) -> std::collections::BTreeSet<String> {
    discover(root)
        .expect("the sources")
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

#[test]
fn comparison_sources_walks_every_compare_module() {
    let area = area("comparison-sources");
    let src = area.path().join("dev/oracle/src");
    std::fs::create_dir_all(src.join("compare")).expect("a compare directory");
    for name in [
        "canonical.rs",
        "workbook.rs",
        "equivalence.rs",
        "equivalence_extra.rs",
        "record.rs",
        "compare/one.rs",
        "compare/report.rs",
        "compare/generate.rs",
    ] {
        std::fs::write(src.join(name), "// a source").expect("a source");
    }
    let synthetic = source_names(area.path(), crate::oracle::comparison_sources);
    for name in [
        "dev/oracle/src/canonical.rs",
        "dev/oracle/src/workbook.rs",
        "dev/oracle/src/equivalence.rs",
        "dev/oracle/src/equivalence_extra.rs",
        "dev/oracle/src/compare/one.rs",
    ] {
        assert!(
            synthetic.contains(name),
            "{name} is part of the comparison identity"
        );
    }
    for name in [
        "dev/oracle/src/record.rs",
        "dev/oracle/src/compare/report.rs",
        "dev/oracle/src/compare/generate.rs",
    ] {
        assert!(
            !synthetic.contains(name),
            "{name} does not decide equivalence"
        );
    }
    let actual = source_names(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
        crate::oracle::comparison_sources,
    );
    for name in [
        "dev/oracle/src/canonical.rs",
        "dev/oracle/src/workbook.rs",
        "dev/oracle/src/equivalence.rs",
    ] {
        assert!(
            actual.contains(name),
            "{name} is part of the comparison identity"
        );
    }
}

#[test]
fn extractor_sources_walks_every_extractor_module() {
    let area = area("extractor-sources");
    let src = area.path().join("dev/oracle/src");
    std::fs::create_dir_all(&src).expect("a source directory");
    for name in ["positions.rs", "future.rs", "record.rs"] {
        std::fs::write(src.join(name), "// a source").expect("a source");
    }
    let synthetic = source_names(area.path(), crate::oracle::extractor_sources);
    assert!(
        synthetic.contains("dev/oracle/src/future.rs"),
        "a new module joins the identity"
    );
    assert!(
        !synthetic.contains("dev/oracle/src/record.rs"),
        "an excluded module stays out"
    );
}

#[test]
fn a_partial_write_preserves_untouched_documents_and_pixel_fractions() {
    let area = area("partial-write");
    let first = write_record(area.path(), &pdf("first"));
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");
    let mut second = first.clone();
    second.id = "docx/other".to_string();
    let second = second.with_shape();
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[
            (first.clone(), pdf("first")),
            (second.clone(), pdf("first")),
        ],
    )
    .expect("a two-document record");
    let other_entry = area.path().join("documents/docx/other");
    let other_document = std::fs::read(other_entry.join("document.json")).expect("an entry");
    let other_pdf = std::fs::read(other_entry.join("produced.pdf")).expect("a kept document");
    let stale = area.path().join("documents/docx/stale");
    std::fs::create_dir_all(&stale).expect("a stale directory");

    let mut changed = first.clone();
    changed.pages.pages[0].lines[0].text = "changed".to_string();
    Record::write_partial(area.path(), &identity, &fonts, &[(changed, pdf("second"))])
        .expect("a partial write");
    assert_eq!(
        std::fs::read(other_entry.join("document.json")).expect("an entry"),
        other_document,
        "an untouched entry is not rewritten"
    );
    assert_eq!(
        std::fs::read(other_entry.join("produced.pdf")).expect("a kept document"),
        other_pdf,
        "an untouched kept document is not rewritten"
    );
    assert!(stale.is_dir(), "a partial write removes no stale entry");

    let removed = Record::write(
        area.path(),
        &identity,
        &fonts,
        &[
            (first.clone(), pdf("first")),
            (second.clone(), pdf("first")),
        ],
    )
    .expect("a full write");
    assert_eq!(removed, ["docx/stale"]);
    assert!(!stale.exists(), "a full write removes stale entries");

    use crate::oracle::compare::fractions::{FractionRecord, Fractions, fraction_string};
    use crate::oracle::compare::paint::OfficePixelClass;
    let entry = |document: &str, changed_pixels: u64| FractionRecord {
        document: document.to_string(),
        page: 1,
        class: OfficePixelClass::Text,
        changed_pixels,
        total_pixels: 1000,
        fraction: fraction_string(changed_pixels, 1000),
    };
    let existing = Fractions {
        schema: crate::oracle::compare::fractions::SCHEMA,
        pages: vec![entry("docx/other", 200), entry("docx/sample", 100)],
    };
    let measured = Fractions {
        schema: crate::oracle::compare::fractions::SCHEMA,
        pages: vec![entry("docx/sample", 300)],
    };
    let replaced: std::collections::BTreeSet<String> =
        ["docx/sample".to_string()].into_iter().collect();
    let merged = crate::oracle::compare::fractions::merge(&existing, &measured, &replaced);
    assert_eq!(
        merged.pages,
        vec![entry("docx/other", 200), entry("docx/sample", 300)],
        "untouched fractions stay and re-surveyed ones are replaced and sorted"
    );
}

#[test]
fn a_rechecking_load_does_not_re_describe_an_untouched_kept_document() {
    let area = area("rechecking-load");
    let first = write_record(area.path(), &pdf("first"));
    let (identity, fonts) = Record::identity(area.path()).expect("a synthetic record's identity");
    let mut second = first.clone();
    second.id = "docx/other".to_string();
    let second = second.with_shape();
    Record::write(
        area.path(),
        &identity,
        &fonts,
        &[(first.clone(), pdf("first")), (second, pdf("first"))],
    )
    .expect("a two-document record");
    std::fs::write(
        area.path().join("documents/docx/other/produced.pdf"),
        b"not a pdf",
    )
    .expect("a corrupted kept document");
    let recheck: std::collections::BTreeSet<String> =
        ["docx/sample".to_string()].into_iter().collect();
    let record =
        Record::load_rechecking(area.path(), &recheck).expect("the untouched entry is not re-read");
    assert!(record.refused("docx/other").is_none());
    assert!(
        Record::load(area.path())
            .expect("the record still reads")
            .refused("docx/other")
            .is_some(),
        "a whole load refuses the corrupted entry"
    );
}
