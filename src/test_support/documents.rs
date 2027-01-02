//! The corpus documents, declared once: the writing cases, the recorded readings and the render
//! list all name these, so a document's name and builder cannot drift apart between the lists.

use super::Document;
use super::build;

/// The Word input the whole edit vocabulary is exercised on: four findable paragraphs, a heading,
/// a list, a header, a footer and a footnote.
pub const BASIC_DOCX: Document = Document {
    name: "basic.docx",
    build: build::docx_basic,
};

/// The same Word input with a table: a table the reader numbers and whose cells it reads.
pub const TABLE_DOCX: Document = Document {
    name: "table.docx",
    build: build::docx_with_table,
};

/// A Word document with two `{placeholder}` runs, for `fill_template`.
pub const TEMPLATE_DOCX: Document = Document {
    name: "template.docx",
    build: build::docx_template,
};

/// The basic Word input with a picture already embedded.
pub const PICTURE_DOCX: Document = Document {
    name: "picture.docx",
    build: build::docx_with_image,
};

/// A Word document with a thread of comments and every kind of tracked change.
pub const TRACKED_DOCX: Document = Document {
    name: "tracked.docx",
    build: build::docx_tracked_and_commented,
};

/// A Word document with a heading, a field, an external and an internal link, a text box and two
/// header variants.
pub const TEXT_BOX_DOCX: Document = Document {
    name: "text-box.docx",
    build: build::docx_text_box_and_links,
};

/// A Word document drawing a column chart with a title, an axis title, a data label and two named
/// series.
pub const CHART_DOCX: Document = Document {
    name: "chart.docx",
    build: build::docx_with_chart,
};

/// A Word document whose chart parts name every kind a chart reading recognizes.
pub const EVERY_CHART_KIND_DOCX: Document = Document {
    name: "every-chart-kind.docx",
    build: build::docx_with_every_chart_kind,
};

/// A Word document whose chart parts are the ones a reading cannot describe.
pub const BROKEN_CHART_DOCX: Document = Document {
    name: "broken-chart.docx",
    build: build::docx_with_unreadable_charts,
};

/// A Word document with a table carrying merges and revisions.
pub const RICH_TABLE_DOCX: Document = Document {
    name: "rich-table.docx",
    build: build::docx_with_rich_table,
};

/// A Word document whose footnote and endnote are not referenced in the text.
pub const UNREFERENCED_NOTES_DOCX: Document = Document {
    name: "unreferenced-notes.docx",
    build: build::docx_with_unreferenced_notes,
};

/// A Word document whose one tracked change names no author.
pub const ANONYMOUS_REVISION_DOCX: Document = Document {
    name: "anonymous-revision.docx",
    build: build::docx_anonymous_revision,
};

/// A Word document carrying every unaccepted change the renderer draws, and the revisions it names
/// as not drawn.
pub const TRACKED_RENDER_DOCX: Document = Document {
    name: "tracked-render.docx",
    build: build::docx_tracked_render,
};

/// A Word document with non-sequential footnote ids, a stated lower-roman format restarting each
/// section, and a note continuing on the next page.
pub const FOOTNOTE_HEAVY_DOCX: Document = Document {
    name: "footnote-heavy.docx",
    build: build::docx_footnote_heavy,
};

/// A Word document whose endnotes are drawn as their own story at the end of the document, with an
/// endnote nothing references.
pub const ENDNOTE_STORY_DOCX: Document = Document {
    name: "endnote-story.docx",
    build: build::docx_endnote_story,
};

/// A Word document carrying a hidden run beside visible text.
pub const HIDDEN_RUN_DOCX: Document = Document {
    name: "hidden-run.docx",
    build: build::docx_hidden_run,
};

/// A Word document carrying a comment thread with a reply and an unanchored comment.
pub const COMMENT_THREAD_DOCX: Document = Document {
    name: "comment-thread.docx",
    build: build::docx_comment_thread,
};

/// A workbook whose cells carry a legacy comment and a threaded comment.
pub const COMMENT_CELL_XLSX: Document = Document {
    name: "comment-cell.xlsx",
    build: build::xlsx_comment_cell,
};

/// A workbook whose two sheets reference the same comments part.
pub const SHARED_COMMENTS_XLSX: Document = Document {
    name: "shared-comments.xlsx",
    build: build::xlsx_shared_comments,
};

/// A deck whose slide carries a comment.
pub const COMMENT_SLIDE_PPTX: Document = Document {
    name: "comment-slide.pptx",
    build: build::pptx_comment_slide,
};

/// A Word document stating every description field beside one body paragraph.
pub const DESCRIBED_DOCX: Document = Document {
    name: "described.docx",
    build: build::docx_with_description,
};

/// A Word document whose only content is its description.
pub const DESCRIPTION_ONLY_DOCX: Document = Document {
    name: "description-only.docx",
    build: build::docx_description_only,
};

/// A Word document whose media and embedded parts cover every kind the reading reports.
pub const ALL_MEDIA_DOCX: Document = Document {
    name: "all-media.docx",
    build: build::docx_with_all_media,
};

/// A Word document whose media parts carry the wider raster formats, an animated GIF, a metafile,
/// an SVG and a format with no decoder.
pub const RASTER_FORMATS_DOCX: Document = Document {
    name: "raster-formats.docx",
    build: build::docx_with_raster_formats,
};

/// A Word document with eight distinct pictures, more than the caller's attachment cap.
pub const MANY_PICTURES_DOCX: Document = Document {
    name: "many-pictures.docx",
    build: build::docx_with_many_pictures,
};

/// The workbook: two sheets, a header row in a bold filled format, a merged range and a formula.
pub const BASIC_XLSX: Document = Document {
    name: "basic.xlsx",
    build: build::xlsx_basic,
};

/// A workbook with two `{placeholder}` cells, for `fill_template`.
pub const TEMPLATE_XLSX: Document = Document {
    name: "template.xlsx",
    build: build::xlsx_template,
};

/// A workbook with a chart sheet, an embedded chart, defined names, hidden geometry and every
/// value kind the deeper reading names.
pub const RICH_XLSX: Document = Document {
    name: "rich.xlsx",
    build: build::xlsx_rich,
};

/// A workbook with legacy and threaded comments, one author and one address unresolved.
pub const COMMENTS_XLSX: Document = Document {
    name: "comments.xlsx",
    build: build::xlsx_with_comments,
};

/// A workbook whose shared string table does not provide every cell's text.
pub const CUT_STRINGS_XLSX: Document = Document {
    name: "cut-strings.xlsx",
    build: build::xlsx_cut_strings,
};

/// A workbook whose own part is cut after its second sheet.
pub const CUT_WORKBOOK_XLSX: Document = Document {
    name: "cut-workbook.xlsx",
    build: build::xlsx_cut_workbook,
};

/// A workbook whose own relationship list is cut inside its last tag, after the entry that names its
/// one sheet.
pub const CUT_RELATIONSHIPS_XLSX: Document = Document {
    name: "cut-relationships.xlsx",
    build: build::xlsx_cut_relationships,
};

/// A deck whose own relationship list is cut inside its last tag, after the entry that names its one
/// master.
pub const PPTX_CUT_RELATIONSHIPS: Document = Document {
    name: "cut-relationships.pptx",
    build: build::pptx_cut_relationships,
};

/// A deck whose own relationship list is cut inside its root start tag, before `<Relationships>`
/// opens: the list states no entry, so the conventionally numbered slide parts are the order both
/// halves deliver.
pub const PPTX_CUT_RELS_ROOT: Document = Document {
    name: "cut-rels-root.pptx",
    build: build::pptx_cut_rels_root,
};

/// A deck whose first slide is cut before its own end.
pub const PPTX_CUT_SLIDE: Document = Document {
    name: "cut-slide.pptx",
    build: build::pptx_cut_slide,
};

/// A workbook whose first sheet is cut before its own end.
pub const XLSX_CUT_SHEET: Document = Document {
    name: "cut-sheet.xlsx",
    build: build::xlsx_cut_sheet,
};

/// A workbook whose first sheet part is cut inside its root start tag, before `<worksheet>` opens:
/// the part states no cell, and both halves name the cut with the part.
pub const XLSX_CUT_SHEET_ROOT: Document = Document {
    name: "cut-sheet-root.xlsx",
    build: build::xlsx_cut_sheet_root,
};
/// A workbook whose first sheet part is valid XML whose root is not `<worksheet>`.
pub const XLSX_FOREIGN_SHEET_ROOT: Document = Document {
    name: "foreign-sheet-root.xlsx",
    build: build::xlsx_foreign_sheet_root,
};

/// A workbook whose workbook part is cut inside its root start tag, before `<workbook>` opens: the
/// part names no sheet, so both halves decline the file whole.
pub const XLSX_CUT_WORKBOOK_ROOT: Document = Document {
    name: "cut-workbook-root.xlsx",
    build: build::xlsx_cut_workbook_root,
};

/// A Word document whose body is cut inside its root start tag, before `<w:document>` opens: the
/// body states nothing, so it has no page.
pub const DOCX_CUT_BODY_ROOT: Document = Document {
    name: "cut-body-root.docx",
    build: build::docx_cut_body_root,
};

/// A workbook that declares no sheet.
pub const NO_SHEETS_XLSX: Document = Document {
    name: "no-sheets.xlsx",
    build: build::xlsx_no_sheets,
};

/// A workbook whose parts are cut or unreadable in each way the reading names.
pub const BROKEN_PARTS_XLSX: Document = Document {
    name: "broken-parts.xlsx",
    build: build::xlsx_broken_parts,
};

/// A workbook whose column definitions are written late, unplaceable or open-ended.
pub const COLUMN_DEFINITIONS_XLSX: Document = Document {
    name: "column-definitions.xlsx",
    build: build::xlsx_column_definitions,
};

/// A workbook declaring more merged ranges than the reading can mark.
pub const RANGE_BUDGET_XLSX: Document = Document {
    name: "range-budget.xlsx",
    build: build::xlsx_range_budget,
};

/// A workbook of arithmetic, a volatile function, an error, text, a stale cache, a shared formula,
/// a spill, a cross-sheet reference, a converging circular reference, a lookup and two defined
/// names.
pub const FORMULAS_XLSX: Document = Document {
    name: "formulas.xlsx",
    build: build::xlsx_formulas,
};

/// A workbook counting its dates from 1904, so a date's serial and the year, month and day read
/// back from it are the 1904 system's.
pub const FORMULAS_DATES_XLSX: Document = Document {
    name: "formulas-dates.xlsx",
    build: build::xlsx_formulas_dates,
};

/// A macro-enabled workbook whose unknown function is a macro function and whose XLM macro sheet
/// is named as one.
pub const FORMULAS_MACRO_XLSX: Document = Document {
    name: "formulas-macro.xlsx",
    build: build::xlsx_formulas_macro,
};

/// A workbook whose formula reads another workbook.
pub const FORMULAS_EXTERNAL_XLSX: Document = Document {
    name: "formulas-external.xlsx",
    build: build::xlsx_formulas_external,
};

/// A workbook whose visible sheet reads a hidden one, and whose second formula is a circular
/// reference in a workbook that does not iterate.
pub const FORMULAS_HIDDEN_XLSX: Document = Document {
    name: "formulas-hidden.xlsx",
    build: build::xlsx_formulas_hidden,
};

/// A workbook of a what-if data table, a legacy array formula, a spill with and without room, every
/// error a formula can compute, and the reasons a formula is uncomputed.
pub const FORMULAS_TABLES_XLSX: Document = Document {
    name: "formulas-tables.xlsx",
    build: build::xlsx_formulas_tables,
};

/// A workbook whose legacy array formulas own the rectangles they were entered over — the cells
/// below the anchor stating only a stale value, a result shorter than its rectangle leaving `#N/A`
/// in the surplus and one longer than it truncated — whose other formulas read the values the engine
/// derived for them, and whose dynamic arrays, marked by their cell metadata, spill into the cells
/// their results reach.
pub const FORMULAS_DERIVED_XLSX: Document = Document {
    name: "formulas-derived.xlsx",
    build: build::xlsx_formulas_derived,
};

/// A workbook with one formula per function family — maths, trigonometry, statistics, text, dates,
/// logic, information, lookup, financial, engineering and database — and the arrays an argument a
/// function reads as one value may hold.
pub const FORMULAS_FAMILIES_XLSX: Document = Document {
    name: "formulas-families.xlsx",
    build: build::xlsx_formulas_families,
};

/// A workbook of legacy array formulas: a choice, a maximum, a rounding, an absolute and an error
/// guard over a range, and the coercion rules that separate a value inside an array from one inside
/// a reference.
pub const FORMULAS_ARRAYS_XLSX: Document = Document {
    name: "formulas-arrays.xlsx",
    build: build::xlsx_formulas_arrays,
};

/// A workbook whose two formulas pass the engine's bounds for a formula's text and for the
/// arguments one call states.
pub const FORMULAS_BOUNDS_XLSX: Document = Document {
    name: "formulas-bounds.xlsx",
    build: build::xlsx_formulas_bounds,
};

/// The manifest's witness workbook: one row block per function the engine implements, its ordinary
/// call, the calls whose argument shape changes its answer, and the call that shows it lifting over
/// an array.
pub const FORMULAS_WITNESSES_XLSX: Document = Document {
    name: "formulas-witnesses.xlsx",
    build: build::xlsx_formulas_witnesses,
};

/// A workbook whose values, sheet names, defined names and table names spell the format's own
/// escape: a sheet named `D_x0061_ta` is `Data`, `_x0031_` is the number one, and a formula states a
/// stale cache. The page, the reading and the computation read every one of them as the characters
/// they spell.
pub const ESCAPES_XLSX: Document = Document {
    name: "escapes.xlsx",
    build: build::xlsx_escapes,
};

/// The workbook every `xlsx_edit` behaviour case runs on: three sheets (one hidden), a defined
/// name of each scope, a drawing, a chart, a table, a pivot and every geometry an edit moves.
pub const XLSX_EDIT: Document = Document {
    name: "edit.xlsx",
    build: build::xlsx_edit,
};

/// The edit workbook plus a macro project and a signature part.
pub const XLSX_MACRO: Document = Document {
    name: "edit.xlsm",
    build: build::xlsx_macro,
};

/// The Word input every `docx_edit` behaviour case runs on: a heading a table of contents lists,
/// plain and styled runs, a fragment spanning two differently formatted runs, a tab between two
/// runs, a list item, a field with a cached result, a page break, a section break, a text box, a
/// comment, tracked changes, a bookmark, a link, a table, a table-of-contents field and a picture,
/// with a header, a footer, a footnote, an endnote and a comments part beside it.
pub const DOCX_EDIT: Document = Document {
    name: "edit.docx",
    build: build::docx_edit,
};

/// The combined Word edit input whose drawing holds two pictures in one inner picture element.
pub const DOCX_UNSPLITTABLE_CARRIER: Document = Document {
    name: "unsplittable-carrier.docx",
    build: build::docx_unsplittable_carrier,
};

/// The combined Word edit input with revisions tracking switched on in its settings part.
pub const DOCX_REVISIONS: Document = Document {
    name: "revisions.docx",
    build: build::docx_edit_revisions,
};

/// The combined Word edit input with a macro project and a signature part, saved as a `.docm`.
pub const DOCX_MACRO: Document = Document {
    name: "edit.docm",
    build: build::docx_edit_macro,
};

/// A Word document written in the strict WordprocessingML dialect.
pub const DOCX_STRICT: Document = Document {
    name: "strict.docx",
    build: build::docx_strict,
};

/// A Word document holding a table at the writing action's own column bound, with no styles part:
/// the input a `format_paragraph` naming a style that is not built in is refused on.
pub const DOCX_COLUMNS: Document = Document {
    name: "columns.docx",
    build: build::docx_columns,
};

/// The Word edit input whose tables carry the structural edges an edit refuses.
pub const DOCX_TABLE_EDGES: Document = Document {
    name: "table-edges.docx",
    build: build::docx_table_edges,
};

/// The Word input for the breaks a call reaches without naming them, so an edit's answer says what
/// went with the text it rewrote.
pub const DOCX_BREAKS: Document = Document {
    name: "breaks.docx",
    build: build::docx_breaks,
};

/// The Word input whose refusals each name the element they found rather than splicing a second one
/// beside it.
pub const DOCX_BROKEN: Document = Document {
    name: "broken.docx",
    build: build::docx_broken,
};

/// The Word input whose run holds `<w:rPr>` opened and never closed, the shape a call that formats
/// text refuses.
pub const DOCX_RUN_PROPERTIES_BROKEN: Document = Document {
    name: "run-properties-broken.docx",
    build: build::docx_run_properties_unclosed,
};

/// A Word document whose body is well-formed but whose numbering part is opened and never closed.
pub const DOCX_NUMBERING_BROKEN: Document = Document {
    name: "numbering-broken.docx",
    build: build::docx_numbering_root_unclosed,
};

/// A Word document whose numbering part is well-formed but carries no `<w:numbering>` root.
pub const DOCX_NUMBERING_MISSING_ROOT: Document = Document {
    name: "numbering-missing-root.docx",
    build: build::docx_numbering_root_missing,
};
/// A Word document whose footnotes part carries no root element.
pub const DOCX_NOTES_NO_ROOT: Document = Document {
    name: "notes-no-root.docx",
    build: build::docx_notes_no_root,
};
/// A Word document whose font table part carries no root element.
pub const DOCX_FONT_TABLE_NO_ROOT: Document = Document {
    name: "font-table-no-root.docx",
    build: build::docx_font_table_no_root,
};
/// A Word document whose font table part's root is not `<fonts>`.
pub const DOCX_FONT_TABLE_BAD_ROOT: Document = Document {
    name: "font-table-bad-root.docx",
    build: build::docx_font_table_bad_root,
};

/// The Word input for the refusals a document without a body earns, which name the block the
/// caller asked for.
pub const DOCX_BODYLESS: Document = Document {
    name: "bodyless.docx",
    build: build::docx_bodyless,
};

/// A workbook with one visible sheet and one cell.
pub const XLSX_ONLY_SHEET: Document = Document {
    name: "only.xlsx",
    build: build::xlsx_only_sheet,
};

/// A workbook with one visible sheet beside a hidden one.
pub const XLSX_ONE_VISIBLE: Document = Document {
    name: "visible.xlsx",
    build: build::xlsx_one_visible,
};

/// A workbook whose two sheets are both hidden.
pub const XLSX_ALL_HIDDEN: Document = Document {
    name: "hidden.xlsx",
    build: build::xlsx_all_hidden,
};

/// A workbook whose `<mergeCells>` is opened and never closed.
pub const XLSX_BROKEN_MERGES: Document = Document {
    name: "broken-merges.xlsx",
    build: build::xlsx_broken_merges,
};
/// A workbook whose first sheet holds a merge ref no reader can place.
pub const XLSX_BAD_MERGE_REF: Document = Document {
    name: "bad-merge.xlsx",
    build: build::xlsx_bad_merge_ref,
};
/// A workbook whose first sheet opens a `<mergeCell>` and never closes it.
pub const XLSX_UNCLOSED_MERGE_CELL: Document = Document {
    name: "unclosed-merge.xlsx",
    build: build::xlsx_unclosed_merge_cell,
};
/// A package that declares content types and holds no family part.
pub const XLSX_NO_FAMILY: Document = Document {
    name: "no-family.xlsx",
    build: build::xlsx_no_family,
};
/// The basic workbook without its `[Content_Types].xml`.
pub const XLSX_NO_CONTENT_TYPES: Document = Document {
    name: "no-types.xlsx",
    build: build::xlsx_no_content_types,
};
/// A workbook whose first row holds a self-closing styled cell beside a cell with text.
pub const XLSX_SELF_CLOSING: Document = Document {
    name: "self-closing.xlsx",
    build: build::xlsx_self_closing,
};

/// A deck whose own face the package carries inside an EOT container, scrambled with the key it
/// states.
pub const PPTX_EMBEDDED_FACE: Document = Document {
    name: "embedded-face.pptx",
    build: build::pptx_embedded_face,
};

/// The deck: three slides with a title and a body each, and speaker notes on the first.
pub const BASIC_PPTX: Document = Document {
    name: "basic.pptx",
    build: build::pptx_basic,
};

/// A deck with one `{placeholder}` run, for `fill_template`.
pub const TEMPLATE_PPTX: Document = Document {
    name: "template.pptx",
    build: build::pptx_template,
};
/// A deck that carries a real template: five layouts whose placeholders state their own frames and
/// text, the fifth styling its title without framing it, a master whose own styles state another
/// size, and a theme that names every colour slot.
pub const LAYOUT_DECK_PPTX: Document = Document {
    name: "layout-deck.pptx",
    build: build::pptx_layout_deck,
};

/// A deck with a table, a chart, a hidden slide, legacy and threaded comments and speaker notes.
pub const RICH_PPTX: Document = Document {
    name: "rich.pptx",
    build: build::pptx_rich,
};
/// A deck whose one chart carries a bar plot and a line plot.
pub const PPTX_CHART_COMBO: Document = Document {
    name: "chart-combo.pptx",
    build: build::pptx_chart_combo,
};

/// A deck with a diagram, one whose data cannot be read, a slide with no text and every media kind.
pub const DIAGRAM_MEDIA_PPTX: Document = Document {
    name: "diagram-media.pptx",
    build: build::pptx_with_diagram_and_media,
};

/// A deck whose slides are each unreadable in one way.
pub const BROKEN_DECK_PPTX: Document = Document {
    name: "broken-deck.pptx",
    build: build::pptx_broken_deck,
};

/// A deck with eight distinct pictures, more than the caller's attachment cap.
pub const MANY_PICTURES_PPTX: Document = Document {
    name: "many-pictures.pptx",
    build: build::pptx_with_many_pictures,
};

/// Two slides whose presentation states no `<p:sldSz>`.
pub const PPTX_NO_SIZE: Document = Document {
    name: "no-size.pptx",
    build: build::pptx_no_size,
};
/// Two slides naming no layout, in a package that holds none.
pub const PPTX_NO_LAYOUT: Document = Document {
    name: "no-layout.pptx",
    build: build::pptx_no_layout,
};
/// The layout deck whose presentation names no master, though the package carries one and its five
/// layouts.
pub const PPTX_UNLISTED_MASTER: Document = Document {
    name: "unlisted-master.pptx",
    build: build::pptx_unlisted_master_deck,
};
/// Two slides in a package holding no notes master.
pub const PPTX_NO_NOTES_MASTER: Document = Document {
    name: "no-notes-master.pptx",
    build: build::pptx_no_notes_master,
};
/// The deck's only slide, declaring speaker notes the package does not hold.
pub const PPTX_MISSING_NOTES: Document = Document {
    name: "missing-notes.pptx",
    build: build::pptx_missing_notes,
};
/// The two-slide deck without its `[Content_Types].xml`.
pub const PPTX_NO_CONTENT_TYPES: Document = Document {
    name: "no-content-types.pptx",
    build: build::pptx_no_content_types,
};
/// Four slides whose slide list names three of them.
pub const PPTX_LIST_DISAGREES: Document = Document {
    name: "list-disagrees.pptx",
    build: build::pptx_list_disagrees,
};
/// Three slides whose slide list names them in another order than their parts are named in.
pub const PPTX_LIST_REORDERED: Document = Document {
    name: "list-reordered.pptx",
    build: build::pptx_list_reordered,
};
/// Three slides beside a custom show and a section list.
pub const PPTX_SECTIONS: Document = Document {
    name: "sections.pptx",
    build: build::pptx_sections,
};
/// A macro-enabled deck with a `vbaProject.bin` part.
pub const PPTX_MACRO: Document = Document {
    name: "macro.pptm",
    build: build::pptx_macro,
};
/// Two slides beside the signature part a signed package carries.
pub const PPTX_SIGNED: Document = Document {
    name: "signed.pptx",
    build: build::pptx_signed,
};
/// Three slides whose first draws a chart, a picture, a comment thread and a diagram, and holds
/// speaker notes.
pub const PPTX_ASSETS: Document = Document {
    name: "assets.pptx",
    build: build::pptx_assets,
};
/// Two slides whose first body holds differently formatted runs.
pub const PPTX_RUNS: Document = Document {
    name: "runs.pptx",
    build: build::pptx_runs,
};
/// Two slides whose first holds a body of one paragraph and a table.
pub const PPTX_TABLE: Document = Document {
    name: "table.pptx",
    build: build::pptx_table_deck,
};
/// Two slides whose first holds two tables in a row.
pub const PPTX_TWO_TABLES: Document = Document {
    name: "two-tables.pptx",
    build: build::pptx_two_tables_deck,
};
/// One slide whose table states more columns than the reading reads, so the columns past the bound
/// are named as left out.
pub const PPTX_WIDE_TABLE: Document = Document {
    name: "wide-table.pptx",
    build: build::pptx_wide_table_deck,
};
/// Two slides with a title and a body each, for a shape placed past the slide's edge.
pub const PPTX_BOXES: Document = Document {
    name: "boxes.pptx",
    build: build::pptx_boxes,
};
/// Three slides: one with no shape tree, one holding only a table, one normal.
pub const PPTX_NO_SHAPE_TREE: Document = Document {
    name: "no-shape-tree.pptx",
    build: build::pptx_no_shape_tree,
};
/// Two slides whose first holds notes without a body placeholder.
pub const PPTX_NOTES_NO_BODY: Document = Document {
    name: "notes-no-body.pptx",
    build: build::pptx_notes_no_body,
};
/// Two slides whose first is stored at `ppt/slides2/slide1.xml`.
pub const PPTX_SLIDE_OUTSIDE: Document = Document {
    name: "slide-outside.pptx",
    build: build::pptx_slide_outside,
};
/// Three slide entries whose middle one names a part the package does not hold.
pub const PPTX_BROKEN_SLOT: Document = Document {
    name: "broken-slot.pptx",
    build: build::pptx_broken_slot,
};
/// Two slides a presentation names through its relationships, and no slide list at all.
pub const PPTX_NO_SLIDE_LIST: Document = Document {
    name: "no-slide-list.pptx",
    build: build::pptx_no_slide_list,
};
/// Two slides beside two notes masters, the second the one the presentation declares.
pub const PPTX_TWO_NOTES_MASTERS: Document = Document {
    name: "two-notes-masters.pptx",
    build: build::pptx_two_notes_masters,
};
/// Two slides whose first holds speaker notes of two paragraphs.
pub const PPTX_NOTES_TWO: Document = Document {
    name: "notes-two.pptx",
    build: build::pptx_notes_two,
};

/// A Word sample with a placeholder in every part family a fill renders and in three it does not.
pub const FILL_PARTS_DOCX: Document = Document {
    name: "fill-parts.docx",
    build: build::docx_fill_parts,
};

/// A Word sample with one paragraph per tag kind a fill reads.
pub const FILL_TAGS_DOCX: Document = Document {
    name: "fill-tags.docx",
    build: build::docx_fill_tags,
};

/// A Word sample of the five section shapes a fill treats differently.
pub const FILL_SECTIONS_DOCX: Document = Document {
    name: "fill-sections.docx",
    build: build::docx_fill_sections,
};

/// A Word sample whose table row is a section's body: a header row, the repeat row, and a total row
/// after it.
pub const FILL_ROWS_DOCX: Document = Document {
    name: "fill-rows.docx",
    build: build::docx_fill_rows,
};

/// A Word sample whose sections nest: an order repeats, and inside it the order's lines repeat with a
/// name read from the root.
pub const FILL_NESTED_DOCX: Document = Document {
    name: "fill-nested.docx",
    build: build::docx_fill_nested,
};

/// A Word sample with a section over a list and the template's own marker for the empty case.
pub const FILL_LIST_DOCX: Document = Document {
    name: "fill-list.docx",
    build: build::docx_fill_list,
};

/// A Word sample whose repeating paragraph carries its own section break, followed by a continuous
/// section the copies after the first declare themselves to be.
pub const FILL_REPEATED_SECTION_DOCX: Document = Document {
    name: "fill-repeated-section.docx",
    build: build::docx_fill_repeated_section,
};

/// A Word package whose two main-type parts carry sections of different kinds.
pub const FILL_TWO_MAIN_SECTIONS_DOCX: Document = Document {
    name: "fill-two-main-sections.docx",
    build: build::docx_fill_two_main_sections,
};

/// A Word sample whose header, footer, footnotes and comments state section tags while only the
/// body states a break.
pub const FILL_SECTION_OUTSIDE_BODY_DOCX: Document = Document {
    name: "fill-section-outside-body.docx",
    build: build::docx_fill_section_outside_body,
};

/// A Word sample whose body, header and footer each state their own next-page section.
pub const FILL_OWN_SECTIONS_DOCX: Document = Document {
    name: "fill-own-sections.docx",
    build: build::docx_fill_own_sections,
};

/// A Word sample whose section declares the next-page break inside the paragraph that opens it.
pub const FILL_NEXT_PAGE_DOCX: Document = Document {
    name: "fill-next-page.docx",
    build: build::docx_fill_next_page,
};

/// A Word sample whose five tags no value answers for.
pub const FILL_MISSING_DOCX: Document = Document {
    name: "fill-missing.docx",
    build: build::docx_fill_missing_shapes,
};

/// A Word sample holding no placeholder at all.
pub const FILL_PLAIN_DOCX: Document = Document {
    name: "fill-plain.docx",
    build: build::docx_fill_plain,
};

/// A Word sample whose one tag is `{.}` at the root.
pub const FILL_DOT_DOCX: Document = Document {
    name: "fill-dot.docx",
    build: build::docx_fill_dot,
};

/// A Word sample whose two tables are the shapes a fill repairs.
pub const FILL_TABLES_DOCX: Document = Document {
    name: "fill-tables.docx",
    build: build::docx_fill_tables,
};

/// A macro-enabled Word sample, named as a macro-enabled document.
pub const FILL_MACRO_DOCM: Document = Document {
    name: "fill-macro.docm",
    build: build::docx_fill_macro,
};

/// A Word sample whose body part is declared as a template's main type.
pub const FILL_TEMPLATE_DOCX: Document = Document {
    name: "fill-template.docx",
    build: build::docx_fill_template_style,
};

/// A Word sample carrying a signature part beside its placeholder.
pub const FILL_SIGNED_DOCX: Document = Document {
    name: "fill-signed.docx",
    build: build::docx_fill_signed,
};

/// A Word sample whose main type is declared on a part the package does not hold.
pub const FILL_NO_MAIN_DOCX: Document = Document {
    name: "fill-no-main.docx",
    build: build::docx_fill_without_main_type,
};

/// A Word sample whose content types declare a header part and no main type.
pub const FILL_HEADER_ONLY_DOCX: Document = Document {
    name: "fill-header-only.docx",
    build: build::docx_fill_header_only,
};

/// A file named as a Word document whose bytes are not a ZIP.
pub const FILL_UNREADABLE_DOCX: Document = Document {
    name: "fill-unreadable.docx",
    build: build::docx_fill_unreadable,
};

/// A ZIP archive holding one text part and no part of any document family.
pub const FILL_ARCHIVE_DOCX: Document = Document {
    name: "fill-archive.docx",
    build: build::docx_fill_plain_archive,
};

/// A Word sample whose one tag is never closed.
pub const FILL_UNCLOSED_DOCX: Document = Document {
    name: "fill-unclosed.docx",
    build: build::docx_fill_unclosed,
};

/// A Word sample whose one tag is opened twice.
pub const FILL_DUPLICATE_OPEN_DOCX: Document = Document {
    name: "fill-duplicate-open.docx",
    build: build::docx_fill_duplicate_open,
};

/// A Word sample whose one tag is closed twice.
pub const FILL_DUPLICATE_CLOSE_DOCX: Document = Document {
    name: "fill-duplicate-close.docx",
    build: build::docx_fill_duplicate_close,
};

/// A Word sample whose one tag is closed and never opened.
pub const FILL_UNOPENED_DOCX: Document = Document {
    name: "fill-unopened.docx",
    build: build::docx_fill_unopened,
};

/// A Word sample whose section is opened and never closed.
pub const FILL_UNCLOSED_LOOP_DOCX: Document = Document {
    name: "fill-unclosed-loop.docx",
    build: build::docx_fill_unclosed_loop,
};

/// A Word sample whose section is closed and never opened.
pub const FILL_UNOPENED_LOOP_DOCX: Document = Document {
    name: "fill-unopened-loop.docx",
    build: build::docx_fill_unopened_loop,
};

/// A Word sample whose section is opened under one name and closed under another.
pub const FILL_MISMATCH_CLOSE_DOCX: Document = Document {
    name: "fill-mismatch-close.docx",
    build: build::docx_fill_mismatch_close,
};

/// A Word sample whose section is opened in a table cell and closed after the table.
pub const FILL_LOOP_POSITION_DOCX: Document = Document {
    name: "fill-loop-position.docx",
    build: build::docx_fill_loop_position,
};

/// A Word sample whose raw tag shares its paragraph with text.
pub const FILL_RAW_TEXT_DOCX: Document = Document {
    name: "fill-raw-text.docx",
    build: build::docx_fill_raw_with_text,
};

/// A Word sample whose raw tag is alone in its paragraph.
pub const FILL_RAW_VALUE_DOCX: Document = Document {
    name: "fill-raw-value.docx",
    build: build::docx_fill_raw_value,
};

/// A Word sample whose one placeholder a case answers with a corrupt value.
pub const FILL_CORRUPT_DOCX: Document = Document {
    name: "fill-corrupt.docx",
    build: build::docx_fill_corrupt,
};

/// A Word sample whose one paragraph changes the delimiters halfway through.
pub const FILL_DELIMITER_DOCX: Document = Document {
    name: "fill-delimiter.docx",
    build: build::docx_fill_delimiter,
};

/// A Word sample whose one paragraph holds two placeholders a case answers with corrupt values.
pub const FILL_MULTI_ERROR_DOCX: Document = Document {
    name: "fill-multi-error.docx",
    build: build::docx_fill_multi_error,
};

/// A Word sample whose one paragraph holds a delimiter tag that names no delimiters.
pub const FILL_BAD_DELIMITERS_DOCX: Document = Document {
    name: "fill-bad-delimiters.docx",
    build: build::docx_fill_bad_delimiters,
};

/// A Word sample whose one paragraph is not well-formed XML.
pub const FILL_INVALID_XML_DOCX: Document = Document {
    name: "fill-invalid-xml.docx",
    build: build::docx_fill_invalid_xml,
};

/// A Word sample whose one paragraph closes its elements in the wrong order.
pub const FILL_MALFORMED_XML_DOCX: Document = Document {
    name: "fill-malformed-xml.docx",
    build: build::docx_fill_malformed_xml,
};

/// A Word sample whose settings part renders a corrupt value while its main part fails to compile.
pub const FILL_COMPILE_BEFORE_RENDER_DOCX: Document = Document {
    name: "fill-compile-before-render.docx",
    build: build::docx_fill_compile_before_render,
};

/// A Word sample whose body holds a raw tag outside any paragraph.
pub const FILL_RAW_NOT_IN_PARAGRAPH_DOCX: Document = Document {
    name: "fill-raw-not-in-paragraph.docx",
    build: build::docx_fill_raw_outside_paragraph,
};

/// A Word sample whose settings part fails to pair while its main part throws in the lexer.
pub const FILL_THROWN_BEFORE_POSTPARSE_DOCX: Document = Document {
    name: "fill-thrown-before-postparse.docx",
    build: build::docx_fill_thrown_before_postparse,
};

/// A Word sample whose one paragraph holds two raw tags.
pub const FILL_RAW_TWO_IN_PARAGRAPH_DOCX: Document = Document {
    name: "fill-raw-two-in-paragraph.docx",
    build: build::docx_fill_raw_two_in_paragraph,
};

/// A Word sample whose two raw tags sit outside any paragraph.
pub const FILL_RAW_TWO_OUTSIDE_DOCX: Document = Document {
    name: "fill-raw-two-outside.docx",
    build: build::docx_fill_raw_two_outside,
};

/// A Word sample holding a raw tag and a section naming a close that does not match it.
pub const FILL_RAW_AND_SECTION_DOCX: Document = Document {
    name: "fill-raw-and-section.docx",
    build: build::docx_fill_raw_and_section,
};

/// A Word sample whose section expands to a table row the sample does not hold.
pub const FILL_TAG_NOT_FOUND_DOCX: Document = Document {
    name: "fill-tag-not-found.docx",
    build: build::docx_fill_tag_not_found,
};

/// A Word sample whose two top-level sections expand to overlapping rows.
pub const FILL_UNBALANCED_LOOPS_DOCX: Document = Document {
    name: "fill-unbalanced-loops.docx",
    build: build::docx_fill_unbalanced_loops,
};

/// A Word sample whose change tag names delimiters one of which is a prefix of the other.
pub const FILL_PREFIX_DELIMITERS_DOCX: Document = Document {
    name: "fill-prefix-delimiters.docx",
    build: build::docx_fill_prefix_delimiters,
};

/// A Word sample whose unterminated change is followed by a tag the new delimiters leave open.
pub const FILL_UNTERMINATED_UNCLOSED_DOCX: Document = Document {
    name: "fill-unterminated-unclosed.docx",
    build: build::docx_fill_unterminated_unclosed,
};

/// A Word sample whose unterminated change is followed by a tag the new delimiters close unopened.
pub const FILL_UNTERMINATED_UNOPENED_DOCX: Document = Document {
    name: "fill-unterminated-unopened.docx",
    build: build::docx_fill_unterminated_unopened,
};

/// A Word sample declaring two main-type parts.
pub const FILL_TWO_MAIN_PARTS_DOCX: Document = Document {
    name: "fill-two-main-parts.docx",
    build: build::docx_fill_two_main_parts,
};

/// A Word sample whose paragraph holds an unterminated delimiter-change tag.
pub const FILL_UNTERMINATED_DELIMITER_DOCX: Document = Document {
    name: "fill-unterminated-delimiter.docx",
    build: build::docx_fill_unterminated_delimiter,
};

/// A Word sample whose unterminated delimiter change is followed by text in the delimiters it
/// names.
pub const FILL_UNTERMINATED_DELIMITER_THEN_TAG_DOCX: Document = Document {
    name: "fill-unterminated-delimiter-then-tag.docx",
    build: build::docx_fill_unterminated_delimiter_then_tag,
};

/// A Word sample whose tag before an unterminated delimiter change is still filled.
pub const FILL_UNTERMINATED_AFTER_TAG_DOCX: Document = Document {
    name: "fill-unterminated-after-tag.docx",
    build: build::docx_fill_unterminated_after_tag,
};

/// A Word sample addressing an array's or a string's own members.
pub const FILL_SCOPE_DOCX: Document = Document {
    name: "fill-scope.docx",
    build: build::docx_fill_scope,
};

/// A ZIP archive holding no entry at all.
pub const FILL_EMPTY_ZIP: Document = Document {
    name: "fill-empty.zip",
    build: build::fill_empty_zip,
};

/// A real presentation package under a `.docx` name.
pub const DECK_AS_DOCX: Document = Document {
    name: "deck-as-docx.docx",
    build: build::pptx_deck_named_docx,
};

/// A real Word package under a `.pptx` name.
pub const WORD_AS_PPTX: Document = Document {
    name: "word-as-pptx.pptx",
    build: build::docx_package_named_pptx,
};

/// A deck whose one slide carries the tag kinds a presentation reads.
pub const FILL_TAGS_PPTX: Document = Document {
    name: "fill-tags.pptx",
    build: build::pptx_fill_tags,
};

/// A deck whose one slide draws a table with a header row, a row the fill repeats and a total row
/// after it.
pub const FILL_TABLE_PPTX: Document = Document {
    name: "fill-table.pptx",
    build: build::pptx_fill_table,
};

/// A deck like [`FILL_TABLE_PPTX`] whose repeated body spans two rows: each item renders two rows,
/// and the two rows' ids are a gap apart, so numbering by the body's row count would let a later
/// copy's row land on an earlier one's.
pub const FILL_TWO_ROW_TABLE_PPTX: Document = Document {
    name: "fill-two-row-table.pptx",
    build: build::pptx_fill_two_row_table,
};

/// A deck whose first slide has speaker notes and whose package holds a `customXml` item.
pub const FILL_NOTES_PPTX: Document = Document {
    name: "fill-notes.pptx",
    build: build::pptx_fill_notes,
};

/// A macro-enabled deck, named as a macro-enabled presentation.
pub const FILL_MACRO_PPTM: Document = Document {
    name: "fill-macro.pptm",
    build: build::pptx_fill_macro,
};

/// A deck whose content types declare a slide part and no presentation main type.
pub const FILL_SLIDE_ONLY_PPTX: Document = Document {
    name: "fill-slide-only.pptx",
    build: build::pptx_fill_slide_only,
};

/// A workbook whose strings live in the shared table, and whose cells hold every shape a workbook
/// fill tells apart.
pub const FILL_STRINGS_XLSX: Document = Document {
    name: "fill-strings.xlsx",
    build: build::xlsx_fill_strings,
};

/// A workbook whose one worksheet part is not named `sheet<digits>.xml`.
pub const FILL_ODD_SHEETS_XLSX: Document = Document {
    name: "fill-odd.xlsx",
    build: build::xlsx_fill_odd_sheets,
};

/// A workbook whose one cell holds `{.}`, the whole value map where one value is expected.
pub const FILL_DOT_XLSX: Document = Document {
    name: "fill-dot.xlsx",
    build: build::xlsx_fill_dot,
};

/// A two-sheet workbook whose archive holds the second sheet first.
pub const FILL_ORDER_XLSX: Document = Document {
    name: "fill-order.xlsx",
    build: build::xlsx_fill_order,
};

/// A workbook whose archive holds two records for one worksheet part.
pub const FILL_DUPLICATE_XLSX: Document = Document {
    name: "fill-duplicate.xlsx",
    build: build::xlsx_fill_duplicate,
};

/// A workbook with no `[Content_Types].xml` part.
pub const FILL_NO_CONTENT_TYPES_XLSX: Document = Document {
    name: "fill-no-content-types.xlsx",
    build: build::xlsx_fill_no_content_types,
};

/// A workbook whose two cells name the indexes of an array or string value map.
pub const FILL_NUMBERED_XLSX: Document = Document {
    name: "fill-numbered.xlsx",
    build: build::xlsx_fill_numbered,
};

/// A workbook whose second row states a row number no `u32` holds, followed by a row that states
/// none.
pub const FILL_TOP_ROW_XLSX: Document = Document {
    name: "fill-top-row.xlsx",
    build: build::xlsx_fill_top_row,
};

/// A workbook whose one cell is a whole-cell placeholder for a number.
pub const FILL_NUMBER_XLSX: Document = Document {
    name: "fill-number.xlsx",
    build: build::xlsx_fill_number,
};

/// A workbook whose sheet holds a formula beside the placeholders it reads: the fill writes the
/// number and the refresh computes the formula's cache from it.
pub const FILL_FORMULA_XLSX: Document = Document {
    name: "fill-formula.xlsx",
    build: build::xlsx_fill_formula,
};

/// A macro-enabled workbook, named as a macro-enabled workbook.
pub const FILL_MACRO_XLSX: Document = Document {
    name: "fill-macro.xlsm",
    build: build::xlsx_fill_macro,
};

/// The macro-enabled workbook under an ordinary `.xlsx` name: the content types are the package's,
/// the name is the caller's, and the fill reads neither as the family.
pub const FILL_MACRO_PLAIN_XLSX: Document = Document {
    name: "fill-macro-plain.xlsx",
    build: build::xlsx_fill_macro,
};

/// A workbook carrying a signature part beside its placeholder.
pub const FILL_SIGNED_XLSX: Document = Document {
    name: "fill-signed.xlsx",
    build: build::xlsx_fill_signed,
};

/// A workbook whose main part is declared as a template's type under a workbook's name.
pub const FILL_TEMPLATE_TYPE_XLSX: Document = Document {
    name: "fill-template.xlsx",
    build: build::xlsx_fill_template_type,
};

/// A real Word package under a `.xlsx` name.
pub const FILL_WORD_AS_XLSX: Document = Document {
    name: "fill-word.xlsx",
    build: build::docx_template,
};

/// A file named as a workbook whose bytes are not a ZIP.
pub const FILL_UNREADABLE_XLSX: Document = Document {
    name: "fill-unreadable.xlsx",
    build: build::docx_fill_unreadable,
};

/// A workbook holding no placeholder at all.
pub const FILL_ZERO_XLSX: Document = Document {
    name: "fill-zero.xlsx",
    build: build::xlsx_basic,
};

/// The PDF: two A4 pages, each drawing its own line.
pub const BASIC_PDF: Document = Document {
    name: "basic.pdf",
    build: build::pdf_basic,
};

/// The PDF whose page tree names one page object twice.
pub const REPEATED_PAGE_PDF: Document = Document {
    name: "repeated-page.pdf",
    build: build::pdf_repeated_page,
};

/// [`REPEATED_PAGE_PDF`] with its box on the page tree and an annotation on the page.
pub const REPEATED_PAGE_ANNOTATED_PDF: Document = Document {
    name: "repeated-page-annotated.pdf",
    build: build::pdf_repeated_page_annotated,
};

/// The basic PDF under the two names a merge names its inputs.
pub const MERGE_A_PDF: Document = Document {
    name: "a.pdf",
    build: build::pdf_basic,
};
pub const MERGE_B_PDF: Document = Document {
    name: "b.pdf",
    build: build::pdf_basic,
};

/// Two A4 pages whose index offsets are all shifted.
pub const DAMAGED_SHIFTED_PDF: Document = Document {
    name: "damaged-shifted.pdf",
    build: build::pdf_damaged_shifted,
};

/// The same pages with no index at all.
pub const DAMAGED_NO_INDEX_PDF: Document = Document {
    name: "damaged-no-index.pdf",
    build: build::pdf_damaged_no_index,
};

/// The same pages with `startxref` naming zero.
pub const DAMAGED_POINTER_PDF: Document = Document {
    name: "damaged-pointer.pdf",
    build: build::pdf_damaged_pointer,
};

/// The same pages rooted at a font rather than a catalog.
pub const DAMAGED_ROOT_PDF: Document = Document {
    name: "damaged-root.pdf",
    build: build::pdf_damaged_root,
};

/// Two A4 pages whose trailer names the first of two catalogs, the second naming a page of its own.
pub const TWO_CATALOGS_PDF: Document = Document {
    name: "two-catalogs.pdf",
    build: build::pdf_two_catalogs,
};

/// The same pages saved again, the index still naming the first definition of a page's content.
pub const DAMAGED_INCREMENTAL_PDF: Document = Document {
    name: "damaged-incremental.pdf",
    build: build::pdf_damaged_incremental,
};

/// The same pages, the first content stream's length ten bytes short.
pub const DAMAGED_LENGTH_SHORT_PDF: Document = Document {
    name: "damaged-length-short.pdf",
    build: build::pdf_damaged_length_short,
};

/// The same pages, the first content stream's length far too long.
pub const DAMAGED_LENGTH_LONG_PDF: Document = Document {
    name: "damaged-length-long.pdf",
    build: build::pdf_damaged_length_long,
};

/// The same pages, the first content stream stating no length.
pub const DAMAGED_LENGTH_ABSENT_PDF: Document = Document {
    name: "damaged-length-absent.pdf",
    build: build::pdf_damaged_length_absent,
};

/// One page drawing twelve lines from twelve streams, each length far too long.
pub const DAMAGED_LENGTH_LONG_MANY_PDF: Document = Document {
    name: "damaged-length-long-many.pdf",
    build: build::pdf_damaged_length_long_many,
};

/// A modern file: objects in an object stream, index a cross-reference stream.
pub const OBJECT_STREAM_PDF: Document = Document {
    name: "object-stream.pdf",
    build: build::pdf_object_stream_stated,
};

/// The same modern file with `startxref` naming zero.
pub const DAMAGED_OBJECT_STREAM_PDF: Document = Document {
    name: "damaged-object-stream.pdf",
    build: build::pdf_damaged_object_stream,
};

/// The same modern file with no index stream.
pub const DAMAGED_INDEX_STREAM_PDF: Document = Document {
    name: "damaged-index-stream.pdf",
    build: build::pdf_damaged_index_stream,
};

/// The same modern file whose container states a length that is not its own.
pub const DAMAGED_OBJECT_STREAM_LENGTH_PDF: Document = Document {
    name: "damaged-object-stream-length.pdf",
    build: build::pdf_damaged_object_stream_length,
};

/// The same modern file whose container is ASCII-hex encoded.
pub const OBJECT_STREAM_ASCII_HEX_PDF: Document = Document {
    name: "object-stream-ascii-hex.pdf",
    build: build::pdf_object_stream_ascii_hex,
};

/// A two-page file whose container states `RunLengthDecode` data that stops two bytes before its own
/// end marker: pdf-lib decodes the runs it holds and edits the file.
pub const OBJECT_STREAM_TRUNCATED_RUN_LENGTH_PDF: Document = Document {
    name: "object-stream-truncated-run-length.pdf",
    build: build::pdf_object_stream_truncated_run_length,
};

/// The same file whose Flate data stops four bytes before its own end, the checksum neither side
/// reads, so the container decodes whole.
pub const OBJECT_STREAM_TRUNCATED_FLATE_PDF: Document = Document {
    name: "object-stream-truncated-flate.pdf",
    build: build::pdf_object_stream_truncated_flate,
};

/// The same modern file whose container decodes to far more than the file holds.
pub const OBJECT_STREAM_INFLATED_PDF: Document = Document {
    name: "object-stream-inflated.pdf",
    build: build::pdf_object_stream_inflated,
};

/// The same modern file whose container states `LZWDecode`, with a table that grows a code early.
pub const OBJECT_STREAM_LZW_PDF: Document = Document {
    name: "object-stream-lzw.pdf",
    build: build::pdf_object_stream_lzw,
};

/// The same file whose container states a `/Predictor` pdf-lib never applies, so the objects
/// the container holds are read from the bytes the filter states.
pub const OBJECT_STREAM_LZW_PREDICTOR_PDF: Document = Document {
    name: "object-stream-lzw-predictor.pdf",
    build: build::pdf_object_stream_lzw_predictor,
};

/// Two A4 pages carrying an encryption dictionary, with a shifted index.
pub const DAMAGED_ENCRYPTED_PDF: Document = Document {
    name: "damaged-encrypted.pdf",
    build: build::pdf_damaged_encrypted,
};

/// A PDF cut inside its body.
pub const DAMAGED_BODY_PDF: Document = Document {
    name: "damaged-body.pdf",
    build: build::pdf_damaged_body,
};

/// Two A4 pages whose font object states a body that does not parse.
pub const BODY_UNPARSABLE_PDF: Document = Document {
    name: "body-unparsable.pdf",
    build: build::pdf_body_unparsable,
};

/// Two A4 pages, the first naming a font object the file does not hold.
pub const DANGLING_REFERENCE_PDF: Document = Document {
    name: "dangling-reference.pdf",
    build: build::pdf_dangling_reference,
};

/// Two A4 pages, the last of which states a body that does not parse.
pub const PAGE_UNPARSABLE_PDF: Document = Document {
    name: "page-unparsable.pdf",
    build: build::pdf_page_unparsable,
};

/// Two A4 pages, the last of which states a value nested past the depth the scan builds.
pub const PAGE_PAST_THE_DEPTH_PDF: Document = Document {
    name: "page-past-the-depth.pdf",
    build: build::pdf_page_past_the_depth,
};

/// One A4 page whose `/Contents` is a dictionary.
pub const CONTENTS_DICTIONARY_PDF: Document = Document {
    name: "contents-dictionary.pdf",
    build: build::pdf_contents_dictionary,
};

/// One A4 page whose `/Contents` names the page itself.
pub const CONTENTS_SELF_PDF: Document = Document {
    name: "contents-self.pdf",
    build: build::pdf_contents_self,
};

/// One A4 page whose page tree names its inner `/Pages` node twice, so the page is reached twice.
pub const PAGE_TREE_NAMED_TWICE_PDF: Document = Document {
    name: "page-tree-named-twice.pdf",
    build: build::pdf_page_tree_named_twice,
};

/// A file whose page tree names itself: pdf-lib's walk recurses until its stack overflows, and
/// both sides refuse the file.
pub const PAGE_TREE_NAMES_ITSELF_PDF: Document = Document {
    name: "page-tree-names-itself.pdf",
    build: build::pdf_page_tree_names_itself,
};

/// Two A4 pages whose page-tree root states no `/Type /Pages`: no page tree to pdf-lib, so both
/// sides refuse.
pub const PAGE_TREE_ROOT_WITHOUT_TYPE_PDF: Document = Document {
    name: "page-tree-root-without-type.pdf",
    build: build::pdf_page_tree_root_without_type,
};

/// Two A4 pages whose catalog states no `/Type`: no catalog to pdf-lib, so both sides refuse.
pub const CATALOG_WITHOUT_TYPE_PDF: Document = Document {
    name: "catalog-without-type.pdf",
    build: build::pdf_catalog_without_type,
};

/// One A4 page whose page tree names the page dictionary itself rather than a reference to it.
pub const PAGE_DICTIONARY_INLINE_PDF: Document = Document {
    name: "page-dictionary-inline.pdf",
    build: build::pdf_page_dictionary_inline,
};

/// One A4 page whose page object is stated at generation 65536, and named the same way.
pub const GENERATION_OUT_OF_RANGE_PDF: Document = Document {
    name: "generation-out-of-range.pdf",
    build: build::pdf_generation_out_of_range,
};

/// The two-page file whose container decodes to eighty mebibytes: far more than the file holds, which
/// is the decode cost the ceiling bounds, though the ceiling itself is past what a case can record.
pub const OBJECT_STREAM_DECODING_EIGHTY_MIB_PDF: Document = Document {
    name: "object-stream-decoding-eighty-mib.pdf",
    build: build::pdf_object_stream_decoding_eighty_mib,
};

/// The two-page file with an object numbered 1 000 001.
pub const OBJECT_NUMBERED_PAST_A_MILLION_PDF: Document = Document {
    name: "object-numbered-past-a-million.pdf",
    build: build::pdf_object_numbered_past_a_million,
};

/// The one-page file whose page tree is a chain of two hundred nodes.
pub const PAGE_TREE_DEEP_PDF: Document = Document {
    name: "page-tree-deep.pdf",
    build: build::pdf_page_tree_deep,
};

/// The one-page file whose page tree is a chain of thousands of nodes: a stack overflow for the
/// pdf-lib's recursive walk; the engine walks it and delivers its page, text and picture alike.
pub const PAGE_TREE_NESTED_THOUSANDS_PDF: Document = Document {
    name: "page-tree-nested-thousands.pdf",
    build: build::pdf_page_tree_nested_thousands,
};

/// The one-page file whose page dictionary holds a value nested past the structure reader's bound:
/// the reader declines the page, and the reading says its pages could not be read.
pub const PAGE_OBJECT_NESTED_PAST_THE_BOUND_PDF: Document = Document {
    name: "page-object-nested-past-the-bound.pdf",
    build: build::pdf_page_object_nested_past_the_bound,
};

/// The three-page file whose middle page nests past the structure reader's bound: the reader
/// declines it, so the text pass numbers the page after it one lower than the tree does.
pub const PAGE_TREE_WITH_A_DECLINED_PAGE_BETWEEN_PDF: Document = Document {
    name: "page-tree-with-a-declined-page-between.pdf",
    build: build::pdf_page_tree_with_a_declined_page_between,
};

/// One delivered page and two the reader declines: both declined pages are reported.
pub const PAGE_TREE_DECLINING_MORE_PAGES_THAN_IT_DELIVERS_PDF: Document = Document {
    name: "page-tree-declining-more-pages-than-it-delivers.pdf",
    build: build::pdf_page_tree_declining_more_pages_than_it_delivers,
};

/// The two-page file whose tree names one node a hundred times and states a million pages under it:
/// the not-shown report is bounded by the pages the file delivers, not by the stated count.
pub const PAGE_TREE_WITH_A_HOSTILE_COUNT_PDF: Document = Document {
    name: "page-tree-with-a-hostile-count.pdf",
    build: build::pdf_page_tree_with_a_hostile_count,
};

/// The one-page file whose picture is defined on the page's ancestor node: the page's own resources
/// name only its font, so the picture is delivered only by carrying the inheritance.
pub const INHERITED_IMAGE_PDF: Document = Document {
    name: "inherited-image.pdf",
    build: build::pdf_page_with_inherited_image,
};

/// The one-page file whose page tree names the page twice, with text long enough that no raster is
/// needed: the reading keeps both namings' text and reports the second as not shown.
pub const PAGE_NAMED_TWICE_PDF: Document = Document {
    name: "page-named-twice.pdf",
    build: build::pdf_page_named_twice_with_text,
};

/// The one-page file whose page tree names the page twice, with text too short to be usable: both
/// namings need a raster, and the second is reported as not shown rather than silently dropped.
pub const PAGE_NAMED_TWICE_WITH_A_RASTER_PDF: Document = Document {
    name: "page-named-twice-with-a-raster.pdf",
    build: build::pdf_page_named_twice_with_a_raster,
};

/// Two pages, the first stated inline in `/Kids`: the text pass knows only the referenced page, so
/// the two page lists cannot be paired and the reading says so rather than pairing by position.
pub const PAGE_DICTIONARY_INLINE_BESIDE_A_REFERENCE_PDF: Document = Document {
    name: "page-dictionary-inline-beside-a-reference.pdf",
    build: build::pdf_page_dictionary_inline_beside_a_reference,
};

/// Two pages, both stated inline under one `/Pages` node: their dictionaries carry that node's object
/// number, so the two are claimed in order and neither is reported as not delivered.
pub const PAGE_TREE_WITH_TWO_INLINE_PAGES_PDF: Document = Document {
    name: "page-tree-with-two-inline-pages.pdf",
    build: build::pdf_page_tree_with_two_inline_pages,
};

/// One readable page and a `/Kids` entry naming an object the file does not hold: nothing is
/// delivered for the second naming, so it is reported as a page not shown.
pub const PAGE_TREE_WITH_A_DANGLING_KID_PDF: Document = Document {
    name: "page-tree-with-a-dangling-kid.pdf",
    build: build::pdf_page_tree_with_a_dangling_kid,
};

/// One readable page and a `/Kids` entry naming an object that is not a dictionary: it is not a
/// page, so nothing is reported as not shown.
pub const PAGE_TREE_WITH_A_KID_THAT_IS_NOT_A_DICTIONARY_PDF: Document = Document {
    name: "page-tree-with-a-kid-that-is-not-a-dictionary.pdf",
    build: build::pdf_page_tree_with_a_kid_that_is_not_a_dictionary,
};

/// The two-page file with an object nested well past the depth the scan builds, and past where the
/// pdf-lib's own parser gives up, so both sides carry it however the stack is set.
pub const OBJECT_NESTED_PAST_THE_BOUND_PDF: Document = Document {
    name: "object-nested-past-the-bound.pdf",
    build: build::pdf_object_nested_past_the_bound,
};

/// The one-page file whose object stream states every entry at the same offset.
pub const OBJECT_STREAM_ONE_OFFSET_PDF: Document = Document {
    name: "object-stream-one-offset.pdf",
    build: build::pdf_object_stream_one_offset,
};

/// The one-page file whose page tree states `/Kids` as a reference that names a reference.
pub const PAGE_TREE_KIDS_BY_REFERENCE_PDF: Document = Document {
    name: "page-tree-kids-by-reference.pdf",
    build: build::pdf_page_tree_kids_by_reference,
};

/// The one-page file whose catalog states `/Pages` as a reference that names a reference.
pub const PAGE_TREE_ROOT_BY_REFERENCE_PDF: Document = Document {
    name: "page-tree-root-by-reference.pdf",
    build: build::pdf_page_tree_root_by_reference,
};

/// The one-page file whose `/MediaBox` is stated as a reference that names a reference.
pub const MEDIA_BOX_BY_REFERENCE_PDF: Document = Document {
    name: "media-box-by-reference.pdf",
    build: build::pdf_media_box_by_reference,
};

/// A PDF whose first cross-reference entry is not a number.
pub const DAMAGED_INDEX_SYNTAX_PDF: Document = Document {
    name: "damaged-index-syntax.pdf",
    build: build::pdf_damaged_index_syntax,
};

/// A third distinct document a merge names, so the order its pages arrive in is judged.
pub const MERGE_C_PDF: Document = Document {
    name: "c.pdf",
    build: build::pdf_third,
};

/// One A4 page whose rotation is stated on the page tree, not on the page.
pub const ROTATED_PDF: Document = Document {
    name: "rotated.pdf",
    build: build::pdf_rotated_page,
};

/// Two A4 pages carrying every document-level structure a merge must drop and an edit must keep.
pub const RICH_PDF: Document = Document {
    name: "rich.pdf",
    build: build::pdf_rich,
};

/// One A4 page whose annotation states no rectangle.
pub const NO_GEOMETRY_PDF: Document = Document {
    name: "no-geometry.pdf",
    build: build::pdf_no_geometry,
};

/// One A4 page drawing a line and painting the sample picture.
pub const PICTURE_PDF: Document = Document {
    name: "picture.pdf",
    build: build::pdf_with_image,
};

/// One A4 page with an AcroForm holding one field of each kind.
pub const FORM_PDF: Document = Document {
    name: "form.pdf",
    build: build::pdf_form,
};

/// One A4 page whose AcroForm holds a text field and also names an XFA entry.
pub const HYBRID_FORM_PDF: Document = Document {
    name: "hybrid-form.pdf",
    build: build::pdf_hybrid_form,
};

/// One A4 page whose AcroForm holds a text field; the form itself is written in the catalog rather
/// than as an object of its own.
pub const HYBRID_DIRECT_FORM_PDF: Document = Document {
    name: "hybrid-direct-form.pdf",
    build: build::pdf_hybrid_direct_form,
};

/// One A4 page with an option list and a text field: the option-list refusal's input.
pub const OPTION_FORM_PDF: Document = Document {
    name: "option-form.pdf",
    build: build::pdf_option_form,
};

/// One A4 page whose option list offers no choice at all: the no-choice refusal's input.
pub const EMPTY_CHOICE_FORM_PDF: Document = Document {
    name: "empty-choice-form.pdf",
    build: build::pdf_empty_choice_form,
};

/// One A4 page whose option list states `[value, display]` pairs: the appearance lists each pair's
/// display name rather than its value.
pub const PAIRED_OPTIONS_FORM_PDF: Document = Document {
    name: "paired-options-form.pdf",
    build: build::pdf_paired_options_form,
};

/// One A4 page whose option list states a three-entry pair with a number where the display name
/// goes: reading the options is pdf-lib's own failure.
pub const BROKEN_PAIR_OPTIONS_FORM_PDF: Document = Document {
    name: "broken-pair-options-form.pdf",
    build: build::pdf_broken_pair_options_form,
};

/// One A4 page whose radio group states `[value, display]` pairs: its export values are none, so a
/// fill has no option to select.
pub const PAIRED_RADIO_FORM_PDF: Document = Document {
    name: "paired-radio-form.pdf",
    build: build::pdf_paired_radio_form,
};

/// One A4 page whose text widget states no rectangle: filling it is pdf-lib's own failure.
pub const RECTLESS_FORM_PDF: Document = Document {
    name: "rectless-form.pdf",
    build: build::pdf_rectless_form,
};

/// One A4 page whose button states no rectangle and no appearance: setting it is pdf-lib's own
/// failure, because the appearance provider reads the rectangle first.
pub const RECTLESS_BUTTON_FORM_PDF: Document = Document {
    name: "rectless-button-form.pdf",
    build: build::pdf_rectless_button_form,
};

/// One A4 page whose button states no rectangle but does carry an appearance: only flattening the
/// form reaches pdf-lib's own rectangle read, which fails.
pub const RECTLESS_FLAT_FORM_PDF: Document = Document {
    name: "rectless-flat-form.pdf",
    build: build::pdf_rectless_flat_form,
};

/// One A4 page carrying a signature field and a text field: a signature's appearance is never
/// regenerated, so flattening the form is a runtime failure.
pub const SIGNATURE_FORM_PDF: Document = Document {
    name: "signature-form.pdf",
    build: build::pdf_signature_form,
};

/// One A4 page whose annotation list carries a field's own dictionary beside the widget it owns:
/// flattening removes both references.
pub const LISTED_FIELD_FORM_PDF: Document = Document {
    name: "listed-field-form.pdf",
    build: build::pdf_listed_field_form,
};

/// One A4 page carrying a text widget whose `/P` names an object that is not a page: a flatten
/// reaches the page whose annotations list the widget.
pub const MISPLACED_FORM_PDF: Document = Document {
    name: "misplaced-form.pdf",
    build: build::pdf_misplaced_form,
};

/// One A4 page carrying a multi-line text field: the wrapping a fill's appearance lays out.
pub const MULTILINE_FORM_PDF: Document = Document {
    name: "multiline-form.pdf",
    build: build::pdf_multiline_form,
};

/// The same field stating its own 9-point appearance size: the value wraps where that size puts it.
pub const STATED_SIZE_FORM_PDF: Document = Document {
    name: "stated-size-form.pdf",
    build: build::pdf_stated_size_form,
};

/// One A4 page carrying a text field with `/MaxLen 3`: a longer value is pdf-lib's own failure.
pub const MAX_LENGTH_FORM_PDF: Document = Document {
    name: "max-length-form.pdf",
    build: build::pdf_max_length_form,
};

/// One A4 page carrying a combed text field with `/MaxLen 5`: one character per cell.
pub const COMBED_FORM_PDF: Document = Document {
    name: "combed-form.pdf",
    build: build::pdf_combed_form,
};

/// One A4 page carrying a combed field whose value is wider than its `/MaxLen`, beside a field a
/// fill can name: regenerating the combed appearance is a runtime layout failure.
pub const COMBED_OVERFLOW_FORM_PDF: Document = Document {
    name: "combed-overflow-form.pdf",
    build: build::pdf_combed_overflow_form,
};

/// One A4 page carrying a text field and a captioned push button: the caption is drawn
/// into the button's appearance on every fill.
pub const PUSHBUTTON_CAPTION_FORM_PDF: Document = Document {
    name: "pushbutton-caption-form.pdf",
    build: build::pdf_pushbutton_caption_form,
};

/// One A4 page carrying a radio group whose `/Opt` export values are matched to its widgets' own
/// on-states by index.
pub const RADIO_OPTIONS_FORM_PDF: Document = Document {
    name: "radio-options-form.pdf",
    build: build::pdf_radio_options_form,
};

/// The same radio group with one more export value than it has on-states: the fill refuses
/// the option that outruns them.
pub const RADIO_OUTRUN_FORM_PDF: Document = Document {
    name: "radio-outrun-form.pdf",
    build: build::pdf_radio_outrun_form,
};

/// One A4 page carrying a text field whose normal appearance is a state dictionary: it is
/// regenerated when the field is filled.
pub const STATE_APPEARANCE_FORM_PDF: Document = Document {
    name: "state-appearance-form.pdf",
    build: build::pdf_state_appearance_form,
};

/// One A4 page carrying a `/Text` annotation.
pub const ANNOTATED_PDF: Document = Document {
    name: "annotated.pdf",
    build: build::pdf_annotated,
};

/// A PDF whose `/AcroForm` is not a dictionary: the engine's own failure.
pub const BROKEN_FORM_PDF: Document = Document {
    name: "broken-form.pdf",
    build: build::pdf_broken_form,
};

/// A PDF whose one page's text fails part-way: the reading keeps what the page drew before the
/// failure and names the partly-read page in a note.
pub const PARTIAL_TEXT_PDF: Document = Document {
    name: "partial-text.pdf",
    build: build::pdf_partial_text,
};

/// A PDF whose one page states no `/MediaBox`: the reader loses the page's text, reports the loss
/// and rasterises the page — the reading's all-text-lost arm.
pub const LOST_TEXT_PDF: Document = Document {
    name: "lost-text.pdf",
    build: build::pdf_text_lost,
};

/// A PDF whose one page maps its one code to a character no face holds: the reader rasterises the
/// page and its picture draws the missing-glyph box for it.
pub const UNDRAWN_PDF: Document = Document {
    name: "undrawn.pdf",
    build: build::pdf_undrawn_character,
};

/// A PDF by its magic bytes alone: nothing a parser can open.
pub const TRUNCATED_PDF: Document = Document {
    name: "truncated.pdf",
    build: build::pdf_truncated,
};

/// A PDF with eight image XObjects across two pages, and three the reading names as skipped.
pub const MANY_IMAGES_PDF: Document = Document {
    name: "many-images.pdf",
    build: build::pdf_many_images,
};

/// A PDF whose page text is longer than the caller's inline bound.
pub const LONG_TEXT_PDF: Document = Document {
    name: "long-text.pdf",
    build: build::pdf_long_text,
};

/// A PDF whose page states two columns row by row, with a full-width title above them and a
/// full-width note below, and draws one of its lines twice in the same place.
pub const TWO_COLUMNS_PDF: Document = Document {
    name: "two-columns.pdf",
    build: build::pdf_two_columns,
};

/// The same page as [`TWO_COLUMNS_PDF`] in a document that states its own reading order: a structure
/// tree names each line in the order the content stream draws them, which the engine does not
/// consult.
pub const TAGGED_TWO_COLUMNS_PDF: Document = Document {
    name: "tagged-two-columns.pdf",
    build: build::pdf_tagged_two_columns,
};

/// A PDF whose page is a table: two columns of short cells, which a person reads row by row.
pub const COLUMNED_TABLE_PDF: Document = Document {
    name: "columned-table.pdf",
    build: build::pdf_two_column_table,
};

/// A PDF whose page is a table of prose cells with a rule between each pair of rows, which a person
/// reads row by row.
pub const RULED_TABLE_PDF: Document = Document {
    name: "ruled-table.pdf",
    build: build::pdf_ruled_two_column_table,
};

/// A PDF whose page is turned a quarter clockwise for display, with two columns of prose that its
/// content stream states row by row.
pub const ROTATED_TWO_COLUMNS_PDF: Document = Document {
    name: "rotated-two-columns.pdf",
    build: build::pdf_rotated_two_columns,
};

/// A PDF whose page is written right to left: two columns of Hebrew, which a person reads from the
/// right-hand one, stated row by row by its content stream.
pub const RIGHT_TO_LEFT_TWO_COLUMNS_PDF: Document = Document {
    name: "right-to-left-two-columns.pdf",
    build: build::pdf_right_to_left_two_columns,
};

/// A PDF with a picture larger than the comparison's per-image decode limit.
pub const LARGE_IMAGE_PDF: Document = Document {
    name: "large-image.pdf",
    build: build::pdf_large_image,
};

/// A PDF just over the caller's `file_max_bytes` gate: the reading itself has no input-size bound.
pub const OVER_FIFTY_MEGABYTES_PDF: Document = Document {
    name: "over-fifty-megabytes.pdf",
    build: build::pdf_over_fifty_megabytes,
};

/// A PDF whose `/Encrypt` dictionary needs a password.
pub const ENCRYPTED_PDF: Document = Document {
    name: "encrypted.pdf",
    build: build::pdf_encrypted,
};

/// A PDF whose AcroForm holds every field kind, more options than it lists and more fields than it
/// reads.
pub const RICH_FORM_PDF: Document = Document {
    name: "rich-form.pdf",
    build: build::pdf_rich_form,
};

/// A PDF with an annotation of every kind the reading names.
pub const EVERY_ANNOTATION_PDF: Document = Document {
    name: "every-annotation.pdf",
    build: build::pdf_every_annotation,
};

/// A PDF carrying a media annotation.
pub const MEDIA_ANNOTATION_PDF: Document = Document {
    name: "media-annotation.pdf",
    build: build::pdf_media_annotation,
};

/// A PDF carrying an attached file.
pub const ATTACHED_FILE_PDF: Document = Document {
    name: "attached-file.pdf",
    build: build::pdf_attached_file,
};

/// A PDF whose Info dictionary states every description entry.
pub const DESCRIBED_PDF: Document = Document {
    name: "described.pdf",
    build: build::pdf_described,
};

/// A PDF whose two pages state no `/MediaBox`.
pub const WITHOUT_MEDIA_BOX_PDF: Document = Document {
    name: "without-media-box.pdf",
    build: build::pdf_without_media_box,
};

/// A PDF whose AcroForm declares no field list.
pub const FORM_NO_FIELDS_PDF: Document = Document {
    name: "form-no-fields.pdf",
    build: build::pdf_form_no_fields,
};

/// A PDF whose AcroForm holds only a pushbutton.
pub const PUSHBUTTON_FORM_PDF: Document = Document {
    name: "pushbutton-form.pdf",
    build: build::pdf_pushbutton_form,
};

/// A PDF whose only page has no area and no usable text.
pub const DEGENERATE_PAGE_PDF: Document = Document {
    name: "degenerate-page.pdf",
    build: build::pdf_degenerate_page,
};

/// A plain text document: the reader's text arm.
pub const PLAIN_TEXT: Document = Document {
    name: "plain.txt",
    build: build::plain_text,
};

/// Bytes that are no document at all: the reader's unsupported arm.
pub const BINARY: Document = Document {
    name: "binary.bin",
    build: build::unsupported_binary,
};

/// A file with no bytes at all.
pub const EMPTY_FILE: Document = Document {
    name: "empty.bin",
    build: build::empty_file,
};

/// A valid ZIP archive that holds no part.
pub const EMPTY_ZIP_DOCX: Document = Document {
    name: "empty.docx",
    build: build::empty_zip,
};

/// A ZIP archive that is no Office package.
pub const PLAIN_ARCHIVE: Document = Document {
    name: "archive.zip",
    build: build::plain_archive,
};

/// A real Word package named as a PDF.
pub const RENAMED_PDF: Document = Document {
    name: "renamed.pdf",
    build: build::renamed_docx,
};

/// A real workbook named as a Word package.
pub const CLAIMS_DOCX: Document = Document {
    name: "claims.docx",
    build: build::claims_docx,
};

/// A real Word package named as no family at all.
pub const PACKAGE_BIN: Document = Document {
    name: "package.bin",
    build: build::package_without_family,
};

/// The first half of a valid Word package.
pub const TRUNCATED_DOCX: Document = Document {
    name: "truncated.docx",
    build: build::truncated_docx,
};

/// The first half of a valid workbook package: a recognized `.xlsx` with no central directory.
pub const TRUNCATED_XLSX: Document = Document {
    name: "truncated.xlsx",
    build: build::truncated_xlsx,
};

/// The first half of a valid presentation package: a recognized `.pptx` with no central directory.
pub const TRUNCATED_PPTX: Document = Document {
    name: "truncated.pptx",
    build: build::truncated_pptx,
};

/// An encrypted CFB package under a Word name.
pub const SECRET_DOCX: Document = Document {
    name: "secret.docx",
    build: build::encrypted_package,
};

/// The three legacy binary families: a CFB container around hand-built Word, BIFF and PowerPoint
/// streams, so the reader's legacy arm has a generated corpus like every other family.
pub const LEGACY_DOC: Document = Document {
    name: "legacy.doc",
    build: build::legacy_doc,
};
pub const LEGACY_XLS: Document = Document {
    name: "legacy.xls",
    build: build::legacy_xls,
};
pub const LEGACY_PPT: Document = Document {
    name: "legacy.ppt",
    build: build::legacy_ppt,
};

/// A `.doc` whose text is cut short.
pub const LEGACY_DOC_CUT: Document = Document {
    name: "legacy-cut.doc",
    build: build::legacy_doc_cut,
};

/// A `.doc` with a header, an endnote and a comment story.
pub const LEGACY_DOC_STORIES: Document = Document {
    name: "legacy-stories.doc",
    build: build::legacy_doc_stories,
};

/// A `.doc` whose `wIdent` marks Word 6.0/95.
pub const LEGACY_DOC_OLD_VERSION: Document = Document {
    name: "legacy-old.doc",
    build: build::legacy_doc_old_version,
};

/// A `.doc` whose identifier no Word version uses.
pub const LEGACY_DOC_CORRUPT: Document = Document {
    name: "legacy-corrupt.doc",
    build: build::legacy_doc_corrupt,
};

/// A `.xls` whose text is cut short.
pub const LEGACY_XLS_CUT: Document = Document {
    name: "legacy-cut.xls",
    build: build::legacy_xls_cut,
};

/// A CFB container with no `Workbook` stream, named `.xls`: the legacy corrupt verdict for
/// that family.
pub const LEGACY_XLS_CORRUPT: Document = Document {
    name: "legacy-corrupt.xls",
    build: build::legacy_xls_corrupt,
};

/// A `.xls` with a chart sheet carrying chart text.
pub const LEGACY_XLS_CHART_SHEET: Document = Document {
    name: "legacy-chart.xls",
    build: build::legacy_xls_chart_sheet,
};

/// A `.ppt` whose text is cut short.
pub const LEGACY_PPT_CUT: Document = Document {
    name: "legacy-cut.ppt",
    build: build::legacy_ppt_cut,
};

/// A CFB container with no `PowerPoint Document` stream, named `.ppt`: the legacy corrupt
/// verdict for that family.
pub const LEGACY_PPT_CORRUPT: Document = Document {
    name: "legacy-corrupt.ppt",
    build: build::legacy_ppt_corrupt,
};

/// A `.ppt` with speaker notes.
pub const LEGACY_PPT_NOTES: Document = Document {
    name: "legacy-notes.ppt",
    build: build::legacy_ppt_notes,
};

/// The sample picture, as a PNG and as a JPEG: the two kinds a placement embeds.
pub const PICTURE_PNG: Document = Document {
    name: "picture.png",
    build: build::png,
};
pub const PICTURE_JPEG: Document = Document {
    name: "picture.jpg",
    build: build::jpeg,
};
/// The sample picture as a WebP: the format a PDF refuses before it embeds.
pub const PICTURE_WEBP: Document = Document {
    name: "picture.webp",
    build: build::webp,
};
/// A picture whose name claims PNG and whose bytes are not one: the placement path's refusal.
pub const PICTURE_BROKEN_PNG: Document = Document {
    name: "broken.png",
    build: build::broken_png,
};
/// The sample picture with one byte of its image chunk's checksum flipped: pdf-lib embeds it,
/// so the writer must too.
pub const PICTURE_STALE_CRC_PNG: Document = Document {
    name: "stale-crc.png",
    build: build::stale_crc_png,
};
/// The smallest picture a page can hold: one pixel, so a case that gives each picture a page pays
/// for the page count alone.
pub const PICTURE_PIXEL: Document = Document {
    name: "pixel.png",
    build: build::pixel_png,
};
/// A picture taller than a page's text column, narrow enough that the column's width clamp cannot
/// shorten it.
pub const PICTURE_TALL: Document = Document {
    name: "tall.png",
    build: build::tall_png,
};
/// A picture at the comparison's per-image decode limit: 4096 by 4096 pixels, its samples
/// incompressible so
/// the produced file is near the comparison's read limit.
pub const PICTURE_LARGE: Document = Document {
    name: "large.png",
    build: build::large_png,
};
/// The sample picture under a `.bmp` name: the extension the shared picture reader refuses before
/// it reads a byte.
pub const PICTURE_BMP: Document = Document {
    name: "picture.bmp",
    build: build::png,
};
/// An 800 by 600 picture: both sides past the created deck's 400 by 374 pixel fit box, so a picture
/// that names no side is scaled down inside it.
pub const PICTURE_OVERSIZE: Document = Document {
    name: "oversize.png",
    build: build::oversize_png,
};

/// A Word document with a filled, outlined and rotated ellipse shape.
pub const DOCX_SHAPE: Document = Document {
    name: "shape.docx",
    build: build::docx_shape_filled_outlined_rotated,
};
/// A deck with a filled, outlined and rotated ellipse shape.
pub const PPTX_SHAPE: Document = Document {
    name: "shape.pptx",
    build: build::pptx_shape_filled_outlined_rotated,
};
/// A workbook with a filled, outlined and rotated ellipse shape.
pub const XLSX_SHAPE: Document = Document {
    name: "shape.xlsx",
    build: build::xlsx_shape_filled_outlined_rotated,
};
/// A workbook with a painted shape carrying text the workbook arm does not draw.
pub const XLSX_SHAPE_TEXT: Document = Document {
    name: "shape-text.xlsx",
    build: build::xlsx_shape_text,
};
/// A deck with a gradient-filled rectangle.
pub const PPTX_GRADIENT_FILL: Document = Document {
    name: "gradient-fill.pptx",
    build: build::pptx_shape_gradient_fill,
};
/// A deck with a picture-filled rectangle.
pub const PPTX_PICTURE_FILL: Document = Document {
    name: "picture-fill.pptx",
    build: build::pptx_shape_picture_fill,
};
/// A deck with a shape drawn from a custom outline.
pub const PPTX_CUSTOM_OUTLINE: Document = Document {
    name: "custom-outline.pptx",
    build: build::pptx_shape_custom_outline,
};
/// A deck whose shapes are all presets.
pub const PPTX_SHAPE_PRESETS: Document = Document {
    name: "shape-presets.pptx",
    build: build::pptx_shape_presets,
};
/// A deck whose shapes each state a property the engine cannot draw.
pub const PPTX_SHAPE_UNSHOWN: Document = Document {
    name: "shape-unshown.pptx",
    build: build::pptx_shape_unshown,
};
/// A Word document carrying styled tables, row height rules, a vertical merge and repeated heading
/// rows.
pub const DOCX_TABLES: Document = Document {
    name: "tables.docx",
    build: build::docx_tables_styled,
};
/// A deck whose table is styled by a carried table style and carries fills, anchors and merges.
pub const PPTX_TABLES: Document = Document {
    name: "tables.pptx",
    build: build::pptx_tables_styled,
};
/// A workbook whose cell paint, wrapping, rotation, hashes and conditional formats are drawn.
pub const XLSX_CELL_PAINT: Document = Document {
    name: "cell-paint.xlsx",
    build: build::xlsx_cell_paint,
};

/// A workbook whose drawings name a classic chart, an extended chart and a 3-D chart, with one
/// chart copied onto a second sheet.
pub const CHART_NAMED_XLSX: Document = Document {
    name: "chart-named.xlsx",
    build: build::xlsx_chart_named,
};
/// A workbook whose drawing repeats one chart reference in an anchor and whose second chart
/// shadows its chart namespace in a foreign title.
pub const CHART_MALFORMED_XLSX: Document = Document {
    name: "chart-malformed.xlsx",
    build: build::xlsx_chart_malformed,
};

/// A workbook whose report names every pivot reading and one pivot that states no location.
pub const PIVOTS_XLSX: Document = Document {
    name: "pivots.xlsx",
    build: build::xlsx_pivots,
};

/// A workbook whose one sheet names more pivot tables than a reading reads.
pub const MANY_PIVOTS_XLSX: Document = Document {
    name: "many-pivots.xlsx",
    build: build::xlsx_many_pivots,
};

/// A workbook whose drawings hold classic, scatter, bubble and 3-D charts, one broken part and a
/// chart drawn on two sheets.
pub const CHARTS_EDIT_XLSX: Document = Document {
    name: "charts-edit.xlsx",
    build: build::xlsx_charts_edit,
};
/// A workbook whose chart references defined names rather than sheet ranges.
pub const CHART_UNRESOLVED_XLSX: Document = Document {
    name: "chart-unresolved.xlsx",
    build: build::xlsx_chart_unresolved,
};

/// A workbook holding the most chart parts a package may hold.
pub const MANY_CHARTS_XLSX: Document = Document {
    name: "many-charts.xlsx",
    build: build::xlsx_many_charts,
};

/// A workbook whose report displays a pivot exactly as the engine recomputes it.
pub const PIVOT_EDIT_XLSX: Document = Document {
    name: "pivot-edit.xlsx",
    build: build::xlsx_pivot_edit,
};

/// A workbook whose report holds a pivot with a base-field reference and hidden items and another
/// whose displayed filter can be cleared, both sharing one cache.
pub const PIVOT_SHIFT_XLSX: Document = Document {
    name: "pivot-shift.xlsx",
    build: build::xlsx_pivot_shift,
};

/// A workbook whose pivot source holds two labels that shorten to the same display cap.
pub const PIVOT_AMBIGUOUS_XLSX: Document = Document {
    name: "pivot-ambiguous.xlsx",
    build: build::xlsx_pivot_ambiguous,
};

/// A workbook whose report holds two pivots sharing one cache.
pub const PIVOTS_SHARED_XLSX: Document = Document {
    name: "pivots-shared.xlsx",
    build: build::xlsx_pivots_shared,
};

/// A workbook whose malformed pivot table and cache parts sit beside sheets an edit changes.
pub const PIVOT_MALFORMED_XLSX: Document = Document {
    name: "pivot-malformed.xlsx",
    build: build::xlsx_pivot_malformed_parts,
};

/// The generated document with this name, when the generated corpus declares one: a reading document, one the
/// writing half's own cases build, or one the renderer's own tests render.
#[must_use]
pub fn document(name: &str) -> Option<Document> {
    reader_documents()
        .into_iter()
        .chain(writer_documents())
        .chain(render_documents())
        .find(|document| document.name == name)
}

/// A Word document whose paragraph is justified: the renderer stretches its spaces to both edges.
pub const DOCX_JUSTIFIED: Document = Document {
    name: "justified.docx",
    build: build::docx_justified,
};
/// A Word document whose word is wider than its column: the renderer clips it at the edge.
pub const DOCX_CLIPPED_WORD: Document = Document {
    name: "clipped-word.docx",
    build: build::docx_clipped_word,
};
/// A Word document whose list format needs a language rule: the renderer names the decimal fallback.
pub const DOCX_NUMBERING_FALLBACK: Document = Document {
    name: "numbering-fallback.docx",
    build: build::docx_numbering_fallback,
};
/// A Word document whose two-column section runs over more than one page.
pub const DOCX_COLUMNS_PAGINATED: Document = Document {
    name: "columns-paginated.docx",
    build: build::docx_columns_paginated,
};
/// A deck whose text body asks to shrink on overflow without a stored scale.
pub const PPTX_AUTOFIT_WITHOUT_SCALE: Document = Document {
    name: "autofit-without-scale.pptx",
    build: build::pptx_autofit_without_scale,
};

/// A Word document stating a run taller than any page.
pub const DOCX_GIANT_FONT: Document = Document {
    name: "giant-font.docx",
    build: build::docx_giant_font,
};

/// The document the prefix fixtures state, written with the conventional prefixes: the twin every
/// re-prefixed, default-namespace and strict fixture is compared with.
pub const DOCX_PREFIX_CONVENTIONAL: Document = Document {
    name: "prefix-conventional.docx",
    build: build::docx_prefix_conventional,
};

/// The same document with every prefix renamed.
pub const DOCX_PREFIX_RENAMED: Document = Document {
    name: "prefix-renamed.docx",
    build: build::docx_prefix_renamed,
};

/// The same document spelled with the default namespace.
pub const DOCX_PREFIX_DEFAULT: Document = Document {
    name: "prefix-default.docx",
    build: build::docx_prefix_default,
};

/// The same document in the strict spelling.
pub const DOCX_PREFIX_STRICT: Document = Document {
    name: "prefix-strict.docx",
    build: build::docx_prefix_strict,
};

/// The conventional document with an element from a namespace the engine does not know.
pub const DOCX_FOREIGN_NAMESPACE: Document = Document {
    name: "foreign-namespace.docx",
    build: build::docx_foreign_namespace,
};

/// The conventional deck with a foreign-namespaced paragraph and run beside its first slide's text.
pub const PPTX_FOREIGN_NAMESPACE: Document = Document {
    name: "foreign-namespace.pptx",
    build: build::pptx_foreign_namespace,
};

/// The conventional deck with every prefix renamed: the same namespaces, spelled with prefixes no
/// producer writes.
pub const PPTX_PREFIX_RENAMED: Document = Document {
    name: "prefix-renamed.pptx",
    build: build::pptx_prefix_renamed,
};

/// The conventional workbook with every prefix renamed: the same namespaces, spelled with prefixes
/// no producer writes.
pub const XLSX_PREFIX_RENAMED: Document = Document {
    name: "prefix-renamed.xlsx",
    build: build::xlsx_prefix_renamed,
};

/// The conventional workbook with a foreign-namespaced cell and value beside its first sheet's cells.
pub const XLSX_FOREIGN_NAMESPACE: Document = Document {
    name: "foreign-namespace.xlsx",
    build: build::xlsx_foreign_namespace,
};

/// A Word package whose body part declares no namespace at all: nothing in it is a name the engine
/// recognises, so it reads as a document holding no words rather than as an unreadable file.
pub const DOCX_NO_NAMESPACE: Document = Document {
    name: "no-namespace.docx",
    build: build::docx_no_namespace,
};

/// A Word package holding a proper paragraph beside one in no namespace and one under a prefix the
/// part never binds: unrecognised content does not corrupt the content the walk recognises.
pub const DOCX_NO_NAMESPACE_PARAGRAPH: Document = Document {
    name: "no-namespace-paragraph.docx",
    build: build::docx_no_namespace_paragraph,
};

/// A package whose body part is not well-formed XML.
pub const DOCX_MALFORMED_PART: Document = Document {
    name: "malformed-part.docx",
    build: build::docx_malformed_part,
};

/// A package whose body part is well-formed as far as it goes and then stops.
pub const DOCX_BODY_UNCLOSED: Document = Document {
    name: "body-unclosed.docx",
    build: build::docx_body_unclosed,
};

/// A package whose body part declares a namespace it cannot resolve.
pub const DOCX_UNDECODABLE_DECLARATION: Document = Document {
    name: "undecodable-declaration.docx",
    build: build::docx_undeclared_entity_in_declaration,
};

/// A package whose body part holds one byte that is not valid UTF-8 between two readable words: the
/// reading delivers what the part states around the hole and names the hole with the part.
pub const DOCX_UNDECODABLE_RUN: Document = Document {
    name: "undecodable-run.docx",
    build: build::docx_undecodable_run,
};

/// A deck whose one slide part is present but not well-formed XML.
pub const PPTX_MALFORMED_SLIDE: Document = Document {
    name: "malformed-slide.pptx",
    build: build::pptx_malformed_slide,
};
/// A deck whose one slide part holds one byte that is not valid UTF-8 between two readable words:
/// the reading delivers what the part states around the hole and names the hole with the part.
pub const PPTX_UNDECODABLE_RUN: Document = Document {
    name: "undecodable-run.pptx",
    build: build::pptx_undecodable_run,
};

/// A workbook whose one worksheet part is present but not well-formed XML.
pub const XLSX_MALFORMED_SHEET: Document = Document {
    name: "malformed-sheet.xlsx",
    build: build::xlsx_malformed_sheet,
};

/// A workbook whose worksheet spells spreadsheetml with another prefix and caches a stale value for
/// its formula cell.
pub const XLSX_PREFIXED_FORMULA: Document = Document {
    name: "prefixed-formula.xlsx",
    build: build::xlsx_prefixed_formula,
};

/// A workbook whose shared-string table is present but not well-formed XML.
pub const XLSX_MALFORMED_SHARED_STRINGS: Document = Document {
    name: "malformed-shared-strings.xlsx",
    build: build::xlsx_malformed_shared_strings,
};

/// A workbook whose shared-string table is cut inside a tag.
pub const XLSX_CUT_SHARED_STRINGS: Document = Document {
    name: "cut-shared-strings.xlsx",
    build: build::xlsx_cut_shared_strings,
};

/// A workbook whose styles part is cut inside its last tag.
pub const XLSX_CUT_STYLES: Document = Document {
    name: "cut-styles.xlsx",
    build: build::xlsx_cut_styles,
};

/// A workbook whose own part is present but not well-formed XML.
pub const XLSX_MALFORMED_WORKBOOK: Document = Document {
    name: "malformed-workbook.xlsx",
    build: build::xlsx_malformed_workbook,
};

/// A Word document whose unrelated theme part cannot be rewritten safely: the edit of the body
/// still runs.
pub const DOCX_UNRELATED_UNSAFE: Document = Document {
    name: "unrelated-unsafe.docx",
    build: build::docx_unrelated_unsafe_part,
};

/// A Word document whose chart relationship list is not readable XML.
pub const DOCX_CHART_RELS_MALFORMED: Document = Document {
    name: "chart-rels-malformed.docx",
    build: build::docx_chart_rels_malformed,
};

/// A deck whose comments part is cut inside its last tag.
pub const PPTX_COMMENTS_CUT: Document = Document {
    name: "comments-cut.pptx",
    build: build::pptx_comments_cut,
};

/// A deck whose comment-author registry entry cannot be read.
pub const PPTX_AUTHORS_UNREADABLE: Document = Document {
    name: "authors-unreadable.pptx",
    build: build::pptx_authors_unreadable,
};

/// A deck whose diagram data part is cut inside its last tag.
pub const PPTX_DIAGRAM_CUT: Document = Document {
    name: "diagram-cut.pptx",
    build: build::pptx_diagram_cut,
};

/// A deck whose cached diagram drawing is cut inside its last tag.
pub const PPTX_DIAGRAM_DRAWING_CUT: Document = Document {
    name: "diagram-drawing-cut.pptx",
    build: build::pptx_diagram_drawing_cut,
};

/// A workbook whose legacy comments part is cut inside its last tag.
pub const XLSX_COMMENTS_CUT: Document = Document {
    name: "comments-cut.xlsx",
    build: build::xlsx_comments_cut,
};

/// A workbook whose threaded-comments part is cut inside its last tag.
pub const XLSX_THREADED_COMMENTS_CUT: Document = Document {
    name: "threaded-comments-cut.xlsx",
    build: build::xlsx_threaded_comments_cut,
};

/// A workbook whose person registry entry cannot be read.
pub const XLSX_PERSONS_UNREADABLE: Document = Document {
    name: "persons-unreadable.xlsx",
    build: build::xlsx_persons_unreadable,
};

/// A workbook whose styles part is cut inside its root start tag.
pub const XLSX_STYLES_ROOT_CUT: Document = Document {
    name: "styles-root-cut.xlsx",
    build: build::xlsx_styles_root_cut,
};

/// A workbook whose shared-string table is cut inside its root start tag.
pub const XLSX_SHARED_STRINGS_ROOT_CUT: Document = Document {
    name: "shared-strings-root-cut.xlsx",
    build: build::xlsx_shared_strings_root_cut,
};

/// A Word document stating more tabs than one paragraph may hold.
pub const DOCX_MANY_TABS: Document = Document {
    name: "many-tabs.docx",
    build: build::docx_many_tabs,
};

/// A workbook stating a margin wider than any page.
pub const XLSX_ABSURD_MARGINS: Document = Document {
    name: "absurd-margins.xlsx",
    build: build::xlsx_absurd_margins,
};

/// A workbook whose one sheet draws an embedded object's own frame beside its EMF preview, a vector
/// drawing, a vector part the package lacks, a raster part the package lacks and a raster part it
/// holds but no decoder can read, a chart frame and a diagram frame whose parts the package lacks,
/// and which holds a chart part no drawing names.
pub const MEDIA_XLSX: Document = Document {
    name: "media.xlsx",
    build: build::xlsx_media,
};

/// A workbook whose one column is stated wider than its page and whose one cell holds a long
/// integer, so the value is drawn past the page's own edge.
pub const WIDE_XLSX: Document = Document {
    name: "wide.xlsx",
    build: build::xlsx_wide,
};

/// A deck whose one slide holds a text shape inside two nested groups that each shrink their
/// children a millionfold: the run is scaled to nothing.
pub const COLLAPSED_PPTX: Document = Document {
    name: "collapsed.pptx",
    build: build::pptx_collapsed,
};

/// A deck whose presentation states a slide width and no height.
pub const PARTIAL_SIZE_PPTX: Document = Document {
    name: "partial-size.pptx",
    build: build::pptx_partial_size,
};

/// A workbook naming more sheets than a render draws, each an empty worksheet and all visible: the
/// sheets past the bound are named, as many as one report line lists and a count of the rest.
pub const MANY_SHEETS_XLSX: Document = Document {
    name: "many-sheets.xlsx",
    build: build::xlsx_many_sheets,
};

/// A Word document stating a different first page and even pages that differ, while referencing
/// only the body's header and footer.
pub const HEADER_KINDS_DOCX: Document = Document {
    name: "header-kinds.docx",
    build: build::docx_header_kinds,
};

/// A Word document stating a video it links to rather than embeds, beside a picture: the link names
/// a file outside the package, so the page that states it names the video, and the still picture the
/// same frame carries is a part of its own, drawn as the picture it is.
pub const LINKED_VIDEO_DOCX: Document = Document {
    name: "linked-video.docx",
    build: build::docx_linked_video,
};

/// A Word document whose one paragraph is Arabic and states itself right-to-left.
pub const DOCX_ARABIC: Document = Document {
    name: "arabic.docx",
    build: build::docx_arabic,
};

/// A Word document whose one paragraph is Hebrew, which states no direction of its own.
pub const DOCX_HEBREW: Document = Document {
    name: "hebrew.docx",
    build: build::docx_hebrew,
};

/// A Word document whose one paragraph mixes Latin and Hebrew.
pub const DOCX_MIXED_DIRECTION: Document = Document {
    name: "mixed-direction.docx",
    build: build::docx_mixed_direction,
};

/// A Word document whose Chinese sentence has no spaces in it and whose face the package embeds.
pub const DOCX_CHINESE: Document = Document {
    name: "chinese.docx",
    build: build::docx_chinese,
};

/// A Word document whose Thai word is longer than its column and whose script needs a dictionary the
/// engine has not.
pub const DOCX_THAI: Document = Document {
    name: "thai.docx",
    build: build::docx_thai,
};

/// A Word document whose Devanagari syllable is drawn by the face the package embeds.
pub const DOCX_DEVANAGARI: Document = Document {
    name: "devanagari.docx",
    build: build::docx_devanagari,
};

/// A Word document whose combining mark is placed at the face's own anchor.
pub const DOCX_COMBINING_MARK: Document = Document {
    name: "combining-mark.docx",
    build: build::docx_combining_mark,
};

/// One Arabic word, stated right-to-left and drawn by the face the package embeds: its letters take
/// the face's joined forms.
pub const DOCX_ARABIC_WORD: Document = Document {
    name: "arabic-word.docx",
    build: build::docx_arabic_word,
};
/// The same word in the same face's glyphs, drawn apart because the face states no joining table:
/// the picture the joined one is measured against.
pub const DOCX_ARABIC_UNJOINED: Document = Document {
    name: "arabic-unjoined.docx",
    build: build::docx_arabic_unjoined,
};
/// The combining-mark document's face with no mark table: the mark is drawn beside its base.
pub const DOCX_COMBINING_MARK_UNANCHORED: Document = Document {
    name: "combining-mark-unanchored.docx",
    build: build::docx_combining_mark_unanchored,
};
/// A Word document whose own face the package carries, obfuscated with the key it states.
pub const DOCX_EMBEDDED_FACE: Document = Document {
    name: "embedded-face.docx",
    build: build::docx_embedded_face,
};

/// A Word document whose embedded font member is not a font at all.
pub const DOCX_UNREADABLE_FACE: Document = Document {
    name: "unreadable-face.docx",
    build: build::docx_unreadable_face,
};

/// A Word document whose embedded face states no units to the em.
pub const DOCX_ZERO_EM: Document = Document {
    name: "zero-em.docx",
    build: build::docx_zero_em,
};

/// A Word document whose embedded face draws with CFF outlines, which the page embeds as a bare CFF
/// program under `/FontFile3`.
pub const DOCX_CFF_FACE: Document = Document {
    name: "cff-face.docx",
    build: build::docx_cff_face,
};

/// A Word document whose run states italic: drawn in the italic member the default family's
/// counterpart carries.
pub const DOCX_ITALIC: Document = Document {
    name: "italic.docx",
    build: build::docx_italic,
};

/// A Word document whose paragraph holds a fraction: its numerator, bar and denominator are drawn as
/// the markup states them.
pub const DOCX_MATH_FRACTION: Document = Document {
    name: "math-fraction.docx",
    build: build::docx_math_fraction,
};
/// A Word document whose paragraph holds a sum with its limits.
pub const DOCX_MATH_SUM: Document = Document {
    name: "math-sum.docx",
    build: build::docx_math_sum,
};
/// A Word document whose paragraph holds a square root.
pub const DOCX_MATH_RADICAL: Document = Document {
    name: "math-radical.docx",
    build: build::docx_math_radical,
};
/// A Word document whose paragraph holds a bracketed matrix.
pub const DOCX_MATH_MATRIX: Document = Document {
    name: "math-matrix.docx",
    build: build::docx_math_matrix,
};
/// A Word document whose paragraph holds a base with both scripts.
pub const DOCX_MATH_SCRIPTS: Document = Document {
    name: "math-scripts.docx",
    build: build::docx_math_scripts,
};
/// A Word document whose paragraph holds an accented base and a barred one.
pub const DOCX_MATH_ACCENTS: Document = Document {
    name: "math-accents.docx",
    build: build::docx_math_accents,
};
/// A Word document whose paragraph is a display equation of two equations.
pub const DOCX_MATH_DISPLAY: Document = Document {
    name: "math-display.docx",
    build: build::docx_math_display,
};
/// A Word document whose paragraph holds the other constructs a technical page carries.
pub const DOCX_MATH_CONSTRUCTS: Document = Document {
    name: "math-constructs.docx",
    build: build::docx_math_constructs,
};
/// A Word document whose equation is nested past the layout's bound: what can be drawn is drawn and
/// the rest is named.
pub const DOCX_MATH_DEEP: Document = Document {
    name: "math-deep.docx",
    build: build::docx_math_deep,
};
/// A Word document whose equation is longer than the reading's linear form prints.
pub const DOCX_MATH_LONG: Document = Document {
    name: "math-long.docx",
    build: build::docx_math_long,
};
/// A Word document whose equations stand in a header and in a footnote.
pub const DOCX_MATH_STORY: Document = Document {
    name: "math-story.docx",
    build: build::docx_math_story,
};
/// A Word document whose equation runs state a plain, an italic, a roman and a large bold style.
pub const DOCX_MATH_STYLE: Document = Document {
    name: "math-style.docx",
    build: build::docx_math_style,
};
/// A Word document whose body part nests past the bound a part may hold.
pub const DOCX_DEEP_PART: Document = Document {
    name: "deep-part.docx",
    build: build::docx_deep_part,
};
/// A slide whose body holds an equation and the fallback an older reader would draw.
pub const PPTX_MATH: Document = Document {
    name: "math.pptx",
    build: build::pptx_math,
};

/// A Word document whose bold and italic runs are drawn in a face that states neither member.
pub const DOCX_SYNTHETIC: Document = Document {
    name: "synthetic.docx",
    build: build::docx_synthetic,
};

/// A Word document whose Chinese text names a family no carried face stands in for.
pub const DOCX_ABSENT_FACE: Document = Document {
    name: "absent-face.docx",
    build: build::docx_absent_face,
};

/// A Word document whose combining mark is a glyph the embedded face maps and cannot draw.
pub const DOCX_NO_OUTLINE: Document = Document {
    name: "no-outline.docx",
    build: build::docx_no_outline,
};

/// A Word document whose embedded face states no outline for its own missing glyph, and whose text
/// holds a character no face has: the page draws the box itself.
pub const DOCX_EMPTY_NOTDEF: Document = Document {
    name: "empty-notdef.docx",
    build: build::docx_empty_notdef,
};

/// A Word document whose Arabic run is drawn by a face that states no Arabic layout.
pub const DOCX_UNSHAPED_ARABIC: Document = Document {
    name: "unshaped-arabic.docx",
    build: build::docx_unshaped_arabic,
};

/// A Word document whose run names the Latin face for an Arabic line: the line stands on the Arabic
/// face's height, which the run does not name.
pub const DOCX_LINE_FACE: Document = Document {
    name: "line-face.docx",
    build: build::docx_line_face,
};

/// A Word document whose Devanagari run names a carried Latin family, which has no glyphs for the
/// script.
pub const DOCX_SCRIPT_FACE: Document = Document {
    name: "script-face.docx",
    build: build::docx_script_face,
};

/// A Word document drawing a classic column chart with a title, legend, axes, gridlines, data
/// labels and two named series, in an inline frame that takes its stated space in the flow.
pub const CHART_FRAME_DOCX: Document = Document {
    name: "chart-frame.docx",
    build: build::docx_chart_record,
};
/// A Word document whose inline chart's values live only in its attached workbook.
pub const CHART_WORKBOOK_DOCX: Document = Document {
    name: "chart-workbook.docx",
    build: build::docx_chart_workbook_record,
};
/// A Word document whose inline chart part cannot be read.
pub const CHART_UNREADABLE_DOCX: Document = Document {
    name: "chart-unreadable.docx",
    build: build::docx_chart_unreadable_record,
};
/// A Word document whose inline chart is an extended `chartEx` kind.
pub const CHART_EXTENDED_DOCX: Document = Document {
    name: "chart-extended.docx",
    build: build::docx_chart_extended_record,
};
/// A workbook whose chart sheet is a page drawing a classic column chart.
pub const CHART_SHEET_XLSX: Document = Document {
    name: "chart-sheet.xlsx",
    build: build::xlsx_chart_sheet_record,
};
/// A deck whose SmartArt diagram carries a cached drawing.
pub const DIAGRAM_CACHED_PPTX: Document = Document {
    name: "diagram-cached.pptx",
    build: build::pptx_diagram_record,
};
/// A deck whose SmartArt diagram carries no cached drawing.
pub const DIAGRAM_NO_CACHE_PPTX: Document = Document {
    name: "diagram-no-cache.pptx",
    build: build::pptx_diagram_no_cache_record,
};
/// A deck holding a 3-D model with a fallback picture.
pub const MODEL_PPTX: Document = Document {
    name: "model.pptx",
    build: build::pptx_model_record,
};
/// A deck holding an embedded object with a preview picture.
pub const OBJECT_PREVIEW_PPTX: Document = Document {
    name: "object-preview.pptx",
    build: build::pptx_object_preview_record,
};
/// A deck holding an ink drawing with a still picture.
pub const INK_PPTX: Document = Document {
    name: "ink.pptx",
    build: build::pptx_ink_record,
};
/// A deck holding an embedded media frame with a still picture.
pub const MEDIA_FRAME_PPTX: Document = Document {
    name: "media-frame.pptx",
    build: build::pptx_media_frame_record,
};
/// A deck holding two embedded objects with no preview: one states its kind, the other none.
pub const OBJECTS_NAMED_PPTX: Document = Document {
    name: "objects-named.pptx",
    build: build::pptx_objects_named_record,
};

/// The documents the rendering tests render.
#[must_use]
pub fn render_documents() -> Vec<Document> {
    vec![
        DOCX_JUSTIFIED,
        DOCX_CLIPPED_WORD,
        DOCX_NUMBERING_FALLBACK,
        DOCX_COLUMNS_PAGINATED,
        PPTX_AUTOFIT_WITHOUT_SCALE,
        DOCX_GIANT_FONT,
        DOCX_MANY_TABS,
        DOCX_ARABIC,
        DOCX_HEBREW,
        DOCX_MIXED_DIRECTION,
        DOCX_CHINESE,
        DOCX_THAI,
        DOCX_DEVANAGARI,
        DOCX_COMBINING_MARK,
        DOCX_COMBINING_MARK_UNANCHORED,
        DOCX_ARABIC_WORD,
        DOCX_ARABIC_UNJOINED,
        DOCX_EMBEDDED_FACE,
        DOCX_UNREADABLE_FACE,
        DOCX_ZERO_EM,
        DOCX_UNSHAPED_ARABIC,
        DOCX_LINE_FACE,
        DOCX_SCRIPT_FACE,
        DOCX_CFF_FACE,
        DOCX_ITALIC,
        DOCX_SYNTHETIC,
        DOCX_ABSENT_FACE,
        DOCX_NO_OUTLINE,
        DOCX_EMPTY_NOTDEF,
        DOCX_MATH_FRACTION,
        DOCX_MATH_SUM,
        DOCX_MATH_RADICAL,
        DOCX_MATH_MATRIX,
        DOCX_MATH_SCRIPTS,
        DOCX_MATH_ACCENTS,
        DOCX_MATH_DISPLAY,
        DOCX_MATH_CONSTRUCTS,
        DOCX_MATH_DEEP,
        DOCX_MATH_LONG,
        DOCX_MATH_STORY,
        DOCX_MATH_STYLE,
        DOCX_DEEP_PART,
        PPTX_MATH,
        XLSX_ABSURD_MARGINS,
        MEDIA_XLSX,
        WIDE_XLSX,
        COLLAPSED_PPTX,
        PARTIAL_SIZE_PPTX,
        MANY_SHEETS_XLSX,
        HEADER_KINDS_DOCX,
        LINKED_VIDEO_DOCX,
        DOCX_PREFIX_CONVENTIONAL,
        DOCX_PREFIX_RENAMED,
        DOCX_PREFIX_DEFAULT,
        DOCX_PREFIX_STRICT,
        DOCX_FOREIGN_NAMESPACE,
        PPTX_FOREIGN_NAMESPACE,
        XLSX_FOREIGN_NAMESPACE,
        PPTX_PREFIX_RENAMED,
        XLSX_PREFIX_RENAMED,
        DOCX_MALFORMED_PART,
        DOCX_BODY_UNCLOSED,
        DOCX_UNDECODABLE_DECLARATION,
        DOCX_UNDECODABLE_RUN,
        PPTX_MALFORMED_SLIDE,
        PPTX_UNDECODABLE_RUN,
        XLSX_MALFORMED_SHEET,
        XLSX_MALFORMED_WORKBOOK,
        DOCX_NO_NAMESPACE,
        DOCX_NO_NAMESPACE_PARAGRAPH,
        XLSX_MALFORMED_SHARED_STRINGS,
        XLSX_CUT_SHARED_STRINGS,
        XLSX_CUT_STYLES,
        XLSX_PREFIXED_FORMULA,
        PPTX_CUT_RELATIONSHIPS,
        PPTX_CUT_RELS_ROOT,
        PPTX_CUT_SLIDE,
        XLSX_CUT_SHEET,
        XLSX_CUT_SHEET_ROOT,
        XLSX_CUT_WORKBOOK_ROOT,
        DOCX_CUT_BODY_ROOT,
        DOCX_SHAPE,
        PPTX_SHAPE,
        XLSX_SHAPE,
        XLSX_SHAPE_TEXT,
        PPTX_GRADIENT_FILL,
        PPTX_PICTURE_FILL,
        PPTX_CUSTOM_OUTLINE,
        PPTX_SHAPE_PRESETS,
        PPTX_SHAPE_UNSHOWN,
        PPTX_CROPPED_PICTURE,
        PPTX_OUTSET_PICTURE,
        PPTX_FLIPPED_PICTURE,
        PPTX_ROTATED_PICTURE,
        PPTX_TRANSPARENT_PICTURE,
        PPTX_PICTURE_EFFECTS,
        PPTX_CLIPPED_PICTURE,
        PPTX_METAFILE_PICTURE,
        PPTX_GIF_PICTURE,
        DOCX_FLOATING_PICTURE_WRAP,
        DOCX_TABLES,
        PPTX_TABLES,
        XLSX_CELL_PAINT,
        PPTX_MASTER_BACKGROUND,
        PPTX_NO_SIZE,
        DOCX_BACKGROUND_TALL_HEADER,
        DOCX_BACKGROUND_HIDDEN,
        XLSX_PRINT_AREA_HEADER,
        XLSX_PRINT_OPTIONS,
        PDF_RENDER_LIMITS,
        TRACKED_RENDER_DOCX,
        FOOTNOTE_HEAVY_DOCX,
        ENDNOTE_STORY_DOCX,
        HIDDEN_RUN_DOCX,
        COMMENT_THREAD_DOCX,
        COMMENT_CELL_XLSX,
        COMMENT_SLIDE_PPTX,
        CHART_FRAME_DOCX,
        CHART_WORKBOOK_DOCX,
        CHART_UNREADABLE_DOCX,
        CHART_EXTENDED_DOCX,
        CHART_SHEET_XLSX,
        DIAGRAM_CACHED_PPTX,
        DIAGRAM_NO_CACHE_PPTX,
        MODEL_PPTX,
        OBJECT_PREVIEW_PPTX,
        INK_PPTX,
        MEDIA_FRAME_PPTX,
        OBJECTS_NAMED_PPTX,
        DOCX_CHART_RELS_MALFORMED,
        PPTX_COMMENTS_CUT,
        PPTX_DIAGRAM_CUT,
        PPTX_DIAGRAM_DRAWING_CUT,
        XLSX_COMMENTS_CUT,
        XLSX_THREADED_COMMENTS_CUT,
        XLSX_STYLES_ROOT_CUT,
        XLSX_SHARED_STRINGS_ROOT_CUT,
    ]
}

/// A deck with one picture cropped on its left side.
pub const PPTX_CROPPED_PICTURE: Document = Document {
    name: "cropped-picture.pptx",
    build: build::pptx_cropped_picture,
};
/// A deck with one picture cropped outward on every side.
pub const PPTX_OUTSET_PICTURE: Document = Document {
    name: "outset-picture.pptx",
    build: build::pptx_outset_picture,
};
/// A deck with one picture mirrored horizontally and one vertically.
pub const PPTX_FLIPPED_PICTURE: Document = Document {
    name: "flipped-picture.pptx",
    build: build::pptx_flipped_picture,
};
/// A deck with one picture turned a third of a turn.
pub const PPTX_ROTATED_PICTURE: Document = Document {
    name: "rotated-picture.pptx",
    build: build::pptx_rotated_picture,
};
/// A deck with one picture drawn at a fifth of its opacity.
pub const PPTX_TRANSPARENT_PICTURE: Document = Document {
    name: "transparent-picture.pptx",
    build: build::pptx_transparent_picture,
};
/// A deck with one picture carrying an outer shadow and a reflection.
pub const PPTX_PICTURE_EFFECTS: Document = Document {
    name: "picture-effects.pptx",
    build: build::pptx_picture_effects,
};
/// A deck with one picture clipped to an ellipse and outlined.
pub const PPTX_CLIPPED_PICTURE: Document = Document {
    name: "clipped-picture.pptx",
    build: build::pptx_clipped_picture,
};
/// A deck with one metafile picture carrying its own bitmap record.
pub const PPTX_METAFILE_PICTURE: Document = Document {
    name: "metafile-picture.pptx",
    build: build::pptx_metafile_picture,
};
/// A deck with one GIF picture.
pub const PPTX_GIF_PICTURE: Document = Document {
    name: "gif-picture.pptx",
    build: build::pptx_gif_picture,
};
/// A Word document with a floating picture and text wrapping around it.
pub const DOCX_FLOATING_PICTURE_WRAP: Document = Document {
    name: "floating-picture-wrap.docx",
    build: build::docx_floating_picture_wrap,
};

/// A deck with a real master and layout, a theme-referenced background, inherited shapes and a
/// slide-number field.
pub const PPTX_MASTER_BACKGROUND: Document = Document {
    name: "master-background.pptx",
    build: build::pptx_master_background,
};

/// A Word document carrying a displayed background and a header taller than the top margin.
pub const DOCX_BACKGROUND_TALL_HEADER: Document = Document {
    name: "background-tall-header.docx",
    build: build::docx_background_tall_header,
};

/// A Word document carrying a background it does not display.
pub const DOCX_BACKGROUND_HIDDEN: Document = Document {
    name: "background-hidden.docx",
    build: build::docx_background_hidden,
};

/// A workbook whose sheet states a print area and a printed header and footer.
pub const XLSX_PRINT_AREA_HEADER: Document = Document {
    name: "print-area-header.xlsx",
    build: build::xlsx_print_area_header,
};

/// A workbook whose print setup states a draft hint and header codes the renderer names.
pub const XLSX_PRINT_OPTIONS: Document = Document {
    name: "print-options.xlsx",
    build: build::xlsx_print_options,
};

/// A Word document whose runs name a mapped symbol, an unknown symbol and a symbol-face bullet
/// list.
pub const DOCX_SYMBOLS: Document = Document {
    name: "symbols.docx",
    build: build::docx_symbols,
};

/// A PDF carrying the shapes its page report names: an unusable font, an undecodable picture,
/// annotations without an appearance or rectangle, groups the engine does not composite as stated,
/// and a plain group left alone.
pub const PDF_RENDER_LIMITS: Document = Document {
    name: "render-limits.pdf",
    build: build::pdf_render_limits,
};

/// A deck whose master and layouts carry text, a table, a diagram and fields, and whose slides
/// inherit fields and hide the master's shapes.
pub const LAYOUT_TEXT_PPTX: Document = Document {
    name: "layout-text.pptx",
    build: build::pptx_layout_text_deck,
};

/// A deck whose layout holds a table stating one column past the reader's bound.
pub const LAYOUT_WIDE_TABLE_PPTX: Document = Document {
    name: "layout-wide-table.pptx",
    build: build::pptx_layout_wide_table,
};

/// A deck whose only slide text is a slide-number field.
pub const FIELD_ONLY_PPTX: Document = Document {
    name: "field-only.pptx",
    build: build::pptx_field_only,
};

/// A workbook whose sheets carry shapes, a vector drawing and a diagram, one of them holding only
/// shapes.
pub const SHAPES_XLSX: Document = Document {
    name: "shapes.xlsx",
    build: build::xlsx_shapes,
};

/// A workbook whose sheet's drawing part is present but not readable XML.
pub const BROKEN_DRAWING_XLSX: Document = Document {
    name: "broken-drawing.xlsx",
    build: build::xlsx_broken_drawing,
};

/// A Word document whose diagram text is read in the body, a header and a footnote.
pub const DIAGRAM_STORIES_DOCX: Document = Document {
    name: "diagram-stories.docx",
    build: build::docx_diagram_stories,
};

/// A Word document whose anchored SVG, EMF and WMF drawings carry visible text.
pub const VECTOR_DRAWING_DOCX: Document = Document {
    name: "vector-drawing.docx",
    build: build::docx_vector_drawing,
};

/// A Word document whose anchored vector drawing does not decode.
pub const FAILED_VECTOR_DOCX: Document = Document {
    name: "failed-vector.docx",
    build: build::docx_failed_vector,
};

/// A Word document whose hidden text comes from a run, styles and the document defaults.
pub const HIDDEN_STYLES_DOCX: Document = Document {
    name: "hidden-styles.docx",
    build: build::docx_hidden_styles,
};

/// A Word document with a cropped, rotated and flipped picture placed twice, a VML-cropped
/// picture and an unreferenced media part.
pub const CROPPED_PICTURE_DOCX: Document = Document {
    name: "cropped-picture.docx",
    build: build::docx_with_cropped_picture,
};

/// A Word document whose chart plots percentages, number first with its display beside it.
pub const PERCENTAGE_CHART_DOCX: Document = Document {
    name: "percentage-chart.docx",
    build: build::docx_with_percentage_chart,
};

/// A Word document whose charts reference an external workbook and the workbook the package
/// carries.
pub const EXTERNAL_CHART_DOCX: Document = Document {
    name: "external-chart.docx",
    build: build::docx_with_external_chart,
};

/// A workbook whose chart plots an indexed external workbook reference resolved through the
/// package's external link.
pub const EXTERNAL_CHART_XLSX: Document = Document {
    name: "external-chart.xlsx",
    build: build::xlsx_with_external_chart,
};

/// A Word document whose extended charts record every kind and layout fact the reading states.
pub const EXTENDED_CHART_DOCX: Document = Document {
    name: "extended-chart.docx",
    build: build::docx_with_extended_chart,
};

/// A Word document with placed embedded objects — a program object, an untyped fallback and a
/// package — and an ActiveX control.
pub const PLACED_OBJECT_DOCX: Document = Document {
    name: "placed-object.docx",
    build: build::docx_with_placed_object,
};

/// A PDF page with a clipped image, an unpainted resource image and readable text.
pub const IMAGE_EDGES_PDF: Document = Document {
    name: "image-edges.pdf",
    build: build::pdf_with_image_edges,
};

/// A PDF page whose painted forms reach the reading's form-visit cap.
pub const FORM_CAP_PDF: Document = Document {
    name: "form-cap.pdf",
    build: build::pdf_with_form_visits_cap,
};

/// A deck whose slides place a cropped, rotated and flipped picture.
pub const PLACED_PICTURE_PPTX: Document = Document {
    name: "placed-picture.pptx",
    build: build::pptx_with_placed_picture,
};

/// A workbook whose sheet anchors pictures by cell range, cell and absolute position.
pub const PLACED_PICTURE_XLSX: Document = Document {
    name: "placed-picture.xlsx",
    build: build::xlsx_with_placed_picture,
};

/// A workbook whose percentage-formatted cell states the number first and its display beside it.
pub const PERCENTAGE_CELL_XLSX: Document = Document {
    name: "percentage-cell.xlsx",
    build: build::xlsx_with_percentage_cell,
};

/// A Word document whose distinct cropped placements reach the reading's crop-decode cap.
pub const CROP_CAP_DOCX: Document = Document {
    name: "crop-cap.docx",
    build: build::docx_with_crop_cap,
};

/// A workbook whose sheets state conditional formats, data validations, panes, filters, hidden
/// lines, tables and hyperlinks of every kind the reader reports.
pub const SHEET_FEATURES_XLSX: Document = Document {
    name: "sheet-features.xlsx",
    build: build::xlsx_sheet_features,
};

/// A workbook whose one sheet passes every new sheet bound.
pub const SHEET_BOUNDS_XLSX: Document = Document {
    name: "sheet-bounds.xlsx",
    build: build::xlsx_sheet_bounds,
};

/// A workbook whose one sheet nests a subtree to exactly the vocabulary's element-depth bound.
pub const DEPTH_BOUND_XLSX: Document = Document {
    name: "depth-bound.xlsx",
    build: build::xlsx_depth_bound,
};

/// A workbook whose one sheet nests a subtree one element past the element-depth bound.
pub const DEPTH_PAST_XLSX: Document = Document {
    name: "depth-past.xlsx",
    build: build::xlsx_depth_past,
};

/// Every document a reading is recorded on, in the order it is recorded: the original corpus
/// first, the deeper-reading documents after it, and the fixed mutations last.
#[must_use]
pub fn reader_documents() -> Vec<Document> {
    let mut documents = vec![
        BASIC_DOCX,
        TABLE_DOCX,
        TEMPLATE_DOCX,
        PICTURE_DOCX,
        BASIC_XLSX,
        TEMPLATE_XLSX,
        BASIC_PPTX,
        TEMPLATE_PPTX,
        LAYOUT_DECK_PPTX,
        PPTX_MASTER_BACKGROUND,
        PPTX_TWO_TABLES,
        PPTX_WIDE_TABLE,
        LAYOUT_TEXT_PPTX,
        LAYOUT_WIDE_TABLE_PPTX,
        FIELD_ONLY_PPTX,
        SHAPES_XLSX,
        BROKEN_DRAWING_XLSX,
        DIAGRAM_STORIES_DOCX,
        VECTOR_DRAWING_DOCX,
        FAILED_VECTOR_DOCX,
        HIDDEN_STYLES_DOCX,
        BASIC_PDF,
        PICTURE_PDF,
        FORM_PDF,
        ANNOTATED_PDF,
        BROKEN_FORM_PDF,
        PARTIAL_TEXT_PDF,
        LOST_TEXT_PDF,
        UNDRAWN_PDF,
        TRUNCATED_PDF,
        PLAIN_TEXT,
        BINARY,
        LEGACY_DOC,
        LEGACY_XLS,
        LEGACY_PPT,
    ];
    documents.extend([
        TRACKED_DOCX,
        TRACKED_RENDER_DOCX,
        FOOTNOTE_HEAVY_DOCX,
        ENDNOTE_STORY_DOCX,
        HIDDEN_RUN_DOCX,
        COMMENT_THREAD_DOCX,
        COMMENT_CELL_XLSX,
        COMMENT_SLIDE_PPTX,
        DESCRIBED_DOCX,
        DESCRIPTION_ONLY_DOCX,
        TEXT_BOX_DOCX,
        DOCX_SYMBOLS,
        CHART_DOCX,
        EVERY_CHART_KIND_DOCX,
        BROKEN_CHART_DOCX,
        RICH_TABLE_DOCX,
        UNREFERENCED_NOTES_DOCX,
        ANONYMOUS_REVISION_DOCX,
        ALL_MEDIA_DOCX,
        RASTER_FORMATS_DOCX,
        MANY_PICTURES_DOCX,
        RICH_XLSX,
        SHEET_FEATURES_XLSX,
        SHEET_BOUNDS_XLSX,
        DEPTH_BOUND_XLSX,
        DEPTH_PAST_XLSX,
        COMMENTS_XLSX,
        CUT_STRINGS_XLSX,
        CUT_WORKBOOK_XLSX,
        CUT_RELATIONSHIPS_XLSX,
        PPTX_CUT_RELATIONSHIPS,
        PPTX_CUT_SLIDE,
        XLSX_CUT_SHEET,
        NO_SHEETS_XLSX,
        BROKEN_PARTS_XLSX,
        COLUMN_DEFINITIONS_XLSX,
        RANGE_BUDGET_XLSX,
        FORMULAS_XLSX,
        FORMULAS_DATES_XLSX,
        FORMULAS_MACRO_XLSX,
        FORMULAS_EXTERNAL_XLSX,
        FORMULAS_HIDDEN_XLSX,
        FORMULAS_TABLES_XLSX,
        FORMULAS_DERIVED_XLSX,
        FORMULAS_FAMILIES_XLSX,
        FORMULAS_ARRAYS_XLSX,
        FORMULAS_WITNESSES_XLSX,
        FORMULAS_BOUNDS_XLSX,
        ESCAPES_XLSX,
        RICH_PPTX,
        PPTX_CHART_COMBO,
        DIAGRAM_MEDIA_PPTX,
        MANY_PICTURES_PPTX,
        BROKEN_DECK_PPTX,
        MANY_IMAGES_PDF,
        INHERITED_IMAGE_PDF,
        PAGE_DICTIONARY_INLINE_BESIDE_A_REFERENCE_PDF,
        LONG_TEXT_PDF,
        TWO_COLUMNS_PDF,
        TAGGED_TWO_COLUMNS_PDF,
        COLUMNED_TABLE_PDF,
        RULED_TABLE_PDF,
        ROTATED_TWO_COLUMNS_PDF,
        RIGHT_TO_LEFT_TWO_COLUMNS_PDF,
        LARGE_IMAGE_PDF,
        OVER_FIFTY_MEGABYTES_PDF,
        ENCRYPTED_PDF,
        RICH_FORM_PDF,
        EVERY_ANNOTATION_PDF,
        MEDIA_ANNOTATION_PDF,
        ATTACHED_FILE_PDF,
        DESCRIBED_PDF,
        WITHOUT_MEDIA_BOX_PDF,
        FORM_NO_FIELDS_PDF,
        PUSHBUTTON_FORM_PDF,
        DEGENERATE_PAGE_PDF,
        EMPTY_FILE,
        EMPTY_ZIP_DOCX,
        PLAIN_ARCHIVE,
        RENAMED_PDF,
        CLAIMS_DOCX,
        PACKAGE_BIN,
        TRUNCATED_DOCX,
        TRUNCATED_XLSX,
        TRUNCATED_PPTX,
        SECRET_DOCX,
        LEGACY_DOC_CUT,
        LEGACY_DOC_STORIES,
        LEGACY_DOC_OLD_VERSION,
        LEGACY_DOC_CORRUPT,
        LEGACY_XLS_CUT,
        LEGACY_XLS_CORRUPT,
        LEGACY_XLS_CHART_SHEET,
        LEGACY_PPT_CUT,
        LEGACY_PPT_CORRUPT,
        LEGACY_PPT_NOTES,
        DOCX_MATH_FRACTION,
        DOCX_MATH_LONG,
        DOCX_MATH_STORY,
        PPTX_MATH,
        CROPPED_PICTURE_DOCX,
        PERCENTAGE_CHART_DOCX,
        EXTERNAL_CHART_DOCX,
        EXTERNAL_CHART_XLSX,
        EXTENDED_CHART_DOCX,
        CHART_NAMED_XLSX,
        CHART_MALFORMED_XLSX,
        PIVOTS_XLSX,
        MANY_PIVOTS_XLSX,
        PLACED_OBJECT_DOCX,
        IMAGE_EDGES_PDF,
        PLACED_PICTURE_PPTX,
        PLACED_PICTURE_XLSX,
        PERCENTAGE_CELL_XLSX,
        CROP_CAP_DOCX,
        FORM_CAP_PDF,
        OBJECT_PREVIEW_PPTX,
        OBJECTS_NAMED_PPTX,
    ]);
    documents.extend(mutations());
    documents
}

/// The fixed set of byte-level mutations over the generated documents.
#[must_use]
pub fn mutations() -> Vec<Document> {
    build::mutations()
}

/// The documents a writing case reads.
#[must_use]
pub fn writer_documents() -> Vec<Document> {
    vec![
        MERGE_A_PDF,
        MERGE_B_PDF,
        MERGE_C_PDF,
        ROTATED_PDF,
        REPEATED_PAGE_PDF,
        REPEATED_PAGE_ANNOTATED_PDF,
        RICH_PDF,
        NO_GEOMETRY_PDF,
        DAMAGED_SHIFTED_PDF,
        DAMAGED_NO_INDEX_PDF,
        DAMAGED_POINTER_PDF,
        DAMAGED_ROOT_PDF,
        TWO_CATALOGS_PDF,
        DAMAGED_INCREMENTAL_PDF,
        DAMAGED_LENGTH_SHORT_PDF,
        DAMAGED_LENGTH_LONG_PDF,
        DAMAGED_LENGTH_ABSENT_PDF,
        DAMAGED_LENGTH_LONG_MANY_PDF,
        OBJECT_STREAM_PDF,
        DAMAGED_OBJECT_STREAM_PDF,
        DAMAGED_INDEX_STREAM_PDF,
        DAMAGED_OBJECT_STREAM_LENGTH_PDF,
        OBJECT_STREAM_ASCII_HEX_PDF,
        OBJECT_STREAM_TRUNCATED_RUN_LENGTH_PDF,
        OBJECT_STREAM_TRUNCATED_FLATE_PDF,
        OBJECT_STREAM_INFLATED_PDF,
        OBJECT_STREAM_LZW_PDF,
        OBJECT_STREAM_LZW_PREDICTOR_PDF,
        DAMAGED_ENCRYPTED_PDF,
        DAMAGED_BODY_PDF,
        DAMAGED_INDEX_SYNTAX_PDF,
        BODY_UNPARSABLE_PDF,
        PAGE_UNPARSABLE_PDF,
        PAGE_TREE_NAMED_TWICE_PDF,
        PAGE_TREE_NAMES_ITSELF_PDF,
        PAGE_DICTIONARY_INLINE_PDF,
        PAGE_TREE_ROOT_WITHOUT_TYPE_PDF,
        CATALOG_WITHOUT_TYPE_PDF,
        GENERATION_OUT_OF_RANGE_PDF,
        DANGLING_REFERENCE_PDF,
        CONTENTS_DICTIONARY_PDF,
        CONTENTS_SELF_PDF,
        OBJECT_STREAM_DECODING_EIGHTY_MIB_PDF,
        OBJECT_NUMBERED_PAST_A_MILLION_PDF,
        PAGE_TREE_DEEP_PDF,
        OBJECT_NESTED_PAST_THE_BOUND_PDF,
        OBJECT_STREAM_ONE_OFFSET_PDF,
        PAGE_TREE_KIDS_BY_REFERENCE_PDF,
        PAGE_TREE_ROOT_BY_REFERENCE_PDF,
        MEDIA_BOX_BY_REFERENCE_PDF,
        DOCX_BODYLESS,
        DOCX_BREAKS,
        DOCX_BROKEN,
        DOCX_UNRELATED_UNSAFE,
        DOCX_RUN_PROPERTIES_BROKEN,
        DOCX_NUMBERING_BROKEN,
        DOCX_NUMBERING_MISSING_ROOT,
        DOCX_NOTES_NO_ROOT,
        DOCX_FONT_TABLE_NO_ROOT,
        DOCX_FONT_TABLE_BAD_ROOT,
        DOCX_COLUMNS,
        DOCX_EDIT,
        DOCX_UNSPLITTABLE_CARRIER,
        DOCX_TABLE_EDGES,
        DOCX_MACRO,
        DOCX_REVISIONS,
        DOCX_STRICT,
        XLSX_ALL_HIDDEN,
        XLSX_BAD_MERGE_REF,
        XLSX_BROKEN_MERGES,
        XLSX_EDIT,
        XLSX_FOREIGN_SHEET_ROOT,
        XLSX_MACRO,
        XLSX_NO_CONTENT_TYPES,
        XLSX_NO_FAMILY,
        XLSX_ONE_VISIBLE,
        XLSX_ONLY_SHEET,
        XLSX_SELF_CLOSING,
        SHARED_COMMENTS_XLSX,
        XLSX_UNCLOSED_MERGE_CELL,
        OPTION_FORM_PDF,
        EMPTY_CHOICE_FORM_PDF,
        HYBRID_FORM_PDF,
        HYBRID_DIRECT_FORM_PDF,
        PAIRED_OPTIONS_FORM_PDF,
        BROKEN_PAIR_OPTIONS_FORM_PDF,
        PAIRED_RADIO_FORM_PDF,
        RECTLESS_FORM_PDF,
        RECTLESS_BUTTON_FORM_PDF,
        RECTLESS_FLAT_FORM_PDF,
        MULTILINE_FORM_PDF,
        STATED_SIZE_FORM_PDF,
        MAX_LENGTH_FORM_PDF,
        COMBED_FORM_PDF,
        COMBED_OVERFLOW_FORM_PDF,
        PUSHBUTTON_CAPTION_FORM_PDF,
        RADIO_OPTIONS_FORM_PDF,
        RADIO_OUTRUN_FORM_PDF,
        STATE_APPEARANCE_FORM_PDF,
        SIGNATURE_FORM_PDF,
        LISTED_FIELD_FORM_PDF,
        MISPLACED_FORM_PDF,
        PICTURE_PNG,
        PICTURE_JPEG,
        PICTURE_BROKEN_PNG,
        PICTURE_STALE_CRC_PNG,
        PICTURE_WEBP,
        PICTURE_PIXEL,
        PICTURE_TALL,
        PICTURE_LARGE,
        PICTURE_BMP,
        PPTX_NO_SIZE,
        PPTX_NO_LAYOUT,
        PPTX_UNLISTED_MASTER,
        PPTX_NO_NOTES_MASTER,
        PPTX_MISSING_NOTES,
        PPTX_NO_CONTENT_TYPES,
        PPTX_LIST_DISAGREES,
        PPTX_LIST_REORDERED,
        PPTX_SECTIONS,
        PPTX_MACRO,
        PPTX_SIGNED,
        PPTX_ASSETS,
        PPTX_RUNS,
        PPTX_TABLE,
        PPTX_BOXES,
        PPTX_NO_SHAPE_TREE,
        PPTX_NOTES_NO_BODY,
        PPTX_SLIDE_OUTSIDE,
        PPTX_BROKEN_SLOT,
        PPTX_NO_SLIDE_LIST,
        PPTX_NOTES_TWO,
        PPTX_TWO_NOTES_MASTERS,
        FILL_PARTS_DOCX,
        FILL_TAGS_DOCX,
        FILL_SECTIONS_DOCX,
        FILL_ROWS_DOCX,
        FILL_NESTED_DOCX,
        FILL_LIST_DOCX,
        FILL_REPEATED_SECTION_DOCX,
        FILL_NEXT_PAGE_DOCX,
        FILL_MISSING_DOCX,
        FILL_PLAIN_DOCX,
        FILL_DOT_DOCX,
        FILL_TABLES_DOCX,
        FILL_MACRO_DOCM,
        FILL_TEMPLATE_DOCX,
        FILL_SIGNED_DOCX,
        FILL_NO_MAIN_DOCX,
        FILL_HEADER_ONLY_DOCX,
        FILL_UNREADABLE_DOCX,
        FILL_ARCHIVE_DOCX,
        FILL_UNCLOSED_DOCX,
        FILL_DUPLICATE_OPEN_DOCX,
        FILL_DUPLICATE_CLOSE_DOCX,
        FILL_UNOPENED_DOCX,
        FILL_UNCLOSED_LOOP_DOCX,
        FILL_UNOPENED_LOOP_DOCX,
        FILL_MISMATCH_CLOSE_DOCX,
        FILL_LOOP_POSITION_DOCX,
        FILL_RAW_TEXT_DOCX,
        FILL_RAW_VALUE_DOCX,
        FILL_CORRUPT_DOCX,
        FILL_DELIMITER_DOCX,
        FILL_MULTI_ERROR_DOCX,
        FILL_BAD_DELIMITERS_DOCX,
        FILL_INVALID_XML_DOCX,
        FILL_MALFORMED_XML_DOCX,
        FILL_COMPILE_BEFORE_RENDER_DOCX,
        FILL_RAW_NOT_IN_PARAGRAPH_DOCX,
        FILL_THROWN_BEFORE_POSTPARSE_DOCX,
        FILL_RAW_TWO_IN_PARAGRAPH_DOCX,
        FILL_RAW_TWO_OUTSIDE_DOCX,
        FILL_RAW_AND_SECTION_DOCX,
        FILL_TAG_NOT_FOUND_DOCX,
        FILL_UNBALANCED_LOOPS_DOCX,
        FILL_PREFIX_DELIMITERS_DOCX,
        FILL_UNTERMINATED_UNCLOSED_DOCX,
        FILL_UNTERMINATED_UNOPENED_DOCX,
        FILL_TWO_MAIN_PARTS_DOCX,
        FILL_TWO_MAIN_SECTIONS_DOCX,
        FILL_SECTION_OUTSIDE_BODY_DOCX,
        FILL_OWN_SECTIONS_DOCX,
        FILL_UNTERMINATED_DELIMITER_DOCX,
        FILL_UNTERMINATED_DELIMITER_THEN_TAG_DOCX,
        FILL_UNTERMINATED_AFTER_TAG_DOCX,
        FILL_SCOPE_DOCX,
        FILL_EMPTY_ZIP,
        DECK_AS_DOCX,
        WORD_AS_PPTX,
        FILL_TAGS_PPTX,
        FILL_TABLE_PPTX,
        FILL_TWO_ROW_TABLE_PPTX,
        FILL_NOTES_PPTX,
        FILL_MACRO_PPTM,
        FILL_SLIDE_ONLY_PPTX,
        FILL_STRINGS_XLSX,
        FILL_ODD_SHEETS_XLSX,
        FILL_ORDER_XLSX,
        FILL_DUPLICATE_XLSX,
        FILL_NO_CONTENT_TYPES_XLSX,
        FILL_NUMBERED_XLSX,
        FILL_TOP_ROW_XLSX,
        FILL_NUMBER_XLSX,
        FILL_FORMULA_XLSX,
        FILL_MACRO_XLSX,
        FILL_MACRO_PLAIN_XLSX,
        FILL_SIGNED_XLSX,
        FILL_TEMPLATE_TYPE_XLSX,
        FILL_WORD_AS_XLSX,
        FILL_UNREADABLE_XLSX,
        FILL_ZERO_XLSX,
        CHARTS_EDIT_XLSX,
        CHART_UNRESOLVED_XLSX,
        MANY_CHARTS_XLSX,
        PIVOT_EDIT_XLSX,
        PIVOT_SHIFT_XLSX,
        PIVOT_AMBIGUOUS_XLSX,
        PIVOTS_SHARED_XLSX,
        PIVOT_MALFORMED_XLSX,
        CHART_SHEET_XLSX,
        PICTURE_OVERSIZE,
    ]
}
