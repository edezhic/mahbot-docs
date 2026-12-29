//! Which parts a sample declares as template-bearing, in the order the reference renders them.
//!
//! The reference reads `[Content_Types].xml` into a part-name → content-type map, inverts it, and
//! walks the three OOXML families' content types in a fixed order. The order decides the order of
//! the missing names a run reports, so it is reproduced here rather than inferred from the archive.

use crate::vocabulary::Family;
use crate::writing::opc;

use super::errors::{self, TemplateError};

/// A family's own reading of a part: which elements hold text a template tag may sit in, which
/// markup the expansion walk follows, and which elements are repaired when a render leaves them
/// empty.
pub(super) struct Config {
    pub family: Family,
    pub text_tags: &'static [&'static str],
    pub lexed_tags: &'static [&'static str],
    pub dropped_tags: &'static [&'static str],
    pub expand_tags: &'static [ExpandRule],
    pub raw_tag: &'static str,
    pub should_contain: &'static [ShouldContain],
    /// The Word family keeps `xml:space` on a text element that needs it; DrawingML has no such
    /// attribute.
    pub space_preserve: bool,
    pub run_tag: &'static str,
    pub run_properties_tag: &'static str,
    pub break_tag: &'static str,
    pub text_element: &'static str,
    pub linebreak_suffix: &'static str,
}

/// One element a section expands to, and what it must contain to be chosen.
pub(super) struct ExpandRule {
    pub contains: &'static str,
    pub expand: &'static str,
    pub only_text_in_tag: bool,
}

/// One element the render repair pass fills or drops when it comes out empty.
pub(super) struct ShouldContain {
    pub tag: &'static str,
    pub contains: &'static [&'static str],
    pub value: &'static str,
    pub drop: bool,
    pub drop_parent: Option<&'static str>,
}

const DOCX_TEXT_TAGS: &[&str] = &[
    "Company",
    "HyperlinkBase",
    "Manager",
    "cp:category",
    "cp:keywords",
    "dc:creator",
    "dc:description",
    "dc:subject",
    "dc:title",
    "cp:contentStatus",
    "PublishDate",
    "Abstract",
    "CompanyAddress",
    "CompanyPhone",
    "CompanyFax",
    "CompanyEmail",
    "w:t",
    "a:t",
    "m:t",
    "vt:lpstr",
    "vt:lpwstr",
];

const DOCX_LEXED_TAGS: &[&str] = &[
    "w:proofState",
    "w:tc",
    "w:tr",
    "w:tbl",
    "w:ftr",
    "w:hdr",
    "w:body",
    "w:document",
    "w:p",
    "w:r",
    "w:br",
    "w:rPr",
    "w:pPr",
    "w:spacing",
    "w:sdtContent",
    "w:sdt",
    "w:drawing",
    "w:sectPr",
    "w:type",
    "w:headerReference",
    "w:footerReference",
    "w:bookmarkStart",
    "w:bookmarkEnd",
    "w:commentRangeStart",
    "w:commentRangeEnd",
    "w:commentReference",
];

const DOCX_DROPPED_TAGS: &[&str] = &["w:p", "w:br", "w:bookmarkStart", "w:bookmarkEnd"];

const DOCX_EXPAND_TAGS: &[ExpandRule] = &[
    ExpandRule {
        contains: "w:tc",
        expand: "w:tr",
        only_text_in_tag: false,
    },
    ExpandRule {
        contains: "w:p",
        expand: "w:p",
        only_text_in_tag: true,
    },
];

const DOCX_SHOULD_CONTAIN: &[ShouldContain] = &[
    ShouldContain {
        tag: "w:sdtContent",
        contains: &["w:p", "w:r", "w:commentRangeStart", "w:sdt"],
        value: "<w:p></w:p>",
        drop: false,
        drop_parent: None,
    },
    ShouldContain {
        tag: "w:tc",
        contains: &["w:p"],
        value: "<w:p></w:p>",
        drop: false,
        drop_parent: None,
    },
    ShouldContain {
        tag: "w:tr",
        contains: &["w:tc"],
        value: "",
        drop: true,
        drop_parent: None,
    },
    ShouldContain {
        tag: "w:tbl",
        contains: &["w:tr"],
        value: "",
        drop: true,
        drop_parent: None,
    },
];

const PPTX_TEXT_TAGS: &[&str] = &[
    "Company",
    "HyperlinkBase",
    "Manager",
    "cp:category",
    "cp:keywords",
    "dc:creator",
    "dc:description",
    "dc:subject",
    "dc:title",
    "a:t",
    "m:t",
    "vt:lpstr",
    "vt:lpwstr",
];

const PPTX_LEXED_TAGS: &[&str] = &[
    "p:sp",
    "a:tc",
    "a:tr",
    "a:tbl",
    "a:graphicData",
    "a:p",
    "a:r",
    "a:rPr",
    "p:txBody",
    "a:txBody",
    "a:off",
    "a:ext",
    "p:graphicFrame",
    "p:xfrm",
    "a16:rowId",
    "a:endParaRPr",
];

const PPTX_DROPPED_TAGS: &[&str] = &["a:p", "a:endParaRPr"];

const PPTX_EXPAND_TAGS: &[ExpandRule] = &[
    ExpandRule {
        contains: "a:tc",
        expand: "a:tr",
        only_text_in_tag: false,
    },
    ExpandRule {
        contains: "a:p",
        expand: "a:p",
        only_text_in_tag: true,
    },
];

const PPTX_SHOULD_CONTAIN: &[ShouldContain] = &[
    ShouldContain {
        tag: "a:tbl",
        contains: &["a:tr"],
        value: "",
        drop: false,
        drop_parent: Some("p:graphicFrame"),
    },
    ShouldContain {
        tag: "p:txBody",
        contains: &["a:p"],
        value: "<a:p></a:p>",
        drop: false,
        drop_parent: None,
    },
    ShouldContain {
        tag: "a:txBody",
        contains: &["a:p"],
        value: "<a:p></a:p>",
        drop: false,
        drop_parent: None,
    },
];

pub(super) const DOCX_CONFIG: Config = Config {
    family: Family::Docx,
    text_tags: DOCX_TEXT_TAGS,
    lexed_tags: DOCX_LEXED_TAGS,
    dropped_tags: DOCX_DROPPED_TAGS,
    expand_tags: DOCX_EXPAND_TAGS,
    raw_tag: "w:p",
    should_contain: DOCX_SHOULD_CONTAIN,
    space_preserve: true,
    run_tag: "w:r",
    run_properties_tag: "w:rPr",
    break_tag: "<w:r><w:br/></w:r>",
    text_element: "w:t",
    linebreak_suffix: " xml:space=\"preserve\"",
};

const PPTX_CONFIG: Config = Config {
    family: Family::Pptx,
    text_tags: PPTX_TEXT_TAGS,
    lexed_tags: PPTX_LEXED_TAGS,
    dropped_tags: PPTX_DROPPED_TAGS,
    expand_tags: PPTX_EXPAND_TAGS,
    raw_tag: "p:sp",
    should_contain: PPTX_SHOULD_CONTAIN,
    space_preserve: false,
    run_tag: "a:r",
    run_properties_tag: "a:rPr",
    break_tag: "<a:br/>",
    text_element: "a:t",
    linebreak_suffix: "",
};

/// What a sample declares: the family its content types name, the parts to render in order, and
/// that family's configuration.
pub(super) struct Selection {
    pub config: &'static Config,
    /// Each part to render, with the content type its package declares for it (empty when the
    /// package states none).
    pub templated: Vec<(String, String)>,
}

use crate::package::content_types::{ContentTypes, set_type};
use crate::package::family::{
    APP_PROPERTIES_CONTENT_TYPE as APP_PROPERTIES_TYPE, CONTENT_TYPES,
    CORE_PROPERTIES_CONTENT_TYPE as CORE_PROPERTIES_TYPE,
    CUSTOM_PROPERTIES_CONTENT_TYPE as CUSTOM_PROPERTIES_TYPE,
    DIAGRAM_DATA_CONTENT_TYPE as DIAGRAM_DATA_TYPE,
    DIAGRAM_DRAWING_CONTENT_TYPE as DIAGRAM_DRAWING_TYPE,
    DOCX_COMMENTS_CONTENT_TYPE as DOCX_COMMENTS, DOCX_ENDNOTES_CONTENT_TYPE as DOCX_ENDNOTES,
    DOCX_FOOTER_CONTENT_TYPE as DOCX_FOOTER, DOCX_FOOTNOTES_CONTENT_TYPE as DOCX_FOOTNOTES,
    DOCX_HEADER_CONTENT_TYPE as DOCX_HEADER, DOCX_MACRO_MAIN_CONTENT_TYPE as DOCX_MACRO_DOCUMENT,
    DOCX_MACRO_TEMPLATE_CONTENT_TYPE as DOCX_MACRO_TEMPLATE,
    DOCX_MAIN_CONTENT_TYPE as DOCX_DOCUMENT, DOCX_SETTINGS_CONTENT_TYPE as SETTINGS_TYPE,
    DOCX_TEMPLATE_CONTENT_TYPE as DOCX_TEMPLATE,
    OFFICE_DOCUMENT_REL_TYPES as OFFICE_DOCUMENT_RELATIONSHIPS,
    PPTX_LAYOUT_CONTENT_TYPE as PPTX_LAYOUT, PPTX_MASTER_CONTENT_TYPE as PPTX_MASTER,
    PPTX_PRESENTATION_CONTENT_TYPE as PPTX_PRESENTATION, PPTX_SLIDE_CONTENT_TYPE as PPTX_SLIDE,
    ROOT_RELS, XLSX_MACRO_CONTENT_TYPE as XLSX_MACRO, XLSX_MAIN_CONTENT_TYPE as XLSX_MAIN,
    XLSX_SHEET_CONTENT_TYPE as XLSX_SHEET,
};

/// The six document-property parts every family renders first.
const COMMON_TYPES: &[&str] = &[
    SETTINGS_TYPE,
    CORE_PROPERTIES_TYPE,
    APP_PROPERTIES_TYPE,
    CUSTOM_PROPERTIES_TYPE,
    DIAGRAM_DATA_TYPE,
    DIAGRAM_DRAWING_TYPE,
];

/// The Word family's part types, in the reference's own order: the header, the four main types, the
/// footer, the footnotes, the endnotes and the comments.
const DOCX_PART_TYPES: &[&str] = &[
    DOCX_HEADER,
    DOCX_DOCUMENT,
    DOCX_MACRO_DOCUMENT,
    DOCX_TEMPLATE,
    DOCX_MACRO_TEMPLATE,
    DOCX_FOOTER,
    DOCX_FOOTNOTES,
    DOCX_ENDNOTES,
    DOCX_COMMENTS,
];

/// The presentation family's part types, in the reference's own order.
const PPTX_PART_TYPES: &[&str] = &[PPTX_SLIDE, PPTX_MASTER, PPTX_LAYOUT, PPTX_PRESENTATION];

/// The spreadsheet family's part types, in the reference's own order.
const XLSX_PART_TYPES: &[&str] = &[XLSX_MAIN, XLSX_MACRO, XLSX_SHEET];

/// Each family with the content types that identify it, in the reference's own order.
const FAMILIES: &[(Family, &[&str])] = &[
    (Family::Docx, DOCX_PART_TYPES),
    (Family::Pptx, PPTX_PART_TYPES),
    (Family::Xlsx, XLSX_PART_TYPES),
];

/// The cover-page namespace a Word custom-XML item must declare to be rendered.
const COVER_PAGE_NAMESPACE: &str = "http://schemas.microsoft.com/office/2006/coverPageProps";

/// What each part of `parts` is, by what the package's `[Content_Types].xml` declares: an
/// `Override` states a part's type, a `Default` states it by extension, and a part neither names is
/// stated as the empty type. The reference reads the overrides first and then walks every part of
/// the archive, so a part the defaults match twice keeps the first match.
///
/// `names` is that walk's list of the archive's own parts, which the caller states again in its
/// refusal when no content type identifies a family; it is passed rather than rebuilt here so both
/// read one list.
fn declared_types(
    parts: &[(String, Vec<u8>)],
    names: &[String],
) -> Result<Vec<(String, String)>, TemplateError> {
    let Some((_, content_types)) = parts.iter().find(|(name, _)| name == CONTENT_TYPES) else {
        return Err(errors::filetype_not_identified(names));
    };
    Ok(ContentTypes::parse(content_types).declared_types(names))
}

/// What `parts` declares, or the reference's sentence for a package it cannot identify.
pub(super) fn select(parts: &[(String, Vec<u8>)]) -> Result<Selection, TemplateError> {
    let names: Vec<String> = parts.iter().map(|(name, _)| name.clone()).collect();
    let files = declared_types(parts, &names)?;
    let mut inverted: Vec<(String, Vec<String>)> = Vec::new();
    for (name, content_type) in &files {
        match inverted.iter_mut().find(|(kind, _)| kind == content_type) {
            Some((_, members)) => members.push(name.clone()),
            None => inverted.push((content_type.clone(), vec![name.clone()])),
        }
    }
    let relationship_types = relationship_types(parts)?;
    let mut targets: Vec<String> = Vec::new();
    for content_type in COMMON_TYPES {
        if let Some((_, members)) = inverted.iter().find(|(kind, _)| kind == content_type) {
            targets.extend(members.iter().cloned());
        }
    }
    let mut found: Option<Family> = None;
    for (family, content_types) in FAMILIES {
        for content_type in *content_types {
            let Some((_, members)) = inverted.iter().find(|(kind, _)| kind == content_type) else {
                continue;
            };
            // A target whose own `.rels` type names something other than the package's main part
            // is not one the reference renders.
            let rendered: Vec<&String> = members
                .iter()
                .filter(|target| {
                    relationship_types
                        .iter()
                        .find(|(name, _)| name == *target)
                        .is_none_or(|(_, kind)| {
                            OFFICE_DOCUMENT_RELATIONSHIPS.contains(&kind.as_str())
                        })
                })
                .collect();
            if rendered.is_empty() {
                continue;
            }
            found = Some(*family);
            // A workbook's parts are not this filler's: the workbook family has its own. In
            // practice this arm is reached by a package that declares a workbook content type but
            // holds no workbook part; a hybrid package holding both parts reaches it too, because
            // the scan keeps every family and the last match wins. The workbook path itself finds
            // its parts by name and never reads content types.
            if *family != Family::Xlsx {
                targets.extend(rendered.into_iter().cloned());
            }
        }
        // docxtemplater's `if (ftCandidate) continue;` is a no-op: it keeps scanning every family,
        // so the last family that matched wins and every family's targets are collected.
    }
    let Some(family) = found else {
        return Err(errors::filetype_not_identified(&names));
    };
    let config = match family {
        Family::Docx => &DOCX_CONFIG,
        Family::Pptx => &PPTX_CONFIG,
        Family::Xlsx => return Err(errors::workbook_sample()),
        // `FAMILIES` names no PDF content type, so the reference's identification never answers it.
        Family::Pdf => return Err(errors::filetype_not_identified(&names)),
    };
    // The Word family renders a custom-XML item that declares the cover-page namespace; the
    // presentation family has no such list.
    if family == Family::Docx {
        for (name, _) in &files {
            let Some(rest) = name.strip_prefix("customXml/item") else {
                continue;
            };
            let Some(number) = rest.strip_suffix(".xml") else {
                continue;
            };
            if !opc::is_digits(number) {
                continue;
            }
            let Some((_, bytes)) = parts.iter().find(|(part, _)| part == name) else {
                continue;
            };
            let text = String::from_utf8_lossy(bytes);
            let declared = format!("xmlns=\"{COVER_PAGE_NAMESPACE}\"");
            if text.contains(&declared) {
                targets.push(name.clone());
            }
        }
    }
    let mut templated: Vec<(String, String)> = Vec::new();
    for target in targets {
        if templated.iter().any(|(held, _)| *held == target) {
            continue;
        }
        let content_type = files
            .iter()
            .find(|(name, _)| *name == target)
            .map_or_default(|(_, kind)| kind.clone());
        templated.push((target, content_type));
    }
    Ok(Selection { config, templated })
}

/// The root relationships' targets and types, in document order, the last statement of a target
/// winning.
fn relationship_types(parts: &[(String, Vec<u8>)]) -> Result<Vec<(String, String)>, TemplateError> {
    let Some((_, bytes)) = parts.iter().find(|(name, _)| name == ROOT_RELS) else {
        return Ok(Vec::new());
    };
    let declared =
        crate::package::rels::parse_any(bytes, None).map_err(|_| errors::invalid_xml())?;
    if declared.cut || declared.lost_chunk {
        return Err(errors::invalid_xml());
    }
    let mut found: Vec<(String, String)> = Vec::new();
    for relationship in declared.entries.unwrap_or_default() {
        set_type(&mut found, &relationship.target, &relationship.kind);
    }
    Ok(found)
}

/// Whether a part's content type is one of the Word types the reference renders, which is also the
/// set whose render is repaired after a table.
pub(super) fn is_docx_type(content_type: &str) -> bool {
    DOCX_PART_TYPES.contains(&content_type)
}

/// Whether a part's values may break at a newline. The document-property parts may not: the
/// reference turns the line-break option off for the settings and the core, app and custom
/// properties, and keeps it for the two diagram parts.
pub(super) fn linebreaks(content_type: &str) -> bool {
    !matches!(
        content_type,
        SETTINGS_TYPE | CORE_PROPERTIES_TYPE | APP_PROPERTIES_TYPE | CUSTOM_PROPERTIES_TYPE
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_content_type_reader_keeps_the_fill_acceptance() {
        let types = ContentTypes::parse(
            br#"<Types><Default Extension="xml" ContentType="a"/><Override PartName="/b" ContentType="c"/></Types>"#,
        );
        let declared = types.declared_types(&["b".to_owned(), "d.xml".to_owned()]);
        assert_eq!(declared[0], ("b".to_owned(), "c".to_owned()));
        assert_eq!(declared[1], ("d.xml".to_owned(), "a".to_owned()));
    }

    #[test]
    fn a_malformed_root_relationships_part_is_refused() {
        let parts = vec![(
            ROOT_RELS.to_owned(),
            b"<Relationships><Relationship></Relationships>".to_vec(),
        )];
        let error = relationship_types(&parts).expect_err("malformed root relationships");
        assert_eq!(error.explanation, errors::invalid_xml().explanation);
    }
}
