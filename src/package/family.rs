//! One home for the part names, content types and relationship types the three OOXML families
//! name their parts by.
//!
//! Relationship matching compares the last segment of a type (`/styles`), so a strict package
//! spelling the same relationship under another namespace reads as its transitional twin.

pub(crate) use crate::package::content_types::CONTENT_TYPES;
pub(crate) const ROOT_RELS: &str = "_rels/.rels";

/// The base of every transitional relationship type.
pub(crate) const REL_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
pub(crate) const DOCX_BASE: &str = "word/";
pub(crate) const DOCX_BODY_PART: &str = "word/document.xml";
pub(crate) const DOCX_RELS_PART: &str = "word/_rels/document.xml.rels";
pub(crate) const DOCX_STYLES_PART: &str = "word/styles.xml";
pub(crate) const DOCX_NUMBERING_PART: &str = "word/numbering.xml";
pub(crate) const DOCX_THEME_PART: &str = "word/theme/theme1.xml";
pub(crate) const DOCX_SETTINGS_PART: &str = "word/settings.xml";
pub(crate) const DOCX_FONT_TABLE_PART: &str = "word/fontTable.xml";
pub(crate) const DOCX_FOOTNOTES_PART: &str = "word/footnotes.xml";
pub(crate) const DOCX_MEDIA_PREFIX: &str = "word/media/";
pub(crate) const DOCX_CHARTS_PREFIX: &str = "word/charts/";
pub(crate) const DOCX_DIAGRAMS_PREFIX: &str = "word/diagrams/";
pub(crate) const DOCX_EMBEDDINGS_PREFIX: &str = "word/embeddings/";

pub(crate) const XLSX_BASE: &str = "xl/";
pub(crate) const WORKBOOK_PART: &str = "xl/workbook.xml";
pub(crate) const WORKBOOK_RELS_PART: &str = "xl/_rels/workbook.xml.rels";
pub(crate) const SHARED_STRINGS_PART: &str = "xl/sharedStrings.xml";
pub(crate) const XLSX_STYLES_PART: &str = "xl/styles.xml";
pub(crate) const XLSX_THEME_PART: &str = "xl/theme/theme1.xml";
pub(crate) const XLSX_METADATA_PART: &str = "xl/metadata.xml";
pub(crate) const XLSX_WORKSHEETS_PREFIX: &str = "xl/worksheets/";
pub(crate) const XLSX_MACROSHEETS_PREFIX: &str = "xl/macrosheets/";
pub(crate) const XLSX_CHARTSHEETS_PREFIX: &str = "xl/chartsheets/";
pub(crate) const XLSX_MEDIA_PREFIX: &str = "xl/media/";
pub(crate) const XLSX_CHARTS_PREFIX: &str = "xl/charts/";
pub(crate) const XLSX_DIAGRAMS_PREFIX: &str = "xl/diagrams/";
pub(crate) const XLSX_EMBEDDINGS_PREFIX: &str = "xl/embeddings/";
pub(crate) const XLSX_DRAWINGS_DIRECTORY: &str = "xl/drawings/";

pub(crate) use crate::deck::{PPT_BASE, PRESENTATION};
pub(crate) const PPTX_SLIDES_PREFIX: &str = "ppt/slides/";
pub(crate) const PPTX_NOTES_SLIDES_PREFIX: &str = "ppt/notesSlides/";
pub(crate) const PPTX_NOTES_MASTERS_PREFIX: &str = "ppt/notesMasters/";
pub(crate) const PPTX_THEME_PART: &str = "ppt/theme/theme1.xml";
pub(crate) const PPTX_COMMENT_AUTHORS_PART: &str = "ppt/commentAuthors.xml";
pub(crate) const PPTX_MODERN_AUTHORS_PART: &str = "ppt/authors.xml";
pub(crate) const PPTX_MEDIA_PREFIX: &str = "ppt/media/";
pub(crate) const PPTX_CHARTS_PREFIX: &str = "ppt/charts/";
pub(crate) const PPTX_EMBEDDINGS_PREFIX: &str = "ppt/embeddings/";

/// Relationship type suffixes, matched against the last segment of a relationship's type.
pub(crate) const REL_STYLES: &str = "/styles";
pub(crate) const REL_THEME: &str = "/theme";
pub(crate) const REL_NUMBERING: &str = "/numbering";
pub(crate) const REL_SHARED_STRINGS: &str = "/sharedStrings";
pub(crate) const REL_SHEET_METADATA: &str = "/sheetMetadata";
pub(crate) const REL_WORKSHEET: &str = "/worksheet";
pub(crate) const REL_CHARTSHEET: &str = "/chartsheet";
pub(crate) const REL_XL_MACROSHEET: &str = "/xlMacrosheet";
pub(crate) const REL_TABLE: &str = "/table";
pub(crate) const REL_PERSON: &str = "/person";
pub(crate) const REL_COMMENTS: &str = "/comments";
pub(crate) const REL_DRAWING: &str = "/drawing";
pub(crate) const REL_CHART: &str = "/chart";
pub(crate) const REL_CHART_EX: &str = "/chartEx";
pub(crate) const REL_SLIDE_LAYOUT: &str = "/slideLayout";
pub(crate) const REL_SLIDE_MASTER: &str = "/slideMaster";
pub(crate) const REL_SLIDE: &str = "/slide";
pub(crate) const REL_NOTES_SLIDE: &str = "/notesSlide";
pub(crate) const REL_COMMENT_AUTHORS: &str = "/commentAuthors";
pub(crate) const REL_THREADED_COMMENT: &str = "/threadedComment";
pub(crate) const REL_AUTHORS: &str = "/authors";
pub(crate) const REL_OLE_OBJECT: &str = "/oleObject";
pub(crate) const REL_PACKAGE: &str = "/package";

pub(crate) const XLSX_STYLES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
pub(crate) const XLSX_WORKSHEET_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
pub(crate) const DRAWING_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";

pub(crate) const OFFICE_DOCUMENT_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(crate) const STRICT_OFFICE_DOCUMENT_REL_TYPE: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";
pub(crate) const APP_PROPERTIES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
pub(crate) const CORE_PROPERTIES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";

/// The `officeDocument` relationship's two spellings.
pub(crate) const OFFICE_DOCUMENT_REL_TYPES: &[&str] =
    &[STRICT_OFFICE_DOCUMENT_REL_TYPE, OFFICE_DOCUMENT_REL_TYPE];

pub(crate) const RELS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-package.relationships+xml";
pub(crate) const CORE_PROPERTIES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-package.core-properties+xml";
pub(crate) const APP_PROPERTIES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.extended-properties+xml";
pub(crate) const CUSTOM_PROPERTIES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.custom-properties+xml";

pub(crate) const DOCX_MAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
pub(crate) const DOCX_MACRO_MAIN_CONTENT_TYPE: &str =
    "application/vnd.ms-word.document.macroEnabled.main+xml";
pub(crate) const DOCX_TEMPLATE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
pub(crate) const DOCX_MACRO_TEMPLATE_CONTENT_TYPE: &str =
    "application/vnd.ms-word.template.macroEnabledTemplate.main+xml";
pub(crate) const DOCX_HEADER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
pub(crate) const DOCX_FOOTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
pub(crate) const DOCX_FOOTNOTES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
pub(crate) const DOCX_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
pub(crate) const DOCX_NUMBERING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
pub(crate) const DOCX_SETTINGS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";

pub(crate) const XLSX_MAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
pub(crate) const XLSX_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
pub(crate) const XLSX_SHEET_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
pub(crate) const XLSX_STYLES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml";
pub(crate) const DRAWING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawing+xml";

pub(crate) const PPTX_PRESENTATION_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
pub(crate) const PPTX_SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
pub(crate) const PPTX_NOTES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
pub(crate) const PPTX_MASTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
pub(crate) const PPTX_LAYOUT_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
pub(crate) const DIAGRAM_DATA_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml";
pub(crate) const DIAGRAM_DRAWING_CONTENT_TYPE: &str =
    "application/vnd.ms-office.drawingml.diagramDrawing+xml";
