//! The coverage ledger: for every mark a reading prints, the generated document whose recorded
//! reading contains it; for every mark a writing operation prints, the recorded case whose
//! recorded answer contains it; and for every mark a render prints, the generated document whose
//! render carries it.
//!
//! The key list is the vocabulary's own — every `marks` entry whose `printed_by` names the
//! reading or the writing, together with the marks the `rules` section states and `derived_marks`
//! says that side prints — so a mark added to the vocabulary without a witness is visible here
//! rather than silently uncovered. Each [`Witness`] names the mark, the generated document
//! and the concrete rendering that document's reading carries; each [`WritingWitness`] names the
//! mark, the recorded case's slug and the rendering that case's answer carries; each
//! [`Unproducible`] / [`Unreached`] names a mark a synthesized document or a generated request
//! genuinely cannot raise and says why; a rendering mark no generated document raises is named the
//! same way.
//!
//! This module is a reviewed statement, not a test: it holds no assertion and reads nothing at run
//! time. The documents it names are built by [`super::build`] and listed by
//! [`super::reader_documents`], so a witness is checkable against the very bytes the comparison
//! records.

/// One mark and the generated document whose reading, answer or render states it.
pub struct Witness {
    /// The vocabulary key, as it appears under `marks`.
    pub mark: &'static str,
    /// The generated document's name, as [`super::documents`] lists it: a reading document or one
    /// the writing half's cases build.
    pub document: &'static str,
    /// The mark rendered with concrete values, as that document's reading, answer or render
    /// prints it.
    pub witness: &'static str,
}

/// The marks no synthesized document or recorded request can carry, and why: a reading's, a writing
/// operation's or a render's. One table serves all three ledgers.
pub struct Unproducible {
    /// Why nothing the recorded comparison generates can raise them, in one sentence.
    pub reason: &'static str,
    /// The vocabulary keys, as they appear under `marks`.
    pub marks: &'static [&'static str],
}

/// The writing marks no generated request reaches, and why.
pub struct Unreached {
    /// Why no recorded request can raise these marks, in one sentence.
    pub reason: &'static str,
    /// The vocabulary keys, as they appear under `marks`.
    pub marks: &'static [&'static str],
}

/// Every reading mark, with the document that witnesses it.
pub const WITNESSES: &[Witness] = &[
    Witness {
        mark: "equation",
        document: "math-fraction.docx",
        witness: r"[equation: \frac{a+b}{2}]",
    },
    Witness {
        mark: "equation_cut",
        document: "math-long.docx",
        witness: "[equation: aaaa",
    },
    Witness {
        mark: "block_annotations",
        document: "every-annotation.pdf",
        witness: "Annotations:",
    },
    Witness {
        mark: "block_defined_names",
        document: "rich.xlsx",
        witness: "Defined names:",
    },
    Witness {
        mark: "block_description",
        document: "described.pdf",
        witness: "Description:",
    },
    Witness {
        mark: "block_form_fields",
        document: "rich-form.pdf",
        witness: "Form fields:",
    },
    Witness {
        mark: "block_page",
        document: "basic.pdf",
        witness: "Page 1:",
    },
    Witness {
        mark: "block_table",
        document: "table.docx",
        witness: "Table 1:",
    },
    Witness {
        mark: "block_table_cell",
        document: "table.docx",
        witness: "C1: Header A",
    },
    Witness {
        mark: "block_table_cell_marks",
        document: "rich-table.docx",
        witness: "C1 (deleted 3, merge revised 4): Gone",
    },
    Witness {
        mark: "block_table_revised",
        document: "rich-table.docx",
        witness: "Table 1 (formatting revised 1):",
    },
    Witness {
        mark: "block_table_row",
        document: "table.docx",
        witness: "  R1: C1: Header A | C2: Header B",
    },
    Witness {
        mark: "block_table_row_marks",
        document: "rich-table.docx",
        witness: "R2 (inserted 2): C1: Inserted row | C2: Second | C3: Third",
    },
    Witness {
        mark: "block_table_summary",
        document: "table.docx",
        witness: "Table 1: 2 rows, 2 columns",
    },
    Witness {
        mark: "block_table_summary_revised",
        document: "rich-table.docx",
        witness: "Table 1 (formatting revised 1): 4 rows, 3 columns",
    },
    Witness {
        mark: "chart_excess",
        document: "chart.docx",
        witness: "3 more value(s)",
    },
    Witness {
        mark: "chart_header",
        document: "every-chart-kind.docx",
        witness: "Chart 2:",
    },
    Witness {
        mark: "chart_header_kind",
        document: "chart.docx",
        witness: "Chart 1 (column chart):",
    },
    Witness {
        mark: "chart_kind_area",
        document: "every-chart-kind.docx",
        witness: "area chart",
    },
    Witness {
        mark: "chart_kind_area_3d",
        document: "every-chart-kind.docx",
        witness: "3-D area chart",
    },
    Witness {
        mark: "chart_kind_bar",
        document: "every-chart-kind.docx",
        witness: "bar chart",
    },
    Witness {
        mark: "chart_kind_bar_3d",
        document: "every-chart-kind.docx",
        witness: "3-D bar chart",
    },
    Witness {
        mark: "chart_kind_bar_of_pie",
        document: "every-chart-kind.docx",
        witness: "bar-of-pie chart",
    },
    Witness {
        mark: "chart_kind_bubble",
        document: "every-chart-kind.docx",
        witness: "bubble chart",
    },
    Witness {
        mark: "chart_kind_column",
        document: "chart.docx",
        witness: "column chart",
    },
    Witness {
        mark: "chart_kind_column_3d",
        document: "every-chart-kind.docx",
        witness: "3-D column chart",
    },
    Witness {
        mark: "chart_kind_doughnut",
        document: "every-chart-kind.docx",
        witness: "doughnut chart",
    },
    Witness {
        mark: "chart_kind_grouping_percent",
        document: "every-chart-kind.docx",
        witness: "100% stacked ",
    },
    Witness {
        mark: "chart_kind_grouping_stacked",
        document: "every-chart-kind.docx",
        witness: "stacked ",
    },
    Witness {
        mark: "chart_kind_line",
        document: "every-chart-kind.docx",
        witness: "line chart",
    },
    Witness {
        mark: "chart_kind_line_3d",
        document: "every-chart-kind.docx",
        witness: "3-D line chart",
    },
    Witness {
        mark: "chart_kind_pie",
        document: "every-chart-kind.docx",
        witness: "pie chart",
    },
    Witness {
        mark: "chart_kind_pie_3d",
        document: "every-chart-kind.docx",
        witness: "3-D pie chart",
    },
    Witness {
        mark: "chart_kind_pie_of_pie",
        document: "every-chart-kind.docx",
        witness: "pie-of-pie chart",
    },
    Witness {
        mark: "chart_kind_radar",
        document: "every-chart-kind.docx",
        witness: "radar chart",
    },
    Witness {
        mark: "chart_kind_scatter",
        document: "every-chart-kind.docx",
        witness: "scatter chart",
    },
    Witness {
        mark: "chart_kind_stock",
        document: "every-chart-kind.docx",
        witness: "stock chart",
    },
    Witness {
        mark: "chart_kind_surface",
        document: "every-chart-kind.docx",
        witness: "surface chart",
    },
    Witness {
        mark: "chart_kind_surface_3d",
        document: "every-chart-kind.docx",
        witness: "3-D surface chart",
    },
    Witness {
        mark: "chart_label",
        document: "chart.docx",
        witness: "Label: Q1 total",
    },
    Witness {
        mark: "chart_label_line",
        document: "chart.docx",
        witness: "Label: Q1 total",
    },
    Witness {
        mark: "chart_no_values",
        document: "broken-chart.docx",
        witness: "(no values in the chart part)",
    },
    Witness {
        mark: "chart_noun_series",
        document: "every-chart-kind.docx",
        witness: "2 more series",
    },
    Witness {
        mark: "chart_noun_text",
        document: "every-chart-kind.docx",
        witness: "1 more text(s)",
    },
    Witness {
        mark: "chart_noun_value",
        document: "chart.docx",
        witness: "3 more value(s)",
    },
    Witness {
        mark: "chart_series_excess",
        document: "chart.docx",
        witness: ", 3 more value(s)",
    },
    Witness {
        mark: "chart_series_line",
        document: "chart.docx",
        witness: "Series \"Revenue\": Jan: 10, Feb: 20",
    },
    Witness {
        mark: "chart_series_missing",
        document: "every-chart-kind.docx",
        witness: "Series \"Named but empty\": North, South (no values in the chart part)",
    },
    Witness {
        mark: "chart_series_named",
        document: "chart.docx",
        witness: "Series \"Revenue\":",
    },
    Witness {
        mark: "chart_series_numbered",
        document: "broken-chart.docx",
        witness: "Series 1:",
    },
    Witness {
        mark: "chart_series_point",
        document: "chart.docx",
        witness: "Jan: 10",
    },
    Witness {
        mark: "chart_size",
        document: "broken-chart.docx",
        witness: "(size 12)",
    },
    Witness {
        mark: "chart_text",
        document: "chart.docx",
        witness: "Text: Month",
    },
    Witness {
        mark: "chart_text_line",
        document: "chart.docx",
        witness: "Text: Month",
    },
    Witness {
        mark: "chart_title",
        document: "chart.docx",
        witness: "Title: Quarterly sales",
    },
    Witness {
        mark: "chart_title_line",
        document: "chart.docx",
        witness: "Title: Quarterly sales",
    },
    Witness {
        mark: "chart_unreadable",
        document: "broken-chart.docx",
        witness: "(the chart part could not be read)",
    },
    Witness {
        mark: "chart_unreadable_line",
        document: "broken-chart.docx",
        witness: "Chart 1: (the chart part could not be read)",
    },
    Witness {
        mark: "chart_values_attached",
        document: "broken-chart.docx",
        witness: "(values only in the attached table)",
    },
    Witness {
        mark: "table_cell_part_of",
        document: "rich-table.docx",
        witness: "(part of R3C2)",
    },
    Witness {
        mark: "table_cell_spans",
        document: "rich-table.docx",
        witness: "(spans C1-C2)",
    },
    Witness {
        mark: "docx_comment_reference_ends",
        document: "tracked.docx",
        witness: "[comment 1 ends]",
    },
    Witness {
        mark: "docx_comment_reference_starts",
        document: "tracked.docx",
        witness: "[comment 1 starts]",
    },
    Witness {
        mark: "docx_comment_reply",
        document: "comment-thread.docx",
        witness: "reply to Comment 1",
    },
    Witness {
        mark: "docx_del_close",
        document: "tracked.docx",
        witness: "[/del 4]",
    },
    Witness {
        mark: "docx_del_open",
        document: "tracked.docx",
        witness: "[del 4]",
    },
    Witness {
        mark: "field",
        document: "text-box.docx",
        witness: "[field PAGE \\* MERGEFORMAT]",
    },
    Witness {
        mark: "field_empty",
        document: "text-box.docx",
        witness: "[field]",
    },
    Witness {
        mark: "docx_format_paragraph",
        document: "tracked.docx",
        witness: "[fmt ¶ 1]",
    },
    Witness {
        mark: "docx_format_run",
        document: "tracked.docx",
        witness: "[fmt 2]",
    },
    Witness {
        mark: "docx_format_section",
        document: "tracked.docx",
        witness: "[fmt section 10]",
    },
    Witness {
        mark: "docx_hidden_close",
        document: "hidden-run.docx",
        witness: "[/hidden]",
    },
    Witness {
        mark: "docx_hidden_open",
        document: "hidden-run.docx",
        witness: "[hidden]",
    },
    Witness {
        mark: "docx_heading",
        document: "basic.docx",
        witness: "[heading 1] ",
    },
    Witness {
        mark: "docx_ins_close",
        document: "tracked.docx",
        witness: "[/ins 3]",
    },
    Witness {
        mark: "docx_ins_open",
        document: "tracked.docx",
        witness: "[ins 3]",
    },
    Witness {
        mark: "docx_link",
        document: "text-box.docx",
        witness: "(link: https://example.com/report)",
    },
    Witness {
        mark: "docx_link_internal",
        document: "text-box.docx",
        witness: "(link: internal)",
    },
    Witness {
        mark: "docx_link_prefix",
        document: "text-box.docx",
        witness: "(link: ",
    },
    Witness {
        mark: "docx_mark_deleted",
        document: "rich-table.docx",
        witness: "deleted 3",
    },
    Witness {
        mark: "docx_mark_formatting_revised",
        document: "rich-table.docx",
        witness: "formatting revised 5",
    },
    Witness {
        mark: "docx_mark_inserted",
        document: "rich-table.docx",
        witness: "inserted 2",
    },
    Witness {
        mark: "docx_mark_merge_revised",
        document: "rich-table.docx",
        witness: "merge revised 4",
    },
    Witness {
        mark: "docx_moved_away_close",
        document: "tracked.docx",
        witness: "[/moved-away 5]",
    },
    Witness {
        mark: "docx_moved_away_open",
        document: "tracked.docx",
        witness: "[moved-away 5]",
    },
    Witness {
        mark: "docx_moved_here_close",
        document: "tracked.docx",
        witness: "[/moved-here 5]",
    },
    Witness {
        mark: "docx_moved_here_open",
        document: "tracked.docx",
        witness: "[moved-here 5]",
    },
    Witness {
        mark: "docx_not_referenced",
        document: "tracked.docx",
        witness: "not referenced in the text",
    },
    Witness {
        mark: "docx_note_block",
        document: "basic.docx",
        witness: "Footnote 1:",
    },
    Witness {
        mark: "docx_note_block_extras",
        document: "tracked.docx",
        witness: "Comment 3 (Maria, not referenced in the text):",
    },
    Witness {
        mark: "docx_note_kind_comment",
        document: "tracked.docx",
        witness: "[comment 2]",
    },
    Witness {
        mark: "docx_note_kind_endnote",
        document: "unreferenced-notes.docx",
        witness: "[endnote ?]",
    },
    Witness {
        mark: "docx_note_kind_footnote",
        document: "tracked.docx",
        witness: "[footnote ?]",
    },
    Witness {
        mark: "docx_note_reference",
        document: "tracked.docx",
        witness: "[comment 2]",
    },
    Witness {
        mark: "docx_note_reference_unknown",
        document: "tracked.docx",
        witness: "[footnote ?]",
    },
    Witness {
        mark: "docx_para_mark_del",
        document: "tracked.docx",
        witness: "[del ¶ 8]",
    },
    Witness {
        mark: "docx_para_mark_ins",
        document: "tracked.docx",
        witness: "[ins ¶ 7]",
    },
    Witness {
        mark: "docx_para_mark_moved_away",
        document: "tracked.docx",
        witness: "[moved-away ¶ 9]",
    },
    Witness {
        mark: "docx_para_mark_moved_here",
        document: "tracked.docx",
        witness: "[moved-here ¶ 9]",
    },
    Witness {
        mark: "docx_story_numbered",
        document: "basic.docx",
        witness: "Footnote 1",
    },
    Witness {
        mark: "docx_story_numbered_variants",
        document: "tracked.docx",
        witness: "Comment 3 (Maria, not referenced in the text):",
    },
    Witness {
        mark: "docx_story_variants",
        document: "basic.docx",
        witness: "Header (default):",
    },
    Witness {
        mark: "table_column_noun",
        document: "rich-table.docx",
        witness: "column",
    },
    Witness {
        mark: "table_row_noun",
        document: "rich-table.docx",
        witness: "row",
    },
    Witness {
        mark: "docx_tally_deletion",
        document: "tracked.docx",
        witness: "2 deletions",
    },
    Witness {
        mark: "docx_tally_formatting",
        document: "tracked.docx",
        witness: "3 formatting changes",
    },
    Witness {
        mark: "docx_tally_insertion",
        document: "tracked.docx",
        witness: "3 insertions",
    },
    Witness {
        mark: "docx_tally_move",
        document: "tracked.docx",
        witness: "2 moves",
    },
    Witness {
        mark: "docx_text_box",
        document: "text-box.docx",
        witness: "[text box]",
    },
    Witness {
        mark: "docx_tracked_changes",
        document: "anonymous-revision.docx",
        witness: "Unaccepted tracked changes: 1 insertion.",
    },
    Witness {
        mark: "docx_tracked_changes_authors",
        document: "tracked.docx",
        witness: "Unaccepted tracked changes: 3 insertions, 2 deletions, 2 moves, 3 formatting changes (authors: Anna Petrova, Ivan Petrov).",
    },
    Witness {
        mark: "formula_reason_array",
        document: "formulas-tables.xlsx",
        witness: "A11: =SEQUENCE(2000000) (not computed: the array is larger than the engine's bound)",
    },
    Witness {
        mark: "formula_reason_arguments",
        document: "formulas-bounds.xlsx",
        witness: "(not computed: a call states more arguments than the engine's bound)",
    },
    Witness {
        mark: "formula_reason_circular",
        document: "formulas-hidden.xlsx",
        witness: "B1: =B1+1 (not computed: a circular reference and the workbook does not iterate)",
    },
    Witness {
        mark: "formula_reason_depth",
        document: "formulas-tables.xlsx",
        witness: "A13: =(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))) (not computed: the formula is nested past the engine's depth bound)",
    },
    Witness {
        mark: "formula_reason_external",
        document: "formulas-external.xlsx",
        witness: "A1: =[Book1.xlsx]Sheet1!A1 (not computed: a reference to another workbook)",
    },
    Witness {
        mark: "formula_reason_function",
        document: "formulas.xlsx",
        witness: "C2: =CONVERT(1,2,3) (not computed: CONVERT is not implemented)",
    },
    Witness {
        mark: "formula_reason_environment",
        document: "formulas-families.xlsx",
        witness: "C14: =CELL(\"width\") (not computed: the answer is the caller's environment — a file name, a directory or a column width — which the engine does not read)",
    },
    Witness {
        mark: "formula_reason_text",
        document: "formulas-bounds.xlsx",
        witness: "(not computed: the formula's text is longer than the engine's bound)",
    },
    Witness {
        mark: "formula_reason_structured",
        document: "formulas-tables.xlsx",
        witness: "A10: =NOSUCHTABLE[Column] (not computed: a structured reference the engine cannot resolve)",
    },
    Witness {
        mark: "formula_reason_syntax",
        document: "formulas-tables.xlsx",
        witness: "A9: =1+ (not computed: the formula is not one the engine can read)",
    },
    Witness {
        mark: "formula_reason_vba",
        document: "formulas-macro.xlsx",
        witness: "A1: =MyUDF(1) (not computed: a macro function)",
    },
    Witness {
        mark: "formula_reason_volatile",
        document: "formulas.xlsx",
        witness: "A1: =TODAY() (not computed: a volatile function with no instant stated)",
    },
    Witness {
        mark: "formula_reason_xlm",
        document: "formulas-macro.xlsx",
        witness: "A1: =1+1 (not computed: an XLM macro sheet)",
    },
    Witness {
        mark: "formula_seed_derived",
        document: "formulas-tables.xlsx",
        witness: "the random functions used a seed derived from the shape of the document's formulas",
    },
    Witness {
        mark: "legacy_note_doc_cut",
        document: "legacy-cut.doc",
        witness: "the reader stopped early — some of the document's text may be missing",
    },
    Witness {
        mark: "legacy_note_ppt_cut",
        document: "legacy-cut.ppt",
        witness: "the reader stopped early — some of the presentation's text may be missing",
    },
    Witness {
        mark: "legacy_note_xls_chart_text",
        document: "legacy-chart.xls",
        witness: "the workbook holds text from its charts (chart titles, series and trendline names, and axis titles), which is not extracted",
    },
    Witness {
        mark: "legacy_note_xls_cut",
        document: "legacy-cut.xls",
        witness: "the workbook was cut short — later sheets or cells may be missing",
    },
    Witness {
        mark: "note_page_noun_many",
        document: "without-media-box.pdf",
        witness: "pages",
    },
    Witness {
        mark: "note_page_noun_one",
        document: "partial-text.pdf",
        witness: "page",
    },
    Witness {
        mark: "note_page_text_lost",
        document: "without-media-box.pdf",
        witness: "the text of pages 1, 2 could not be read (2 of 2 pages)",
    },
    Witness {
        mark: "note_page_text_partial",
        document: "partial-text.pdf",
        witness: "the text of page 1 could not be read in full (1 of 1 pages)",
    },
    Witness {
        mark: "note_pages_unaligned",
        document: "page-dictionary-inline-beside-a-reference.pdf",
        witness: "the page tree and the text reader name different pages, so page text and page \
                  pictures may be numbered differently",
    },
    Witness {
        mark: "note_pdf_annotations_truncated",
        document: "every-annotation.pdf",
        witness: "only the first 1000 annotations were read",
    },
    Witness {
        mark: "note_pdf_fields_truncated",
        document: "rich-form.pdf",
        witness: "only the first 1000 form fields were read",
    },
    Witness {
        mark: "note_pdf_options_truncated",
        document: "rich-form.pdf",
        witness: "only the first 100 options of a form field were listed",
    },
    Witness {
        mark: "note_skipped_failed",
        document: "many-images.pdf",
        witness: "that could not be extracted",
    },
    Witness {
        mark: "note_skipped_images",
        document: "many-images.pdf",
        witness: "skipped 1 embedded image(s) in a format this pipeline cannot convert",
    },
    Witness {
        mark: "note_picture_frames",
        document: "raster-formats.docx",
        witness: "holds 2 images; the primary one is shown",
    },
    Witness {
        mark: "note_skipped_oversized",
        document: "many-images.pdf",
        witness: "over the image size limit",
    },
    Witness {
        mark: "note_skipped_unsupported",
        document: "many-images.pdf",
        witness: "in a format this pipeline cannot convert",
    },
    Witness {
        mark: "note_slide_comments_unreadable",
        document: "broken-deck.pptx",
        witness: "slide 4 comments could not be read",
    },
    Witness {
        mark: "note_slide_notes_unreadable",
        document: "broken-deck.pptx",
        witness: "slide 3 notes could not be read",
    },
    Witness {
        mark: "note_slide_rels_unreadable",
        document: "broken-deck.pptx",
        witness: "slide 5 relationships could not be read",
    },
    Witness {
        mark: "note_slide_table_columns_left_out",
        document: "wide-table.pptx",
        witness: "slide 1: 2 columns left out of table 1: the table states more columns than this reader reads",
    },
    Witness {
        mark: "note_slide_unreadable",
        document: "broken-deck.pptx",
        witness: "slide 1 could not be read",
    },
    Witness {
        mark: "note_xlsx_cells_lost",
        document: "cut-strings.xlsx",
        witness: "1 cell(s) left out: the shared string table does not provide their text",
    },
    Witness {
        mark: "note_xlsx_columns_late",
        document: "column-definitions.xlsx",
        witness: "sheet \"Data\": 1 column definition(s) left out: the sheet writes them after its data, where they reach no cell of it",
    },
    Witness {
        mark: "note_xlsx_columns_lost",
        document: "column-definitions.xlsx",
        witness: "sheet \"Data\": 2 column definition(s) left out: the columns they hide or style are not ones this reader can place",
    },
    Witness {
        mark: "note_xlsx_columns_partial",
        document: "column-definitions.xlsx",
        witness: "sheet \"Data\": 1 column definition(s) cover a range whose end this reader cannot place, so only the column each one starts at is hidden or styled",
    },
    Witness {
        mark: "note_xlsx_comment_authors_lost",
        document: "comments.xlsx",
        witness: "sheet \"Data\": 1 comment author(s) could not be resolved",
    },
    Witness {
        mark: "note_xlsx_comments_lost",
        document: "comments.xlsx",
        witness: "sheet \"Data\": 1 comment(s) left out: the cell they name is not one this reader can resolve",
    },
    Witness {
        mark: "note_xlsx_comments_unreadable",
        document: "broken-parts.xlsx",
        witness: "sheet \"BadComments\": its comments could not be read",
    },
    Witness {
        mark: "note_xlsx_links_lost",
        document: "rich.xlsx",
        witness: "sheet \"Data\": 1 link(s) left out: the target or the cell range it names is not one this reader can resolve",
    },
    Witness {
        mark: "note_xlsx_marks_dropped",
        document: "range-budget.xlsx",
        witness: "sheet \"Data\": later merged ranges and links left out: the sheet declares more of them than this reader marks",
    },
    Witness {
        mark: "note_xlsx_merges_lost",
        document: "column-definitions.xlsx",
        witness: "sheet \"Data\": 2 merged range(s) left out: the cell range they name is not one this reader can mark",
    },
    Witness {
        mark: "note_xlsx_sheet_rels_unreadable",
        document: "broken-parts.xlsx",
        witness: "sheet \"BadRelsPage\": its relationships could not be read",
    },
    Witness {
        mark: "note_xlsx_sheet_unreadable",
        document: "broken-parts.xlsx",
        witness: "sheet \"Broken\" could not be read",
    },
    Witness {
        mark: "note_xlsx_threaded_comments_unreadable",
        document: "broken-parts.xlsx",
        witness: "sheet \"BadThread\": its threaded comments could not be read",
    },
    Witness {
        mark: "number_computed_mark",
        document: "formulas-derived.xlsx",
        witness: "6 (=SUM(A1:A3)) (computed number, format not shown)",
    },
    Witness {
        mark: "number_stored_mark",
        document: "rich.xlsx",
        witness: " (stored number, format not shown)",
    },
    Witness {
        mark: "part_cut",
        document: "cut-relationships.xlsx",
        witness: "the part xl/_rels/workbook.xml.rels is cut short, so what it states after that point is not read",
    },
    Witness {
        mark: "part_too_deep",
        document: "depth-past.xlsx",
        witness: "the part xl/worksheets/sheet1.xml nests past",
    },
    Witness {
        mark: "pdf_annotation",
        document: "every-annotation.pdf",
        witness: "note on page 1",
    },
    Witness {
        mark: "pdf_annotation_author",
        document: "every-annotation.pdf",
        witness: "note (Ivan Petrov) on page 1",
    },
    Witness {
        mark: "pdf_annotation_caret",
        document: "every-annotation.pdf",
        witness: "caret on page 1",
    },
    Witness {
        mark: "pdf_annotation_circle",
        document: "every-annotation.pdf",
        witness: "circle on page 1",
    },
    Witness {
        mark: "pdf_annotation_free_text",
        document: "every-annotation.pdf",
        witness: "free text on page 1",
    },
    Witness {
        mark: "pdf_annotation_highlight",
        document: "every-annotation.pdf",
        witness: "highlight on page 1",
    },
    Witness {
        mark: "pdf_annotation_ink",
        document: "every-annotation.pdf",
        witness: "ink on page 1",
    },
    Witness {
        mark: "pdf_annotation_line",
        document: "every-annotation.pdf",
        witness: "line on page 1",
    },
    Witness {
        mark: "pdf_annotation_note",
        document: "every-annotation.pdf",
        witness: "note on page 1",
    },
    Witness {
        mark: "pdf_annotation_polygon",
        document: "every-annotation.pdf",
        witness: "polygon on page 1",
    },
    Witness {
        mark: "pdf_annotation_polyline",
        document: "every-annotation.pdf",
        witness: "polyline on page 1",
    },
    Witness {
        mark: "pdf_annotation_signature",
        document: "every-annotation.pdf",
        witness: "signature on page 1",
    },
    Witness {
        mark: "pdf_annotation_square",
        document: "every-annotation.pdf",
        witness: "square on page 1",
    },
    Witness {
        mark: "pdf_annotation_squiggly",
        document: "every-annotation.pdf",
        witness: "squiggly underline on page 1",
    },
    Witness {
        mark: "pdf_annotation_stamp",
        document: "every-annotation.pdf",
        witness: "stamp on page 1",
    },
    Witness {
        mark: "pdf_annotation_strikeout",
        document: "every-annotation.pdf",
        witness: "strikeout on page 1",
    },
    Witness {
        mark: "pdf_annotation_text",
        document: "every-annotation.pdf",
        witness: "note on page 1:",
    },
    Witness {
        mark: "pdf_annotation_underline",
        document: "every-annotation.pdf",
        witness: "underline on page 1",
    },
    Witness {
        mark: "pdf_checkbox_state",
        document: "rich-form.pdf",
        witness: "checked (A)",
    },
    Witness {
        mark: "pdf_checked",
        document: "rich-form.pdf",
        witness: "agree (checkbox) on page 1: checked",
    },
    Witness {
        mark: "pdf_description_entry",
        document: "described.pdf",
        witness: "title: Quarterly report",
    },
    Witness {
        mark: "pdf_field",
        document: "rich-form.pdf",
        witness: "name (text) on page 1: Ada",
    },
    Witness {
        mark: "pdf_field_no_page",
        document: "rich-form.pdf",
        witness: "pageless (text): (no value)",
    },
    Witness {
        mark: "pdf_field_no_value",
        document: "rich-form.pdf",
        witness: "(no value)",
    },
    Witness {
        mark: "pdf_field_not_fillable",
        document: "rich-form.pdf",
        witness: "; not fillable",
    },
    Witness {
        mark: "pdf_field_options",
        document: "rich-form.pdf",
        witness: "; options: option 0, option 1",
    },
    Witness {
        mark: "pdf_field_options_truncated",
        document: "rich-form.pdf",
        witness: ", …",
    },
    Witness {
        mark: "pdf_field_unnamed",
        document: "rich-form.pdf",
        witness: "unnamed field",
    },
    Witness {
        mark: "pdf_not_checked",
        document: "rich-form.pdf",
        witness: "pending (checkbox) on page 1: not checked",
    },
    Witness {
        mark: "pdf_note_fields_unreadable",
        document: "form-no-fields.pdf",
        witness: "the document has a form, but its fields could not be read",
    },
    Witness {
        mark: "pdf_note_no_fillable_fields",
        document: "pushbutton-form.pdf",
        witness: "the document has a form, but no field that can be filled",
    },
    Witness {
        mark: "pdf_radio_value",
        document: "rich-form.pdf",
        witness: "checked (one)",
    },
    Witness {
        mark: "pptx_comment",
        document: "rich.pptx",
        witness: "Anna Petrova: needs a citation",
    },
    Witness {
        mark: "pptx_comment_no_author",
        document: "rich.pptx",
        witness: "agreed",
    },
    Witness {
        mark: "pptx_layout_entry",
        document: "layout-deck.pptx",
        witness: "1. Title and Content",
    },
    Witness {
        mark: "pptx_layout_line",
        document: "layout-deck.pptx",
        witness: "(layout 1) Title and Content",
    },
    Witness {
        mark: "pptx_layout_unnamed",
        document: "layout-deck.pptx",
        witness: "4. (no name)",
    },
    Witness {
        mark: "pptx_layouts_header",
        document: "layout-deck.pptx",
        witness: "Layouts:",
    },
    Witness {
        mark: "pptx_slide_hidden",
        document: "rich.pptx",
        witness: "Slide 3: (hidden slide)",
    },
    Witness {
        mark: "pptx_title_line",
        document: "rich.pptx",
        witness: "(title) First slide",
    },
    Witness {
        mark: "reason_corrupt_or_unreadable",
        document: "legacy-corrupt.doc",
        witness: "corrupt or unreadable .doc",
    },
    Witness {
        mark: "reason_corrupt_or_unsupported",
        document: "truncated.docx",
        witness: "corrupt or unsupported .docx",
    },
    Witness {
        mark: "reason_could_not_be_parsed",
        document: "truncated.pdf",
        witness: "could not be parsed",
    },
    Witness {
        mark: "reason_password_protected",
        document: "encrypted.pdf",
        witness: "password-protected",
    },
    Witness {
        mark: "unshown_attachment",
        document: "attached-file.pdf",
        witness: "1 attached file(s) not shown",
    },
    Witness {
        mark: "unshown_audio",
        document: "all-media.docx",
        witness: "1 embedded audio(s) not shown",
    },
    Witness {
        mark: "unshown_chart",
        document: "broken-chart.docx",
        witness: "1 chart(s) not shown",
    },
    Witness {
        mark: "unshown_chart_sheet",
        document: "legacy-chart.xls",
        witness: "1 chart sheet(s) not shown",
    },
    Witness {
        mark: "unshown_diagram",
        document: "all-media.docx",
        witness: "1 diagram(s) not shown",
    },
    Witness {
        mark: "unshown_drawing",
        document: "all-media.docx",
        witness: "1 embedded drawing(s) not shown",
    },
    Witness {
        mark: "unshown_line",
        document: "broken-chart.docx",
        witness: "1 chart(s) not shown",
    },
    Witness {
        mark: "unshown_media",
        document: "all-media.docx",
        witness: "1 embedded media file(s) not shown",
    },
    Witness {
        mark: "unshown_media_annotation",
        document: "media-annotation.pdf",
        witness: "1 media annotation(s) not shown",
    },
    Witness {
        mark: "unshown_object",
        document: "all-media.docx",
        witness: "1 embedded object part(s) not shown",
    },
    Witness {
        mark: "unshown_pivot",
        document: "many-pivots.xlsx",
        witness: "1 pivot table(s) not shown",
    },
    Witness {
        mark: "unshown_video",
        document: "all-media.docx",
        witness: "2 embedded video(s) not shown",
    },
    Witness {
        mark: "word_comment",
        document: "tracked.docx",
        witness: "Comment",
    },
    Witness {
        mark: "word_comments",
        document: "legacy-stories.doc",
        witness: "Comments",
    },
    Witness {
        mark: "word_endnote",
        document: "unreferenced-notes.docx",
        witness: "Endnote",
    },
    Witness {
        mark: "word_endnotes",
        document: "legacy-stories.doc",
        witness: "Endnotes",
    },
    Witness {
        mark: "word_footer",
        document: "basic.docx",
        witness: "Footer",
    },
    Witness {
        mark: "word_footnote",
        document: "basic.docx",
        witness: "Footnote",
    },
    Witness {
        mark: "word_footnotes",
        document: "legacy.doc",
        witness: "Footnotes",
    },
    Witness {
        mark: "word_body",
        document: "cropped-picture.docx",
        witness: "body, position 1",
    },
    Witness {
        mark: "word_header",
        document: "basic.docx",
        witness: "Header",
    },
    Witness {
        mark: "word_headers_and_footers",
        document: "legacy-stories.doc",
        witness: "Headers and footers",
    },
    Witness {
        mark: "word_variant_default",
        document: "text-box.docx",
        witness: "default",
    },
    Witness {
        mark: "word_variant_even_pages",
        document: "text-box.docx",
        witness: "even pages",
    },
    Witness {
        mark: "word_variant_first_page",
        document: "text-box.docx",
        witness: "first page",
    },
    Witness {
        mark: "xlsx_boolean_false",
        document: "rich.xlsx",
        witness: "FALSE",
    },
    Witness {
        mark: "xlsx_boolean_true",
        document: "rich.xlsx",
        witness: "TRUE",
    },
    Witness {
        mark: "xlsx_cell",
        document: "basic.xlsx",
        witness: "A1: Name",
    },
    Witness {
        mark: "xlsx_cell_computed",
        document: "formulas.xlsx",
        witness: "A3: 3 (=SUM(A1:A2)) (computed)",
    },
    Witness {
        mark: "xlsx_cell_computed_nothing",
        document: "formulas.xlsx",
        witness: "D2: =\"\" (computed: nothing)",
    },
    Witness {
        mark: "xlsx_cell_data_table",
        document: "formulas-tables.xlsx",
        witness: "B2: 20 (data table)",
    },
    Witness {
        mark: "xlsx_cell_formula",
        document: "rich.xlsx",
        witness: "B2: 0 (=SUM(B5:B6)) (the file states 3)",
    },
    Witness {
        mark: "xlsx_cell_formula_only",
        document: "formulas.xlsx",
        witness: "A1: =TODAY()",
    },
    Witness {
        mark: "xlsx_cell_from_cache",
        document: "formulas-tables.xlsx",
        witness: "A1: 45000 (=TODAY()) (the file's stored value) (not computed: a volatile function with no instant stated)",
    },
    Witness {
        mark: "xlsx_cell_in_merged_range",
        document: "rich.xlsx",
        witness: "B1: extra (in merged range A1:B1)",
    },
    Witness {
        mark: "xlsx_cell_merged",
        document: "rich.xlsx",
        witness: "A1: Title (merged A1:B1)",
    },
    Witness {
        mark: "xlsx_cell_states",
        document: "formulas.xlsx",
        witness: "D1: 3 (=A1+A2) (the file states 99)",
    },
    Witness {
        mark: "xlsx_cell_states_nothing",
        document: "formulas-derived.xlsx",
        witness: "E1: 2x (=B1&\"x\") (the file states nothing)",
    },
    Witness {
        mark: "xlsx_cell_stored",
        document: "rich.xlsx",
        witness: "F2: 1.5 (stored number, format not shown)",
    },
    Witness {
        mark: "xlsx_chart_sheet",
        document: "rich.xlsx",
        witness: "(chart sheet)",
    },
    Witness {
        mark: "xlsx_comment",
        document: "comments.xlsx",
        witness: "A1 comment (Old Author): legacy one",
    },
    Witness {
        mark: "xlsx_comment_no_author",
        document: "comments.xlsx",
        witness: "A2 comment: no author",
    },
    Witness {
        mark: "xlsx_defined_name",
        document: "rich.xlsx",
        witness: "Rate: Data!$B$1",
    },
    Witness {
        mark: "xlsx_defined_name_local",
        document: "rich.xlsx",
        witness: "Local (sheet \"Data\"): Data!$B$2",
    },
    Witness {
        mark: "xlsx_formula_declares",
        document: "formulas-derived.xlsx",
        witness: "G1: 1 (={1;2}) (computed) (spills G1:G2) (the file declares G1:G5)",
    },
    Witness {
        mark: "xlsx_formula_spills",
        document: "formulas.xlsx",
        witness: "G1: 1 (=SEQUENCE(3)) (computed) (spills G1:G3)",
    },
    Witness {
        mark: "xlsx_formula_uncomputed",
        document: "formulas.xlsx",
        witness: "A1: =TODAY() (not computed: a volatile function with no instant stated)",
    },
    Witness {
        mark: "xlsx_hidden_columns",
        document: "rich.xlsx",
        witness: "(hidden columns: C:D)",
    },
    Witness {
        mark: "xlsx_hidden_rows",
        document: "rich.xlsx",
        witness: "(hidden rows: 3)",
    },
    Witness {
        mark: "xlsx_in_merged_range",
        document: "rich.xlsx",
        witness: "(in merged range A1:B1)",
    },
    Witness {
        mark: "xlsx_link_caption",
        document: "rich.xlsx",
        witness: "Report -> Data!C3",
    },
    Witness {
        mark: "xlsx_link_line",
        document: "rich.xlsx",
        witness: "G6: Jump (link location: Data!A2)",
    },
    Witness {
        mark: "xlsx_link_line_bare",
        document: "rich.xlsx",
        witness: "G5: (link location: Data!A1)",
    },
    Witness {
        mark: "xlsx_merged",
        document: "rich.xlsx",
        witness: "(merged A1:B1)",
    },
    Witness {
        mark: "xlsx_no_values",
        document: "rich.xlsx",
        witness: "(no values)",
    },
    Witness {
        mark: "xlsx_note_no_sheets",
        document: "no-sheets.xlsx",
        witness: "the workbook declares no sheets",
    },
    Witness {
        mark: "xlsx_note_styles",
        document: "broken-parts.xlsx",
        witness: "the workbook's cell formats could not be read, so values are shown as stored",
    },
    Witness {
        mark: "xlsx_sheet",
        document: "basic.xlsx",
        witness: "Sheet \"First\":",
    },
    Witness {
        mark: "xlsx_sheet_hidden",
        document: "rich.xlsx",
        witness: "Sheet \"Hidden\" (hidden):",
    },
    Witness {
        mark: "xlsx_sheet_very_hidden",
        document: "rich.xlsx",
        witness: "Sheet \"Secret\" (very hidden):",
    },
    Witness {
        mark: "render_face_boxes",
        document: "undrawn.pdf",
        witness: "the page draws a missing-glyph box for 1 character no face draws",
    },
    Witness {
        mark: "render_picture_undrawn",
        document: "undrawn.pdf",
        witness: "1 character no face holds where the document states them",
    },
    Witness {
        mark: "render_face_substituted",
        document: "undrawn.pdf",
        witness: "the document names FixtureShared; its pages are drawn in Liberation Sans instead",
    },
    Witness {
        mark: "symbol_unknown",
        document: "symbols.docx",
        witness: "[symbol Wingdings F0FF]",
    },
    Witness {
        mark: "pptx_master_header",
        document: "layout-text.pptx",
        witness: "Master:",
    },
    Witness {
        mark: "pptx_layout_text_header",
        document: "layout-text.pptx",
        witness: "Layout 1: Content:",
    },
    Witness {
        mark: "pptx_master_shapes_hidden",
        document: "layout-text.pptx",
        witness: "(master shapes hidden)",
    },
    Witness {
        mark: "pptx_slide_number_from_layout",
        document: "layout-text.pptx",
        witness: "(slide number from the layout)",
    },
    Witness {
        mark: "pptx_field_from_layout",
        document: "layout-text.pptx",
        witness: "(field from the layout)",
    },
    Witness {
        mark: "drawing_text",
        document: "vector-drawing.docx",
        witness: "(drawing text)",
    },
    Witness {
        mark: "note_drawing_text_failed",
        document: "failed-vector.docx",
        witness: "drawing word/media/bad.emf: its text could not be read",
    },
    Witness {
        mark: "xlsx_shape_anchored",
        document: "shapes.xlsx",
        witness: "Shape at B2: Anchored shape",
    },
    Witness {
        mark: "xlsx_shape_unanchored",
        document: "shapes.xlsx",
        witness: "Shape (unanchored): Floating shape",
    },
    Witness {
        mark: "note_part_table_columns_left_out",
        document: "layout-wide-table.pptx",
        witness: "ppt/slideLayouts/slideLayout1.xml: 1 column left out of table 1: the table states more columns than this reader reads",
    },
    Witness {
        mark: "note_xlsx_drawing_unreadable",
        document: "broken-drawing.xlsx",
        witness: "the drawing part xl/drawings/drawing1.xml could not be read",
    },
    Witness {
        mark: "number_with_display",
        document: "percentage-chart.docx",
        witness: "0.25 (25.0%)",
    },
    Witness {
        mark: "pictures_header",
        document: "cropped-picture.docx",
        witness: "Pictures:",
    },
    Witness {
        mark: "picture_line",
        document: "cropped-picture.docx",
        witness: "image1.png: body, position 1",
    },
    Witness {
        mark: "picture_place_story",
        document: "cropped-picture.docx",
        witness: "body, position 1",
    },
    Witness {
        mark: "picture_place_slide",
        document: "placed-picture.pptx",
        witness: "slide 1, position 1",
    },
    Witness {
        mark: "picture_place_notes_slide",
        document: "placed-picture.pptx",
        witness: "slide 1 notes, position 1",
    },
    Witness {
        mark: "picture_place_page",
        document: "image-edges.pdf",
        witness: "page 1, position 1",
    },
    Witness {
        mark: "picture_place_sheet_cell",
        document: "placed-picture.xlsx",
        witness: "sheet \"Data\", cell D1",
    },
    Witness {
        mark: "picture_place_sheet_range",
        document: "placed-picture.xlsx",
        witness: "sheet \"Data\", cells A1:C4",
    },
    Witness {
        mark: "picture_place_sheet_absolute",
        document: "placed-picture.xlsx",
        witness: "sheet \"Data\", absolute position",
    },
    Witness {
        mark: "picture_place_none",
        document: "cropped-picture.docx",
        witness: "image2.png: no place",
    },
    Witness {
        mark: "picture_extent_points",
        document: "cropped-picture.docx",
        witness: "extent 120 x 60 pt",
    },
    Witness {
        mark: "picture_extent_cells",
        document: "placed-picture.xlsx",
        witness: "extent A1:C4",
    },
    Witness {
        mark: "picture_crop",
        document: "cropped-picture.docx",
        witness: "crop 25% left, 0% top, 0% right, 0% bottom",
    },
    Witness {
        mark: "picture_rotation",
        document: "cropped-picture.docx",
        witness: "rotation 90 degrees",
    },
    Witness {
        mark: "picture_flip_horizontal",
        document: "cropped-picture.docx",
        witness: "flip horizontal",
    },
    Witness {
        mark: "picture_flip_vertical",
        document: "cropped-picture.docx",
        witness: "flip vertical",
    },
    Witness {
        mark: "picture_flip_both",
        document: "cropped-picture.docx",
        witness: "flip horizontal and vertical",
    },
    Witness {
        mark: "picture_clipped",
        document: "image-edges.pdf",
        witness: "clipped to the visible area",
    },
    Witness {
        mark: "picture_not_drawn",
        document: "image-edges.pdf",
        witness: "not drawn on the page",
    },
    Witness {
        mark: "note_picture_crop_failed",
        document: "cropped-picture.docx",
        witness: "its crop could not be applied, so it is delivered as the part holds it",
    },
    Witness {
        mark: "note_crop_decode_capped",
        document: "crop-cap.docx",
        witness: "the reading's picture transform decode limit (32) was reached",
    },
    Witness {
        mark: "note_pdf_form_visits_capped",
        document: "form-cap.pdf",
        witness: "the form walk stopped after 256 form visits, so forms past that limit were not walked",
    },
    Witness {
        mark: "note_page_picture",
        document: "undrawn.pdf",
        witness: "page 1 was delivered as a picture",
    },
    Witness {
        mark: "note_pages_picture",
        document: "basic.pdf",
        witness: "pages 1, 2 were delivered as pictures",
    },
    Witness {
        mark: "object_line",
        document: "placed-object.docx",
        witness: "Embedded object (Excel.Sheet.12)",
    },
    Witness {
        mark: "object_line_anchored",
        document: "placed-picture.xlsx",
        witness: "Embedded object (Word.Document.12) at A1",
    },
    Witness {
        mark: "object_kind_control",
        document: "placed-object.docx",
        witness: "Embedded object (ActiveX control)",
    },
    Witness {
        mark: "object_kind_fragment",
        document: "all-media.docx",
        witness: "Embedded object (included fragment)",
    },
    Witness {
        mark: "object_kind_embedded",
        document: "placed-object.docx",
        witness: "Embedded object (embedded part)",
    },
    Witness {
        mark: "chart_reference_values",
        document: "percentage-chart.docx",
        witness: "; values: Sheet1!$B$2:$B$3",
    },
    Witness {
        mark: "chart_reference_categories",
        document: "percentage-chart.docx",
        witness: "; categories: Sheet1!$A$2:$A$3",
    },
    Witness {
        mark: "chart_reference_x_values",
        document: "percentage-chart.docx",
        witness: "; x values: Sheet1!$C$2:$C$3",
    },
    Witness {
        mark: "chart_reference_sizes",
        document: "percentage-chart.docx",
        witness: "; sizes: Sheet1!$E$2:$E$3",
    },
    Witness {
        mark: "chart_reference_name",
        document: "percentage-chart.docx",
        witness: "; name: Sheet1!$B$1",
    },
    Witness {
        mark: "chart_kind_separator",
        document: "every-chart-kind.docx",
        witness: "area chart + 3-D area chart",
    },
    Witness {
        mark: "chart_label_separator",
        document: "extended-chart.docx",
        witness: "A1 / A0",
    },
    Witness {
        mark: "chart_external_workbook",
        document: "external-chart.docx",
        witness: "the values live in Budget.xlsx, a workbook this reading does not read",
    },
    Witness {
        mark: "chart_cached_values",
        document: "percentage-chart.docx",
        witness: "the values shown are the last values the chart used",
    },
    Witness {
        mark: "chart_levels_line",
        document: "extended-chart.docx",
        witness: "Levels: 2",
    },
    Witness {
        mark: "chart_subtotals_line",
        document: "extended-chart.docx",
        witness: "Subtotals: 1, 3",
    },
    Witness {
        mark: "chart_binning_line",
        document: "extended-chart.docx",
        witness: "Binning: bin count 5, closed on the left, underflow automatic, overflow automatic",
    },
    Witness {
        mark: "chart_bin_size",
        document: "extended-chart.docx",
        witness: "bin size 10",
    },
    Witness {
        mark: "chart_bin_count",
        document: "extended-chart.docx",
        witness: "bin count 5",
    },
    Witness {
        mark: "chart_bin_interval_left",
        document: "extended-chart.docx",
        witness: "closed on the left",
    },
    Witness {
        mark: "chart_bin_interval_right",
        document: "extended-chart.docx",
        witness: "closed on the right",
    },
    Witness {
        mark: "chart_bin_underflow",
        document: "extended-chart.docx",
        witness: "underflow automatic",
    },
    Witness {
        mark: "chart_bin_overflow",
        document: "extended-chart.docx",
        witness: "overflow automatic",
    },
    Witness {
        mark: "chart_bin_automatic",
        document: "extended-chart.docx",
        witness: "underflow automatic",
    },
    Witness {
        mark: "chart_quartile_line",
        document: "extended-chart.docx",
        witness: "Quartile method: inclusive",
    },
    Witness {
        mark: "chart_kind_histogram",
        document: "extended-chart.docx",
        witness: "histogram chart",
    },
    Witness {
        mark: "chart_kind_pareto_line",
        document: "extended-chart.docx",
        witness: "Pareto line chart",
    },
    Witness {
        mark: "chart_kind_waterfall",
        document: "extended-chart.docx",
        witness: "waterfall chart",
    },
    Witness {
        mark: "chart_kind_box_whisker",
        document: "extended-chart.docx",
        witness: "box-and-whisker chart",
    },
    Witness {
        mark: "chart_kind_funnel",
        document: "extended-chart.docx",
        witness: "funnel chart",
    },
    Witness {
        mark: "chart_kind_treemap",
        document: "extended-chart.docx",
        witness: "treemap chart",
    },
    Witness {
        mark: "chart_kind_sunburst",
        document: "extended-chart.docx",
        witness: "sunburst chart",
    },
    Witness {
        mark: "office_description_entry",
        document: "described.docx",
        witness: "title: Described title",
    },
    Witness {
        mark: "pptx_comment_reply",
        document: "comment-slide.pptx",
        witness: "Ivan Petrov: Agreed (reply to comment 2)",
    },
    Witness {
        mark: "pptx_comment_reply_no_author",
        document: "comment-slide.pptx",
        witness: "No author reply (reply to comment 2)",
    },
    Witness {
        mark: "xlsx_comment_reply",
        document: "comment-cell.xlsx",
        witness: "B3 reply to comment 1 (Anna Petrova): A reply on B3",
    },
    Witness {
        mark: "xlsx_comment_reply_no_author",
        document: "comment-cell.xlsx",
        witness: "B3 reply to comment 1: An anonymous reply",
    },
    Witness {
        mark: "xlsx_link",
        document: "sheet-features.xlsx",
        witness: "(link external: https://example.com/report)",
    },
    Witness {
        mark: "xlsx_tooltip",
        document: "sheet-features.xlsx",
        witness: "(tooltip: Open report)",
    },
    Witness {
        mark: "xlsx_frozen_pane",
        document: "sheet-features.xlsx",
        witness: "(frozen pane: 1 rows, 1 columns, top-left B2)",
    },
    Witness {
        mark: "xlsx_split_pane",
        document: "sheet-features.xlsx",
        witness: "(split pane: 1200 by 600 twips)",
    },
    Witness {
        mark: "xlsx_filter",
        document: "sheet-features.xlsx",
        witness: "(filter on A1:D4: column A: values",
    },
    Witness {
        mark: "xlsx_table_filter",
        document: "sheet-features.xlsx",
        witness: "(table Table1 filter on A1:C3:",
    },
    Witness {
        mark: "xlsx_filter_values",
        document: "sheet-features.xlsx",
        witness: "column A: values \"Alpha\", \"Beta\", blank",
    },
    Witness {
        mark: "xlsx_filter_custom",
        document: "sheet-features.xlsx",
        witness: "column B: custom > 5 or < 10",
    },
    Witness {
        mark: "xlsx_filter_operator_value",
        document: "sheet-features.xlsx",
        witness: "> 5",
    },
    Witness {
        mark: "xlsx_filter_quoted_value",
        document: "sheet-features.xlsx",
        witness: "\"Alpha\"",
    },
    Witness {
        mark: "xlsx_filter_top",
        document: "sheet-features.xlsx",
        witness: "column C: top 2",
    },
    Witness {
        mark: "xlsx_filter_bottom",
        document: "sheet-features.xlsx",
        witness: "column D: bottom 20%",
    },
    Witness {
        mark: "xlsx_filter_none",
        document: "sheet-features.xlsx",
        witness: "(filter on A1:B2: no criteria)",
    },
    Witness {
        mark: "xlsx_conditional_format",
        document: "sheet-features.xlsx",
        witness: "(conditional format A2:A5 #1: comparison greaterThan 5",
    },
    Witness {
        mark: "xlsx_cf_comparison",
        document: "sheet-features.xlsx",
        witness: "comparison greaterThan 5",
    },
    Witness {
        mark: "xlsx_cf_top",
        document: "sheet-features.xlsx",
        witness: "top 2",
    },
    Witness {
        mark: "xlsx_cf_bottom",
        document: "sheet-features.xlsx",
        witness: "bottom 10%",
    },
    Witness {
        mark: "xlsx_cf_above_average",
        document: "sheet-features.xlsx",
        witness: "above average",
    },
    Witness {
        mark: "xlsx_cf_below_average",
        document: "sheet-features.xlsx",
        witness: "below average",
    },
    Witness {
        mark: "xlsx_cf_above_average_equal",
        document: "sheet-features.xlsx",
        witness: "above average or equal",
    },
    Witness {
        mark: "xlsx_cf_below_average_equal",
        document: "sheet-features.xlsx",
        witness: "below average or equal",
    },
    Witness {
        mark: "xlsx_cf_duplicates",
        document: "sheet-features.xlsx",
        witness: "duplicates",
    },
    Witness {
        mark: "xlsx_cf_unique",
        document: "sheet-features.xlsx",
        witness: "unique values",
    },
    Witness {
        mark: "xlsx_cf_text",
        document: "sheet-features.xlsx",
        witness: "text containsText yes",
    },
    Witness {
        mark: "xlsx_cf_date",
        document: "sheet-features.xlsx",
        witness: "date today",
    },
    Witness {
        mark: "xlsx_cf_formula",
        document: "sheet-features.xlsx",
        witness: "formula TRUE",
    },
    Witness {
        mark: "xlsx_cf_color_scale",
        document: "sheet-features.xlsx",
        witness: "color scale minimum, number 50, maximum colors FFF8696B, FFFFEB84, FF63BE7B",
    },
    Witness {
        mark: "xlsx_cf_data_bar",
        document: "sheet-features.xlsx",
        witness: "data bar minimum, maximum color default",
    },
    Witness {
        mark: "xlsx_cf_icon_set",
        document: "sheet-features.xlsx",
        witness: "icon set 3Arrows percent 0, percent 33, percent 67",
    },
    Witness {
        mark: "xlsx_cf_icon_set_with_thresholds",
        document: "sheet-features.xlsx",
        witness: "icon set 3Arrows percent 0, percent 33, percent 67",
    },
    Witness {
        mark: "xlsx_cf_threshold_value",
        document: "sheet-features.xlsx",
        witness: "percent 33",
    },
    Witness {
        mark: "xlsx_cf_format",
        document: "sheet-features.xlsx",
        witness: "format bold text, italic text, underlined text, struck through, font name Arial, font size 12, font color FF0000FF, fill color FF00FF00, border styling left, right, number format 0.00, alignment center, vertical alignment top, wrap text",
    },
    Witness {
        mark: "xlsx_dxf_bold",
        document: "sheet-features.xlsx",
        witness: "bold text",
    },
    Witness {
        mark: "xlsx_dxf_italic",
        document: "sheet-features.xlsx",
        witness: "italic text",
    },
    Witness {
        mark: "xlsx_dxf_underline",
        document: "sheet-features.xlsx",
        witness: "underlined text",
    },
    Witness {
        mark: "xlsx_dxf_strike",
        document: "sheet-features.xlsx",
        witness: "struck through",
    },
    Witness {
        mark: "xlsx_dxf_font_name",
        document: "sheet-features.xlsx",
        witness: "font name Arial",
    },
    Witness {
        mark: "xlsx_dxf_font_size",
        document: "sheet-features.xlsx",
        witness: "font size 12",
    },
    Witness {
        mark: "xlsx_dxf_font_color",
        document: "sheet-features.xlsx",
        witness: "font color FF0000FF",
    },
    Witness {
        mark: "xlsx_dxf_fill_color",
        document: "sheet-features.xlsx",
        witness: "fill color FF00FF00",
    },
    Witness {
        mark: "xlsx_dxf_border_sides",
        document: "sheet-features.xlsx",
        witness: "border styling left, right",
    },
    Witness {
        mark: "xlsx_dxf_borders",
        document: "sheet-features.xlsx",
        witness: "; format border styling)",
    },
    Witness {
        mark: "xlsx_dxf_number_format",
        document: "sheet-features.xlsx",
        witness: "number format 0.00",
    },
    Witness {
        mark: "xlsx_dxf_alignment",
        document: "sheet-features.xlsx",
        witness: "alignment center",
    },
    Witness {
        mark: "xlsx_dxf_vertical",
        document: "sheet-features.xlsx",
        witness: "vertical alignment top",
    },
    Witness {
        mark: "xlsx_dxf_wrap",
        document: "sheet-features.xlsx",
        witness: "wrap text",
    },
    Witness {
        mark: "xlsx_cf_data_bar_color_default",
        document: "sheet-features.xlsx",
        witness: "data bar minimum, maximum color default",
    },
    Witness {
        mark: "xlsx_color_theme",
        document: "sheet-features.xlsx",
        witness: "theme 4",
    },
    Witness {
        mark: "xlsx_color_indexed",
        document: "sheet-features.xlsx",
        witness: "indexed 2",
    },
    Witness {
        mark: "xlsx_none",
        document: "sheet-features.xlsx",
        witness: "input none, alert none",
    },
    Witness {
        mark: "xlsx_data_validation",
        document: "sheet-features.xlsx",
        witness: "(data validation A2 #1: whole between 1 to 10",
    },
    Witness {
        mark: "xlsx_validation_rule",
        document: "sheet-features.xlsx",
        witness: "whole between 1 to 10",
    },
    Witness {
        mark: "xlsx_validation_list",
        document: "sheet-features.xlsx",
        witness: "list \"A,B,C\"",
    },
    Witness {
        mark: "xlsx_validation_custom",
        document: "sheet-features.xlsx",
        witness: "custom formula AND(A2>0,B2<10)",
    },
    Witness {
        mark: "xlsx_validation_flags",
        document: "sheet-features.xlsx",
        witness: "allow blank yes, dropdown shown, input Enter: a number, alert stop Bad: Must be 1 to 10",
    },
    Witness {
        mark: "xlsx_message_join",
        document: "sheet-features.xlsx",
        witness: "Enter: a number",
    },
    Witness {
        mark: "xlsx_error_message_join",
        document: "sheet-features.xlsx",
        witness: "stop Bad: Must be 1 to 10",
    },
    Witness {
        mark: "xlsx_empty",
        document: "sheet-bounds.xlsx",
        witness: "input empty, alert stop",
    },
    Witness {
        mark: "xlsx_allow_blank_yes",
        document: "sheet-features.xlsx",
        witness: "allow blank yes",
    },
    Witness {
        mark: "xlsx_allow_blank_no",
        document: "sheet-features.xlsx",
        witness: "allow blank no",
    },
    Witness {
        mark: "xlsx_dropdown_shown",
        document: "sheet-features.xlsx",
        witness: "dropdown shown",
    },
    Witness {
        mark: "xlsx_dropdown_hidden",
        document: "sheet-features.xlsx",
        witness: "dropdown hidden",
    },
    Witness {
        mark: "xlsx_dxf_ref",
        document: "sheet-features.xlsx",
        witness: "format dxf 99",
    },
    Witness {
        mark: "xlsx_join_and",
        document: "sheet-features.xlsx",
        witness: "comparison between 1 and 10",
    },
    Witness {
        mark: "xlsx_join_or",
        document: "sheet-features.xlsx",
        witness: "custom > 5 or < 10",
    },
    Witness {
        mark: "xlsx_join_to",
        document: "sheet-features.xlsx",
        witness: "whole between 1 to 10",
    },
    Witness {
        mark: "xlsx_cf_reversed",
        document: "sheet-features.xlsx",
        witness: "icon set 3Arrows percent 0, percent 33, percent 67, reversed",
    },
    Witness {
        mark: "xlsx_cf_hide_value",
        document: "sheet-features.xlsx",
        witness: "data bar minimum, maximum color default, show value hidden",
    },
    Witness {
        mark: "xlsx_filter_blank",
        document: "sheet-features.xlsx",
        witness: "values \"Alpha\", \"Beta\", blank",
    },
    Witness {
        mark: "note_xlsx_conditional_formats_truncated",
        document: "sheet-bounds.xlsx",
        witness: "sheet \"Bounds\": 1 conditional format rule(s) left out: more than the 1000 one sheet states",
    },
    Witness {
        mark: "note_xlsx_validations_truncated",
        document: "sheet-bounds.xlsx",
        witness: "sheet \"Bounds\": 1 validation(s) left out: more than the 1000 one sheet states",
    },
    Witness {
        mark: "note_xlsx_hidden_rows_left_out",
        document: "sheet-bounds.xlsx",
        witness: "sheet \"Bounds\": 1 hidden row(s) left out: the sheet hides more than the 1000 this reading states",
    },
    Witness {
        mark: "note_xlsx_hidden_columns_left_out",
        document: "sheet-bounds.xlsx",
        witness: "sheet \"Bounds\": 1 hidden column(s) left out: the sheet hides more than the 1000 this reading states",
    },
    Witness {
        mark: "note_xlsx_link_target_truncated",
        document: "sheet-bounds.xlsx",
        witness: "sheet \"Bounds\": 1 link target(s) cut to the 300 characters one may state",
    },
    Witness {
        mark: "chart_header_name",
        document: "chart-named.xlsx",
        witness: r#"Chart 2 "Mystery":"#,
    },
    Witness {
        mark: "chart_header_name_kind",
        document: "chart-named.xlsx",
        witness: r#"Chart 1 "Sales chart" (column chart):"#,
    },
    Witness {
        mark: "pivot_header",
        document: "pivots.xlsx",
        witness: r#"Pivot table "Aggregations":"#,
    },
    Witness {
        mark: "pivot_location_line",
        document: "pivots.xlsx",
        witness: r#"Location: A1:H9"#,
    },
    Witness {
        mark: "pivot_source_line",
        document: "pivots.xlsx",
        witness: r#"Source: Data!A1:C5"#,
    },
    Witness {
        mark: "pivot_rows_line",
        document: "pivots.xlsx",
        witness: r#"Rows: Category"#,
    },
    Witness {
        mark: "pivot_columns_line",
        document: "pivots.xlsx",
        witness: r#"Columns: (none)"#,
    },
    Witness {
        mark: "pivot_values_line",
        document: "pivots.xlsx",
        witness: r#"Values: Sales (sum), Sales (count of values), Sales (count of numbers), Sales (average value), Sales (minimum), Sales (maximum), Sales (product value)"#,
    },
    Witness {
        mark: "pivot_filters_line",
        document: "pivots.xlsx",
        witness: r#"Filters: (none)"#,
    },
    Witness {
        mark: "pivot_filter_selected",
        document: "pivots.xlsx",
        witness: r#"Filters: Category (selected: Alpha)"#,
    },
    Witness {
        mark: "pivot_selection_excess",
        document: "pivots.xlsx",
        witness: r#", 5 more item(s)"#,
    },
    Witness {
        mark: "pivot_noun_item",
        document: "pivots.xlsx",
        witness: r#", 5 more item(s)"#,
    },
    Witness {
        mark: "pivot_recompute_line",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine can recompute it"#,
    },
    Witness {
        mark: "pivot_not_recompute_line",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "list_none",
        document: "pivots.xlsx",
        witness: r#"Columns: (none)"#,
    },
    Witness {
        mark: "pivot_value_item",
        document: "pivots.xlsx",
        witness: r#"Sales (sum)"#,
    },
    Witness {
        mark: "pivot_aggregation_sum",
        document: "pivots.xlsx",
        witness: r#"Sales (sum)"#,
    },
    Witness {
        mark: "pivot_aggregation_count",
        document: "pivots.xlsx",
        witness: r#"Sales (count of values)"#,
    },
    Witness {
        mark: "pivot_aggregation_count_numbers",
        document: "pivots.xlsx",
        witness: r#"Sales (count of numbers)"#,
    },
    Witness {
        mark: "pivot_aggregation_average",
        document: "pivots.xlsx",
        witness: r#"Sales (average value)"#,
    },
    Witness {
        mark: "pivot_aggregation_minimum",
        document: "pivots.xlsx",
        witness: r#"Sales (minimum)"#,
    },
    Witness {
        mark: "pivot_aggregation_maximum",
        document: "pivots.xlsx",
        witness: r#"Sales (maximum)"#,
    },
    Witness {
        mark: "pivot_aggregation_product",
        document: "pivots.xlsx",
        witness: r#"Sales (product value)"#,
    },
    Witness {
        mark: "pivot_noun_field",
        document: "pivots.xlsx",
        witness: r#"2 more field(s)"#,
    },
    Witness {
        mark: "pivot_excess",
        document: "pivots.xlsx",
        witness: r#"2 more field(s)"#,
    },
    Witness {
        mark: "pivot_unreadable",
        document: "pivots.xlsx",
        witness: r#"Pivot table "pivotTable6": (the pivot table part could not be read)"#,
    },
    Witness {
        mark: "pivot_unreadable_line",
        document: "pivots.xlsx",
        witness: r#"Pivot table "pivotTable6": (the pivot table part could not be read)"#,
    },
    Witness {
        mark: "pivot_reason_source_columns",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (a source range whose columns no longer match the cache's fields)"#,
    },
    Witness {
        mark: "pivot_reason_sorting",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_subtotals",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_grouping",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_calculated_fields",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_value_filters",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_source",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range)"#,
    },
    Witness {
        mark: "pivot_reason_cache",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (a cache the engine cannot read)"#,
    },
    Witness {
        mark: "pivot_reason_source_sheet",
        document: "pivots.xlsx",
        witness: r#"a source sheet the workbook does not hold"#,
    },
    Witness {
        mark: "pivot_reason_part",
        document: "pivots.xlsx",
        witness: r#"Recompute: the engine cannot recompute it (a pivot table part that cannot be read)"#,
    },
    Witness {
        mark: "pivot_noun_table",
        document: "many-pivots.xlsx",
        witness: r#"1 more pivot table(s) not read"#,
    },
    Witness {
        mark: "pivot_tables_excess",
        document: "many-pivots.xlsx",
        witness: r#"1 more pivot table(s) not read"#,
    },
];

/// Why no generated document names a part whose ZIP entry cannot be read.
const UNREADABLE_ENTRY: &str = "a part whose ZIP entry cannot be read is named with the part; the formula reader's own unit test states one, and no generated document carries an unreadable entry.";

/// The reading marks a synthesized document cannot carry.
pub const UNPRODUCIBLE: &[Unproducible] = &[
    Unproducible {
        reason: "the engine prints it only when the file itself cannot be read or the reader panics. A synthesized document always reaches a format reader that answers for it; the only way to reach this reason is an environmental failure — an input the process cannot open, say — which a generated file cannot carry.",
        marks: &["reason_could_not_be_read"],
    },
    Unproducible {
        reason: "office_oxide 0.1.17 routes a 0xA5DC wIdent to its Word 6/95 reader before the Word 97 FIB parser that refuses it, so DocError::UnsupportedVersion is never constructed for a .doc and the reason cannot be printed.",
        marks: &["reason_old_office_version"],
    },
    Unproducible {
        reason: "the engine prints it when its own code panics inside a contained region, and the writing half also prints it for a request's malformed shape — a content list that is absent, null or not a list, a null block, an image that is not a path, a null description on a fresh-document path, a sheet list that is absent, null or not a list, a row that is not a list, and a truthy `rows` value that is not one. No recorded transcript prints it: a synthesized document cannot make a reader do any of that, and a writing case that expects a fault records the whole reason as a placeholder rather than the sentence.",
        marks: &["engine_failed"],
    },
    Unproducible {
        reason: "every half prints it when the formula engine panics, which only a defect in the engine can make happen: a synthesized document and a generated request always compute, and `src/formula/eval.rs`'s `a_package_that_panics_answers_a_computation_that_computed_nothing` witnesses the degradation a panic is answered with.",
        marks: &["formula_not_computed"],
    },
    Unproducible {
        reason: "a package whose body part is not well-formed XML is refused with the part and the fault the reader found; the rendering half's own fixture (`malformed-part.docx`) states one, and no recorded generated document is malformed.",
        marks: &["part_malformed"],
    },
    Unproducible {
        reason: UNREADABLE_ENTRY,
        marks: &["part_unreadable"],
    },
    Unproducible {
        reason: "the reading prints it for a part one of whose chunks is not valid UTF-8. `undecodable-run.docx` states one and is the rendering ledger's witness for the sentence; `undecodable-run.pptx` states one too, and `tests/reading.rs` witnesses both families. Both are rendering fixtures, so no recorded reading states it.",
        marks: &["part_lost_chunk"],
    },
    Unproducible {
        reason: "the reading prints it for a workbook whose own relationship list is present and is no relationship list at all, so every part is read by its conventional name. `broken-parts.xlsx` states a list that stops inside a tag instead, which the reading names with the part, and a package holding an error page where its list belongs would be one no produced workbook states.",
        marks: &["xlsx_note_rels"],
    },
    Unproducible {
        reason: "a page the tree names is delivered or reported, and the shapes that make it reported — a page named twice, a dictionary nested past the reader's bound, a `/Kids` entry the file does not resolve, a subtree stating a hostile `/Count` — have no generated document that reaches them; the failed raster it also covers is an environmental write failure a synthesized document cannot force either.",
        marks: &["unshown_page"],
    },
    Unproducible {
        reason: "the reading prints it for a document whose pages the structure reader resolved none of and whose text and marks are empty. No generated document is that shape: `tests/pdf_page_tree.rs` witnesses one on a two-mebibyte thread.",
        marks: &["reason_pages_could_not_be_read"],
    },
    Unproducible {
        reason: "the reading's page-render refusals answer a caller that renders a page; the recorded comparison records readings, and no recorded reading renders one",
        marks: &[
            "render_unreadable",
            "picture_not_pdf",
            "render_password_protected",
            "picture_no_such_page",
            "picture_no_pixels",
            "picture_failed",
            "picture_invalid_size",
        ],
    },
    Unproducible {
        reason: "a page without a usable text layer would have to state several characters at one position, so the glyph it draws stands for them; no generated document does, and `tests/reading.rs`'s `a_page_pictures_note_reaches_the_reading` builds one. `render_face_one_glyph_more` counts the places past the ones a line names, needing more than `report_names_max` of them — `src/font/pdf/draw.rs`'s `a_page_names_so_many_shared_glyphs_and_counts_the_rest` builds them. `render_names_more` bounds the list a note names, and no generated document's reading carries it; the rendering's own is `many-sheets.xlsx`'s",
        marks: &[
            "render_face_one_glyph",
            "render_face_one_glyph_more",
            "render_names_more",
        ],
    },
    Unproducible {
        reason: "a page without a usable text layer would have to state more text at one position than one glyph holds; no generated document does, and `src/font/pdf/draw.rs`'s `a_statement_one_index_cannot_hold_is_named_as_the_pages_loss` and `a_page_names_so_many_positions_one_glyph_cannot_hold_and_counts_the_rest` build the shapes",
        marks: &["render_face_one_index", "render_face_one_index_more"],
    },
    Unproducible {
        reason: "a page without a usable text layer would have to spend its program budget, state a program the page cannot hold, or draw in more faces than `render.faces_per_page_max` allows; no generated document comes near any of them, and `tests/render.rs`'s `a_page_whose_codes_fall_back_to_the_last_index_is_bounded_work` with `src/font/pdf/draw.rs`'s `a_program_the_page_cannot_state_is_named_with_its_font`, `a_page_names_so_many_programs_it_cannot_state_and_counts_the_rest` and `a_face_the_page_drops_does_not_claim_its_shared_glyph` build them",
        marks: &[
            "render_face_program_beyond_bound",
            "render_face_program_unstatable",
            "render_programs_more",
            "render_faces_truncated",
        ],
    },
    Unproducible {
        reason: "a page without a usable text layer would have to state a map that says nothing, more fonts than the item bound reads, or more limits than a report line names; no generated document does, and `tests/render.rs`'s `a_map_that_states_no_character_for_the_codes_is_named`, `src/font/pdf/draw.rs`'s `a_font_the_bound_stopped_names_every_character_it_states` and `src/font/pdf/mod.rs`'s `a_page_of_more_limits_than_a_report_names_is_counted` build them",
        marks: &[
            "render_face_text_beyond_bound",
            "render_face_map_silent",
            "render_limits_more",
        ],
    },
    Unproducible {
        reason: "the reading states a picture's findings once for the document, capped at `report_names_max`; no generated document raises a picture's findings past the cap, and `src/reading/mod.rs`'s `a_documents_picture_lines_are_stated_once_and_bounded` builds one that does",
        marks: &["render_picture_notes_more"],
    },
    Unproducible {
        reason: "the reading prints them for a PDF it rasterises, and the one recorded reading whose page is rasterised (`undrawn.pdf`) answers a composite font that was substituted; no recorded reading rasterises a page naming a face the set has no answer for, a program it cannot read, a map that cannot draw it or more faces than a report line names. `tests/reading.rs`'s `a_page_picture_names_the_face_a_simple_font_asked_for` builds a simple font the set holds nothing for and asserts the reading carries the renderer's own sentence; the rendering ledger's entries for these marks state their other shapes",
        marks: &[
            "render_face_absent",
            "render_face_damaged",
            "render_face_unmappable",
            "render_face_standard",
            "render_face_unreachable",
            "render_faces_more",
        ],
    },
    Unproducible {
        reason: "a cell's evaluation would have to pass `engine.formula_work_max`; no builder states a formula with enough large ranges to reach the bound, and one would spend the comparison's time for a single reason",
        marks: &["formula_reason_work"],
    },
    Unproducible {
        reason: "every formula of one workbook would have to pass `engine.formula_total_work_max` between them; no builder states a workbook whose formulas are heavy enough to pass the call's own bound, and one would spend the comparison's time for a single reason",
        marks: &["formula_reason_budget"],
    },
    Unproducible {
        reason: "a workbook would have to add more computed cells than `engine.formula_model_cells_max`; two `SEQUENCE(1024,1024)` anchors would do it inside every other bound, and a generated workbook that heavy is deliberately not built",
        marks: &["formula_reason_model"],
    },
    Unproducible {
        reason: "a package would have to expand past the bytes one part or one package may hold; the shared package reader's own unit test reaches both bounds with numbers small enough to test, and no generated document comes near",
        marks: &["package_part_too_large", "package_too_large"],
    },
];

/// One writing mark and the recorded case whose recorded answer renders it.
pub struct WritingWitness {
    /// The vocabulary key, as it appears under `marks`.
    pub mark: &'static str,
    /// The recorded case's slug, as the recorded comparison keys it.
    pub case: &'static str,
    /// The mark rendered with concrete values, as that case's answer prints it.
    pub witness: &'static str,
}

/// Every writing mark, with the case that witnesses it.
pub const WRITING_WITNESSES: &[WritingWitness] = &[
    WritingWitness {
        mark: "edit_formula_malformed",
        case: "xlsx/create@malformed_formula_input",
        witness: "the formula input is not a moment and a seed",
    },
    // ── the Word edit's marks ─────────────────────────────────────────────────────────────────────
    // The fragments a sentence is composed from (`edit_docx_addressed_*`, `edit_docx_edited_*`,
    // `edit_break_reason`, `edit_reached_*`) are witnessed by the sentence that carries them.
    WritingWitness {
        mark: "edit_align_value",
        case: "docx/docx_edit/format_paragraph@align_value",
        witness: "align must be left, center, right or justify, got: \"middle\"",
    },
    WritingWitness {
        mark: "edit_break_reason",
        case: "docx/docx_edit/replace_text@break_markup",
        witness: "the fragment holds a tab or a line break, and the file keeps it as markup of its own (<w:tab/>, <w:br/>, <w:cr/>) or as a paragraph of its own (<w:p>), not as text",
    },
    WritingWitness {
        mark: "edit_docx_addressed_block",
        case: "docx/docx_edit/add_paragraph@unknown_anchor",
        witness: "a table cell's own text is addressed, a text box's or a field's cached result is not",
    },
    WritingWitness {
        mark: "edit_docx_addressed_text",
        case: "docx/docx_edit/replace_text@absent",
        witness: "a text box's own text and a table cell's are addressed",
    },
    WritingWitness {
        mark: "edit_find_field",
        case: "docx/docx_edit/replace_text@field_result",
        witness: "a field's cached result",
    },
    WritingWitness {
        mark: "edit_find_layout",
        case: "pptx/pptx_edit/replace_text@layout_text",
        witness: "layout or master text",
    },
    WritingWitness {
        mark: "edit_find_unaddressed",
        case: "docx/docx_edit/replace_text@field_result",
        witness: "which an edit does not address",
    },
    WritingWitness {
        mark: "edit_docx_after_empty",
        case: "docx/docx_edit/add_paragraph@empty_after",
        witness: "after must not be empty",
    },
    WritingWitness {
        mark: "edit_docx_anchor_text_box",
        case: "docx/docx_edit/add_paragraph@after_text_box",
        witness: "is inside a text box: an add_paragraph after anchors in the document's own paragraphs (a table cell's counts), and a text box's paragraph is a nested one",
    },
    WritingWitness {
        mark: "edit_docx_bridged",
        case: "docx/docx_edit/remove_text@tab_bridged",
        witness: "reaches across a tab in the file: a tab is markup of its own, not text an edit addresses",
    },
    WritingWitness {
        mark: "edit_docx_container_last",
        case: "docx/docx_edit/remove_paragraph@container_last",
        witness: "would leave a table cell with no paragraph — a table cell must keep one",
    },
    WritingWitness {
        mark: "edit_docx_edited_text",
        case: "docx/docx_edit/replace_text@contents_entry",
        witness: "the body's own text, a text box's and a table cell's included",
    },
    WritingWitness {
        mark: "edit_property_unknown",
        case: "docx/create@unknown_property_size",
        witness: "the create request has no property size",
    },
    WritingWitness {
        mark: "edit_docx_find_absent",
        case: "docx/docx_edit/replace_text@absent",
        witness: "is not in the body — a text box's own text and a table cell's are addressed",
    },
    WritingWitness {
        mark: "edit_docx_find_across",
        case: "docx/docx_edit/replace_text@across_paragraphs",
        witness: "the fragment reaches across a paragraph boundary, and an edit addresses one paragraph at a time",
    },
    WritingWitness {
        mark: "edit_docx_find_break",
        case: "docx/docx_edit/replace_text@break_markup",
        witness: "the file keeps it as markup of its own (<w:tab/>, <w:br/>, <w:cr/>) or as a paragraph of its own (<w:p>), not as text",
    },
    WritingWitness {
        mark: "edit_docx_find_contents",
        case: "docx/docx_edit/replace_text@contents_entry",
        witness: "is in this document's table of contents, which an edit does not change — its entries and their page numbers are the table's own field result",
    },
    WritingWitness {
        mark: "edit_docx_find_empty",
        case: "docx/docx_edit/replace_text@empty_find",
        witness: "find must not be empty",
    },
    WritingWitness {
        mark: "edit_docx_find_indent",
        case: "docx/docx_edit/replace_text@leading_indent",
        witness: "the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for \"Alpha\"",
    },
    WritingWitness {
        mark: "edit_docx_find_label",
        case: "docx/docx_edit/replace_text@reading_mark",
        witness: "is a label the reader prints, not text in the file",
    },
    WritingWitness {
        mark: "edit_docx_find_revised",
        case: "docx/docx_edit/replace_text@revised_text",
        witness: "it is text a tracked revision holds, which the reading prints as revised rather than as live text",
    },
    WritingWitness {
        mark: "edit_docx_format_no_property",
        case: "docx/docx_edit/format_text@no_property",
        witness: "format_text needs at least one of bold, italic, underline, strike, size, color or font",
    },
    WritingWitness {
        mark: "edit_docx_insert_empty",
        case: "docx/docx_edit/insert_text@empty_insert",
        witness: "insert must not be empty",
    },
    WritingWitness {
        mark: "edit_docx_level",
        case: "docx/docx_edit/format_paragraph@level_out_of_span",
        witness: "level must be a whole number from 0 to 8, got: 99",
    },
    WritingWitness {
        mark: "edit_docx_level_without_list",
        case: "docx/docx_edit/format_paragraph@level_without_list",
        witness: "level needs a list to belong to — name \"list\" as bullet or number beside it",
    },
    WritingWitness {
        mark: "edit_docx_list_value",
        case: "docx/docx_edit/format_paragraph@list_value",
        witness: "list must be bullet or number, or false to take the paragraph's list away, got: \"roman\"",
    },
    WritingWitness {
        mark: "edit_docx_listed_heading",
        case: "docx/docx_edit/replace_text@listed_heading",
        witness: "is in a heading this document's table of contents lists — an edit cannot rewrite the table's own entries",
    },
    WritingWitness {
        mark: "edit_docx_no_body",
        case: "docx/docx_edit/add_paragraph@no_body",
        witness: "the body has no root element to add a paragraph to",
    },
    WritingWitness {
        mark: "edit_docx_no_body_anchor",
        case: "docx/docx_edit/add_table@no_body_anchor",
        witness: "the body has no root element, so there is nothing to place an add_table after",
    },
    WritingWitness {
        mark: "edit_docx_no_property",
        case: "docx/docx_edit/format_paragraph@no_property",
        witness: "format_paragraph needs at least one of align, style, indent_left, indent_right, indent_first_line, spacing_before, spacing_after, line_spacing or list",
    },
    WritingWitness {
        mark: "edit_docx_no_style",
        case: "docx/docx_edit/format_paragraph@style_unknown",
        witness: "the document defines no paragraph style named \"Nonexistent\" — it defines Normal, heading 1, heading 2, Custom Body, List Paragraph",
    },
    WritingWitness {
        mark: "edit_docx_no_styles",
        case: "docx/docx_edit/format_paragraph@style_no_styles_part",
        witness: "the document defines no paragraph styles, so \"Nonexistent\" cannot be resolved — hint: a built-in name such as Normal or Heading 1 always works",
    },
    WritingWitness {
        mark: "edit_docx_numbering_root",
        case: "docx/docx_edit/format_paragraph@numbering_root_missing",
        witness: "the document's numbering part cannot be written into: its <w:numbering> root is missing or never closed",
    },
    WritingWitness {
        mark: "edit_docx_page_break",
        case: "docx/docx_edit/remove_paragraph@page_break",
        witness: "the paragraph holding \"Eta page\" holds a page break, and removing it would delete the page break",
    },
    WritingWitness {
        mark: "edit_docx_points",
        case: "docx/docx_edit/format_paragraph@indent_out_of_span",
        witness: "indent_left must be between -2000 and 2000 points, got: 5000",
    },
    WritingWitness {
        mark: "edit_docx_position",
        case: "docx/docx_edit/insert_text@unknown_position",
        witness: "position must be \"after\" or \"before\", got: \"middle\"",
    },
    WritingWitness {
        mark: "edit_docx_headers_shape",
        case: "docx/docx_edit/add_table@headers_shape",
        witness: "table headers must be a list of cells",
    },
    WritingWitness {
        mark: "edit_docx_row_shape",
        case: "docx/docx_edit/add_table@row_shape",
        witness: "every table row must be a list of cells",
    },
    WritingWitness {
        mark: "edit_docx_section_break",
        case: "docx/docx_edit/remove_paragraph@section_break",
        witness: "the paragraph holding \"Theta section\" ends a section, and removing it would delete the section break",
    },
    WritingWitness {
        mark: "edit_size_span",
        case: "docx/docx_edit/format_text@size_out_of_span",
        witness: "size must be between 0.5 and 819 points, got: 1000",
    },
    WritingWitness {
        mark: "edit_docx_style_not_paragraph",
        case: "docx/docx_edit/format_paragraph@style_character",
        witness: "\"Emphasis\" is the document's character style, and paragraph formatting needs a paragraph style",
    },
    WritingWitness {
        mark: "edit_table_columns",
        case: "docx/docx_edit/add_table@past_column_bound",
        witness: "a table may hold at most 63 columns, got: 64",
    },
    WritingWitness {
        mark: "edit_docx_table_empty",
        case: "docx/docx_edit/add_table@empty_table",
        witness: "a table needs at least one row or one heading",
    },
    WritingWitness {
        mark: "edit_reached_bookmark",
        case: "docx/docx_edit/remove_paragraph@reaches_bookmark",
        witness: "a bookmark",
    },
    WritingWitness {
        mark: "edit_reached_page_break",
        case: "docx/docx_edit/format_text@reaches_page_break",
        witness: "a page break",
    },
    WritingWitness {
        mark: "edit_reached_section_break",
        case: "docx/docx_edit/remove_paragraph@reaches_section_break",
        witness: "a section break",
    },
    WritingWitness {
        mark: "edit_reached_comment",
        case: "docx/docx_edit/remove_paragraph@reaches_comment",
        witness: "a comment",
    },
    WritingWitness {
        mark: "edit_reached_endnote",
        case: "docx/docx_edit/remove_paragraph@reaches_endnote",
        witness: "an endnote reference",
    },
    WritingWitness {
        mark: "edit_reached_footnote",
        case: "docx/docx_edit/remove_paragraph@reaches_footnote",
        witness: "a footnote reference",
    },
    WritingWitness {
        mark: "edit_reached_hyperlink",
        case: "docx/docx_edit/remove_paragraph@reaches_hyperlink",
        witness: "a hyperlink",
    },
    WritingWitness {
        mark: "edit_reached_revision",
        case: "docx/docx_edit/remove_paragraph@reaches_paragraph_mark_revision",
        witness: "an unaccepted tracked change",
    },
    WritingWitness {
        mark: "note_box_past_edge",
        case: "docx/docx_edit/add_image@past_page",
        witness: "[the picture's box reaches past the page — the part beyond the page's edge is not shown on it]",
    },
    WritingWitness {
        mark: "note_docx_added_heading",
        case: "docx/docx_edit/add_paragraph@after_heading",
        witness: "[the paragraph added after a heading is a heading of its own, and this document's table of contents does not list it]",
    },
    WritingWitness {
        mark: "note_docx_added_section",
        case: "docx/docx_edit/add_paragraph@after_section",
        witness: "[the paragraph the new one follows ends a section, so the new one does not carry its section break]",
    },
    WritingWitness {
        mark: "note_docx_heading_unlisted",
        case: "docx/docx_edit/format_paragraph@style_builtin",
        witness: "[the paragraph is a heading this document's table of contents does not list]",
    },
    WritingWitness {
        mark: "note_docx_matched_paragraphs",
        case: "docx/docx_edit/format_paragraph@every_match",
        witness: "[the fragment matched 4 paragraphs — every one was formatted]",
    },
    WritingWitness {
        mark: "note_docx_matched_times",
        case: "docx/docx_edit/format_text@every_match",
        witness: "[the fragment matched 4 times — every one was formatted]",
    },
    WritingWitness {
        mark: "note_docx_partial_run",
        case: "docx/docx_edit/format_text",
        witness: "[the fragment covers only part of a run, and a run is the smallest unit formatting is stated on — the rest of that run's text took the formatting too]",
    },
    WritingWitness {
        mark: "note_docx_reached",
        case: "docx/docx_edit/remove_paragraph@reaches_bookmark",
        witness: "[the edit also reached a bookmark and a hyperlink, which the call did not name]",
    },
    WritingWitness {
        mark: "note_docx_replacement_formatting",
        case: "docx/docx_edit/replace_text@formatted_runs",
        witness: "[the replaced text spanned several differently formatted runs — it took the formatting of the first one]",
    },
    WritingWitness {
        mark: "note_docx_tracked_on",
        case: "docx/docx_edit/replace_text@tracked_on",
        witness: "[the document has tracked changes turned on, and what this call changed is written as plain content, not as a recorded revision]",
    },
    WritingWitness {
        mark: "edit_address_shape",
        case: "xlsx/xlsx_edit/format_cells@column_range",
        witness: "range must be an A1 address like B7, got: \"A\"",
    },
    WritingWitness {
        mark: "edit_chart_note",
        case: "xlsx/xlsx_edit/clear_cell@formula",
        witness: "[charts this call did not change kept their cached values — the changed cells are not recomputed into them, so a chart that reads those cells keeps the values it had]",
    },
    WritingWitness {
        mark: "edit_format_row_no_property",
        case: "xlsx/xlsx_edit/format_cells@row_no_height",
        witness: "a format_cells row target names no height_points or style property — hint: name height_points or at least one of font, size, bold, italic, underline, strike, color, fill, border, align, vertical, wrap, number_format",
    },
    WritingWitness {
        mark: "edit_format_no_property",
        case: "xlsx/xlsx_edit/format_cells@no_property",
        witness: "a format_cells range target names no property — hint: name at least one of font, size, bold, italic, underline, strike, color, fill, border, align, vertical, wrap or number_format",
    },
    WritingWitness {
        mark: "edit_format_column_no_property",
        case: "xlsx/xlsx_edit/format_cells@column_no_width",
        witness: "a format_cells column target names no width_chars or style property — hint: name width_chars or at least one of font, size, bold, italic, underline, strike, color, fill, border, align, vertical, wrap, number_format",
    },
    WritingWitness {
        mark: "note_docx_contents_stale",
        case: "docx/docx_edit/replace_text@every_occurrence",
        witness: "[the document's cached table of contents and page references were left as they hold them — an edit does not recompute them]",
    },
    WritingWitness {
        mark: "edit_format_target_many",
        case: "xlsx/xlsx_edit/format_cells@two_targets",
        witness: "a format_cells edit names more than one target (range or column), but takes exactly one",
    },
    WritingWitness {
        mark: "edit_formula_uncomputed",
        case: "xlsx/xlsx_edit/set_cell@formula_uncomputed",
        witness: "1 formula value could not be computed; the workbook asks for a recalculation",
    },
    WritingWitness {
        mark: "edit_formula_unwritten",
        case: "xlsx/create@computed_blocked_spill_read",
        witness: "a computed value could not be written, so the workbook asks for a recalculation",
    },
    WritingWitness {
        mark: "edit_wrong_family",
        case: "xlsx/xlsx_edit/set_cell@wrong_family",
        witness: "the input is really a .docx package, not the .xlsx one its name says — hint: use docx_edit to edit it",
    },
    WritingWitness {
        mark: "edit_wrong_family_hint",
        case: "xlsx/xlsx_edit/set_cell@wrong_family",
        witness: "use docx_edit to edit it",
    },
    WritingWitness {
        mark: "edit_no_family_part",
        case: "xlsx/xlsx_edit/set_cell@no_family_part",
        witness: "cannot edit no-family.xlsx: it holds no document, workbook or presentation part, so it is not a .xlsx package",
    },
    WritingWitness {
        mark: "edit_no_content_types",
        case: "xlsx/xlsx_edit/add_sheet@no_content_types",
        witness: "cannot edit no-types.xlsx: it has no [Content_Types].xml part",
    },
    WritingWitness {
        mark: "edit_address_column",
        case: "xlsx/create@merge_column_out_of_range",
        witness: "sheet \"Data\": range XFE1: the column must be between A and XFD",
    },
    WritingWitness {
        mark: "edit_address_row",
        case: "xlsx/create@merge_row_out_of_range",
        witness: "sheet \"Data\": range A0: the row must be between 1 and 1048576",
    },
    WritingWitness {
        mark: "edit_range_shape",
        case: "xlsx/create@merge_shape_object",
        witness: "sheet \"Data\": range must be an A1 address or an A1:B2 range, got: {\"a\":1}",
    },
    WritingWitness {
        mark: "edit_sheet_name_length",
        case: "xlsx/create@empty_name",
        witness: "sheet 1: a sheet name must be 1 to 31 characters, got:",
    },
    WritingWitness {
        mark: "edit_sheet_name_text",
        case: "xlsx/create@null_name",
        witness: "sheet 1: a sheet name must be text, got: null",
    },
    WritingWitness {
        mark: "edit_null_value",
        case: "xlsx/create@null_name",
        witness: "a sheet name must be text, got: null",
    },
    WritingWitness {
        mark: "create_merge_overlap",
        case: "xlsx/create@merge_overlap",
        witness: "sheet \"Data\": the merge A1:B2 overlaps B2:C3, and a workbook with two merges over one cell needs repairing",
    },
    WritingWitness {
        mark: "create_merges_list",
        case: "xlsx/create@merges_string",
        witness: "sheet 1: merges must be a list of A1:B2 ranges",
    },
    WritingWitness {
        mark: "create_sheet_name_unique",
        case: "xlsx/create@name_case",
        witness: "sheet 2: a sheet name must be unique, ignoring case, got: data",
    },
    WritingWitness {
        mark: "create_sheet_object",
        case: "xlsx/create@non_object_sheet",
        witness: "sheet 1 must be an object, got: \"Data\"",
    },
    WritingWitness {
        mark: "edit_formula_shape",
        case: "xlsx/xlsx_edit/set_cell@formula_shape",
        witness: "cell A1: an object value must be {\"formula\": \"SUM(A1:A2)\"}",
    },
    WritingWitness {
        mark: "edit_image_label_png",
        case: "xlsx/xlsx_edit/add_image@broken_picture",
        witness: "PNG",
    },
    WritingWitness {
        mark: "edit_image_not_whole",
        case: "xlsx/xlsx_edit/add_image@broken_picture",
        witness: "cannot embed broken.png as a PNG image: the file's bytes are not a whole PNG image",
    },
    WritingWitness {
        mark: "edit_kind_absolute_anchors",
        case: "xlsx/xlsx_edit/insert_row@formula_refreshed",
        witness: "the absolutely anchored objects",
    },
    WritingWitness {
        mark: "edit_kind_chart_series",
        case: "xlsx/xlsx_edit/delete_sheet@parts_and_names",
        witness: "the charts' series",
    },
    WritingWitness {
        mark: "edit_kind_defined_names",
        case: "xlsx/xlsx_edit/delete_name@in_use_defined_name",
        witness: "the workbook's defined names",
    },
    WritingWitness {
        mark: "edit_kind_external",
        case: "xlsx/xlsx_edit/insert_row@three_dimensional_and_external",
        witness: "the external-workbook references",
    },
    WritingWitness {
        mark: "edit_kind_formulas",
        case: "xlsx/xlsx_edit/delete_row@formula_refreshed",
        witness: "the workbook's 1 formula",
    },
    WritingWitness {
        mark: "edit_kind_links",
        case: "xlsx/xlsx_edit/delete_column@formula_refreshed",
        witness: "the sheets' links",
    },
    WritingWitness {
        mark: "edit_kind_other_sheets",
        case: "xlsx/xlsx_edit/delete_sheet@other_sheet_formula",
        witness: "the other sheets' formulas naming this sheet",
    },
    WritingWitness {
        mark: "edit_kind_pivot_cache",
        case: "xlsx/xlsx_edit/delete_row@table_gone",
        witness: "the pivot caches",
    },
    WritingWitness {
        mark: "edit_kind_pivot_tables",
        case: "xlsx/xlsx_edit/delete_row@table_gone",
        witness: "the pivot tables' locations",
    },
    WritingWitness {
        mark: "edit_kind_rule_formulas",
        case: "xlsx/xlsx_edit/delete_column@rule_error",
        witness: "the sheets' conditional-format and data-validation formulas",
    },
    WritingWitness {
        mark: "edit_kind_sparklines",
        case: "xlsx/xlsx_edit/delete_row@formula_refreshed",
        witness: "the sheets' sparklines",
    },
    WritingWitness {
        mark: "edit_kind_table_formulas",
        case: "xlsx/xlsx_edit/delete_column@table_column_removed",
        witness: "the sheets' table formulas",
    },
    WritingWitness {
        mark: "edit_kind_table_ranges",
        case: "xlsx/xlsx_edit/delete_row@table_gone",
        witness: "the sheet's table ranges",
    },
    WritingWitness {
        mark: "edit_kind_three_dimensional",
        case: "xlsx/xlsx_edit/insert_row@three_dimensional_and_external",
        witness: "the three-dimensional references",
    },
    WritingWitness {
        mark: "edit_left_note",
        case: "xlsx/xlsx_edit/insert_row@formula_refreshed",
        witness: "[the shift left the absolutely anchored objects as the document states]",
    },
    WritingWitness {
        mark: "edit_ref_error_note",
        case: "xlsx/xlsx_edit/delete_row@formula_refreshed",
        witness: "[the shift turned the workbook's 1 formula",
    },
    WritingWitness {
        mark: "edit_name_ref_error",
        case: "xlsx/xlsx_edit/delete_sheet@parts_and_names",
        witness: "[the defined name Rate became #REF!]",
    },
    WritingWitness {
        mark: "edit_name_scoped",
        case: "xlsx/xlsx_edit/delete_sheet@name_scope_error",
        witness: "LocalFirst (sheet \"Second\")",
    },
    WritingWitness {
        mark: "edit_shift_cut",
        case: "xlsx/xlsx_edit/delete_row@cut_shared",
        witness: "would cut the shared or array formula",
    },
    WritingWitness {
        mark: "edit_shift_shared_part",
        case: "xlsx/xlsx_edit/insert_row@shared_comments",
        witness: "the shift cannot move the shared part xl/comments1.xml",
    },
    WritingWitness {
        mark: "edit_name_collision",
        case: "xlsx/xlsx_edit/rename_name@function_collision",
        witness: "cannot be named \"SUM\"",
    },
    WritingWitness {
        mark: "edit_name_column",
        case: "xlsx/xlsx_edit/rename_name@column_collision",
        witness: "a structured-reference column",
    },
    WritingWitness {
        mark: "edit_name_dangling",
        case: "xlsx/xlsx_edit/delete_name@forced",
        witness: "[the defined name \"Rate\" was removed, leaving",
    },
    WritingWitness {
        mark: "edit_name_function",
        case: "xlsx/xlsx_edit/rename_name@function_collision",
        witness: "a function name",
    },
    WritingWitness {
        mark: "edit_name_in_scope",
        case: "xlsx/xlsx_edit/rename_name@missing_scoped",
        witness: " on sheet \"Second\"",
    },
    WritingWitness {
        mark: "edit_name_in_use",
        case: "xlsx/xlsx_edit/delete_name@in_use",
        witness: "is used by",
    },
    WritingWitness {
        mark: "edit_name_missing",
        case: "xlsx/xlsx_edit/rename_name@missing",
        witness: "there is no defined name",
    },
    WritingWitness {
        mark: "edit_name_none",
        case: "xlsx/xlsx_edit/rename_name@missing_none",
        witness: "this workbook has none",
    },
    WritingWitness {
        mark: "edit_name_reference",
        case: "xlsx/xlsx_edit/define_name@bad_reference",
        witness: "reference must be formula text",
    },
    WritingWitness {
        mark: "edit_name_same_scope",
        case: "xlsx/xlsx_edit/rename_name@same_scope_collision",
        witness: "a defined name in the same scope",
    },
    WritingWitness {
        mark: "edit_name_scope",
        case: "xlsx/xlsx_edit/rename_name@scope_collision",
        witness: "another scope's name",
    },
    WritingWitness {
        mark: "edit_name_shape",
        case: "xlsx/xlsx_edit/define_name@bad_name",
        witness: "a defined name must start",
    },
    WritingWitness {
        mark: "edit_name_sheet",
        case: "xlsx/xlsx_edit/rename_name@sheet_collision",
        witness: "a sheet name",
    },
    WritingWitness {
        mark: "edit_name_table",
        case: "xlsx/xlsx_edit/rename_name@table_collision",
        witness: "a table name",
    },
    WritingWitness {
        mark: "edit_toggle_boolean",
        case: "xlsx/xlsx_edit/delete_name@force_not_boolean",
        witness: "force must be true or false",
    },
    WritingWitness {
        mark: "create_name_object",
        case: "xlsx/create@name_not_object",
        witness: "name 1 must be an object",
    },
    WritingWitness {
        mark: "create_names_list",
        case: "xlsx/create@names_not_list",
        witness: "names must be a list",
    },
    WritingWitness {
        mark: "edit_list_too_many",
        case: "xlsx/xlsx_edit/set_cell@too_many_edits",
        witness: "a call may carry at most 200 edits, got: 201",
    },
    WritingWitness {
        mark: "edit_merge_already",
        case: "xlsx/xlsx_edit/merge_cells@repeat",
        witness: "sheet \"First\" already has A9:B9 merged — hint: unmerge A9:B9 first, or name a range that is not merged",
    },
    WritingWitness {
        mark: "edit_merge_none",
        case: "xlsx/xlsx_edit/unmerge_cells@none",
        witness: "none",
    },
    WritingWitness {
        mark: "edit_merge_one_cell",
        case: "xlsx/xlsx_edit/merge_cells@single_cell",
        witness: "the range A9 covers one cell, and a merge needs at least two — hint: name a range like A1:B2",
    },
    WritingWitness {
        mark: "edit_merge_overlaps",
        case: "xlsx/xlsx_edit/merge_cells@overlap",
        witness: "the range A5:B6 overlaps A5:B5, which sheet \"First\" already has merged — hint: unmerge A5:B5 first",
    },
    WritingWitness {
        mark: "edit_merge_unreadable",
        case: "xlsx/xlsx_edit/merge_cells@unreadable_ref",
        witness: "sheet \"First\" holds a merge whose range cannot be read, so a merge into it was refused rather than written over it",
    },
    WritingWitness {
        mark: "edit_move_no_position",
        case: "xlsx/xlsx_edit/move_sheet@no_position",
        witness: "no position 9: this workbook has 3 sheets",
    },
    WritingWitness {
        mark: "edit_move_same_position",
        case: "xlsx/xlsx_edit/move_sheet@same_position",
        witness: "sheet \"Second\" is already at position 2 — moving it there would change nothing",
    },
    WritingWitness {
        mark: "edit_only_sheet",
        case: "xlsx/xlsx_edit/delete_sheet@only_sheet",
        witness: "sheet \"Only\" is the workbook's only sheet, and a workbook keeps at least one",
    },
    WritingWitness {
        mark: "edit_only_visible_sheet",
        case: "xlsx/xlsx_edit/delete_sheet@last_visible",
        witness: "sheet \"First\" is the workbook's only visible sheet, and a workbook keeps at least one",
    },
    WritingWitness {
        mark: "edit_open_unreadable",
        case: "xlsx/xlsx_edit/set_cell@truncated_input",
        witness: "truncated.xlsx is not a readable .xlsx package: {{variable}}",
    },
    WritingWitness {
        mark: "edit_pivot_note",
        case: "xlsx/xlsx_edit/clear_cell@formula",
        witness: "[pivot tables this call did not change kept their cached values — the changed cells are not recomputed into them, so a pivot that reads those cells keeps the values it had]",
    },
    WritingWitness {
        mark: "edit_range_cap",
        case: "xlsx/xlsx_edit/format_cells@too_many_cells",
        witness: "the range A1:BZ1000 covers 78000 cells, more than the 10000 one format may name",
    },
    WritingWitness {
        mark: "edit_range_data_validation",
        case: "xlsx/xlsx_edit/delete_column@formula_refreshed",
        witness: "data validation's range",
    },
    WritingWitness {
        mark: "edit_row_past_range",
        case: "xlsx/xlsx_edit/insert_row@past_range",
        witness: "row 500 is past the sheet's used range (1-22)",
    },
    WritingWitness {
        mark: "edit_scoped_names_gone",
        case: "xlsx/xlsx_edit/delete_sheet@drops_scoped_names",
        witness: "[the workbook's sheet-scoped names for \"Second\" went with the sheet]",
    },
    WritingWitness {
        mark: "edit_set_cell_no_value",
        case: "xlsx/xlsx_edit/set_cell@no_value",
        witness: "set_cell needs a value — hint: use the format_cells op to change only a cell's formatting",
    },
    WritingWitness {
        mark: "edit_sheet_exists",
        case: "xlsx/xlsx_edit/add_sheet@exists",
        witness: "a sheet named \"First\" already exists — hint: pick a name no sheet uses, ignoring case",
    },
    WritingWitness {
        mark: "edit_sheet_missing",
        case: "xlsx/xlsx_edit/set_cell@missing_sheet",
        witness: "there is no sheet named \"Nope\": this workbook has First, Second or Third",
    },
    WritingWitness {
        mark: "edit_shift_range_gone",
        case: "xlsx/xlsx_edit/delete_column@formula_refreshed",
        witness: "[the deleted column covered the whole data validation's range, \"A2:A3\", which is gone with it]",
    },
    WritingWitness {
        mark: "edit_signature_note",
        case: "xlsx/xlsx_edit/set_cell@macro_keeps_extension",
        witness: "[the input carries a digital signature, which was carried through unchanged — the file changed, so the signature no longer matches it]",
    },
    WritingWitness {
        mark: "edit_span_between",
        case: "xlsx/xlsx_edit/format_cells@width_span",
        witness: "between 0 and 255",
    },
    WritingWitness {
        mark: "edit_font_too_long",
        case: "xlsx/xlsx_edit/format_cells@text_counted_in_characters",
        witness: "font must be at most 31 characters, got: 7000",
    },
    WritingWitness {
        mark: "edit_number_format_too_long",
        case: "xlsx/xlsx_edit/set_cell@text_counted_in_characters",
        witness: "a number format must be at most 200 characters, got: 7000",
    },
    WritingWitness {
        mark: "edit_text_too_long",
        case: "xlsx/xlsx_edit/set_cell@text_too_long",
        witness: "number_format must be at most 20000 characters",
    },
    WritingWitness {
        mark: "edit_unmerge_not_merge",
        case: "xlsx/xlsx_edit/unmerge_cells@none",
        witness: "the range A1:B1 is not a merge in sheet \"Only\": it has none",
    },
    WritingWitness {
        mark: "edit_width_span",
        case: "xlsx/xlsx_edit/format_cells@width_span",
        witness: "width_chars must be between 0 and 255 characters, got: 300",
    },
    // ── the PDF page actions' marks ───────────────────────────────────────────────────────────────
    // The PDF page actions' refusals and their one note, each witnessed by the case that reaches it.
    WritingWitness {
        mark: "pdf_page_unparseable",
        case: "pdf/pdf_rotate/unreadable_input",
        witness: "cannot read truncated.pdf as a PDF — its bytes do not form a PDF this tool can read",
    },
    WritingWitness {
        mark: "pdf_page_encrypted",
        case: "pdf/pdf_rotate/encrypted",
        witness: "encrypted.pdf is password-protected — the tool cannot open an encrypted PDF",
    },
    WritingWitness {
        mark: "pdf_page_no_page",
        case: "pdf/pdf_rotate/no_page",
        witness: "no page 5: this document has 2 page(s)",
    },
    WritingWitness {
        mark: "pdf_page_degrees",
        case: "pdf/pdf_rotate/degrees_not_a_quarter_turn",
        witness: "\"degrees\" must be a multiple of 90, got: 45",
    },
    WritingWitness {
        mark: "pdf_page_area_shape",
        case: "pdf/pdf_crop/area_shape",
        witness: "\"area\" must be an object of x, y, width and height, as fractions of the page",
    },
    WritingWitness {
        mark: "pdf_page_area_side",
        case: "pdf/pdf_crop/area_side",
        witness: "\"area.x\" must be between 0 and 1 of the page, got: 2",
    },
    WritingWitness {
        mark: "pdf_page_area_inside",
        case: "pdf/pdf_crop/area_inside",
        witness: "\"area\" must lie inside the page and be non-degenerate: its x and y must leave room for its width and height, and both must be positive",
    },
    WritingWitness {
        mark: "pdf_page_no_area_crop",
        case: "pdf/pdf_crop/no_visible_area",
        witness: "page 1 has no visible area to crop",
    },
    WritingWitness {
        mark: "pdf_page_no_area_resize",
        case: "pdf/pdf_resize/no_visible_area",
        witness: "page 1 has no visible area to resize",
    },
    WritingWitness {
        mark: "pdf_page_side",
        case: "pdf/pdf_resize/side",
        witness: "\"width\" must be greater than 0 and at most 20000 points, and a resize names both sides, got: 0",
    },
    WritingWitness {
        mark: "edit_span_above",
        case: "pdf/pdf_resize/side",
        witness: "greater than 0 and at most 20000",
    },
    WritingWitness {
        mark: "pdf_page_metadata_text",
        case: "pdf/pdf_rotate/metadata_not_text",
        witness: "\"title\" must be text",
    },
    WritingWitness {
        mark: "pdf_page_stuck",
        case: "pdf/pdf_resize/no_geometry",
        witness: "[1 annotation(s) could not follow the resized content on page 1]",
    },
    // ── the three PDF drawing actions ──────────────────────────────────────────────────────────
    WritingWitness {
        mark: "edit_color_digits",
        case: "pdf/pdf_text/color@refused_color",
        witness: "color must be 6 hex digits, with an optional leading \"#\", got: red",
    },
    WritingWitness {
        mark: "pdf_page_point",
        case: "pdf/pdf_text/point@refused_point",
        witness: "\"x\" must be within ±20000 points, got 20001",
    },
    WritingWitness {
        mark: "pdf_text_size",
        case: "pdf/pdf_text/size@refused_size",
        witness: "\"size\" must be greater than 0 and at most 20000 points, got 0",
    },
    WritingWitness {
        mark: "write_face_drawn",
        case: "pdf/pdf_text/carried_face@carried_face",
        witness: "the produced file draws text in Noto Sans Georgian",
    },
    WritingWitness {
        mark: "pdf_text_opacity",
        case: "pdf/pdf_text/opacity@refused_opacity",
        witness: "\"opacity\" must be greater than 0 and at most 1, got: 0",
    },
    WritingWitness {
        mark: "note_pdf_past_area",
        case: "pdf/pdf_text/off_page@off_page",
        witness: "[the text's box reaches past the visible area of page 1 — the part beyond is not shown on it]",
    },
    WritingWitness {
        mark: "edit_image_side_span",
        case: "pdf/pdf_image/side@refused_side",
        witness: "an image's width and height must be greater than 0 and at most 20000 points, got: 0",
    },
    WritingWitness {
        mark: "edit_image_implied_span",
        case: "pdf/pdf_image/implied_side@refused_implied_side",
        witness: "an image's width implied by its height must be greater than 0 and at most 20000 points, got: 40000",
    },
    WritingWitness {
        mark: "pdf_image_webp",
        case: "pdf/pdf_image/webp@refused_webp",
        witness: "a PDF cannot embed picture.webp: a PDF holds a picture as PNG or JPEG — convert the WebP picture first",
    },
    // ── the created document's marks ──────────────────────────────────────────────────────────────
    // The fragments `create_word_only` interpolates are not marks of their own; the sentence that
    // carries them is witnessed here, and the fragments are held by the mark check.
    WritingWitness {
        mark: "create_word_only",
        case: "pdf/create@word_only_link",
        witness: "a link block is a Word document's own, and pdf holds none",
    },
    // ── the created Word document's own marks ───────────────────────────────────────────────────
    WritingWitness {
        mark: "create_unknown_type",
        case: "docx/create@unknown_type",
        witness: "a content block of unknown type \"notes\" — a document takes a heading, a paragraph, a list, a table, an image, a link, a page break, a section break or a table of contents",
    },
    WritingWitness {
        mark: "create_one_contents",
        case: "docx/create@two_contents",
        witness: "a document holds one table of contents",
    },
    WritingWitness {
        mark: "create_link_absolute",
        case: "docx/create@link_not_absolute",
        witness: "a link's address must be an absolute URL, e.g. https://example.com, got: \"example.com\"",
    },
    WritingWitness {
        mark: "create_link_scheme",
        case: "docx/create@link_scheme",
        witness: "a link's address must be an http, https, mailto or tel address, got: \"ftp://example.com/file\"",
    },
    WritingWitness {
        mark: "note_page_break_before",
        case: "docx/create@edge_breaks",
        witness: "[a page break before the first block was left out — a document does not begin with an empty page]",
    },
    WritingWitness {
        mark: "note_page_break_after",
        case: "docx/create@edge_breaks",
        witness: "[a page break after the last block was left out — it would leave the document with an empty last page]",
    },
    WritingWitness {
        mark: "note_contents_empty",
        case: "docx/create@empty_contents",
        witness: "[the table of contents is empty — the document has no headings]",
    },
    WritingWitness {
        mark: "note_contents_gap_one",
        case: "docx/create@unstated_stop_one_gap",
        witness: "[the table of contents has one entry with no page number — the writer could not work out the page it starts on]",
    },
    WritingWitness {
        mark: "note_contents_gaps",
        case: "docx/create@unstated_stop_two_gaps",
        witness: "[the table of contents has 2 entries with no page number — the writer could not work out the pages they start on]",
    },
    WritingWitness {
        mark: "note_page_count_gap",
        case: "docx/create@unstated_stop_one_gap",
        witness: "[the page count a header or a footer states could not be worked out — {pages} is left blank rather than filled with a number that may be wrong]",
    },
    WritingWitness {
        mark: "create_heading_level",
        case: "pdf/create@heading_level_out_of_range",
        witness: "a heading's level must be 1, 2 or 3, got: 9",
    },
    WritingWitness {
        mark: "create_unknown_size",
        case: "pptx/create@size_unknown",
        witness: "unknown slide size \"huge\" — hint: use widescreen, standard or portrait",
    },
    WritingWitness {
        mark: "edit_text_not_text",
        case: "pdf/create@heading_text_number",
        witness: "a heading's text must be text",
    },
    WritingWitness {
        mark: "edit_value_kind",
        case: "pdf/create@bullet_null",
        witness: "a bullet must be text, a number or a boolean",
    },
    WritingWitness {
        mark: "edit_table_cell_kind",
        case: "pdf/create@cell_null",
        witness: "a table cell must be text, a number, a boolean, or an object carrying text, fill or vertical",
    },
    WritingWitness {
        mark: "edit_image_extension",
        case: "pdf/create@image_extension",
        witness: "only PNG, JPEG or WebP images can be embedded, got: picture.bmp",
    },
    WritingWitness {
        mark: "pdf_form_no_field",
        case: "pdf/pdf_form_fill/missing_field@refused_missing_field",
        witness: "no such form field: nope; this document has: name (text), agree (checkbox), choice (radio; options: one, two), colour (choice; options: red, green, blue)",
    },
    WritingWitness {
        mark: "pdf_form_catalogue_field",
        case: "pdf/pdf_form_fill/missing_field@refused_missing_field",
        witness: "name (text)",
    },
    WritingWitness {
        mark: "pdf_form_catalogue_options",
        case: "pdf/pdf_form_fill/missing_field@refused_missing_field",
        witness: "choice (radio; options: one, two)",
    },
    WritingWitness {
        mark: "pdf_form_catalogue_none",
        case: "pdf/pdf_form_fill/unfillable@refused_unfillable",
        witness: "no fillable fields",
    },
    WritingWitness {
        mark: "pdf_form_not_fillable",
        case: "pdf/pdf_form_fill/unfillable@refused_unfillable",
        witness: "form field \"button\" cannot take a value — it is not a fillable field; this document has: no fillable fields",
    },
    WritingWitness {
        mark: "pdf_form_checkbox_value",
        case: "pdf/pdf_form_fill/checkbox_state@refused_checkbox_state",
        witness: "form field \"agree\" is a checkbox and takes true or false, got: \"Yes\"",
    },
    WritingWitness {
        mark: "pdf_form_option",
        case: "pdf/pdf_form_fill/option@refused_option",
        witness: "form field \"fruit\" takes one of: apple, pear; got: plum",
    },
    WritingWitness {
        mark: "pdf_form_option_failed",
        case: "pdf/pdf_form_fill/radio_outrun@refused_radio_outrun",
        witness: "form field \"choice\" cannot take \"Three\": {{variable}}",
    },
    WritingWitness {
        mark: "pdf_form_max_length",
        case: "pdf/pdf_form_fill/max_length@refused_max_length",
        witness: "Attempted to set text with length=6 for TextField with maxLength=3 and name=name",
    },
    WritingWitness {
        mark: "pdf_form_combed_layout",
        case: "pdf/pdf_form_fill/combed_overflow@refused_combed_overflow",
        witness: "Failed to layout combed text as lineLength=4 is greater than cellCount=3",
    },
    WritingWitness {
        mark: "pdf_form_no_choice",
        case: "pdf/pdf_form_fill/no_choice@refused_no_choice",
        witness: "form field \"fruit\" offers no choice to select; this document has: note (text)",
    },
    WritingWitness {
        mark: "surface_value_structure",
        case: "pdf/pdf_form_fill/structure@refused_structure",
        witness: "the value for \"name\" must be text, a number or a boolean, not a structure",
    },
    // ── the presentation edit ──────────────────────────────────────────────────────────────────
    // The sentences a miss is composed from (`edit_pptx_miss_*`) are witnessed by the sentence that
    // carries them; a mark that names the same sentence the Word family prints keeps that family's
    // witness rather than gaining a second one.
    WritingWitness {
        mark: "edit_pptx_add_after_unlisted",
        case: "pptx/pptx_edit/add_slide@list_disagrees_after",
        witness: "a slide cannot be placed after slide 1: the presentation's slide list does not number its slides the way the reader shows them",
    },
    WritingWitness {
        mark: "edit_pptx_after_table",
        case: "pptx/pptx_edit/add_paragraph@in_table",
        witness: "the text \"Cell A\" is inside a table on slide 1: after names the slide's own text, so address the cell with table, row and cell",
    },
    WritingWitness {
        mark: "edit_pptx_already_there",
        case: "pptx/pptx_edit/move_slide@already_there",
        witness: "slide 2 is already at position 2 — moving it there would change nothing",
    },
    WritingWitness {
        mark: "edit_pptx_bullets_many",
        case: "pptx/pptx_edit/add_slide@bullets_many",
        witness: "a slide may hold at most 100 bullets, got: 101",
    },
    WritingWitness {
        mark: "edit_pptx_bullets_not_list",
        case: "pptx/pptx_edit/add_slide@bullets_not_list",
        witness: "bullets must be a list",
    },
    WritingWitness {
        mark: "edit_pptx_cell_address",
        case: "pptx/pptx_edit/add_paragraph@cell_partial",
        witness: "a table cell is addressed by table, row and cell together",
    },
    WritingWitness {
        mark: "edit_pptx_cell_after",
        case: "pptx/pptx_edit/add_paragraph@cell_after",
        witness: "a cell is addressed by table, row and cell, and after names the slide's own text, so the two cannot be given together",
    },
    WritingWitness {
        mark: "edit_pptx_cell_op",
        case: "pptx/pptx_edit/format_text@cell_address",
        witness: "a table cell is addressed by add_paragraph and remove_paragraph; this operation addresses every match on the slide, table cells included",
    },
    WritingWitness {
        mark: "edit_pptx_copy_outside",
        case: "pptx/pptx_edit/duplicate_slide@outside",
        witness: "slide 1 is stored outside ppt/slides/, so a copy of it cannot be placed among the presentation's other slides",
    },
    WritingWitness {
        mark: "edit_pptx_delete_unlisted",
        case: "pptx/pptx_edit/delete_slide@list_disagrees_unnamed",
        witness: "slide 4 cannot be deleted: the presentation's slide list does not name it",
    },
    WritingWitness {
        mark: "edit_pptx_duplicate_unlisted",
        case: "pptx/pptx_edit/duplicate_slide@list_disagrees",
        witness: "the presentation's slide list does not number its slides the way the reader shows them, so a slide cannot be duplicated",
    },
    WritingWitness {
        mark: "edit_pptx_find_absent",
        case: "pptx/pptx_edit/replace_text@comment",
        witness: "the text \"needs a citation\" is not on slide 2",
    },
    WritingWitness {
        mark: "edit_pptx_find_across",
        case: "pptx/pptx_edit/replace_text@across_paragraphs",
        witness: "the text \"First slide\\nAlpha body\" is not on slide 1: the fragment reaches across a paragraph boundary, and a slide text op addresses one paragraph at a time",
    },
    WritingWitness {
        mark: "edit_pptx_find_break",
        case: "pptx/pptx_edit/replace_text@break",
        witness: "the text \"Alpha\\tbody\" is not on slide 1: the fragment holds a tab or a line break, and the file keeps it as markup of its own (<a:tab/>, <a:br/>) or as a paragraph of its own (<a:p>), not as text — name a fragment on one side of it",
    },
    WritingWitness {
        mark: "edit_pptx_find_diagram",
        case: "pptx/pptx_edit/replace_text@diagram",
        witness: "the text \"North\" is inside a diagram on slide 1, whose text a presentation edit does not change",
    },
    WritingWitness {
        mark: "edit_pptx_find_indent",
        case: "pptx/pptx_edit/replace_text@indent",
        witness: "the text \" Alpha body\" is not on slide 1: the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for \"Alpha body\"",
    },
    WritingWitness {
        mark: "edit_pptx_find_label",
        case: "pptx/pptx_edit/replace_text@label",
        witness: "the text \"Slide 1:\" is not on slide 1: \"Slide 1:\" is a label the reader prints, not text on the slide",
    },
    WritingWitness {
        mark: "edit_pptx_find_notes",
        case: "pptx/pptx_edit/replace_text@notes_text",
        witness: "the text \"Note one\" is in the speaker notes of slide 1, which a slide text op does not edit (replace_notes and remove_notes do)",
    },
    WritingWitness {
        mark: "edit_pptx_format_no_property",
        case: "pptx/pptx_edit/format_text@no_property",
        witness: "format_text needs at least one of bold, italic, underline, strike, size, color or align",
    },
    WritingWitness {
        mark: "edit_pptx_fraction",
        case: "pptx/pptx_edit/add_image@fraction",
        witness: "x_fraction must be between 0 and 1, got: 2",
    },
    WritingWitness {
        mark: "edit_pptx_layout_type",
        case: "pptx/pptx_edit/add_slide@layout_type",
        witness: "layout must be the name a layout states or its position, got: true",
    },
    WritingWitness {
        mark: "edit_pptx_layout_frame",
        case: "pptx/pptx_edit/add_slide@layout_places_itself",
        witness: "neither layout \"Title Only\" nor its master states a frame for the title placeholder, so the slide places it itself",
    },
    WritingWitness {
        mark: "edit_pptx_layout_no_body",
        case: "pptx/pptx_edit/add_slide@layout_no_body",
        witness: "layout \"Title Only\" has no placeholder that holds bullets: its placeholders are title",
    },
    WritingWitness {
        mark: "edit_pptx_layout_spare",
        case: "pptx/pptx_edit/add_slide@layout_spare",
        witness: "layout \"Two Content\" has 2 content placeholders: the bullets went in the first, and it leaves 1 placeholder empty",
    },
    WritingWitness {
        mark: "edit_pptx_layout_used",
        case: "pptx/pptx_edit/add_slide@layout_default",
        witness: "the slide was built on layout 1 \"Title and Content\", the presentation's default",
    },
    WritingWitness {
        mark: "edit_pptx_miss_not_text_notes",
        case: "pptx/pptx_edit/replace_notes@label",
        witness: "\"Slide 1 notes:\" is a label the reader prints, not text in the notes",
    },
    WritingWitness {
        mark: "edit_pptx_miss_not_text_slide",
        case: "pptx/pptx_edit/replace_text@label",
        witness: "\"Slide 1:\" is a label the reader prints, not text on the slide",
    },
    WritingWitness {
        mark: "edit_pptx_miss_what_notes",
        case: "pptx/pptx_edit/replace_notes@across",
        witness: "a notes edit addresses one paragraph at a time",
    },
    WritingWitness {
        mark: "edit_pptx_miss_what_slide",
        case: "pptx/pptx_edit/replace_text@across_paragraphs",
        witness: "a slide text op addresses one paragraph at a time",
    },
    WritingWitness {
        mark: "edit_pptx_miss_where_cell",
        case: "pptx/pptx_edit/remove_paragraph@cell_missing",
        witness: "in row 2, cell 1 of table 1 on slide 1",
    },
    WritingWitness {
        mark: "edit_pptx_miss_where_notes",
        case: "pptx/pptx_edit/replace_notes@across",
        witness: "is not in the speaker notes of slide 1",
    },
    WritingWitness {
        mark: "edit_pptx_miss_where_slide",
        case: "pptx/pptx_edit/replace_text@across_paragraphs",
        witness: "is not on slide 1",
    },
    WritingWitness {
        mark: "edit_pptx_move_unlisted",
        case: "pptx/pptx_edit/move_slide@list_disagrees",
        witness: "the presentation's slide list does not number its slides the way the reader shows them, so a slide cannot be moved",
    },
    WritingWitness {
        mark: "edit_pptx_no_cell",
        case: "pptx/pptx_edit/remove_paragraph@cell_no_cell",
        witness: "no cell 9 in row 1 of table 1: it has 2 cell(s)",
    },
    WritingWitness {
        mark: "edit_pptx_not_whole",
        case: "pptx/pptx_edit/add_paragraph@cell_not_whole",
        witness: r#"cell must be a whole number, and "1" is not one"#,
    },
    WritingWitness {
        mark: "edit_pptx_layout_none",
        case: "pptx/pptx_edit/add_slide@no_layout_fallback",
        witness: "the presentation carries no slide layout, so the slide is placed by the engine itself",
    },
    WritingWitness {
        mark: "edit_pptx_no_layout",
        case: "pptx/pptx_edit/add_slide@no_layout",
        witness: "the presentation has no slide layout, so no layout can be named for the new slide",
    },
    WritingWitness {
        mark: "edit_pptx_no_layout_named",
        case: "pptx/pptx_edit/add_slide@layout_unknown",
        witness: "no layout named \"Nope\": this presentation has 1. Title and Content, 2. Title Only, 3. Two Content, 4. (no name), 5. Unframed Title",
    },
    WritingWitness {
        mark: "edit_pptx_no_layout_position",
        case: "pptx/pptx_edit/add_slide@layout_past",
        witness: "no layout 9: this presentation has 5 layout(s)",
    },
    WritingWitness {
        mark: "edit_pptx_no_notes",
        case: "pptx/pptx_edit/replace_notes@no_notes",
        witness: "slide 2 has no speaker notes to replace text in",
    },
    WritingWitness {
        mark: "edit_pptx_no_notes_master",
        case: "pptx/pptx_edit/add_notes@no_notes_master",
        witness: "the presentation has no notes master, so a notes slide cannot be created for it",
    },
    WritingWitness {
        mark: "edit_pptx_no_position",
        case: "pptx/pptx_edit/move_slide@no_position",
        witness: "no position 99: this presentation has 3 slide(s)",
    },
    WritingWitness {
        mark: "edit_pptx_no_row",
        case: "pptx/pptx_edit/remove_paragraph@cell_no_row",
        witness: "no row 3 in table 1: it has 2 row(s)",
    },
    WritingWitness {
        mark: "edit_pptx_no_shape_tree_image",
        case: "pptx/pptx_edit/add_image@no_shape_tree",
        witness: "the slide has no shape tree to place an image in",
    },
    WritingWitness {
        mark: "edit_pptx_no_shape_tree_table",
        case: "pptx/pptx_edit/add_table@no_shape_tree",
        witness: "the slide has no shape tree to place a table in",
    },
    WritingWitness {
        mark: "edit_pptx_no_slide",
        case: "pptx/pptx_edit/replace_text@no_slide",
        witness: "no slide 99: this presentation has 3 slide(s)",
    },
    WritingWitness {
        mark: "edit_pptx_no_slide_list",
        case: "pptx/pptx_edit/add_slide@no_slide_list",
        witness: "the presentation has no slide list to add a slide to",
    },
    WritingWitness {
        mark: "edit_pptx_no_table",
        case: "pptx/pptx_edit/add_paragraph@cell_no_table",
        witness: "no table 2: slide 1 has 1 table(s)",
    },
    WritingWitness {
        mark: "edit_pptx_no_text_body",
        case: "pptx/pptx_edit/add_paragraph@no_text_body",
        witness: "the slide has no text body to add a paragraph to",
    },
    WritingWitness {
        mark: "edit_pptx_notes_missing",
        case: "pptx/pptx_edit/duplicate_slide@missing_notes",
        witness: "slide 1 declares speaker notes (ppt/notesSlides/notesSlide1.xml) the presentation does not hold, so a copy of it cannot have notes of its own",
    },
    WritingWitness {
        mark: "edit_pptx_notes_no_body",
        case: "pptx/pptx_edit/add_notes@no_body",
        witness: "the notes of slide 1 have no body to add a paragraph to",
    },
    WritingWitness {
        mark: "edit_pptx_only_slide",
        case: "pptx/pptx_edit/delete_slide@only_slide",
        witness: "the presentation's only slide cannot be deleted",
    },
    WritingWitness {
        mark: "edit_pptx_remove_last",
        case: "pptx/pptx_edit/remove_paragraph@shape_last",
        witness: "removing \"Body line\" would leave a shape's text body with no paragraph — a text body must keep one",
    },
    WritingWitness {
        mark: "edit_pptx_rows_not_arrays",
        case: "pptx/pptx_edit/add_table@rows_not_arrays",
        witness: "a table's rows must be arrays of cells",
    },
    WritingWitness {
        mark: "edit_pptx_table_empty",
        case: "pptx/pptx_edit/add_table@empty",
        witness: "the table states no rows and no headers — hint: give it at least one row or one header",
    },
    WritingWitness {
        mark: "note_pptx_paragraph_align",
        case: "pptx/pptx_edit/format_text@partial_run",
        witness: "[a paragraph's alignment is the whole paragraph's, so the text beside the named fragment was aligned too]",
    },
    WritingWitness {
        mark: "note_pptx_partial_run",
        case: "pptx/pptx_edit/format_text@partial_run",
        witness: "[the named text is part of a longer run, so the formatting also applied to the rest of that run]",
    },
    // ── the template fill ───────────────────────────────────────────────────────────────────────
    // The wrong-family sentence is the edit path's (`edit_wrong_family`), witnessed there; the
    // fill's own advice is its hint. The compile-failure frame and docxtemplater's sentence inside
    // it are two marks, each witnessed by the case that prints it. An empty list a section repeats
    // over says so once, unless the template carries its own inverted marker for the section: the
    // deck's table row is the case with no marker. A name every copy of a section lacked is one
    // entry with the count, and a name only some copies lacked is named by the first few paths and
    // then counted, so the answer does not grow with the values.
    WritingWitness {
        mark: "note_fill_empty_list",
        case: "pptx/fill_template@empty_rows",
        witness: "[the section \"rows\" produced nothing — its value is an empty list]",
    },
    WritingWitness {
        mark: "fill_missing_copies",
        case: "docx/fill_template@missing_from_every_item",
        witness: "orders[].lines[].qty (missing from 4 copies)",
    },
    WritingWitness {
        mark: "fill_missing_more",
        case: "docx/fill_template@missing_many_items",
        witness: "orders[].lines[].qty (missing from 2 more)",
    },
    WritingWitness {
        mark: "fill_wrong_family_hint",
        case: "docx/fill_template@other_family",
        witness: "rename it to match its content",
    },
    WritingWitness {
        mark: "fill_compile_failed",
        case: "docx/fill_template@unclosed",
        witness: "the sample cannot be filled: The tag beginning with \"{name\" is unclosed",
    },
    WritingWitness {
        mark: "fill_tag_unclosed",
        case: "docx/fill_template@unclosed",
        witness: "The tag beginning with \"{name\" is unclosed",
    },
    WritingWitness {
        mark: "fill_tag_duplicate_open",
        case: "docx/fill_template@duplicate_open",
        witness: "The tag beginning with \"{{name\" has duplicate open tags",
    },
    WritingWitness {
        mark: "fill_tag_duplicate_close",
        case: "docx/fill_template@duplicate_close",
        witness: "The tag ending with \"name}}\" has duplicate close tags",
    },
    WritingWitness {
        mark: "fill_tag_unopened",
        case: "docx/fill_template@unopened",
        witness: "The tag beginning with \"name\" is unopened",
    },
    WritingWitness {
        mark: "fill_loop_unclosed",
        case: "docx/fill_template@unclosed_loop",
        witness: "The loop with tag \"a\" is unclosed",
    },
    WritingWitness {
        mark: "fill_loop_unopened",
        case: "docx/fill_template@unopened_loop",
        witness: "The loop with tag \"a\" is unopened",
    },
    WritingWitness {
        mark: "fill_closing_mismatch",
        case: "docx/fill_template@mismatch_close",
        witness: "The tag \"a\" is closed by the tag \"b\"",
    },
    WritingWitness {
        mark: "fill_loop_position",
        case: "docx/fill_template@loop_position",
        witness: "The tags \"a\" are misplaced in the document, for example one of them is in a table and the other one outside the table",
    },
    WritingWitness {
        mark: "fill_raw_not_alone",
        case: "docx/fill_template@raw_with_text",
        witness: "The raw tag \"raw\" should be the only text in this paragraph.",
    },
    WritingWitness {
        mark: "fill_raw_not_in_paragraph",
        case: "docx/fill_template@raw_not_in_paragraph",
        witness: "The tag \"{@x}\" is not inside a paragraph, putting raw tags inside an inline loop is disallowed.",
    },
    WritingWitness {
        mark: "fill_corrupt_characters",
        case: "docx/fill_template@corrupt_characters",
        witness: "There are some corrupt characters for the field \"v\"",
    },
    WritingWitness {
        mark: "fill_raw_not_text",
        case: "docx/fill_template@raw_value_not_text",
        witness: "The value of the raw tag : \"{@raw}\" is not a string",
    },
    WritingWitness {
        mark: "fill_filetype_not_identified",
        case: "docx/fill_template@no_filetype",
        witness: "The filetype for this file could not be identified, is this file corrupted ? Zip file contains : hello.txt",
    },
    WritingWitness {
        mark: "fill_zip_contains",
        case: "docx/fill_template@no_filetype",
        witness: "Zip file contains : hello.txt",
    },
    WritingWitness {
        mark: "fill_empty_zip",
        case: "docx/fill_template@empty_zip",
        witness: "Empty zip file",
    },
    WritingWitness {
        mark: "fill_delimiters_invalid",
        case: "docx/fill_template@bad_delimiters",
        witness: "the sample cannot be filled: New Delimiters cannot be parsed",
    },
    WritingWitness {
        mark: "fill_malformed_xml",
        case: "docx/fill_template@malformed_xml",
        witness: "the sample cannot be filled: Malformed xml",
    },
    WritingWitness {
        mark: "fill_tag_not_found",
        case: "docx/fill_template@tag_not_found",
        witness: "the sample cannot be filled: No tag \"w:tr\" was found at the left",
    },
    WritingWitness {
        mark: "fill_unbalanced_loops",
        case: "docx/fill_template@unbalanced_loops",
        witness: "the sample cannot be filled: Unbalanced loop tags {#a}{/a}{#b}{/b}",
    },
    WritingWitness {
        mark: "edit_comment_many",
        case: "docx/docx_edit/add_comment@too_many",
        witness: "one call may state at most 100 comments, got: 101",
    },
    WritingWitness {
        mark: "edit_comment_text_empty",
        case: "docx/docx_edit/add_comment@empty_text",
        witness: "comment text must not be empty",
    },
    WritingWitness {
        mark: "edit_comment_fields_empty",
        case: "docx/docx_edit/edit_comment@no_fields",
        witness: "a comment edit must state text, author, initials or date",
    },
    WritingWitness {
        mark: "edit_comment_text_long",
        case: "docx/docx_edit/add_comment@text_too_long",
        witness: "a comment's text is longer than 32767 characters",
    },
    WritingWitness {
        mark: "edit_comment_upgraded",
        case: "xlsx/xlsx_edit/edit_comment@upgrade",
        witness: "[the comment is written in the family's current comment encoding]",
    },
    WritingWitness {
        mark: "edit_docx_comment_missing",
        case: "docx/docx_edit/edit_comment@missing",
        witness: "no comment 1: the document has 0 comments",
    },
    WritingWitness {
        mark: "edit_pptx_comment_initials",
        case: "pptx/pptx_edit/add_comment@initials_without_author",
        witness: "a deck comment's initials need an author",
    },
    WritingWitness {
        mark: "edit_pptx_comment_missing",
        case: "pptx/pptx_edit/edit_comment@missing",
        witness: "no comment 9 on slide 1: the slide has 0 comments",
    },
    WritingWitness {
        mark: "edit_revision_bad",
        case: "docx/docx_edit/accept_revisions@bad_selection",
        witness: "revisions must be a list of positive whole numbers, got:",
    },
    WritingWitness {
        mark: "edit_revision_empty",
        case: "docx/docx_edit/accept_revisions@empty_selection",
        witness: "revisions must name at least one revision; omit it to resolve every revision",
    },
    WritingWitness {
        mark: "edit_revision_inside",
        case: "docx/docx_edit/replace_text@inside_revision",
        witness: "the edit would land inside 1 unaccepted tracked change: insertion",
    },
    WritingWitness {
        mark: "edit_revision_missing",
        case: "docx/docx_edit/accept_revisions@missing",
        witness: "no revision 99: the body has",
    },
    WritingWitness {
        mark: "edit_xlsx_comment_initials",
        case: "xlsx/xlsx_edit/edit_comment@initials_only",
        witness: "a workbook comment does not store initials",
    },
    WritingWitness {
        mark: "edit_xlsx_comment_missing",
        case: "xlsx/xlsx_edit/edit_comment@missing",
        witness: "no comment 1 on A1: the cell has 0 comments",
    },
    WritingWitness {
        mark: "note_fill_description_request",
        case: "docx/fill_template@metadata",
        witness: "[description fields from the request: category]",
    },
    WritingWitness {
        mark: "note_fill_description_template",
        case: "docx/fill_template@metadata",
        witness: "[description fields from the template: title]",
    },
    WritingWitness {
        mark: "office_metadata_date",
        case: "docx/create@metadata_bad_date",
        witness: "\"created\" must be a date in the form",
    },
    WritingWitness {
        mark: "office_metadata_refused",
        case: "docx/create@metadata_creator",
        witness: "\"creator\" is not a property an Office document states",
    },
    WritingWitness {
        mark: "office_metadata_text",
        case: "docx/create@metadata_not_text",
        witness: "\"title\" must be text",
    },
    WritingWitness {
        mark: "office_metadata_shape",
        case: "docx/create@metadata_non_object",
        witness: "metadata must be an object of document properties, got: \"not an object\"",
    },
    WritingWitness {
        mark: "office_metadata_too_long",
        case: "docx/create@metadata_too_long",
        witness: "\"title\" is longer than 4096 characters",
    },
    WritingWitness {
        mark: "edit_docx_anchor_after",
        case: "docx/docx_edit/add_image@anchor_after",
        witness: "an anchored picture needs an after paragraph to stand in",
    },
    WritingWitness {
        mark: "edit_docx_anchor_axis",
        case: "docx/docx_edit/add_image@anchor_axis",
        witness: "the horizontal anchor must be an object carrying relative and offset",
    },
    WritingWitness {
        mark: "edit_docx_anchor_behind",
        case: "docx/docx_edit/add_image@anchor_behind",
        witness: "wrap none needs behind stated as true or false",
    },
    WritingWitness {
        mark: "edit_docx_anchor_behind_kind",
        case: "docx/docx_edit/add_image@anchor_behind_kind",
        witness: "behind must be true or false, got: \"yes\"",
    },
    WritingWitness {
        mark: "edit_docx_anchor_distance",
        case: "docx/docx_edit/add_image@anchor_distance",
        witness: "text distance left must be a number of points between 0 and 14400, got: -1",
    },
    WritingWitness {
        mark: "edit_docx_anchor_distance_shape",
        case: "docx/docx_edit/add_image@anchor_distance_shape",
        witness: "distances must be an object naming left, right, top or bottom",
    },
    WritingWitness {
        mark: "edit_docx_anchor_offset",
        case: "docx/docx_edit/add_image@anchor_offset",
        witness: "the horizontal anchor offset must be a number of points between -14400 and 14400, got: \"ten\"",
    },
    WritingWitness {
        mark: "edit_docx_anchor_relative",
        case: "docx/docx_edit/add_image@anchor_relative",
        witness: "the horizontal anchor must be relative to page, margin, column, character, leftMargin, rightMargin, insideMargin, outsideMargin, got: \"nowhere\"",
    },
    WritingWitness {
        mark: "edit_docx_anchor_shape",
        case: "docx/docx_edit/add_image@anchor_shape",
        witness: "anchor must be an object",
    },
    WritingWitness {
        mark: "edit_docx_anchor_side",
        case: "docx/docx_edit/add_image@anchor_side",
        witness: "wrap side must be one of both_sides, left, right, largest, got: \"middle\"",
    },
    WritingWitness {
        mark: "edit_docx_anchor_side_unused",
        case: "docx/docx_edit/add_image@anchor_side_unused",
        witness: "wrap top_and_bottom takes no side, got: \"left\"",
    },
    WritingWitness {
        mark: "edit_docx_anchor_wrap",
        case: "docx/docx_edit/add_image@anchor_wrap",
        witness: "wrap must be one of none, square, tight, through, top_and_bottom, got: \"spiral\"",
    },
    WritingWitness {
        mark: "edit_docx_body_number",
        case: "docx/docx_edit/replace_text@body_number",
        witness: "the body story has no number other than 1",
    },
    WritingWitness {
        mark: "edit_number_minimum",
        case: "docx/docx_edit/page_setup@page_columns",
        witness: "columns must be a whole number of at least 1, got: 0",
    },
    WritingWitness {
        mark: "edit_docx_cell_outside",
        case: "docx/docx_edit/replace_text@cell_outside",
        witness: "table 1 has no cell at row 9, column 1",
    },
    WritingWitness {
        mark: "edit_docx_cell_scope",
        case: "docx/docx_edit/replace_text@absent_cell",
        witness: "the body, table 1, row 1, column 1",
    },
    WritingWitness {
        mark: "edit_docx_cell_shape",
        case: "docx/docx_edit/replace_text@cell_shape",
        witness: "cell must be an object carrying table, row and column",
    },
    WritingWitness {
        mark: "edit_docx_cell_story",
        case: "docx/docx_edit/replace_text@cell_story",
        witness: "the named cell is not in the named story — name a cell of the story the edit targets",
    },
    WritingWitness {
        mark: "edit_docx_column_width",
        case: "docx/docx_edit/insert_table_column@column_width",
        witness: "column width must be greater than 0 and at most 20000 points, got: 0",
    },
    WritingWitness {
        mark: "edit_docx_comment_story",
        case: "docx/docx_edit/remove_comment@comment_story",
        witness: "\"remove_comment\" addresses comments across the whole document, not header 1",
    },
    WritingWitness {
        mark: "edit_docx_edited_block",
        case: "docx/docx_edit/add_paragraph@edited_block",
        witness: "the body's own paragraphs, a table cell's included",
    },
    WritingWitness {
        mark: "edit_docx_font_control",
        case: "docx/docx_edit/format_text@font_control",
        witness: "a font name must not contain control characters, got: \"A\\u0007B\"",
    },
    WritingWitness {
        mark: "edit_docx_font_table_root",
        case: "docx/docx_edit/format_text@font_table_bad_root",
        witness: "the document's font table cannot be written into: it has no <fonts> root element",
    },
    WritingWitness {
        mark: "edit_docx_font_theme",
        case: "docx/docx_edit/format_text@font_theme",
        witness: "a theme reference is not a font name: \"+mn-lt\"",
    },
    WritingWitness {
        mark: "edit_docx_occurrence_absent",
        case: "docx/docx_edit/replace_text@occurrence_absent",
        witness: "\"Alpha\" occurs 1 time, so occurrence 5 does not exist",
    },
    WritingWitness {
        mark: "edit_docx_occurrence_outside_cell",
        case: "docx/docx_edit/replace_text@occurrence_outside_cell",
        witness: "\"Alpha\" occurrence 1 is in the body, outside the selected cell",
    },
    WritingWitness {
        mark: "edit_docx_occurrence_shape",
        case: "docx/docx_edit/replace_text@occurrence_shape",
        witness: "occurrence must be a whole number of at least 1 or \"all\", got: \"first\"",
    },
    WritingWitness {
        mark: "edit_docx_page_cell",
        case: "docx/docx_edit/page_setup@page_cell",
        witness: "\"page_setup\" addresses the document's sections, not a table cell",
    },
    WritingWitness {
        mark: "edit_docx_page_columns",
        case: "docx/docx_edit/page_setup@page_columns",
        witness: "columns must be a whole number of at least 1, got: 0",
    },
    WritingWitness {
        mark: "edit_docx_page_columns_max",
        case: "docx/docx_edit/page_setup@page_columns_max",
        witness: "a section may state at most 1000 columns, got: 1001",
    },
    WritingWitness {
        mark: "edit_docx_page_dimensions",
        case: "docx/docx_edit/page_setup@page_dimensions",
        witness: "page width and height must be positive numbers of points",
    },
    WritingWitness {
        mark: "edit_docx_page_margin",
        case: "docx/docx_edit/page_setup@page_margin",
        witness: "top margin must be a number between 0 and 14400 pt, got: -1",
    },
    WritingWitness {
        mark: "edit_docx_page_no_area",
        case: "docx/docx_edit/page_setup@page_no_area",
        witness: "the page size and margins leave no text area",
    },
    WritingWitness {
        mark: "edit_docx_page_orientation",
        case: "docx/docx_edit/page_setup@page_orientation",
        witness: "orientation must be portrait or landscape, got: \"sideways\"",
    },
    WritingWitness {
        mark: "edit_docx_page_shape",
        case: "docx/docx_edit/page_setup@page_shape",
        witness: "margins must be an object",
    },
    WritingWitness {
        mark: "edit_docx_page_size",
        case: "docx/docx_edit/page_setup@page_size",
        witness: "unknown paper size \"Ledger\" — hint: use Letter, Tabloid, Legal, Executive, A3, A4, A5",
    },
    WritingWitness {
        mark: "edit_docx_page_size_shape",
        case: "docx/docx_edit/page_setup@page_size_shape",
        witness: "size must be a paper name or an object carrying width and height",
    },
    WritingWitness {
        mark: "edit_docx_page_start",
        case: "docx/docx_edit/page_setup@page_start",
        witness: "section start must be one of next_page, continuous, even_page, odd_page, next_column, got: \"sideways\"",
    },
    WritingWitness {
        mark: "edit_docx_page_story",
        case: "docx/docx_edit/page_setup@page_story",
        witness: "\"page_setup\" addresses the document's body, not header 1",
    },
    WritingWitness {
        mark: "edit_docx_page_unit",
        case: "docx/docx_edit/page_setup@page_unit",
        witness: "margin unit must be one of pt, in, cm, mm, twips, got: \"furlong\"",
    },
    WritingWitness {
        mark: "edit_docx_picture_carrier",
        case: "docx/docx_edit/anchor_image@picture_carrier",
        witness: "picture 1 sits in a drawing whose markup cannot be rewritten safely",
    },
    WritingWitness {
        mark: "edit_docx_picture_missing",
        case: "docx/docx_edit/anchor_image@picture_missing",
        witness: "there is no picture 9 in the body: it has 1 picture (1: image1.png)",
    },
    WritingWitness {
        mark: "edit_docx_picture_outside",
        case: "docx/docx_edit/anchor_image@picture_outside_cell",
        witness: "picture 1 is not inside the body, table 1, row 1, column 1",
    },
    WritingWitness {
        mark: "edit_docx_section_break_after",
        case: "docx/docx_edit/section_break@section_break_after",
        witness: "a section break needs an after anchor in the document",
    },
    WritingWitness {
        mark: "edit_docx_section_break_table",
        case: "docx/docx_edit/section_break@section_break_table",
        witness: "the text \"Cell A\" is inside a table: a section break after anchors in the document's own paragraphs, not a table cell",
    },
    WritingWitness {
        mark: "edit_docx_section_missing",
        case: "docx/docx_edit/page_setup@section_missing",
        witness: "there is no section 9: the document has 2",
    },
    WritingWitness {
        mark: "edit_docx_selector_cell",
        case: "docx/docx_edit/insert_table_row@selector_cell",
        witness: "\"insert_table_row\" does not take a cell selector",
    },
    WritingWitness {
        mark: "edit_docx_selector_occurrence",
        case: "docx/docx_edit/add_paragraph@selector_occurrence",
        witness: "\"add_paragraph\" does not take an occurrence selector",
    },
    WritingWitness {
        mark: "edit_docx_story_kind",
        case: "docx/docx_edit/replace_text@story_kind",
        witness: "story kind must be one of body, header, footer, footnote, endnote, comment, got: \"chapter\"",
    },
    WritingWitness {
        mark: "edit_docx_story_missing",
        case: "docx/docx_edit/replace_text@story_missing",
        witness: "there is no header story 2: the document has 1",
    },
    WritingWitness {
        mark: "edit_docx_story_no_body",
        case: "docx/docx_edit/replace_text@story_no_body",
        witness: "the document has no body to attach a header to",
    },
    WritingWitness {
        mark: "edit_docx_story_number",
        case: "docx/docx_edit/replace_text@story_number",
        witness: "story number must be a whole number of at least 1, got: 0",
    },
    WritingWitness {
        mark: "edit_docx_story_root",
        case: "docx/docx_edit/add_paragraph@notes_no_root",
        witness: "the story part cannot be written into: it has no <footnotes> root element",
    },
    WritingWitness {
        mark: "edit_docx_story_shape",
        case: "docx/docx_edit/replace_text@story_shape",
        witness: "story must be an object carrying kind and, optionally, number",
    },
    WritingWitness {
        mark: "edit_docx_table_column_merged",
        case: "docx/docx_edit/insert_table_column@table_column_merged",
        witness: "column 1 is inside a merged cell",
    },
    WritingWitness {
        mark: "edit_docx_table_column_missing",
        case: "docx/docx_edit/insert_table_column@table_column_missing",
        witness: "table 1 has no column 9: it has 2",
    },
    WritingWitness {
        mark: "edit_docx_table_column_span",
        case: "docx/docx_edit/insert_table_column@table_column_span",
        witness: "column 1 is inside a cell that spans more than one column",
    },
    WritingWitness {
        mark: "edit_docx_table_contents",
        case: "docx/docx_edit/delete_table_row@table_contents",
        witness: "that would remove the document's table of contents",
    },
    WritingWitness {
        mark: "edit_docx_table_dangling",
        case: "docx/docx_edit/delete_table_row@table_dangling",
        witness: "that would remove a note the document still references: 1",
    },
    WritingWitness {
        mark: "edit_docx_table_empty_result",
        case: "docx/docx_edit/delete_table_column@table_empty_columns",
        witness: "that would leave the table with no columns",
    },
    WritingWitness {
        mark: "edit_docx_table_last_column",
        case: "docx/docx_edit/insert_table_column@table_last_column",
        witness: "the table already has 63 columns, so adding one would pass the cap of 63",
    },
    WritingWitness {
        mark: "edit_docx_table_merge_overlap",
        case: "docx/docx_edit/merge_table_cells@table_merge_overlap",
        witness: "the merge overlaps a merge the table already states",
    },
    WritingWitness {
        mark: "edit_docx_table_merge_reversed",
        case: "docx/docx_edit/merge_table_cells@table_merge_reversed",
        witness: "the merge's first cell comes after its last",
    },
    WritingWitness {
        mark: "edit_docx_table_merge_single",
        case: "docx/docx_edit/merge_table_cells@table_merge_single",
        witness: "a merge needs at least two cells",
    },
    WritingWitness {
        mark: "edit_docx_table_missing",
        case: "docx/docx_edit/insert_table_row@table_missing",
        witness: "there is no table 9: the document has 1 table",
    },
    WritingWitness {
        mark: "edit_docx_table_range_shape",
        case: "docx/docx_edit/merge_table_cells@table_range_shape",
        witness: "the merge must name from and to as {row, column} objects",
    },
    WritingWitness {
        mark: "edit_docx_table_row_missing",
        case: "docx/docx_edit/insert_table_row@table_row_missing",
        witness: "table 1 has no row 9: it has 2",
    },
    WritingWitness {
        mark: "edit_docx_table_split_unmerged",
        case: "docx/docx_edit/split_table_cell@table_split_unmerged",
        witness: "the cell at row 1, column 1 is not merged",
    },
    WritingWitness {
        mark: "edit_docx_table_story",
        case: "docx/docx_edit/insert_table_row@table_story",
        witness: "table 1 is not in footnote 1",
    },
    WritingWitness {
        mark: "edit_docx_table_toc_heading",
        case: "docx/docx_edit/delete_table_row@table_toc_heading",
        witness: "that would remove a heading the table of contents lists: \"Listed heading\"",
    },
    WritingWitness {
        mark: "edit_print_area_empty",
        case: "xlsx/xlsx_edit/set_print_area@print_area_empty",
        witness: "print_area must name at least one A1:B2 range, got: []",
    },
    WritingWitness {
        mark: "edit_print_area_range",
        case: "xlsx/xlsx_edit/set_print_area@print_area_range",
        witness: "print_area range must be an A1:B2 range on sheet \"First\", got: \"First!not-a-range\"",
    },
    WritingWitness {
        mark: "edit_print_area_shape",
        case: "xlsx/xlsx_edit/set_print_area@print_area_shape",
        witness: "print_area must be an A1:B2 range or a list of them",
    },
    WritingWitness {
        mark: "edit_print_area_sheet",
        case: "xlsx/xlsx_edit/set_print_area@print_area_sheet",
        witness: "print_area must name cells on sheet \"First\", got: \"Second!A1:B2\"",
    },
    WritingWitness {
        mark: "edit_selector_changed",
        case: "docx/docx_edit/replace_text@selector_changed_cell",
        witness: "[changed 1 cell]",
    },
    WritingWitness {
        mark: "edit_sheet_fit",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_fit",
        witness: "fit_to_width and fit_to_height must be whole numbers between 1 and 32767, got: 0",
    },
    WritingWitness {
        mark: "edit_sheet_fit_boolean",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_fit_boolean",
        witness: "fit_to_page must be true or false, got: \"yes\"",
    },
    WritingWitness {
        mark: "edit_sheet_fit_combination",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_fit_combination",
        witness: "fit_to_width and fit_to_height need fit_to_page on",
    },
    WritingWitness {
        mark: "edit_sheet_margin",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_margin",
        witness: "left margin must be a number between 0 and 49 in, got: -1",
    },
    WritingWitness {
        mark: "edit_sheet_margins_shape",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_margins_shape",
        witness: "margins must be an object naming sides",
    },
    WritingWitness {
        mark: "edit_sheet_page_no_area",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_page_no_area",
        witness: "the page size and margins leave no text area",
    },
    WritingWitness {
        mark: "edit_sheet_page_orientation",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_page_orientation",
        witness: "orientation must be portrait or landscape, got: \"sideways\"",
    },
    WritingWitness {
        mark: "edit_sheet_page_size",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_page_size",
        witness: "unknown paper size \"Ledger\" — hint: use Letter, Tabloid, Legal, Executive, A3, A4, A5",
    },
    WritingWitness {
        mark: "edit_sheet_page_unit",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_page_unit",
        witness: "margin unit must be one of pt, in, cm, mm, got: \"furlong\"",
    },
    WritingWitness {
        mark: "edit_sheet_scale",
        case: "xlsx/xlsx_edit/set_page_setup@sheet_scale",
        witness: "scale must be a whole percentage between 10 and 400, got: 5",
    },
    WritingWitness {
        mark: "note_docx_anchor_flow",
        case: "docx/docx_edit/add_image@anchor_in_cell",
        witness: "[the page view cannot place an anchored picture at its anchor in a note, comment, footer or table cell]",
    },
    WritingWitness {
        mark: "note_docx_anchor_unresolved",
        case: "docx/docx_edit/anchor_image@anchor_unresolved",
        witness: "[the picture's vertical anchor is relative to line, which this answer cannot place without the page view]",
    },
    WritingWitness {
        mark: "note_docx_layout_sections",
        case: "docx/create@columns_layout_note",
        witness: "[the page numbers were computed without some of the document's sections — the layout pass does not lay out columns]",
    },
    WritingWitness {
        mark: "note_docx_picture_rect",
        case: "docx/docx_edit/anchor_image@picture_rect",
        witness: "[picture 1 lands at (10, 20) points from the page's top-left corner, 3 by 1.5 points]",
    },
    WritingWitness {
        mark: "edit_sheet_protected",
        case: "xlsx/xlsx_edit/set_cell@protected",
        witness: "is protected and refuses content edits",
    },
    WritingWitness {
        mark: "edit_conditional_format_limit",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_limit",
        witness: "the sheet already states 1001 conditional format rule(s), at the 1000 one sheet may state",
    },
    WritingWitness {
        mark: "edit_validation_limit",
        case: "xlsx/xlsx_edit/add_validation@validation_limit",
        witness: "the sheet already states 1001 validation(s), at the 1000 one sheet may state",
    },
    WritingWitness {
        mark: "edit_hidden_rows_limit",
        case: "xlsx/xlsx_edit/set_hidden@hidden_limit",
        witness: "hiding 1001 rows passes the 1000 rows one edit may hide",
    },
    WritingWitness {
        mark: "edit_hidden_columns_limit",
        case: "xlsx/xlsx_edit/set_hidden@hidden_columns_limit",
        witness: "hiding 1001 columns passes the 1000 columns one edit may hide",
    },
    WritingWitness {
        mark: "edit_hide_all_rows",
        case: "xlsx/xlsx_edit/set_hidden@hide_all_rows",
        witness: "hiding these rows would leave every row of",
    },
    WritingWitness {
        mark: "edit_hidden_selection",
        case: "xlsx/xlsx_edit/set_hidden@hidden_selection",
        witness: "set_hidden needs rows or columns, got none",
    },
    WritingWitness {
        mark: "edit_conditional_format_position",
        case: "xlsx/xlsx_edit/remove_conditional_format@conditional_position",
        witness: "no conditional format rule 2 on B2:B3: the range has 1 rule(s)",
    },
    WritingWitness {
        mark: "edit_worksheet_root",
        case: "xlsx/xlsx_edit/set_freeze@foreign_sheet_root",
        witness: "the sheet part's <worksheet> root is missing or is not the root element",
    },
    WritingWitness {
        mark: "edit_conditional_format_kind",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_kind",
        witness: "conditional format kind must be one of",
    },
    WritingWitness {
        mark: "edit_conditional_format_operator",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_operator",
        witness: "conditional format operator must be one of",
    },
    WritingWitness {
        mark: "edit_conditional_format_criteria",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_criteria",
        witness: "the comparison conditional format needs",
    },
    WritingWitness {
        mark: "edit_conditional_format_threshold",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_threshold",
        witness: "a conditional format threshold must be one of",
    },
    WritingWitness {
        mark: "edit_conditional_format_icon_set",
        case: "xlsx/xlsx_edit/add_conditional_format@conditional_icon_set",
        witness: "icon set name must be one of",
    },
    WritingWitness {
        mark: "edit_validation_index",
        case: "xlsx/xlsx_edit/remove_validation@validation_index",
        witness: "no validation 2 on B2:B3: the range has 1 validation(s)",
    },
    WritingWitness {
        mark: "edit_validation_type",
        case: "xlsx/xlsx_edit/add_validation@validation_type",
        witness: "validation type must be one of",
    },
    WritingWitness {
        mark: "edit_validation_operator",
        case: "xlsx/xlsx_edit/add_validation@validation_operator",
        witness: "validation operator must be one of",
    },
    WritingWitness {
        mark: "edit_validation_criteria",
        case: "xlsx/xlsx_edit/add_validation@validation_criteria",
        witness: "a list validation needs",
    },
    WritingWitness {
        mark: "edit_hyperlink_shape",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_shape",
        witness: "a hyperlink must be an object carrying kind and target",
    },
    WritingWitness {
        mark: "edit_hyperlink_target_empty",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_empty",
        witness: "a hyperlink target cannot be empty",
    },
    WritingWitness {
        mark: "edit_hyperlink_target_control",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_control",
        witness: "a hyperlink target cannot carry a control character",
    },
    WritingWitness {
        mark: "edit_hyperlink_target_file_path",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_external_slash",
        witness: "an external hyperlink target cannot start with '/'",
    },
    WritingWitness {
        mark: "edit_hyperlink_kind",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_kind",
        witness: "hyperlink kind must be external, file or location, got: ftp",
    },
    WritingWitness {
        mark: "edit_hyperlink_range_partial",
        case: "xlsx/xlsx_edit/set_cell@hyperlink_partial",
        witness: "a hyperlink covering F3:G4 must name the whole range",
    },
    WritingWitness {
        mark: "edit_set_cell_range",
        case: "xlsx/xlsx_edit/set_cell@range",
        witness: "set_cell names one cell; a range needs a hyperlink, got: A1:B2",
    },
    WritingWitness {
        mark: "edit_hyperlink_alone",
        case: "xlsx/create@hyperlink_alone",
        witness: "a created cell with a hyperlink also needs a value or a formula",
    },
    WritingWitness {
        mark: "create_cell_shape",
        case: "xlsx/create@cell_shape",
        witness: "a created cell must be a value, a formula object or an object carrying a value or formula and a hyperlink",
    },
    WritingWitness {
        mark: "edit_hyperlink_split",
        case: "xlsx/xlsx_edit/clear_cell@hyperlink_split",
        witness: "split link F3:G4 into 2 hyperlink(s)",
    },
    WritingWitness {
        mark: "edit_filter_removed_note",
        case: "xlsx/xlsx_edit/remove_filter",
        witness: "the filter was removed; rows it hid stay hidden",
    },
    WritingWitness {
        mark: "edit_filter_shape",
        case: "xlsx/xlsx_edit/set_filter@filter_shape",
        witness: "a filter needs a range or a table",
    },
    WritingWitness {
        mark: "edit_filter_table_missing",
        case: "xlsx/xlsx_edit/set_filter@filter_table_range",
        witness: "has the range",
    },
    WritingWitness {
        mark: "edit_filter_table_name_missing",
        case: "xlsx/xlsx_edit/set_filter@filter_table_missing",
        witness: "is named",
    },
    WritingWitness {
        mark: "edit_filter_column_outside",
        case: "xlsx/xlsx_edit/set_filter@filter_column_outside",
        witness: "filter column Z is outside the range A1:B3",
    },
    WritingWitness {
        mark: "edit_filter_criteria",
        case: "xlsx/xlsx_edit/set_filter@filter_criteria",
        witness: "a filter criterion must be a value list",
    },
    WritingWitness {
        mark: "edit_filter_duplicate_column",
        case: "xlsx/xlsx_edit/set_filter@filter_duplicate_column",
        witness: "filter column A appears more than once in the range A1:B3",
    },
    WritingWitness {
        mark: "edit_freeze_shape",
        case: "xlsx/xlsx_edit/set_freeze@freeze_shape",
        witness: "a freeze needs a cell, rows and columns, or split offsets",
    },
    WritingWitness {
        mark: "edit_shift_split_pane",
        case: "xlsx/xlsx_edit/insert_row@split_pane",
        witness: "the sheet's split pane keeps its 1200 by 600 twip offsets",
    },
    WritingWitness {
        mark: "edit_chart_kind_unknown",
        case: "xlsx/xlsx_edit/add_chart@kind_unknown",
        witness: r#"unknown chart kind "5": the kinds are column, bar, line, area, pie, doughnut, scatter, bubble, radar"#,
    },
    WritingWitness {
        mark: "edit_chart_kind_refused",
        case: "xlsx/xlsx_edit/add_chart@kind_out_of_scope",
        witness: r#"chart kind "pie3d" is refused because it is a 3-D, stock, surface, pie-of-pie or extended kind the engine does not produce; the kinds are column, bar, line, area, pie, doughnut, scatter, bubble, radar"#,
    },
    WritingWitness {
        mark: "edit_chart_reason_out_of_scope",
        case: "xlsx/xlsx_edit/add_chart@kind_out_of_scope",
        witness: r#"it is a 3-D, stock, surface, pie-of-pie or extended kind the engine does not produce"#,
    },
    WritingWitness {
        mark: "edit_chart_reason_unknown",
        case: "xlsx/xlsx_edit/add_chart@kind_refused_unknown",
        witness: r#"the engine does not know it"#,
    },
    WritingWitness {
        mark: "edit_chart_kind_missing",
        case: "xlsx/xlsx_edit/add_chart@kind_missing",
        witness: r#"a chart needs a kind: the kinds are column, bar, line, area, pie, doughnut, scatter, bubble, radar"#,
    },
    WritingWitness {
        mark: "edit_chart_grouping_unknown",
        case: "xlsx/xlsx_edit/add_chart@grouping_unknown",
        witness: r#"unknown chart grouping "bogus": the groupings are clustered, stacked, percent_stacked"#,
    },
    WritingWitness {
        mark: "edit_chart_grouping_refused",
        case: "xlsx/xlsx_edit/add_chart@grouping_refused",
        witness: r#"a "pie" chart does not take a grouping, got "stacked""#,
    },
    WritingWitness {
        mark: "edit_chart_existing_kind",
        case: "xlsx/xlsx_edit/edit_chart@existing_kind",
        witness: r#"chart #4 "Legacy 3D" has kind 3-D column, which the engine cannot change; only 2-D column, bar, line, area, pie, doughnut, scatter, bubble, radar can be changed"#,
    },
    WritingWitness {
        mark: "edit_chart_combo",
        case: "pptx/pptx_edit/edit_chart@combo_kind",
        witness: r#"chart #1 "Chart" combines several plots, so its kind, series and grouping cannot be changed"#,
    },
    WritingWitness {
        mark: "edit_chart_series_one",
        case: "xlsx/xlsx_edit/add_chart@series_one",
        witness: r#"a pie chart takes one series, got 2"#,
    },
    WritingWitness {
        mark: "edit_chart_series_none",
        case: "xlsx/xlsx_edit/add_chart@series_none",
        witness: r#"a column chart needs at least one series"#,
    },
    WritingWitness {
        mark: "edit_chart_series_count",
        case: "xlsx/xlsx_edit/add_chart@series_count",
        witness: r#"the chart states 9 series, more than the 8 one chart may hold"#,
    },
    WritingWitness {
        mark: "edit_chart_points_count",
        case: "xlsx/xlsx_edit/add_chart@points_count",
        witness: r#"the chart's values holds 26 points, more than the 25 one series may hold"#,
    },
    WritingWitness {
        mark: "edit_chart_parts_count",
        case: "xlsx/xlsx_edit/add_chart@parts_count",
        witness: r#"the document would hold 65 charts, more than the 64 one package may hold"#,
    },
    WritingWitness {
        mark: "edit_chart_series_role_missing",
        case: "xlsx/xlsx_edit/add_chart@role_missing",
        witness: r#"a scatter chart's series 1 states no x values"#,
    },
    WritingWitness {
        mark: "edit_chart_series_role_unexpected",
        case: "xlsx/xlsx_edit/add_chart@role_unexpected",
        witness: r#"a column chart's series 1 states x values, which a column chart does not take"#,
    },
    WritingWitness {
        mark: "edit_chart_series_values_both",
        case: "xlsx/xlsx_edit/add_chart@values_and_y",
        witness: r#"series 1 states both values and y"#,
    },
    WritingWitness {
        mark: "edit_chart_series_no_numeric",
        case: "xlsx/xlsx_edit/add_chart@series_no_numeric",
        witness: r#"the scatter chart's series 1 holds no numeric values"#,
    },
    WritingWitness {
        mark: "edit_chart_series_length",
        case: "xlsx/xlsx_edit/add_chart@series_length",
        witness: r#"series 1: values has 3 points, while categories has 2"#,
    },
    WritingWitness {
        mark: "edit_chart_data_missing",
        case: "xlsx/xlsx_edit/add_chart@data_missing",
        witness: r#"a chart needs a range or series and categories"#,
    },
    WritingWitness {
        mark: "edit_chart_data_both",
        case: "xlsx/xlsx_edit/add_chart@data_both",
        witness: r#"a chart is created from a range or from series, not both"#,
    },
    WritingWitness {
        mark: "edit_chart_range_empty",
        case: "xlsx/xlsx_edit/add_chart@range_empty",
        witness: r#"the chart range "A1:B1" holds no data"#,
    },
    WritingWitness {
        mark: "edit_chart_range_bubble",
        case: "xlsx/xlsx_edit/add_chart@range_bubble",
        witness: r#"a bubble chart's range needs two value columns per series after the categories, got 3"#,
    },
    WritingWitness {
        mark: "edit_chart_missing",
        case: "xlsx/xlsx_edit/edit_chart@missing",
        witness: r#"there is no chart #9 on sheet "First": it has (none)"#,
    },
    WritingWitness {
        mark: "edit_chart_name_duplicate",
        case: "xlsx/xlsx_edit/add_chart@name_duplicate",
        witness: r#"a chart named "Stacked" already exists in this document: it has "Stacked", "Scatter", "Bubbles", "Legacy 3D", "Broken", "Copy""#,
    },
    WritingWitness {
        mark: "edit_chart_name_empty",
        case: "xlsx/xlsx_edit/add_chart@name_empty",
        witness: r#"a chart name must not be empty"#,
    },
    WritingWitness {
        mark: "edit_chart_whole_sheet",
        case: "xlsx/xlsx_edit/edit_chart@whole_sheet",
        witness: r#"chart #1 is the chart sheet "Chart1": it cannot be edited or removed without removing the sheet"#,
    },
    WritingWitness {
        mark: "edit_chart_shared",
        case: "xlsx/xlsx_edit/remove_chart@shared",
        witness: r#"[chart #1 "Stacked" is also drawn by "Mirror", so only this reference was detached and the chart part was kept]"#,
    },
    WritingWitness {
        mark: "edit_chart_side_span",
        case: "xlsx/xlsx_edit/add_chart@side_span",
        witness: r#"a chart's width and height must be greater than 0 and at most 20000 points, got: 0"#,
    },
    WritingWitness {
        mark: "edit_chart_loss",
        case: "xlsx/xlsx_edit/edit_chart@kind",
        witness: r#"changing the chart dropped its stacked grouping"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_grouping",
        case: "xlsx/xlsx_edit/edit_chart@kind",
        witness: r#"changing the chart dropped its stacked grouping"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_x_values",
        case: "xlsx/xlsx_edit/edit_chart@kind_bubble",
        witness: r#"changing the chart dropped its series' x values"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_sizes",
        case: "xlsx/xlsx_edit/edit_chart@kind_bubble",
        witness: r#"changing the chart dropped its series' sizes"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_axes",
        case: "xlsx/xlsx_edit/edit_chart@kind_pie",
        witness: r#"changing the chart dropped its axes"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_plot",
        case: "xlsx/xlsx_edit/edit_chart@kind",
        witness: r#"changing the chart dropped its plot settings"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_series_style",
        case: "xlsx/xlsx_edit/edit_chart@kind",
        witness: r#"changing the chart dropped its series styling"#,
    },
    WritingWitness {
        mark: "edit_chart_loss_reference",
        case: "xlsx/xlsx_edit/edit_chart@unresolved_reference",
        witness: r#"changing the chart dropped its series' cached values"#,
    },
    WritingWitness {
        mark: "edit_pptx_no_shape_tree_chart",
        case: "pptx/pptx_edit/add_chart@no_shape_tree",
        witness: r#"the slide has no shape tree to place a chart in"#,
    },
    WritingWitness {
        mark: "edit_pivot_missing",
        case: "xlsx/xlsx_edit/edit_pivot@missing",
        witness: r#"there is no pivot table "Nope" on sheet "Report": it has "SalesPivot""#,
    },
    WritingWitness {
        mark: "edit_pivot_name_duplicate",
        case: "xlsx/xlsx_edit/add_pivot@name_duplicate",
        witness: r#"a pivot table named "SalesPivot" already exists: the workbook has "SalesPivot""#,
    },
    WritingWitness {
        mark: "edit_pivot_name_empty",
        case: "xlsx/xlsx_edit/add_pivot@name_empty",
        witness: r#"a pivot table name must not be empty"#,
    },
    WritingWitness {
        mark: "edit_pivot_source_missing",
        case: "xlsx/xlsx_edit/add_pivot@source_missing",
        witness: r#"a pivot table needs a source range"#,
    },
    WritingWitness {
        mark: "edit_pivot_field_unknown",
        case: "xlsx/xlsx_edit/add_pivot@field_unknown",
        witness: r#"the source range A1:C5 has no field "Nope": it has "Category", "Region", "Sales""#,
    },
    WritingWitness {
        mark: "edit_pivot_fields_none",
        case: "xlsx/xlsx_edit/add_pivot@fields_none",
        witness: r#"a pivot table needs at least one field in rows, columns or values"#,
    },
    WritingWitness {
        mark: "edit_pivot_aggregation_unknown",
        case: "xlsx/xlsx_edit/add_pivot@aggregation_unknown",
        witness: r#"unknown pivot aggregation "bogus": the aggregations are sum, count, count_numbers, average, minimum, maximum, product"#,
    },
    WritingWitness {
        mark: "edit_pivot_value_shape",
        case: "xlsx/xlsx_edit/add_pivot@value_shape",
        witness: r#"a pivot value needs a field and an aggregation, got: 5"#,
    },
    WritingWitness {
        mark: "edit_pivot_filter_shape",
        case: "xlsx/xlsx_edit/add_pivot@filter_shape",
        witness: r#"a pivot filter must be a field name or a {field, items} object, got: 5"#,
    },
    WritingWitness {
        mark: "edit_pivot_items_shape",
        case: "xlsx/xlsx_edit/add_pivot@items_shape",
        witness: r#"a pivot filter's items must be a list, got: "x""#,
    },
    WritingWitness {
        mark: "edit_pivot_item_unknown",
        case: "xlsx/xlsx_edit/add_pivot@item_unknown",
        witness: r#"field "Category" has no value "Zeta": its values are Alpha, Beta, Gamma"#,
    },
    WritingWitness {
        mark: "edit_pivot_item_ambiguous",
        case: "xlsx/xlsx_edit/edit_pivot@item_ambiguous",
        witness: "has more than one value shortened to",
    },
    WritingWitness {
        mark: "edit_pivot_fields_max",
        case: "xlsx/xlsx_edit/add_pivot@fields_max",
        witness: r#"a pivot table may state at most 8 fields, got 10"#,
    },
    WritingWitness {
        mark: "edit_pivot_tables_max",
        case: "xlsx/xlsx_edit/add_pivot@tables_max",
        witness: r#"the workbook would hold 35 pivot tables, more than the 32 one package may hold"#,
    },
    WritingWitness {
        mark: "edit_pivot_records_max",
        case: "xlsx/xlsx_edit/add_pivot@records_max",
        witness: r#"the pivot source A1:B10002 holds 10001 records, more than the 10000 one pivot may hold"#,
    },
    WritingWitness {
        mark: "edit_pivot_source_cells_max",
        case: "xlsx/xlsx_edit/add_pivot@source_cells_max",
        witness: r#"the pivot source A1:XFD8 covers 131072 cells, more than the 100000 one pivot may read"#,
    },
    WritingWitness {
        mark: "edit_pivot_selection_max",
        case: "xlsx/xlsx_edit/add_pivot@selection_max",
        witness: r#"a pivot filter may select at most 200 items, got 201"#,
    },
    WritingWitness {
        mark: "edit_pivot_display_occupied",
        case: "xlsx/xlsx_edit/add_pivot@display_occupied",
        witness: r#"a pivot table cannot be created over A1:B5, which holds values"#,
    },
    WritingWitness {
        mark: "edit_pivot_grow_occupied",
        case: "xlsx/xlsx_edit/edit_pivot@grow_occupied",
        witness: r#"changing the pivot table "SalesPivot" would grow its displayed area into E3, which holds values"#,
    },
    WritingWitness {
        mark: "edit_pivot_inside_display",
        case: "xlsx/xlsx_edit/set_cell@pivot_inside",
        witness: r#"the cell A4 is inside the displayed area A3:D8 of the pivot table "SalesPivot"; change the pivot table instead"#,
    },
    WritingWitness {
        mark: "edit_pivot_shrink_cleared",
        case: "xlsx/xlsx_edit/edit_pivot@shrink",
        witness: r#"[the pivot table "SalesPivot" no longer displays A5:D8; the cells it covered were cleared]"#,
    },
    WritingWitness {
        mark: "edit_pivot_unsupported",
        case: "xlsx/xlsx_edit/edit_pivot@unsupported",
        witness: r#"cannot change the pivot table "Unsupported": it carries sorting, field subtotals, field grouping, calculated fields, value or label filters, a source that is not a worksheet range, which the engine does not compute; it can be removed"#,
    },
    WritingWitness {
        mark: "edit_pivot_cache_shared",
        case: "xlsx/xlsx_edit/remove_pivot@shared",
        witness: r#"[the pivot cache is also used by "Right", so it was kept]"#,
    },
    WritingWitness {
        mark: "edit_pivot_source_deleted",
        case: "xlsx/xlsx_edit/delete_sheet@pivot_source",
        witness: r#"[the pivot table "SalesPivot" on "Report" was removed because its source sheet "Data" was deleted; its displayed values in A3:D8 were removed]"#,
    },
    WritingWitness {
        mark: "edit_pivot_sheet_deleted",
        case: "xlsx/xlsx_edit/delete_sheet@pivot_sheet",
        witness: r#"[the pivot table "SalesPivot" was removed with its sheet "Report"]"#,
    },
    WritingWitness {
        mark: "edit_pivot_default_cell",
        case: "xlsx/xlsx_edit/add_pivot@default_cell",
        witness: r#"a pivot table needs a cell to sit at"#,
    },
    WritingWitness {
        mark: "edit_chart_unreadable",
        case: "xlsx/xlsx_edit/edit_chart@unreadable",
        witness: r#"the chart part xl/charts/chart5.xml cannot be read as a chart"#,
    },
    WritingWitness {
        mark: "edit_chart_series_list",
        case: "xlsx/xlsx_edit/add_chart@series_list",
        witness: r#"a chart's series must be a list, got: "x""#,
    },
    WritingWitness {
        mark: "edit_chart_series_object",
        case: "xlsx/xlsx_edit/add_chart@series_object",
        witness: r#"a chart's series 1 must be an object, got: 5"#,
    },
    WritingWitness {
        mark: "edit_chart_list",
        case: "xlsx/create@charts_not_list",
        witness: r#"a sheet's charts must be a list, got: 5"#,
    },
    WritingWitness {
        mark: "edit_chart_object",
        case: "xlsx/create@chart_not_object",
        witness: r#"a chart 1 must be an object, got: 5"#,
    },
    WritingWitness {
        mark: "edit_chart_source_shape",
        case: "xlsx/xlsx_edit/add_chart@source_shape",
        witness: r#"range must be a list of values or an A1 range, got: 5"#,
    },
    WritingWitness {
        mark: "edit_chart_headers_boolean",
        case: "xlsx/xlsx_edit/add_chart@headers_boolean",
        witness: r#"header_row and header_column must be true or false, got: "yes""#,
    },
    WritingWitness {
        mark: "edit_chart_legend_boolean",
        case: "xlsx/xlsx_edit/add_chart@legend_boolean",
        witness: r#"legend must be true or false, got: "yes""#,
    },
    WritingWitness {
        mark: "edit_pivot_rows_list",
        case: "xlsx/xlsx_edit/edit_pivot@rows_list",
        witness: r#"rows must be a list of field names, got: "x""#,
    },
    WritingWitness {
        mark: "edit_pivot_columns_list",
        case: "xlsx/xlsx_edit/edit_pivot@columns_list",
        witness: r#"columns must be a list of field names, got: 5"#,
    },
    WritingWitness {
        mark: "edit_pivot_values_list",
        case: "xlsx/xlsx_edit/edit_pivot@values_list",
        witness: r#"values must be a list of field and aggregation objects, got: "x""#,
    },
    WritingWitness {
        mark: "edit_pivot_filters_list",
        case: "xlsx/xlsx_edit/edit_pivot@filters_list",
        witness: r#"filters must be a list, got: "x""#,
    },
    WritingWitness {
        mark: "edit_pivot_layout_missing",
        case: "xlsx/xlsx_edit/edit_pivot@layout_missing",
        witness: r#"a pivot change states rows, columns and values"#,
    },
    WritingWitness {
        mark: "edit_sheet_is_chart",
        case: "xlsx/xlsx_edit/add_chart@chart_sheet",
        witness: r#"the sheet "Chart1" is a chart sheet, and this tool edits worksheets only"#,
    },
];

pub const WRITING_UNREACHED: &[Unreached] = &[
    Unreached {
        reason: "a pivot scheduled for recompute keeps its cache fields consistent through a column shift, and every other same-call edit either removes the pivot or refuses it before recompute, so no recorded case prints the skip note",
        marks: &["edit_pivot_recompute_skipped"],
    },
    Unreached {
        reason: "docxtemplater lexes every part a sample's content types declare as templated, and the well-formedness gate validates only the family's own part and its sheets or slides; a malformed body is refused by name before the lexer runs, so only a header, footer or custom-XML item can reach the lexer's own invalid-XML sentence, and no recorded case carries one",
        marks: &["fill_invalid_xml"],
    },
    Unreached {
        reason: "these request-vocabulary phrase fragments are filled into refusal sentences rather than printed as a line of their own, so no recorded answer prints one alone",
        marks: &[
            "xlsx_phrase_alert_message",
            "xlsx_phrase_alert_object",
            "xlsx_phrase_alert_style",
            "xlsx_phrase_alert_title",
            "xlsx_phrase_bool",
            "xlsx_phrase_color",
            "xlsx_phrase_count",
            "xlsx_phrase_formula",
            "xlsx_phrase_icon_set_name",
            "xlsx_phrase_input_message_object",
            "xlsx_phrase_input_message_text",
            "xlsx_phrase_input_message_title",
            "xlsx_phrase_list",
            "xlsx_phrase_list_values",
            "xlsx_phrase_one_or_two_operands",
            "xlsx_phrase_operator_operands",
            "xlsx_phrase_period",
            "xlsx_phrase_text",
            "xlsx_phrase_thresholds",
            "xlsx_phrase_thresholds_colors",
            "xlsx_phrase_what_alert",
            "xlsx_phrase_what_conditional_format",
            "xlsx_phrase_what_format",
            "xlsx_phrase_what_hyperlink",
            "xlsx_phrase_what_hyperlink_target",
            "xlsx_phrase_what_input_message",
            "xlsx_phrase_what_validation",
        ],
    },
    Unreached {
        reason: "a part the writer cannot rewrite to the engine's spelling needs a package that binds a conventional prefix to a namespace the engine does not know, two declarations competing for one spelling, a tag that states the default namespace and undeclares it, or an element whose bare conventional name would stand in another default; no recorded case carries such a part, and `tests/operations.rs` raises the refusal from one",
        marks: &[
            "edit_part_rewrite_unsafe",
            "rewrite_default_two_namespaces",
            "rewrite_default_undeclared",
            "rewrite_element_loses_namespace",
            "rewrite_element_moves_default",
            "rewrite_prefix_two_namespaces",
            "rewrite_prefix_unknown_namespace",
        ],
    },
    Unreached {
        reason: "the writer's recorded cases state no equation, so no case aims a find at one; the shared math reader's own test builds the markup an equation's text is written in and checks that the text is recognised",
        marks: &["edit_docx_find_equation", "edit_pptx_find_equation"],
    },
    Unreached {
        reason: "a produced file would have to draw text in a face whose `OS/2` licence forbids embedding it, permits only preview or printing, forbids a subset, or permits only a bitmap; the recorded comparison embeds no face of its own and this machine's faces are installable, and the writer's own test builds each licence with a synthetic face",
        marks: &[
            "write_face_bitmap_only",
            "write_face_no_subset",
            "write_face_preview",
            "write_face_restricted",
        ],
    },
    Unreached {
        reason: "a produced file would have to draw text in a face that cannot be parsed or whose glyphs do not fit a subset's own ids; the recorded comparison embeds no face of its own and every face it draws in is readable, and the writer's own test raises the mark from a synthetic face",
        marks: &["write_face_unembedded"],
    },
    Unreached {
        reason: "a call would have to draw text in more faces than one report line names; no recorded case writes in more than a handful of scripts, and the writer's own test raises the mark from a text that names nine",
        marks: &["write_faces_more"],
    },
    Unreached {
        reason: "the bound is the crate's own: a column loop over a stated length would hang rather than answer, so the writer's own test raises the refusal from a literal",
        marks: &["create_row_length"],
    },
    Unreached {
        reason: "no generated document carries more fillable fields than the shared cap, so no recorded case reaches the truncation; the crate's own test builds one past the cap and raises the mark",
        marks: &["pdf_form_catalogue_more"],
    },
    Unreached {
        reason: "no recorded case hands a PDF action a PNG whose header is whole and whose data will not decode — the shared image check refuses a truncated one first; `src/writing/pdf/mod.rs`'s `a_png_s_checksum_does_not_cost_the_picture_and_its_data_must_inflate` builds one",
        marks: &["pdf_image_unreadable"],
    },
    Unreached {
        reason: "no recorded page states an object the produced file cannot carry — a container whose filters it cannot decode, a count its bytes could not hold, or a number stated twice in two runs that key as one; the writer's own tests build each and raise the note",
        marks: &[
            "pdf_page_objects_lost",
            "pdf_page_objects_unread",
            "pdf_page_objects_unread_over",
        ],
    },
    Unreached {
        reason: "a reference inside an object the walk carried as bytes, naming an object that was given a number of this document's own: no recorded page states one, and `tests/pdf_tolerance.rs`'s `a_reference_inside_a_carried_body_is_reported_when_its_object_moves` builds one",
        marks: &["pdf_page_references_lost"],
    },
    Unreached {
        reason: "an edit sub-operation the writer does not know: the crate's request surface refuses that name before dispatch, so no recorded case reaches the writer with one",
        marks: &["edit_docx_unknown", "edit_pptx_unknown"],
    },
    Unreached {
        reason: "every layout the recorded comparison generates states a title placeholder, since a request that asks for a title picks a layout by one; the refusal is a layout's own state, which no generated deck holds",
        marks: &["edit_pptx_layout_no_title"],
    },
    Unreached {
        reason: "no generated deck carries two layouts of one name; `p:cSld/@name` is optional and need not be unique, so the writer resolves the first and says how many carry the name, which a unit test builds directly",
        marks: &["edit_pptx_layout_duplicate"],
    },
    Unreached {
        reason: "every table cell the recorded comparison generates states an `a:txBody` holding a paragraph; the state that reaches this refusal is a cell whose `a:txBody` closes itself and so has nowhere for a paragraph to go, which no generated deck holds",
        marks: &["edit_pptx_cell_no_body"],
    },
    Unreached {
        reason: "the cap that stops a deeply nested part is the crate's own (`engine.paragraph_nesting_max`). The create path cannot reach it either: a create request is flat, and the two probes — a table cell holding a block, then a list item holding one — are refused as a malformed table cell and `a bullet must be text, a number or a boolean`, so a created body's deepest paragraph is one against the cap",
        marks: &["edit_docx_nested"],
    },
    Unreached {
        reason: "the bound on the section copies one fill adds is the crate's own: a recorded sample would have to carry more values than `engine.template_repeat_max` before the refusal is reached, and the crate's own test builds that list",
        marks: &["fill_repeat_max"],
    },
    Unreached {
        reason: "reaching it needs a section body and a list whose product passes `engine.template_fill_max_bytes`, which no recorded sample states, and the crate's own test builds that pair",
        marks: &["fill_size_max"],
    },
    Unreached {
        reason: "a value a request names that breaks a formatting rule the recorded comparison's own values satisfy; the port reads each rule from the same vocabulary entry, and a case per refused value would add one case per bound",
        marks: &[
            "edit_absent_value",
            "edit_border_boolean",
            "edit_border_empty",
            "edit_border_object",
            "edit_border_side",
            "edit_font_empty",
            "edit_height_span",
            "edit_number_format_empty",
            "edit_vertical_value",
            "edit_wrap_boolean",
        ],
    },
    Unreached {
        reason: "the word JavaScript prints for a value that is not one; it is fifteen characters, below the sixteen the ledger's reverse check needs to recognise a mark, so no recorded answer can witness it even where a refusal renders a value — and no case sends a structure where one does",
        marks: &["surface_object_value"],
    },
    Unreached {
        reason: "no case sends a column letter or a row number outside the grid, or a format_cells edit naming no target at all: every generated edit names a cell or target the workbook holds, and a created workbook names its own columns by position; the merge ranges a create case does spell wrongly reach the address refusals (`A0:B2`, `XFE1`) rather than these three; the crate's own tests raise each of them from a literal",
        marks: &[
            "edit_column_letters",
            "edit_format_target_missing",
            "edit_row_number",
        ],
    },
    Unreached {
        reason: "a workbook state the recorded comparison does not build: a cell or column the sheet does not hold, a sheet at the grid's last row or column, a workbook that declares no sheets, or rows out of address order",
        marks: &[
            "edit_cell_not_in_sheet",
            "edit_column_past_range",
            "edit_rows_not_ordered",
            "edit_sheet_last_column",
            "edit_sheet_last_row",
            "edit_sheet_none",
        ],
    },
    Unreached {
        reason: "a sheet name holding a forbidden character: the recorded comparison names none — a short name such as `a/b` would reach this refusal, so no length check shields it — and the crate's own test raises it from a literal",
        marks: &["edit_sheet_name_forbidden"],
    },
    Unreached {
        reason: "the refusal a written sheet part earns when it states one address twice, and the labels it names that address by; no recorded edit leaves a duplicate",
        marks: &[
            "edit_cell_address",
            "edit_row_address",
            "edit_sheet_repeat_address",
        ],
    },
    Unreached {
        reason: "a part with an element opened and never closed; every generated part closes these elements, and the crate's own tests raise each refusal from a literal part",
        marks: &[
            "edit_cells_unclosed",
            "edit_content_types_no_close",
            "edit_drawing_no_close",
            "edit_element_unclosed",
            "edit_move_no_close",
            "edit_rows_unclosed",
            "edit_styles_root",
            "edit_worksheet_no_close",
        ],
    },
    Unreached {
        reason: "a part whose relationship list cannot be read; every generated package's relationships are readable",
        marks: &["edit_relationships_unreadable"],
    },
    Unreached {
        reason: "a sheet list naming another non-worksheet part; every generated workbook holds worksheets",
        marks: &["edit_sheet_not_worksheet"],
    },
    Unreached {
        reason: "a sheet whose part neither the workbook's relationships nor the package holds; every generated sheet has its part, and its drawing when it has one",
        marks: &[
            "edit_image_no_drawing",
            "edit_sheet_no_part",
            "edit_sheet_part_missing",
        ],
    },
    Unreached {
        reason: "a workbook with no sheet list; every generated workbook declares one",
        marks: &["edit_sheet_list_missing"],
    },
    Unreached {
        reason: "a sheet with no rows, or no <cols> block, for a shift to act on; every generated sheet holds what the edit names",
        marks: &[
            "edit_sheet_no_columns",
            "edit_sheet_no_columns_insert",
            "edit_sheet_no_rows",
            "edit_sheet_no_rows_insert",
        ],
    },
    Unreached {
        reason: "a sheet part stating a row outside its <sheetData>, or a second <sheetData>; every generated part holds one body",
        marks: &["edit_sheet_rows_outside"],
    },
    Unreached {
        reason: "a format target a merge widens; the recorded formats name cells no merge covers",
        marks: &[
            "edit_format_widened",
            "edit_format_widened_many",
            "edit_format_widened_one",
        ],
    },
    Unreached {
        reason: "a JPEG or a WebP label, which the engine prints for a picture whose bytes it cannot sniff: the recorded comparison's WebP picture is a whole one, so it reads and prints no label, and every picture a case hands the writer whose bytes it cannot read is a PNG — the truncated one included, because a truncated JPEG or WebP would witness the label this reason covers rather than the refusal the case is for",
        marks: &["edit_image_label_jpeg", "edit_image_label_webp"],
    },
    Unreached {
        reason: "an input picture the engine cannot read at all: the comparison materialises every file a case names, so no recorded run met one that was gone or unreadable between the request and the read",
        marks: &["edit_image_unreadable"],
    },
    Unreached {
        reason: "the noun a shift prints for a range-carrying element it empties; the recorded delete empties a data validation's range, which prints a different noun",
        marks: &[
            "edit_range_conditional_format",
            "edit_range_extended_conditional_format",
            "edit_range_extended_data_validation",
            "edit_range_ignored_error",
            "edit_range_protected",
            "edit_range_selection",
        ],
    },
    Unreached {
        reason: "a formula the lexer cannot read; every generated formula is well formed",
        marks: &["edit_kind_unreadable_formulas"],
    },
    Unreached {
        reason: "an environmental failure a generated case cannot force: a call over the work budget, or a destination that refuses the write. Both belong to the edit seam, which charges the walks that take a part into hand; a create request charges nothing at all, because its parts are built as strings rather than read. The probes — one paragraph of 200,000 characters, then one of 2,000,000 — are produced in a tenth of a second each, so 21,474 such paragraphs are a fraction of `limits.edit_work_max_code_units`, and no generated case reaches it",
        marks: &["edit_work_over_budget", "edit_write_failed"],
    },
    Unreached {
        reason: "the writer's duplicate-part guard, which `writing/package.rs` documents as unreachable: a fill's archive is collapsed by the reader first — the `duplicate_part` case records that collapse — and no other writer is handed one name twice. It states a crate defect rather than a refusal a caller can reach",
        marks: &["write_part_duplicate"],
    },
    Unreached {
        reason: "an internal invariant of the styles engine: its block table is closed and its root is checked before any edit runs",
        marks: &[
            "edit_styles_no_entry_element",
            "edit_styles_no_root_to_write",
        ],
    },
    Unreached {
        reason: "a workbook whose relationships cannot name a styles part; every generated workbook names one",
        marks: &["edit_styles_no_relationship"],
    },
    Unreached {
        reason: "a call site naming a worksheet child the sequence does not list; every call passes a name it does, so only a defect in this module reaches it",
        marks: &["edit_worksheet_order"],
    },
    Unreached {
        reason: "every recorded case names an input that exists, so a request naming an absent one is only reached directly",
        marks: &["edit_input_missing"],
    },
    Unreached {
        reason: "the operation surface refuses a request's shape before any operation runs; the recorded comparison only sends requests the surface accepts, and operation's own tests pin each sentence",
        marks: &[
            "surface_edit_unnamed",
            "surface_edits_missing",
            "surface_format_missing",
            "surface_reserved_output",
            "surface_unknown_edit",
            "surface_unknown_format",
            "surface_unknown_operation",
        ],
    },
    Unreached {
        reason: "the crate's surface refuses a request whose required entry is absent before opening the file; every recorded case names the entry, so no generated case reaches it",
        marks: &["surface_image_missing", "surface_text_missing"],
    },
    Unreached {
        reason: "the operation surface refuses a split's shape before any operation runs; the recorded comparison's split cases name a non-empty groups array under the cap",
        marks: &[
            "surface_groups_empty",
            "surface_groups_missing",
            "surface_groups_too_many",
        ],
    },
    Unreached {
        reason: "the destination is checked before any work, and the comparison hands every case its own real, empty directory with a one-component base name",
        marks: &[
            "surface_base_not_a_name",
            "surface_destination_missing",
            "surface_destination_not_directory",
            "surface_destination_symlink",
            "surface_destination_unreadable",
            "surface_output_taken",
        ],
    },
    Unreached {
        reason: "every input a recorded case names is materialised, so no generated case meets a file it cannot read",
        marks: &["pdf_page_unreadable_file"],
    },
    Unreached {
        reason: "an I/O failure while a produced file is written; the comparison hands every case its own writable directory, so no recorded run met one",
        marks: &["create_write_failed", "pdf_page_write_failed"],
    },
    Unreached {
        reason: "a call that failed after it had written some of its files and could not remove one of them; the comparison hands every case its own writable directory, so no recorded run met one",
        marks: &["write_leftover"],
    },
    Unreached {
        reason: "a request whose \"inputs\" is absent or is not a list of file paths; the recorded comparison's merge cases all name their inputs, and the surface refuses such a request before the engine runs, so its own test pins the sentence",
        marks: &["surface_inputs_missing"],
    },
    Unreached {
        reason: "a selection longer than the shared page cap, which no generated fixture is: a document that long would make every case that reads it a fixture of its own",
        marks: &["pdf_page_count_limit"],
    },
    Unreached {
        reason: "the crate's own cap on a merge's inputs; no recorded merge names more than two — one names none at all",
        marks: &["surface_merge_inputs_too_many"],
    },
    Unreached {
        reason: "the crate's own cap on what a merge reads; a recorded input that large is a file no generated case carries, so the cap is reached through the crate's own test seam",
        marks: &["surface_merge_bytes_too_many"],
    },
    Unreached {
        reason: "no recorded sample nests sections past the engine's bound; the crate's own test builds one a level deeper and raises the refusal",
        marks: &["fill_nested"],
    },
    Unreached {
        reason: "an I/O failure while the filled package is written; the comparison hands every case its own writable directory, so no recorded run met one",
        marks: &["fill_write_failed"],
    },
    Unreached {
        reason: "a sample whose delimiter changes return to a pair the scan has already restarted with: the scan re-enters that state forever and never answers, so no recorded answer can print the refusal; the crate's own test pins the sentence and its internal class",
        marks: &["fill_delimiters_repeat"],
    },
    Unreached {
        reason: "a package sent down the Word or presentation path whose workbook part is left to the workbook filler — in practice one that declares a workbook content type but holds no workbook part, and a hybrid package holding both a Word and a workbook part, since the scan keeps every family and the last match wins: the fill's content-type scan answers a workbook and refuses, while the workbook path finds its parts by name and produces the package. No generated sample has either shape, so no case reaches it",
        marks: &["fill_workbook_sample"],
    },
    Unreached {
        reason: "an archive would have to fail to open; the writing refusal names an unreadable archive through `edit_open_unreadable`, whose recorded message is a placeholder",
        marks: &["package_unreadable"],
    },
    Unreached {
        reason: "the grand total labels a rendered pivot layout's subtotal row and column inside the sheet XML; no answer line states it",
        marks: &["edit_pivot_grand_total"],
    },
    Unreached {
        reason: "no recorded chart request states categories for a scatter or bubble chart, which takes none",
        marks: &["edit_chart_categories_unexpected"],
    },
    Unreached {
        reason: "no recorded chart part holds a point index past the chart_points_max bound an edit refuses",
        marks: &["edit_chart_oversized"],
    },
    Unreached {
        reason: "no recorded chart request meets a sheet whose drawing part is missing or lacks its root close",
        marks: &["edit_chart_no_drawing", "edit_chart_drawing_no_close"],
    },
    Unreached {
        reason: "no recorded presentation chart names a range as a source, which a slide chart cannot resolve",
        marks: &["edit_chart_source_list"],
    },
    Unreached {
        reason: "no recorded pivot's displayed grid reaches the cell bound",
        marks: &["edit_pivot_display_cells_max"],
    },
];

// ── the rendering marks ─────────────────────────────────────────────────────────────────────────

/// Every rendering mark a generated document witnesses, and the rendering it carries.
///
/// The witnesses are checked by rendering the named document through the public entry point and
/// finding the rendering in its answer — a page's report, the document's report, its notes, or the
/// reason it was refused. A mark whose witness is not found fails that check, so this table cannot
/// drift into a list of test names.
pub const RENDER_WITNESSES: &[Witness] = &[
    Witness {
        mark: "render_math_unlaid",
        document: "math-deep.docx",
        witness: "an equation is nested past the depth the engine walks",
    },
    Witness {
        mark: "render_unshown_equation",
        document: "math.pptx",
        witness: "1 equation not drawn",
    },
    Witness {
        mark: "part_too_deep",
        document: "deep-part.docx",
        witness: "the part word/document.xml nests past",
    },
    Witness {
        mark: "part_malformed",
        document: "malformed-part.docx",
        witness: "the part word/document.xml is not readable XML:",
    },
    Witness {
        mark: "part_cut",
        document: "cut-relationships.xlsx",
        witness: "the part xl/_rels/workbook.xml.rels is cut short, so what it states after that point is not read",
    },
    Witness {
        mark: "part_lost_chunk",
        document: "undecodable-run.docx",
        witness: "the part word/document.xml holds a chunk that is not valid UTF-8, so what it states around it is delivered without it",
    },
    Witness {
        mark: "render_unreadable",
        document: "truncated.pdf",
        witness: "the file could not be read",
    },
    Witness {
        mark: "render_unsupported",
        document: "plain.txt",
        witness: "the engine has no page renderer for this kind of file",
    },
    Witness {
        mark: "render_password_protected",
        document: "encrypted.pdf",
        witness: "it is password-protected",
    },
    Witness {
        mark: "render_no_pages",
        document: "no-sheets.xlsx",
        witness: "the document states no page to draw",
    },
    Witness {
        mark: "render_legacy",
        document: "legacy.doc",
        witness: "the legacy binary format is read but not rendered",
    },
    Witness {
        mark: "render_face_substituted",
        document: "zero-em.docx",
        witness: "the document names Fixture Zero Em; its pages are drawn in Liberation Sans instead",
    },
    Witness {
        mark: "render_face_script",
        document: "line-face.docx",
        witness: "the page drew Arabic text in Noto Sans Arabic",
    },
    Witness {
        mark: "render_face_synthetic_bold",
        document: "synthetic.docx",
        witness: "Noto Sans states no bold; the weight was drawn as a stroke",
    },
    Witness {
        mark: "render_face_synthetic_italic",
        document: "synthetic.docx",
        witness: "Noto Sans states no italic; the text was drawn as a lean",
    },
    Witness {
        mark: "render_face_unshaped",
        document: "unshaped-arabic.docx",
        witness: "Fixture Plain Arabic states no layout for Arabic; the text was drawn as it stands",
    },
    Witness {
        mark: "render_face_untrusted",
        document: "unreadable-face.docx",
        witness: "Fixture Broken could not be read as a face: not a font",
    },
    Witness {
        mark: "render_face_no_outline",
        document: "no-outline.docx",
        witness: "Fixture Blank Mark carries \u{308} as a picture the page cannot place",
    },
    Witness {
        mark: "render_script_unsegmented",
        document: "thai.docx",
        witness: "the Thai words were not segmented: this engine has no dictionary for Thai, so the page broke them where the document allows",
    },
    Witness {
        mark: "render_face_boxes",
        document: "absent-face.docx",
        witness: "the page draws a missing-glyph box for 4 characters no face draws",
    },
    Witness {
        mark: "render_unshown_chart",
        document: "chart-unreadable.docx",
        witness: "1 chart not drawn",
    },
    Witness {
        mark: "render_unshown_model",
        document: "model.pptx",
        witness: "1 3-D model not drawn",
    },
    Witness {
        mark: "render_unshown_ink",
        document: "ink.pptx",
        witness: "1 ink drawing not drawn",
    },
    Witness {
        mark: "render_unshown_media_frame",
        document: "media-frame.pptx",
        witness: "1 embedded media frame not drawn",
    },
    Witness {
        mark: "render_chart_unreadable",
        document: "chart-unreadable.docx",
        witness: "the chart part chart1.xml is missing or unreadable",
    },
    Witness {
        mark: "render_chart_workbook",
        document: "chart-workbook.docx",
        witness: "the chart's values live only in its attached workbook",
    },
    Witness {
        mark: "render_chart_extended",
        document: "chart-extended.docx",
        witness: "the chart is an extended kind this renderer does not draw",
    },
    Witness {
        mark: "render_chart_3d_flat",
        document: "every-chart-kind.docx",
        witness: "the chart is three-dimensional and is drawn flat",
    },
    Witness {
        mark: "render_chart_feature",
        document: "chart-frame.docx",
        witness: "the chart could not draw its trendline",
    },
    Witness {
        mark: "render_diagram_unreadable",
        document: "diagram-media.pptx",
        witness: "the diagram part data2.xml is missing or unreadable",
    },
    Witness {
        mark: "render_diagram_no_cache",
        document: "diagram-no-cache.pptx",
        witness: "the diagram carries no cached drawing this renderer can draw",
    },
    Witness {
        mark: "render_object_preview_undecodable",
        document: "media.xlsx",
        witness: "the embedded object's preview cannot be decoded",
    },
    Witness {
        mark: "render_object_kind",
        document: "objects-named.pptx",
        witness: "the embedded object is Excel.Sheet.12 and is not drawn",
    },
    Witness {
        mark: "render_object_plain",
        document: "objects-named.pptx",
        witness: "the embedded object is not drawn",
    },
    Witness {
        mark: "render_unshown_formula",
        document: "formulas.xlsx",
        witness: "1 formula value not drawn",
    },
    Witness {
        mark: "render_formula_cached",
        document: "formulas-tables.xlsx",
        witness: "1 formula value drawn from the file's stored value",
    },
    Witness {
        mark: "formula_seed_derived",
        document: "formulas-tables.xlsx",
        witness: "the random functions used a seed derived from the shape of the document's formulas",
    },
    Witness {
        mark: "render_placeholder_default",
        document: "basic.pptx",
        witness: "placeholders whose frame no part states, drawn in its kind's default area",
    },
    Witness {
        mark: "render_slide_hidden",
        document: "rich.pptx",
        witness: "slide 3 is hidden; it is not drawn",
    },
    Witness {
        mark: "render_sheet_hidden",
        document: "rich.xlsx",
        witness: "the workbook hides sheet \"Hidden\"; it was not drawn",
    },
    Witness {
        mark: "render_sheet_hidden_columns",
        document: "rich.xlsx",
        witness: "the sheet hides 2 columns; C:D are not drawn",
    },
    Witness {
        mark: "render_sheet_hidden_rows",
        document: "rich.xlsx",
        witness: "the sheet hides 1 row; 3 is not drawn",
    },
    Witness {
        mark: "render_pages_truncated",
        document: "range-budget.xlsx",
        witness: "the document's pages past the first 1000 were not drawn",
    },
    Witness {
        mark: "render_slide_missing",
        document: "broken-deck.pptx",
        witness: "slide 1 is not drawn: the package holds no readable part for it",
    },
    Witness {
        mark: "render_slide_unlisted",
        document: "list-disagrees.pptx",
        witness: "the deck holds a slide part `ppt/slides/slide4.xml` its own list does not name",
    },
    Witness {
        mark: "render_slide_source",
        document: "basic.pptx",
        witness: "slide 1",
    },
    Witness {
        mark: "render_sheet_source",
        document: "basic.xlsx",
        witness: "sheet \"First\", page 1",
    },
    Witness {
        mark: "render_line_face",
        document: "line-face.docx",
        witness: "a line stands on Noto Sans Arabic's height, which the run does not name",
    },
    Witness {
        mark: "render_size_clamped",
        document: "giant-font.docx",
        witness: "a run states a size taller than its page",
    },
    Witness {
        mark: "render_tabs_truncated",
        document: "many-tabs.docx",
        witness: "tabs it may hold",
    },
    Witness {
        mark: "render_margins_refused",
        document: "absurd-margins.xlsx",
        witness: "the margins the sheet states leave no room on its page",
    },
    Witness {
        mark: "render_sheet_missing",
        document: "broken-parts.xlsx",
        witness: "sheet \"Broken\" is not drawn: the package holds no readable part for it",
    },
    Witness {
        mark: "render_unshown_audio",
        document: "all-media.docx",
        witness: "1 embedded audio file not drawn",
    },
    Witness {
        mark: "render_unshown_media",
        document: "all-media.docx",
        witness: "1 embedded media file not drawn",
    },
    Witness {
        mark: "render_unshown_video",
        document: "all-media.docx",
        witness: "2 embedded videos not drawn",
    },
    Witness {
        mark: "render_unshown_diagram",
        document: "all-media.docx",
        witness: "1 diagram not drawn",
    },
    Witness {
        mark: "render_unshown_drawing",
        document: "all-media.docx",
        witness: "1 embedded drawing not drawn",
    },
    Witness {
        mark: "render_unshown_object",
        document: "all-media.docx",
        witness: "2 embedded object parts not drawn",
    },
    Witness {
        mark: "render_unshown_missing_part",
        document: "media.xlsx",
        witness: "1 frame whose part is not drawn",
    },
    Witness {
        mark: "render_page_declined",
        document: "page-tree-names-itself.pdf",
        witness: "page 1 is not drawn: the file names it and it could not be produced",
    },
    Witness {
        mark: "render_picture_not_drawn",
        document: "range-budget.xlsx",
        witness: "page 100's picture was not drawn",
    },
    Witness {
        mark: "render_unshown_picture",
        document: "media.xlsx",
        witness: "3 pictures not drawn",
    },
    Witness {
        mark: "render_picture_alt",
        document: "floating-picture-wrap.docx",
        witness: "alt text: A sample picture",
    },
    Witness {
        mark: "render_picture_frames",
        document: "gif-picture.pptx",
        witness: "holds 2 images; the primary one is drawn",
    },
    Witness {
        mark: "render_picture_preview",
        document: "metafile-picture.pptx",
        witness: "drawn from its raster preview",
    },
    Witness {
        mark: "render_unshown_picture_effect",
        document: "picture-effects.pptx",
        witness: "2 picture effects not drawn",
    },
    Witness {
        mark: "render_wide_column",
        document: "wide.xlsx",
        witness: "1 run in a column wider than the printable area",
    },
    Witness {
        mark: "render_past_edge",
        document: "wide.xlsx",
        witness: "1 run placed past the page's edge",
    },
    Witness {
        mark: "render_scaled_away",
        document: "collapsed.pptx",
        witness: "1 run scaled to nothing, not drawn: Collapsed",
    },
    Witness {
        mark: "render_sheets_truncated",
        document: "many-sheets.xlsx",
        witness: "the workbook's sheets past the first 1000 were not drawn: S1000",
    },
    Witness {
        mark: "render_names_more",
        document: "many-sheets.xlsx",
        witness: ", and 3 more",
    },
    Witness {
        mark: "render_unshown_shape",
        document: "fill-macro.pptm",
        witness: "1 unsupported shape not drawn",
    },
    Witness {
        mark: "render_unshown_shape_geometry",
        document: "shape-unshown.pptx",
        witness: "1 shape whose geometry is not drawn",
    },
    Witness {
        mark: "render_unshown_shape_fill",
        document: "shape-unshown.pptx",
        witness: "1 shape fill not drawn as stated",
    },
    Witness {
        mark: "render_unshown_shape_outline",
        document: "shape-unshown.pptx",
        witness: "1 shape outline not drawn as stated",
    },
    Witness {
        mark: "render_unshown_shape_effect",
        document: "shape-unshown.pptx",
        witness: "1 shape effect not drawn",
    },
    Witness {
        mark: "render_unshown_shape_property",
        document: "shape-unshown.pptx",
        witness: "1 shape attribute ignored",
    },
    Witness {
        mark: "render_unshown_shape_text",
        document: "shape-text.xlsx",
        witness: "1 shape text not drawn",
    },
    Witness {
        mark: "render_unshown_link",
        document: "linked-video.docx",
        witness: "1 linked video or audio part not drawn",
    },
    Witness {
        mark: "render_unshown_attachment",
        document: "attached-file.pdf",
        witness: "1 attached file not drawn",
    },
    Witness {
        mark: "render_unshown_media_annotation",
        document: "media-annotation.pdf",
        witness: "1 media annotation not drawn",
    },
    Witness {
        mark: "render_unshown_annotation",
        document: "attached-file.pdf",
        witness: "1 annotation not drawn",
    },
    Witness {
        mark: "render_pdf_font_fallback",
        document: "render-limits.pdf",
        witness: "a font the page states could not be used; its text is drawn in a fallback face",
    },
    Witness {
        mark: "render_pdf_group_uncomposited",
        document: "render-limits.pdf",
        witness: "the page draws a transparency group the renderer does not composite as the document states",
    },
    Witness {
        mark: "render_slide_size_partial",
        document: "partial-size.pptx",
        witness: "the deck states a slide width of 720 points but no height",
    },
    Witness {
        mark: "render_slide_size_absent",
        document: "no-size.pptx",
        witness: "the deck states no slide size; the page is drawn at the format's assumed 720 by 540 points",
    },
    Witness {
        mark: "render_unshown_background",
        document: "background-hidden.docx",
        witness: "1 background not drawn",
    },
    Witness {
        mark: "render_unshown_print_option",
        document: "print-options.xlsx",
        witness: "5 print options not honoured",
    },
    Witness {
        mark: "render_print_picture",
        document: "print-options.xlsx",
        witness: "states a picture code",
    },
    Witness {
        mark: "render_print_code_unhonoured",
        document: "print-options.xlsx",
        witness: "formatting code &S",
    },
    Witness {
        mark: "render_print_field_unknown",
        document: "print-options.xlsx",
        witness: "field code &Z",
    },
    Witness {
        mark: "render_print_moment_missing",
        document: "print-options.xlsx",
        witness: "no moment was given",
    },
    Witness {
        mark: "render_numbering_fallback",
        document: "numbering-fallback.docx",
        witness: "cardinalText",
    },
    Witness {
        mark: "render_autofit_unscaled",
        document: "autofit-without-scale.pptx",
        witness: "asks to shrink on overflow without a stored scale",
    },
    Witness {
        mark: "render_table_style_missing",
        document: "tables.docx",
        witness: "the table style NoSuchStyle is not in the package",
    },
    Witness {
        mark: "render_table_border_form",
        document: "tables.docx",
        witness: "the wave form this renderer cannot draw",
    },
    Witness {
        mark: "render_table_merge_split",
        document: "tables.docx",
        witness: "a merged cell crosses a page or column boundary",
    },
    Witness {
        mark: "render_table_row_split",
        document: "tables.docx",
        witness: "splits anyway",
    },
    Witness {
        mark: "render_table_clipped",
        document: "tables.docx",
        witness: "clipped by its height",
    },
    Witness {
        mark: "render_table_fill_form",
        document: "cell-paint.xlsx",
        witness: "lightGrid fill this renderer cannot draw",
    },
    Witness {
        mark: "render_conditional_format",
        document: "cell-paint.xlsx",
        witness: "cellIs conditional format on A9:A9",
    },
    Witness {
        mark: "render_icon_missing",
        document: "cell-paint.xlsx",
        witness: "5Boxes icon has no glyph",
    },
    Witness {
        mark: "render_sparkline_unreadable",
        document: "cell-paint.xlsx",
        witness: "sparkline's data is missing or unreadable",
    },
    Witness {
        mark: "render_revision_note",
        document: "anonymous-revision.docx",
        witness: "this page draws 1 unaccepted change",
    },
    Witness {
        mark: "render_revision_note_authors",
        document: "tracked-render.docx",
        witness: "unaccepted changes by Anna Petrova, Ivan Petrov, Maria",
    },
    Witness {
        mark: "render_comment_note",
        document: "comment-thread.docx",
        witness: "this page carries 2 comments it does not draw",
    },
    Witness {
        mark: "render_comment_document",
        document: "comment-thread.docx",
        witness: "1 comment not drawn",
    },
    Witness {
        mark: "render_comment_text",
        document: "comment-cell.xlsx",
        witness: "comment not drawn: Legacy comment on B2",
    },
    Witness {
        mark: "render_note_undefined",
        document: "tracked.docx",
        witness: "a reference to an undefined footnote 9 is drawn as the document gives it",
    },
    Witness {
        mark: "render_unshown_paragraph_mark_revision",
        document: "tracked-render.docx",
        witness: "1 paragraph-mark revision not drawn",
    },
    Witness {
        mark: "render_unshown_table_revision",
        document: "tracked-render.docx",
        witness: "1 table revision not drawn",
    },
    Witness {
        mark: "render_unshown_row_revision",
        document: "tracked-render.docx",
        witness: "2 table row revisions not drawn",
    },
    Witness {
        mark: "render_unshown_cell_revision",
        document: "tracked-render.docx",
        witness: "2 table cell revisions not drawn",
    },
    Witness {
        mark: "render_unshown_footnote",
        document: "footnote-heavy.docx",
        witness: "1 unreferenced footnote not drawn",
    },
    Witness {
        mark: "render_unshown_endnote",
        document: "endnote-story.docx",
        witness: "1 unreferenced endnote not drawn",
    },
    Witness {
        mark: "render_symbol_unknown",
        document: "symbols.docx",
        witness: "the page draws a box for the symbol Wingdings code F0FF",
    },
    Witness {
        mark: "symbol_unknown",
        document: "symbols.docx",
        witness: "[symbol Wingdings F0FF]",
    },
];

/// The rendering marks no generated document raises, and why.
pub const UNRENDERED: &[Unproducible] = &[
    Unproducible {
        reason: "no generated document renders a PDF whose font names a family the set has neither a face nor its counterpart for: the page view resolves the program a file names (`Faces::face_named`) and leaves a class stand-in out, so such a name is absent rather than substituted as it is for a text run, and only `src/render/pdf.rs`'s own `a_composite_face_whose_name_resembles_a_standard_family_is_resolved_by_its_own_name` and `tests/render.rs`'s `a_composite_face_the_file_maps_nothing_for_is_named_with_its_text` render a file with a set that prints it",
        marks: &["render_face_absent"],
    },
    Unproducible {
        reason: "a page past the size a render may draw is refused by the surface test's own hand-built document; no reading generated document states one",
        marks: &["render_page_size"],
    },
    Unproducible {
        reason: "a PDF page would have to hold more content work than the report scan reads, or nest it past the scan's depth bound; `tests/render.rs` builds forms nested past the depth bound and prints it",
        marks: &[
            "render_pdf_scan_truncated",
            "render_pdf_scan_depth_truncated",
        ],
    },
    Unproducible {
        reason: "the rendering prints it when the formula engine panics, which only a defect in the engine can make happen: every recorded workbook computes, and `src/formula/eval.rs`'s `a_package_that_panics_answers_a_computation_that_computed_nothing` witnesses the degradation a panic is answered with",
        marks: &["formula_not_computed"],
    },
    Unproducible {
        reason: "a package would have to expand past the bytes one render may hold; the package reader's own unit test reaches both bounds with numbers small enough to test, and no generated document comes near",
        marks: &["package_too_large", "package_part_too_large"],
    },
    Unproducible {
        reason: UNREADABLE_ENTRY,
        marks: &["part_unreadable"],
    },
    Unproducible {
        reason: "a part would have to hold more elements than the element bound; the tree's own unit test states that many empty elements, and no generated document comes near",
        marks: &["render_part_too_many"],
    },
    Unproducible {
        reason: "a document would have to state a page size that is no finite number of points; the Word arm's own test states one, and no generated document does",
        marks: &["render_page_size_ignored"],
    },
    Unproducible {
        reason: "a deck would have to state a slide axis that is not a positive number of points; the presentation arm's own tests state one, with and without the other axis, and no generated deck does",
        marks: &["render_slide_size_ignored", "render_slide_size_axis_absent"],
    },
    Unproducible {
        reason: "a workbook stating a boolean cell is drawn by the workbook arm's own test; no reading workbook states one",
        marks: &["xlsx_boolean_true", "xlsx_boolean_false"],
    },
    Unproducible {
        reason: "a stated page count past the bound is refused by the surface test's own hand-built document; no reading generated document states one",
        marks: &["render_pages_max"],
    },
    Unproducible {
        reason: "a page would have to hold more things than `render.items_max_per_page` to reach it; the page's own `push` reads the bound, and no generated document comes near it",
        marks: &["render_items_truncated"],
    },
    Unproducible {
        reason: "the workbook arm's own test states a paper code its table does not know; no reading workbook states one",
        marks: &["render_paper_unknown"],
    },
    Unproducible {
        reason: "a page count that never settles is contrived: the Word arm lays out until the header's stated counts agree, and no generated document oscillates",
        marks: &["render_page_count_unsettled"],
    },
    Unproducible {
        reason: "a note numbering that never settles needs a document whose restart rule keeps moving a note's reference between pages as the notes reflow; the Word arm repeats until numbering and reflow agree within its bound, and no generated document carries such a page",
        marks: &["render_note_numbering_unsettled"],
    },
    Unproducible {
        reason: "no generated document states custom separator content; the Word arm's own test states one",
        marks: &["render_note_separator_custom"],
    },
    Unproducible {
        reason: "a page with no room for any note needs a zero page height or margins past the page; the Word arm's own test states one, and no generated document does",
        marks: &["render_note_no_room"],
    },
    Unproducible {
        reason: "the Word arm's own background test states a colour together with a form the renderer cannot draw; no generated document states both",
        marks: &["render_background_form_unshown"],
    },
    Unproducible {
        reason: "the Word arm's own tests state an underline style it cannot draw and a page-number format it cannot write; no generated document states them",
        marks: &["render_underline_style", "render_page_number_fallback"],
    },
    Unproducible {
        reason: "the deck arm's own test states a stacked vertical writing mode; no generated document states one",
        marks: &["render_vertical_stacked"],
    },
    Unproducible {
        reason: "the Word arm's own test states an anchor this flow cannot measure; no reading document does",
        marks: &["render_anchor_unresolved"],
    },
    Unproducible {
        reason: "a page whose own drawing the rasteriser refuses: no generated document draws one it fails on",
        marks: &["render_unshown_rendered_page"],
    },
    Unproducible {
        reason: "a document stating a page of no size is refused by the surface test's own hand-built document; no reading generated document states one",
        marks: &["render_page_empty"],
    },
    Unproducible {
        reason: "a workbook would have to state more ranges than the shared probe budget covers before any cell is drawn; no generated document comes near it, and one that did would cost the whole `limits.xlsx_range_probes_max` budget",
        marks: &["render_merges_truncated"],
    },
    Unproducible {
        reason: "a workbook would have to state more ranges than the shared probe budget covers before any cell is drawn; no generated document comes near it, and one that did would cost the whole `limits.xlsx_range_probes_max` budget",
        marks: &["render_conditional_truncated"],
    },
    Unproducible {
        reason: "the Word arm's own test states a tight wrap; no generated document states one",
        marks: &["render_picture_wrap_outline"],
    },
    Unproducible {
        reason: "a page would have to draw text in more faces than `render.faces_per_page_max` allows; the Office arm's `push` reads it and counts the rest, the PDF arm's `names` does the same for a page of faces, and `src/font/pdf/draw.rs`'s `a_face_the_page_drops_does_not_claim_its_shared_glyph` builds a page that reaches it — no generated document comes near",
        marks: &["render_faces_truncated"],
    },
    Unproducible {
        reason: "the scan would have to open `render.faces_scanned_max` font files before the one a page needed; the crate's own set is a handful of faces and this machine's is a few hundred, so no render reaches the bound",
        marks: &["render_faces_cut_short"],
    },
    Unproducible {
        reason: "a face's layout would have to ask for more than `render.shape_work_max` lookup applications on one unit; the shaper's own test builds that table, and no generated document embeds one",
        marks: &["render_shape_cut_short"],
    },
    Unproducible {
        reason: "a face the page drew in would have to parse and then fail to fit a subset's own glyph ids when the Office arm embeds it; the face layer's own test builds one, and no generated document embeds one. The PDF arm's program-field failure is `render_face_program_unstatable`'s",
        marks: &["render_face_unembedded"],
    },
    Unproducible {
        reason: "a PDF would have to state a program for a composite font and the program be unreadable; every PDF the recorded comparison writes embeds a program the renderer reads, and the render arm's own test damages one",
        marks: &["render_face_damaged"],
    },
    Unproducible {
        reason: "a PDF would have to name a composite font, embed no program for it, and state neither a `/ToUnicode` map nor a character collection the renderer maps its codes through; the writer states one or the other for every face it embeds, and `tests/render.rs`'s `a_composite_face_the_file_maps_nothing_for_is_named_with_its_text` covers both halves — the face absent and the face held",
        marks: &["render_face_unmappable"],
    },
    Unproducible {
        reason: "a PDF would have to name a simple font that is not one of the fourteen standard faces and embed no program for it; every PDF the recorded comparison writes embeds a program or states a standard face",
        marks: &["render_face_standard"],
    },
    Unproducible {
        reason: "a PDF would have to state a `/ToUnicode` map for a composite font that states no character for the codes its pages draw; no generated document writes one — the writer states every character it draws — and `tests/render.rs`'s `a_map_that_states_no_character_for_the_codes_is_named` builds one",
        marks: &["render_face_map_silent"],
    },
    Unproducible {
        reason: "a PDF would have to ask for more on one page than the items this reader reads before the survey's record is cut short; no generated document comes near it, and `src/font/pdf/draw.rs`'s `a_font_the_bound_stopped_names_every_character_it_states` builds the record by hand",
        marks: &["render_face_text_beyond_bound"],
    },
    Unproducible {
        reason: "a PDF would have to send several codes to one glyph, so the page shows that glyph at each of their positions; no generated document does, and `src/font/pdf/draw.rs`'s `an_index_several_statements_reach_draws_the_fullest_the_face_forms` builds one",
        marks: &["render_face_one_glyph"],
    },
    Unproducible {
        reason: "a PDF would have to state more places sharing one glyph than a report line names; no generated document states one, and `src/font/pdf/draw.rs`'s `a_page_names_so_many_shared_glyphs_and_counts_the_rest` builds them",
        marks: &["render_face_one_glyph_more"],
    },
    Unproducible {
        reason: "a PDF would have to state several characters for one code and a face would have to place every one but draw them as several glyphs; no generated document does, and `src/font/pdf/draw.rs`'s `a_statement_one_index_cannot_hold_is_named_as_the_pages_loss` builds one",
        marks: &["render_face_one_index"],
    },
    Unproducible {
        reason: "a PDF would have to state more positions a single glyph cannot hold than a report line names; no generated document does, and `src/font/pdf/draw.rs`'s `a_page_names_so_many_positions_one_glyph_cannot_hold_and_counts_the_rest` builds them",
        marks: &["render_face_one_index_more"],
    },
    Unproducible {
        reason: "a PDF's codes would have to fall back to indices whose programs state more glyphs than a page may hold; no generated document comes near the bound, and `tests/render.rs`'s `a_page_whose_codes_fall_back_to_the_last_index_is_bounded_work` builds the shape",
        marks: &["render_face_program_beyond_bound"],
    },
    Unproducible {
        reason: "a PDF's codes would have to fall back to an index no program can state — the glyph count is a `u16`, so the last index has none; no generated document states one, and `src/font/pdf/draw.rs`'s `a_program_the_page_cannot_state_is_named_with_its_font` builds it",
        marks: &["render_face_program_unstatable"],
    },
    Unproducible {
        reason: "a page would have to leave more programs unstated than a report line names; no generated document comes near it, and `src/font/pdf/draw.rs`'s `a_page_names_so_many_programs_it_cannot_state_and_counts_the_rest` builds them",
        marks: &["render_programs_more"],
    },
    Unproducible {
        reason: "a PDF would have to state more fonts whose map is silent or whose text the item bound stopped than a report line names; no generated document comes near it, and `src/font/pdf/mod.rs`'s `a_page_of_more_limits_than_a_report_names_is_counted` builds them",
        marks: &["render_limits_more"],
    },
    Unproducible {
        reason: "the machine's own set would have to hold more faces it cannot read than one report line names; the scan reads what this machine installs and none of it is unreadable, and `tests/render.rs`'s `more_unreadable_faces_than_one_report_names_are_counted_in_a_sentence` builds a set that does",
        marks: &["render_faces_unreadable_more"],
    },
    Unproducible {
        reason: "a PDF would have to state more faces than one report line names; no generated document states that many, and the render arm's own test names ten",
        marks: &["render_faces_more"],
    },
    Unproducible {
        reason: "a PDF would have to compress a composite font's dictionary into an object stream and be a file the engine's own re-save cannot write; the re-save writes every generated document again, so only a file the writer refuses reaches it",
        marks: &["render_face_unreachable"],
    },
    Unproducible {
        reason: "a document would have to hold more than eight characters no face draws; the carried set draws every character of every generated document that names one, and the render arm's own test builds one that holds ten",
        marks: &["render_unsupported_more"],
    },
    Unproducible {
        reason: "no generated document nests tables past render.table_depth_max; the Word arm's own test builds one",
        marks: &["render_table_depth"],
    },
    Unproducible {
        reason: "no generated document states overlapping vertical merges; the Word arm's own test builds one",
        marks: &["render_table_merged_overlap"],
    },
    Unproducible {
        reason: "no generated document splits a table row across a column of a different width; the Word arm's own test builds one",
        marks: &["render_table_line_split"],
    },
    Unproducible {
        reason: "no generated document states more than the report cap of unknown symbol codes on one page; the render arm's own test builds one",
        marks: &["render_symbol_more"],
    },
    Unproducible {
        reason: "no generated chart leaves a series unnamed, so no generated legend draws the fallback label; the chart drawer's own test draws one",
        marks: &["render_chart_series_name"],
    },
];
