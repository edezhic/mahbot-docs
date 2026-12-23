//! The fixed set of PDFs the comparison judges: what each one is, how it is produced, and the
//! generated inputs the cases need.
//!
//! The set is deliberately small and named, not "every PDF a gate case produces": the comparison
//! judges the engine's own output, and its runtime must not move with a corpus it does not own. Six
//! documents cover the shapes a PDF renderer must draw — text, a picture, several pages, a
//! non-standard page size, an annotation, and the limits a page report names.
//!
//! Every input is generated in code. A created document cannot carry an annotation or the shapes
//! the limits case states, so those cases begin from generated PDFs and judge the engine's
//! `pdf_text` output: the file under comparison is the engine's, and what that operation preserves
//! and moves is what the case measures.

use std::path::Path;

use document_engine::vocabulary::Family;
use serde_json::{Value, json};

use crate::oracle::chain::{Asset, Assets, Produced, Step, build as build_chain};
use crate::oracle::compare::words::named_all;

named_all! {
    /// The content class a document's pages are compared under. The threshold each class uses is in
    /// `compare/calibration.json`; the class is declared here so a page is never classified by
    /// guesswork.
    Class {
        /// A page whose ink is text.
        Text => "text",
        /// A page whose ink is a picture.
        Picture => "picture",
        /// A page carrying an annotation beside its text.
        Annotation => "annotation",
    }
}

/// The long side, in points, of the largest page the fixed set carries. The comparison asks for a
/// scale large enough not to clamp it, and `Calibration::validate` checks the committed cap against
/// this number, so changing the page changes the guard rather than silently escaping it.
pub const LARGEST_PAGE_POINTS: u32 = 300;

/// The generated files the cases embed, written once per run.
pub const ASSETS: &[Asset] = &[
    crate::oracle::corpus::PICTURE_FILE,
    Asset {
        name: "annotated",
        extension: "pdf",
        bytes: annotated_pdf,
    },
    Asset {
        name: "limits",
        extension: "pdf",
        bytes: render_limits_pdf,
    },
];

/// One PDF the comparison judges.
pub struct Case {
    /// Its name, `pdf/<name>`, which is also the report's document key.
    pub id: &'static str,
    /// The family it belongs to. The report groups documents by this field, never by the shape of
    /// the id, so a document from another family cannot silently vanish.
    pub family: Family,
    /// The content class its pages are compared under.
    pub class: Class,
    /// The operations that produce it, in order.
    pub steps: &'static [Step],
}

/// Produce one case under `root` and answer with what came out.
///
/// # Errors
///
/// A step is refused by the engine, a step writes no file or more than one, or the produced file
/// cannot be read.
pub fn build(case: &Case, root: &Path, assets: &Assets) -> Result<Produced, String> {
    let directory = root.join("cases").join(case.id.replace('/', "-"));
    build_chain(
        case.id,
        case.steps,
        &directory,
        |index| format!("{}-{index}", case.id.replace('/', "-")),
        assets,
        |_, _| {},
    )
}

/// The fixed set, in report order.
pub const CASES: &[Case] = &[
    Case {
        id: "pdf/text",
        family: Family::Pdf,
        class: Class::Text,
        steps: &[Step {
            operation: "create",
            values: text,
        }],
    },
    Case {
        id: "pdf/picture",
        family: Family::Pdf,
        class: Class::Picture,
        steps: &[Step {
            operation: "create",
            values: picture_page,
        }],
    },
    Case {
        id: "pdf/pages",
        family: Family::Pdf,
        class: Class::Picture,
        steps: &[Step {
            operation: "create",
            values: pages,
        }],
    },
    Case {
        id: "pdf/small",
        family: Family::Pdf,
        class: Class::Text,
        steps: &[
            Step {
                operation: "create",
                values: small,
            },
            Step {
                operation: "pdf_resize",
                values: resize,
            },
        ],
    },
    Case {
        id: "pdf/annotated",
        family: Family::Pdf,
        class: Class::Annotation,
        steps: &[Step {
            operation: "pdf_text",
            values: annotated,
        }],
    },
    Case {
        id: "pdf/limits",
        family: Family::Pdf,
        class: Class::Annotation,
        steps: &[Step {
            operation: "pdf_text",
            values: limits,
        }],
    },
];

/// A dense text page: enough lines that a whole-pixel shift moves many block means, which is what
/// makes the text class's threshold calibratable in both directions.
fn text() -> Value {
    json!({
        "op": "create",
        "format": "pdf",
        "content": (0..28)
            .map(|index| json!({
                "type": "paragraph",
                "text": format!(
                    "Paragraph {index} carries a line of ordinary words for the comparison to see."
                ),
            }))
            .collect::<Vec<_>>(),
    })
}

/// One picture on a page of its own.
fn picture_page() -> Value {
    json!({
        "op": "create",
        "format": "pdf",
        "content": [{ "type": "image", "image": "$asset:picture", "width": 200, "height": 150 }],
    })
}

/// Two pictures, which the picture-only layout puts on two pages.
fn pages() -> Value {
    json!({
        "op": "create",
        "format": "pdf",
        "content": [
            { "type": "image", "image": "$asset:picture" },
            { "type": "image", "image": "$asset:picture" },
        ],
    })
}

/// The seed page the resize starts from.
fn small() -> Value {
    json!({
        "op": "create",
        "format": "pdf",
        "content": [
            { "type": "heading", "level": 1, "text": "Small page" },
            (0..12)
                .map(|index| json!({
                    "type": "paragraph",
                    "text": format!("Line {index} of a small page that still carries enough ink to see a blank."),
                }))
                .collect::<Vec<_>>(),
        ],
    })
}

/// A 300-point square, a page size no default paper states. The comparison asks for a scale large
/// enough not to clamp it; a caller's own cap would.
fn resize() -> Value {
    json!({
        "op": "pdf_resize",
        "input": "$previous",
        "width": LARGEST_PAGE_POINTS,
        "height": LARGEST_PAGE_POINTS,
    })
}

/// The engine's text operation on the generated annotated input: the output is the engine's, and it
/// keeps and moves the annotation the input carries.
fn annotated() -> Value {
    json!({
        "op": "pdf_text",
        "input": "$asset:annotated",
        "text": "Stamped",
        "size": 24,
    })
}

/// The engine's text operation on the generated limits input: the output is the engine's, and it
/// preserves the annotations, pictures, fonts and groups the pages carry.
fn limits() -> Value {
    json!({
        "op": "pdf_text",
        "input": "$asset:limits",
        "text": "Limits",
        "size": 24,
        "pages": [1],
    })
}

/// A one-page PDF carrying a red square annotation with a normal appearance stream, so a renderer
/// that draws annotations has something to draw.
pub(crate) fn annotated_pdf() -> Vec<u8> {
    use lopdf::{Dictionary, Document, Object, Stream};

    let mut document = Document::with_version("1.7");
    let pages = document.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font = document.add_object(font);
    let mut fonts = Dictionary::new();
    fonts.set("F1", font);
    let mut resources = Dictionary::new();
    resources.set("Font", fonts);
    let resources = document.add_object(resources);
    let content = document.add_object(Stream::new(
        Dictionary::new(),
        b"BT /F1 24 Tf 72 760 Td (Annotated page) Tj ET".to_vec(),
    ));
    let mut form = Dictionary::new();
    form.set("Type", Object::Name(b"XObject".to_vec()));
    form.set("Subtype", Object::Name(b"Form".to_vec()));
    form.set(
        "BBox",
        Object::Array(vec![0.into(), 0.into(), 1.into(), 1.into()]),
    );
    form.set("Resources", Dictionary::new());
    let appearance = document.add_object(Stream::new(form, b"1 0 0 rg 0 0 1 1 re f".to_vec()));
    let mut annotation = Dictionary::new();
    annotation.set("Type", Object::Name(b"Annot".to_vec()));
    annotation.set("Subtype", Object::Name(b"Square".to_vec()));
    annotation.set(
        "Rect",
        Object::Array(vec![300.into(), 600.into(), 420.into(), 700.into()]),
    );
    annotation.set("F", 4);
    let mut appearance_entry = Dictionary::new();
    appearance_entry.set("N", appearance);
    annotation.set("AP", appearance_entry);
    let annotation = document.add_object(annotation);
    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", pages);
    page.set(
        "MediaBox",
        Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()]),
    );
    page.set("Resources", resources);
    page.set("Contents", content);
    page.set("Annots", Object::Array(vec![annotation.into()]));
    let page = document.add_object(page);
    let mut tree = Dictionary::new();
    tree.set("Type", Object::Name(b"Pages".to_vec()));
    tree.set("Kids", Object::Array(vec![page.into()]));
    tree.set("Count", 1);
    document.objects.insert(pages, Object::Dictionary(tree));
    let mut root = Dictionary::new();
    root.set("Type", Object::Name(b"Catalog".to_vec()));
    root.set("Pages", pages);
    let root = document.add_object(root);
    document.trailer.set("Root", root);
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("a generated PDF is writable");
    bytes
}

/// A multi-page PDF carrying the shapes a page report names: an unusable font, an undecodable
/// picture, an annotation with no appearance, one with an appearance but no rectangle, form
/// transparency groups the engine does not composite as stated, a plain group, and a field widget.
pub(crate) fn render_limits_pdf() -> Vec<u8> {
    use lopdf::{Dictionary, Document, Object, Stream, StringFormat};

    fn resources(
        fonts: &[(&str, lopdf::ObjectId)],
        xobjects: &[(&str, lopdf::ObjectId)],
        ext: Option<(&str, Dictionary)>,
    ) -> Dictionary {
        let mut resources = Dictionary::new();
        if !fonts.is_empty() {
            let mut entries = Dictionary::new();
            for (name, id) in fonts {
                entries.set(*name, Object::Reference(*id));
            }
            resources.set("Font", entries);
        }
        if !xobjects.is_empty() {
            let mut entries = Dictionary::new();
            for (name, id) in xobjects {
                entries.set(*name, Object::Reference(*id));
            }
            resources.set("XObject", entries);
        }
        if let Some((name, state)) = ext {
            let mut entries = Dictionary::new();
            entries.set(name, state);
            resources.set("ExtGState", entries);
        }
        resources
    }

    fn group(entries: &[(&str, Object)]) -> Dictionary {
        let mut group = Dictionary::new();
        group.set("S", Object::Name(b"Transparency".to_vec()));
        for (key, value) in entries {
            group.set(*key, value.clone());
        }
        group
    }

    fn add_form(
        document: &mut Document,
        group: Option<Dictionary>,
        resources: Dictionary,
        content: &[u8],
    ) -> lopdf::ObjectId {
        let mut form = Dictionary::new();
        form.set("Type", Object::Name(b"XObject".to_vec()));
        form.set("Subtype", Object::Name(b"Form".to_vec()));
        form.set(
            "BBox",
            Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()]),
        );
        if let Some(group) = group {
            form.set("Group", group);
        }
        form.set("Resources", resources);
        document.add_object(Stream::new(form, content.to_vec()))
    }

    fn add_page(
        document: &mut Document,
        pages: lopdf::ObjectId,
        content: &[u8],
        resources: Dictionary,
        annots: Vec<Object>,
        group: Option<Dictionary>,
    ) -> lopdf::ObjectId {
        let contents = document.add_object(Stream::new(Dictionary::new(), content.to_vec()));
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages));
        page.set(
            "MediaBox",
            Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()]),
        );
        page.set("Resources", resources);
        page.set("Contents", Object::Reference(contents));
        if !annots.is_empty() {
            page.set("Annots", Object::Array(annots));
        }
        if let Some(group) = group {
            page.set("Group", group);
        }
        document.add_object(page)
    }

    let mut document = Document::with_version("1.7");
    let pages = document.new_object_id();
    let helvetica = document.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"Font".to_vec())),
        ("Subtype", Object::Name(b"Type1".to_vec())),
        ("BaseFont", Object::Name(b"Helvetica".to_vec())),
    ]));
    let unusable = document.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"Font".to_vec())),
        ("Subtype", Object::Name(b"Bogus".to_vec())),
        ("BaseFont", Object::Name(b"Unusable".to_vec())),
    ]));
    let bad_image = document.add_object(Stream::new(
        Dictionary::from_iter([
            ("Type", Object::Name(b"XObject".to_vec())),
            ("Subtype", Object::Name(b"Image".to_vec())),
            ("Width", 4.into()),
            ("Height", 2.into()),
            ("ColorSpace", Object::Name(b"DeviceRGB".to_vec())),
            ("BitsPerComponent", 8.into()),
            ("Filter", Object::Name(b"DCTDecode".to_vec())),
        ]),
        b"not a jpeg image".to_vec(),
    ));
    let appearance = {
        let mut form = Dictionary::new();
        form.set("Type", Object::Name(b"XObject".to_vec()));
        form.set("Subtype", Object::Name(b"Form".to_vec()));
        form.set(
            "BBox",
            Object::Array(vec![0.into(), 0.into(), 1.into(), 1.into()]),
        );
        form.set("Resources", Dictionary::new());
        document.add_object(Stream::new(form, b"1 0 0 rg 0 0 1 1 re f".to_vec()))
    };
    let translucent_state = Dictionary::from_iter([("ca", Object::Real(0.5))]);
    let non_isolated = add_form(
        &mut document,
        Some(group(&[("I", Object::Boolean(false))])),
        resources(
            &[],
            &[],
            Some((
                "GS1",
                Dictionary::from_iter([("BM", Object::Name(b"Multiply".to_vec()))]),
            )),
        ),
        b"q /GS1 gs 1 1 1 rg 50 50 495 742 re f Q",
    );
    let knockout = add_form(
        &mut document,
        Some(group(&[
            ("I", Object::Boolean(true)),
            ("K", Object::Boolean(true)),
        ])),
        resources(&[], &[], Some(("GS1", translucent_state))),
        b"0 0 1 rg 0 0 595 842 re f q /GS1 gs 1 0 0 rg 0 0 595 842 re f Q",
    );
    let blended = add_form(
        &mut document,
        Some(group(&[("I", Object::Boolean(true))])),
        resources(
            &[],
            &[],
            Some((
                "GS1",
                Dictionary::from_iter([
                    ("BM", Object::Name(b"Multiply".to_vec())),
                    ("ca", Object::Real(0.5)),
                ]),
            )),
        ),
        b"0 0 1 rg 0 0 595 842 re f q /GS1 gs 1 0 0 rg 0 0 595 842 re f Q",
    );
    let plain = add_form(
        &mut document,
        Some(group(&[("I", Object::Boolean(true))])),
        Dictionary::new(),
        b"0 0 1 rg 0 0 595 842 re f",
    );
    let ground = b"0.9 0.9 0.9 rg 50 50 495 742 re f ";
    let with = |tail: &[u8]| {
        let mut content = ground.to_vec();
        content.extend_from_slice(tail);
        content
    };
    let mut free_text = Dictionary::new();
    free_text.set("Type", Object::Name(b"Annot".to_vec()));
    free_text.set("Subtype", Object::Name(b"FreeText".to_vec()));
    free_text.set(
        "Rect",
        Object::Array(vec![72.into(), 650.into(), 450.into(), 740.into()]),
    );
    free_text.set(
        "Contents",
        Object::String(b"Field appearance".to_vec(), StringFormat::Literal),
    );
    free_text.set(
        "DA",
        Object::String(b"/F1 24 Tf 0 g".to_vec(), StringFormat::Literal),
    );
    let free_text = document.add_object(free_text);
    let mut no_rect = Dictionary::new();
    no_rect.set("Type", Object::Name(b"Annot".to_vec()));
    no_rect.set("Subtype", Object::Name(b"Square".to_vec()));
    let mut appearance_entry = Dictionary::new();
    appearance_entry.set("N", Object::Reference(appearance));
    no_rect.set("AP", appearance_entry);
    let no_rect = document.add_object(no_rect);
    let mut widget = Dictionary::new();
    widget.set("Type", Object::Name(b"Annot".to_vec()));
    widget.set("Subtype", Object::Name(b"Widget".to_vec()));
    widget.set("FT", Object::Name(b"Tx".to_vec()));
    widget.set(
        "T",
        Object::String(b"Field".to_vec(), StringFormat::Literal),
    );
    widget.set(
        "V",
        Object::String(b"Value".to_vec(), StringFormat::Literal),
    );
    widget.set(
        "DA",
        Object::String(b"/F1 12 Tf 0 g".to_vec(), StringFormat::Literal),
    );
    widget.set(
        "Rect",
        Object::Array(vec![72.into(), 620.into(), 272.into(), 644.into()]),
    );
    let widget = document.add_object(widget);

    let mut kids = vec![add_page(
        &mut document,
        pages,
        &with(b"BT /Bad 24 Tf 72 760 Td (Unusable) Tj ET"),
        resources(&[("Bad", unusable)], &[], None),
        Vec::new(),
        None,
    )];
    kids.push(add_page(
        &mut document,
        pages,
        &with(b"q 80 0 0 40 72 700 cm /Im1 Do Q"),
        resources(&[], &[("Im1", bad_image)], None),
        Vec::new(),
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        ground,
        resources(&[("F1", helvetica)], &[], None),
        vec![Object::Reference(free_text)],
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        ground,
        resources(&[("F1", helvetica)], &[], None),
        vec![Object::Reference(no_rect)],
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        &with(b"q 1 0 0 1 0 0 cm /Fm1 Do Q"),
        resources(&[], &[("Fm1", non_isolated)], None),
        Vec::new(),
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        &with(b"q 1 0 0 1 0 0 cm /Fm1 Do Q"),
        resources(&[], &[("Fm1", knockout)], None),
        Vec::new(),
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        &with(b"q 1 0 0 1 0 0 cm /Fm1 Do Q"),
        resources(&[], &[("Fm1", blended)], None),
        Vec::new(),
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        &with(b"q 1 0 0 1 0 0 cm /Fm1 Do Q"),
        resources(&[], &[("Fm1", plain)], None),
        Vec::new(),
        None,
    ));
    kids.push(add_page(
        &mut document,
        pages,
        ground,
        resources(&[("F1", helvetica)], &[], None),
        vec![Object::Reference(widget)],
        None,
    ));
    let mut tree = Dictionary::new();
    tree.set("Type", Object::Name(b"Pages".to_vec()));
    tree.set(
        "Kids",
        Object::Array(kids.into_iter().map(Object::Reference).collect()),
    );
    tree.set("Count", 9);
    document.objects.insert(pages, Object::Dictionary(tree));
    let mut root = Dictionary::new();
    root.set("Type", Object::Name(b"Catalog".to_vec()));
    root.set("Pages", Object::Reference(pages));
    let root = document.add_object(root);
    document.trailer.set("Root", Object::Reference(root));
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("a generated PDF is writable");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_names_the_shapes_it_must_cover() {
        let ids: Vec<&str> = CASES.iter().map(|case| case.id).collect();
        assert_eq!(
            ids,
            [
                "pdf/text",
                "pdf/picture",
                "pdf/pages",
                "pdf/small",
                "pdf/annotated",
                "pdf/limits"
            ]
        );
        assert!(CASES.iter().any(|case| case.class == Class::Text));
        assert!(CASES.iter().any(|case| case.class == Class::Picture));
        assert!(CASES.iter().any(|case| case.class == Class::Annotation));
        assert!(CASES.iter().any(|case| case.steps.len() > 1));
    }

    #[test]
    fn the_generated_limits_document_carries_each_shape() {
        let text = String::from_utf8_lossy(&render_limits_pdf()).into_owned();
        for shape in [
            "/Subtype/Bogus",
            "/DCTDecode",
            "/Subtype/FreeText",
            "/Subtype/Square",
            "/I false",
            "/K true",
            "/BM/Multiply",
            "/Subtype/Widget",
        ] {
            assert!(text.contains(shape), "the limits document states {shape}");
        }
    }

    #[test]
    fn the_generated_annotation_is_a_pdf_with_a_square_appearance() {
        let bytes = annotated_pdf();
        assert!(bytes.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Subtype/Square"));
        assert!(text.contains("/AP"));
        assert!(text.contains("1 0 0 rg"));
    }
}
