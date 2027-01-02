//! One home for the part names, content types and relationship types the three OOXML families
//! name their parts by.
//!
//! Relationship matching compares the last segment of a type (`/styles`), so a strict package
//! spelling the same relationship under another namespace reads as its transitional twin.

pub(crate) const CONTENT_TYPES: &str = "[Content_Types].xml";
pub(crate) const ROOT_RELS: &str = "_rels/.rels";
pub(crate) const APP_PART: &str = "docProps/app.xml";
pub(crate) const CORE_PART: &str = "docProps/core.xml";
pub(crate) const DOCX_CUSTOM_PROPERTIES_PART: &str = "docProps/custom.xml";

/// The base of every transitional relationship type.
pub(crate) const REL_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const DOCX_BASE: &str = "word/";
pub(crate) const DOCX_BODY_PART: &str = "word/document.xml";
pub(crate) const DOCX_RELS_PART: &str = "word/_rels/document.xml.rels";
pub(crate) const DOCX_STYLES_PART: &str = "word/styles.xml";
pub(crate) const DOCX_NUMBERING_PART: &str = "word/numbering.xml";
pub(crate) const DOCX_THEME_PART: &str = "word/theme/theme1.xml";
pub(crate) const DOCX_SETTINGS_PART: &str = "word/settings.xml";
pub(crate) const DOCX_FONT_TABLE_PART: &str = "word/fontTable.xml";
pub(crate) const DOCX_FOOTNOTES_PART: &str = "word/footnotes.xml";
pub(crate) const DOCX_HEADER_PART: &str = "word/header1.xml";
pub(crate) const DOCX_FOOTER_PART: &str = "word/footer1.xml";
pub(crate) const DOCX_ENDNOTES_PART: &str = "word/endnotes.xml";
pub(crate) const DOCX_COMMENTS_PART: &str = "word/comments.xml";
pub(crate) const DOCX_COMMENTS_EXTENDED_PART: &str = "word/commentsExtended.xml";
pub(crate) const DOCX_COMMENTS_IDS_PART: &str = "word/commentsIds.xml";
pub(crate) const DOCX_PEOPLE_PART: &str = "word/people.xml";
pub(crate) const DOCX_ENDNOTES_RELS_PART: &str = "word/_rels/endnotes.xml.rels";
pub(crate) const DOCX_FONT_TABLE_RELS_PART: &str = "word/_rels/fontTable.xml.rels";
pub(crate) const DOCX_FOOTNOTES_RELS_PART: &str = "word/_rels/footnotes.xml.rels";
pub(crate) const DOCX_MEDIA_PREFIX: &str = "word/media/";
pub(crate) const DOCX_CHARTS_PREFIX: &str = "word/charts/";
pub(crate) const DOCX_DIAGRAMS_PREFIX: &str = "word/diagrams/";
pub(crate) const PPTX_DIAGRAMS_PREFIX: &str = "ppt/diagrams/";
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
pub(crate) const XLSX_TABLES_PREFIX: &str = "xl/tables/";
pub(crate) const XLSX_DIAGRAMS_PREFIX: &str = "xl/diagrams/";
pub(crate) const XLSX_EMBEDDINGS_PREFIX: &str = "xl/embeddings/";
pub(crate) const XLSX_DRAWINGS_DIRECTORY: &str = "xl/drawings/";
pub(crate) const XLSX_COMMENTS_PREFIX: &str = "xl/comments";
pub(crate) const XLSX_THREADED_COMMENTS_PREFIX: &str = "xl/threadedComments/threadedComment";
pub(crate) const XLSX_PERSONS_PART: &str = "xl/persons/person.xml";
pub(crate) const XLSX_VML_DRAWINGS_PREFIX: &str = "xl/drawings/vmlDrawing";

pub(crate) const XLSX_CALC_CHAIN_PART: &str = "xl/calcChain.xml";
pub(crate) const XLSX_VBA_PROJECT_PART: &str = "xl/vbaProject.bin";
pub(crate) const XLSX_PIVOT_TABLES_PREFIX: &str = "xl/pivotTables/";
pub(crate) const XLSX_PIVOT_CACHE_PREFIX: &str = "xl/pivotCache/";

pub(crate) const PPT_BASE: &str = "ppt/";
pub(crate) const PRESENTATION: &str = "ppt/presentation.xml";
pub(crate) const PPTX_SLIDES_PREFIX: &str = "ppt/slides/";
pub(crate) const PPTX_NOTES_SLIDES_PREFIX: &str = "ppt/notesSlides/";
pub(crate) const PPTX_SLIDE_MASTERS_PREFIX: &str = "ppt/slideMasters/";
pub(crate) const PPTX_SLIDE_LAYOUTS_PREFIX: &str = "ppt/slideLayouts/";
pub(crate) const PPTX_NOTES_MASTERS_PREFIX: &str = "ppt/notesMasters/";
pub(crate) const PPTX_SLIDE_MASTER_PART: &str = "ppt/slideMasters/slideMaster1.xml";
pub(crate) const PPTX_SLIDE_LAYOUT_PART: &str = "ppt/slideLayouts/slideLayout1.xml";
pub(crate) const PPTX_NOTES_MASTER_PART: &str = "ppt/notesMasters/notesMaster1.xml";
pub(crate) const PPTX_SLIDE_MASTER_RELS_PART: &str = "ppt/slideMasters/_rels/slideMaster1.xml.rels";
pub(crate) const PPTX_SLIDE_LAYOUT_RELS_PART: &str = "ppt/slideLayouts/_rels/slideLayout1.xml.rels";
pub(crate) const PPTX_NOTES_MASTER_RELS_PART: &str = "ppt/notesMasters/_rels/notesMaster1.xml.rels";
pub(crate) const PPTX_PRES_PROPS_PART: &str = "ppt/presProps.xml";
pub(crate) const PPTX_VIEW_PROPS_PART: &str = "ppt/viewProps.xml";
pub(crate) const PPTX_TABLE_STYLES_PART: &str = "ppt/tableStyles.xml";
pub(crate) const PPTX_THEME_PART: &str = "ppt/theme/theme1.xml";
pub(crate) const PPTX_COMMENT_AUTHORS_PART: &str = "ppt/commentAuthors.xml";
pub(crate) const PPTX_MODERN_AUTHORS_PART: &str = "ppt/authors.xml";
pub(crate) const PPTX_MODERN_COMMENTS_PREFIX: &str = "ppt/comments/modernComment_";
pub(crate) const PPTX_LEGACY_COMMENTS_PREFIX: &str = "ppt/comments/comment";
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
pub(crate) const REL_PIVOT_TABLE: &str = "/pivotTable";
pub(crate) const REL_PIVOT_CACHE_DEFINITION: &str = "/pivotCacheDefinition";
pub(crate) const REL_PIVOT_CACHE_RECORDS: &str = "/pivotCacheRecords";
pub(crate) const REL_SLIDE_LAYOUT: &str = "/slideLayout";
pub(crate) const REL_SLIDE_MASTER: &str = "/slideMaster";
pub(crate) const REL_SLIDE: &str = "/slide";
pub(crate) const REL_NOTES_SLIDE: &str = "/notesSlide";
pub(crate) const REL_COMMENT_AUTHORS: &str = "/commentAuthors";
pub(crate) const REL_THREADED_COMMENT: &str = "/threadedComment";
pub(crate) const REL_AUTHORS: &str = "/authors";
pub(crate) const REL_VML_DRAWING: &str = "/vmlDrawing";
pub(crate) const REL_COMMENTS_EXTENDED: &str = "/commentsExtended";
pub(crate) const REL_COMMENTS_IDS: &str = "/commentsIds";
pub(crate) const REL_PEOPLE: &str = "/people";
pub(crate) const REL_OLE_OBJECT: &str = "/oleObject";
pub(crate) const REL_PACKAGE: &str = "/package";
pub(crate) const REL_FOOTNOTES: &str = "/footnotes";
pub(crate) const REL_ENDNOTES: &str = "/endnotes";
pub(crate) const REL_SETTINGS: &str = "/settings";
pub(crate) const REL_HEADER: &str = "/header";
pub(crate) const REL_FOOTER: &str = "/footer";
pub(crate) const REL_FONT_TABLE: &str = "/fontTable";
pub(crate) const REL_IMAGE: &str = "/image";
pub(crate) const REL_HYPERLINK: &str = "/hyperlink";
pub(crate) const REL_NOTES_MASTER: &str = "/notesMaster";
pub(crate) const REL_PRES_PROPS: &str = "/presProps";
pub(crate) const REL_VIEW_PROPS: &str = "/viewProps";
pub(crate) const REL_TABLE_STYLES: &str = "/tableStyles";
pub(crate) const REL_OFFICE_DOCUMENT: &str = "/officeDocument";
pub(crate) const REL_EXTENDED_PROPERTIES: &str = "/extended-properties";

pub(crate) const XLSX_STYLES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
pub(crate) const XLSX_WORKSHEET_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
pub(crate) const XLSX_SHARED_STRINGS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";
pub(crate) const DRAWING_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
pub(crate) const XLSX_COMMENTS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
pub(crate) const XLSX_THREADED_COMMENT_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
pub(crate) const XLSX_PERSON_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2017/10/relationships/person";
pub(crate) const VML_DRAWING_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
pub(crate) const DOCX_COMMENTS_EXTENDED_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
pub(crate) const DOCX_COMMENTS_IDS_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2016/09/relationships/commentsIds";
pub(crate) const DOCX_PEOPLE_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2011/relationships/people";

pub(crate) const OFFICE_DOCUMENT_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(crate) const STRICT_OFFICE_DOCUMENT_REL_TYPE: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";
pub(crate) const CORE_PROPERTIES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";

/// The `officeDocument` relationship's two spellings.
pub(crate) const OFFICE_DOCUMENT_REL_TYPES: &[&str] =
    &[STRICT_OFFICE_DOCUMENT_REL_TYPE, OFFICE_DOCUMENT_REL_TYPE];

pub(crate) const XML_CONTENT_TYPE: &str = "application/xml";
pub(crate) const THEME_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.theme+xml";
pub(crate) const VML_DRAWING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.vmlDrawing";
pub(crate) const EMBEDDED_XLSX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
pub(crate) const IMAGE_JPEG_CONTENT_TYPE: &str = "image/jpeg";
pub(crate) const IMAGE_JPG_CONTENT_TYPE: &str = "image/jpg";
pub(crate) const IMAGE_PNG_CONTENT_TYPE: &str = "image/png";
pub(crate) const IMAGE_GIF_CONTENT_TYPE: &str = "image/gif";
pub(crate) const IMAGE_WEBP_CONTENT_TYPE: &str = "image/webp";
pub(crate) const IMAGE_SVG_CONTENT_TYPE: &str = "image/svg+xml";
pub(crate) const VIDEO_MP4_CONTENT_TYPE: &str = "video/mp4";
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
pub(crate) const DOCX_ENDNOTES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml";
pub(crate) const DOCX_FONT_TABLE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml";
pub(crate) const DOCX_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
pub(crate) const DOCX_COMMENTS_EXTENDED_CONTENT_TYPE: &str =
    "application/vnd.ms-word.commentsExtended+xml";
pub(crate) const DOCX_COMMENTS_IDS_CONTENT_TYPE: &str = "application/vnd.ms-word.commentsIds+xml";
pub(crate) const DOCX_PEOPLE_CONTENT_TYPE: &str = "application/vnd.ms-word.people+xml";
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
pub(crate) const XLSX_SHARED_STRINGS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml";
pub(crate) const DRAWING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawing+xml";
pub(crate) const XLSX_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml";
pub(crate) const XLSX_THREADED_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.ms-excel.threadedcomments+xml";
pub(crate) const XLSX_PERSON_CONTENT_TYPE: &str = "application/vnd.ms-excel.person+xml";
pub(crate) const CHART_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
pub(crate) const PIVOT_TABLE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml";
pub(crate) const PIVOT_CACHE_DEFINITION_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml";
pub(crate) const PIVOT_CACHE_RECORDS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml";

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
pub(crate) const PPTX_PRES_PROPS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml";
pub(crate) const PPTX_VIEW_PROPS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml";
pub(crate) const PPTX_NOTES_MASTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
pub(crate) const PPTX_TABLE_STYLES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml";
pub(crate) const PPTX_LEGACY_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
pub(crate) const PPTX_MODERN_COMMENTS_CONTENT_TYPE: &str =
    "application/vnd.ms-powerpoint.comments+xml";
pub(crate) const PPTX_COMMENT_AUTHORS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
pub(crate) const PPTX_MODERN_AUTHORS_CONTENT_TYPE: &str =
    "application/vnd.ms-powerpoint.authors+xml";
pub(crate) const PPTX_MODERN_COMMENTS_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2018/10/relationships/comments";
pub(crate) const PPTX_MODERN_AUTHORS_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2018/10/relationships/authors";
pub(crate) const PPTX_COMMENT_AUTHORS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors";
pub(crate) const DIAGRAM_DATA_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml";
pub(crate) const DIAGRAM_DRAWING_CONTENT_TYPE: &str =
    "application/vnd.ms-office.drawingml.diagramDrawing+xml";
