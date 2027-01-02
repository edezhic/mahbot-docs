//! Every sentence the producing half prints, frozen as literals.
//!
//! `vocabulary.json` is the one home of these sentences and the code reads them from there. This
//! table is the second statement of the same words, kept so that editing the data file is a
//! reviewed diff rather than an invisible change: nothing else says what the engine prints.
//!
//! The table is every mark `Marks::printed(Producer::Writing)` yields — the `marks` section's own
//! entries plus the ones the `rules` section states and `derived_marks` says the writing half
//! prints — sorted by key, and transcribed from the crate once into these literals. A key that joins
//! either set without a line here fails, and so does a line whose words no longer match.

use document_engine::vocabulary::{Producer, vocabulary};

/// The exact sentence of every mark the producing half prints, frozen.
const SENTENCES: &[(&str, &str)] = &[
    ("chart_no_values", "(no values in the chart part)"),
    ("chart_unreadable", "(the chart part could not be read)"),
    (
        "chart_values_attached",
        "(values only in the attached table)",
    ),
    (
        "create_cell_shape",
        "a created cell must be a value, a formula object or an object carrying a value or formula and a hyperlink, got: {value}",
    ),
    (
        "create_heading_level",
        "a heading's level must be {levels}, got: {value}",
    ),
    (
        "create_link_absolute",
        "a link's address must be an absolute URL, e.g. https://example.com, got: {url}",
    ),
    (
        "create_link_scheme",
        "a link's address must be an http, https, mailto or tel address, got: {url}",
    ),
    (
        "create_merge_overlap",
        "{where}the merge {first} overlaps {second}, and a workbook with two merges over one cell needs repairing",
    ),
    (
        "create_merges_list",
        "sheet {index}: merges must be a list of A1:B2 ranges",
    ),
    (
        "create_name_object",
        "name {index} must be an object, got: {value}",
    ),
    ("create_names_list", "names must be a list, got: {value}"),
    (
        "create_one_contents",
        "a document holds one table of contents",
    ),
    (
        "create_row_length",
        "a table row's stated length must be at most {max}, got: {value}",
    ),
    (
        "create_sheet_name_unique",
        "sheet {index}: a sheet name must be unique, ignoring case, got: {name}",
    ),
    (
        "create_sheet_object",
        "sheet {index} must be an object, got: {value}",
    ),
    (
        "create_unknown_size",
        "unknown slide size {size} — hint: use {sizes}",
    ),
    (
        "create_unknown_type",
        "a content block of unknown type {type} — a document takes a heading, a paragraph, a list, a table, an image, a link, a page break, a section break or a table of contents",
    ),
    (
        "create_word_only",
        "{feature} is a Word document's own, and {format} holds none",
    ),
    (
        "create_write_failed",
        "the created document could not be written: {message}",
    ),
    ("docx_hidden_close", "[/hidden]"),
    ("docx_hidden_open", "[hidden]"),
    ("docx_link_internal", "(link: internal)"),
    ("docx_note_kind_comment", "comment"),
    ("docx_note_kind_endnote", "endnote"),
    ("docx_note_kind_footnote", "footnote"),
    ("docx_text_box", "[text box]"),
    ("edit_absent_value", "undefined"),
    (
        "edit_address_column",
        "{what} {value}: the column must be between A and {last}",
    ),
    (
        "edit_address_row",
        "{what} {value}: the row must be between 1 and {max}",
    ),
    (
        "edit_address_shape",
        "{what} must be an A1 address like B7, got: {value}",
    ),
    ("edit_align_value", "align must be {values}, got: {value}"),
    ("edit_border_boolean", "border.{side} must be true or false"),
    (
        "edit_border_empty",
        "border must name at least one side ({sides})",
    ),
    (
        "edit_border_object",
        "border must be an object naming sides ({sides}), got: {value}",
    ),
    (
        "edit_border_side",
        "border has no side {side} — hint: use {sides}",
    ),
    (
        "edit_break_reason",
        "the fragment holds a tab or a line break, and the file keeps it as markup of its own ({markup}) or as a paragraph of its own ({paragraph}), not as text — name a fragment on one side of it",
    ),
    ("edit_cell_address", "the cell {reference}"),
    (
        "edit_cell_not_in_sheet",
        "the cell {cell} is not in sheet {sheet}",
    ),
    (
        "edit_cells_unclosed",
        "the sheet part holds a <c> opened and never closed, so its cells cannot be read",
    ),
    (
        "edit_chart_data_both",
        "a chart is created from a range or from series, not both",
    ),
    (
        "edit_chart_data_missing",
        "a chart needs a range or series and categories",
    ),
    (
        "edit_chart_categories_unexpected",
        "a {kind} chart takes no categories, got: {value}",
    ),
    (
        "edit_chart_combo",
        "chart {chart} combines several plots, so its kind, series and grouping cannot be changed",
    ),
    (
        "edit_chart_existing_kind",
        "chart {chart} has kind {kind}, which the engine cannot change; only 2-D {kinds} can be changed",
    ),
    (
        "edit_chart_grouping_refused",
        "a {kind} chart does not take a grouping, got {grouping}",
    ),
    (
        "edit_chart_grouping_unknown",
        "unknown chart grouping {grouping}: the groupings are {groupings}",
    ),
    (
        "edit_chart_headers_boolean",
        "header_row and header_column must be true or false, got: {value}",
    ),
    (
        "edit_chart_kind_missing",
        "a chart needs a kind: the kinds are {kinds}",
    ),
    (
        "edit_chart_kind_refused",
        "chart kind {kind} is refused because {reason}; the kinds are {kinds}",
    ),
    (
        "edit_chart_kind_unknown",
        "unknown chart kind {kind}: the kinds are {kinds}",
    ),
    (
        "edit_chart_legend_boolean",
        "legend must be true or false, got: {value}",
    ),
    (
        "edit_chart_list",
        "a sheet's charts must be a list, got: {value}",
    ),
    ("edit_chart_loss", "changing the chart dropped {feature}"),
    ("edit_chart_loss_axes", "its axes"),
    ("edit_chart_loss_grouping", "its {grouping} grouping"),
    ("edit_chart_loss_plot", "its plot settings"),
    ("edit_chart_loss_reference", "its series' cached values"),
    ("edit_chart_loss_series_style", "its series styling"),
    ("edit_chart_loss_sizes", "its series' sizes"),
    ("edit_chart_loss_x_values", "its series' x values"),
    (
        "edit_chart_missing",
        "there is no chart {chart} on {where}: it has {charts}",
    ),
    (
        "edit_chart_name_duplicate",
        "a chart named {name} already exists in this document: it has {names}",
    ),
    ("edit_chart_name_empty", "a chart name must not be empty"),
    (
        "edit_chart_note",
        "[charts this call did not change kept their cached values — the changed cells are not recomputed into them, so a chart that reads those cells keeps the values it had]",
    ),
    (
        "edit_chart_object",
        "a chart {index} must be an object, got: {value}",
    ),
    (
        "edit_chart_oversized",
        "the chart part {part} holds a point index past the engine's bound of {max} points per series",
    ),
    (
        "edit_chart_parts_count",
        "the document would hold {count} charts, more than the {max} one package may hold",
    ),
    (
        "edit_chart_points_count",
        "the chart's {role} holds {count} points, more than the {max} one series may hold",
    ),
    (
        "edit_chart_range_bubble",
        "a bubble chart's range needs two value columns per series after the categories, got {count}",
    ),
    (
        "edit_chart_range_empty",
        "the chart range {range} holds no data",
    ),
    (
        "edit_chart_reason_out_of_scope",
        "it is a 3-D, stock, surface, pie-of-pie or extended kind the engine does not produce",
    ),
    ("edit_chart_reason_unknown", "the engine does not know it"),
    (
        "edit_chart_series_count",
        "the chart states {count} series, more than the {max} one chart may hold",
    ),
    (
        "edit_chart_series_length",
        "series {index}: {role} has {count} points, while {other} has {expected}",
    ),
    (
        "edit_chart_series_list",
        "a chart's series must be a list, got: {value}",
    ),
    (
        "edit_chart_series_none",
        "a {kind} chart needs at least one series",
    ),
    (
        "edit_chart_series_object",
        "a chart's series {index} must be an object, got: {value}",
    ),
    (
        "edit_chart_series_one",
        "a {kind} chart takes one series, got {count}",
    ),
    (
        "edit_chart_series_role_missing",
        "a {kind} chart's series {index} states no {role}",
    ),
    (
        "edit_chart_series_role_unexpected",
        "a {kind} chart's series {index} states {role}, which a {kind} chart does not take",
    ),
    (
        "edit_chart_series_values_both",
        "series {index} states both values and y",
    ),
    (
        "edit_chart_series_no_numeric",
        "the {kind} chart's series {index} holds no numeric values",
    ),
    (
        "edit_chart_shared",
        "[chart {chart} is also drawn by {where}, so only this reference was detached and the chart part was kept]",
    ),
    (
        "edit_chart_side_span",
        "a chart's width and height must be {bounds} points, got: {side}",
    ),
    (
        "edit_chart_source_shape",
        "{what} must be a list of values or an A1 range, got: {value}",
    ),
    (
        "edit_chart_source_list",
        "{what} must be a list of values, got: {value}",
    ),
    (
        "edit_chart_no_drawing",
        "sheet {sheet} names a drawing part the package does not hold, so the chart was not added",
    ),
    (
        "edit_chart_drawing_no_close",
        "the drawing part {part} has no closing tag to place a chart in",
    ),
    (
        "edit_chart_unreadable",
        "the chart part {part} cannot be read as a chart",
    ),
    (
        "edit_chart_whole_sheet",
        "chart {chart} is the chart sheet {sheet}: it cannot be edited or removed without removing the sheet",
    ),
    (
        "edit_color_digits",
        "color must be {digits} hex digits, with an optional leading \"#\", got: {value}",
    ),
    (
        "edit_column_letters",
        "column must be column letters between A and {last}, got: {value}",
    ),
    (
        "edit_column_past_range",
        "column {column} is past the sheet's used range (A-{last})",
    ),
    (
        "edit_comment_fields_empty",
        "a comment edit must state text, author, initials or date",
    ),
    (
        "edit_comment_many",
        "one call may state at most {max} comments, got: {count}",
    ),
    ("edit_comment_text_empty", "comment text must not be empty"),
    (
        "edit_comment_text_long",
        "a comment's text is longer than {max} characters",
    ),
    (
        "edit_comment_upgraded",
        "[the comment is written in the family's current comment encoding]",
    ),
    (
        "edit_conditional_format_criteria",
        "the {kind} conditional format needs {needs}",
    ),
    (
        "edit_conditional_format_icon_set",
        "icon set name must be one of {sets}, got: {value}",
    ),
    (
        "edit_conditional_format_kind",
        "conditional format kind must be one of {kinds}, got: {kind}",
    ),
    (
        "edit_conditional_format_limit",
        "the sheet already states {count} conditional format rule(s), at the {max} one sheet may state",
    ),
    (
        "edit_conditional_format_operator",
        "conditional format operator must be one of {operators}, got: {operator}",
    ),
    (
        "edit_conditional_format_position",
        "no conditional format rule {position} on {range}: the range has {count} rule(s)",
    ),
    (
        "edit_conditional_format_threshold",
        "a conditional format threshold must be one of {thresholds}, got: {value}",
    ),
    (
        "edit_content_types_no_close",
        "[Content_Types].xml has no <Types> close to hold a part's content type",
    ),
    (
        "edit_docx_addressed_block",
        "a table cell's own text is addressed, a text box's or a field's cached result is not",
    ),
    (
        "edit_docx_addressed_text",
        "a text box's own text and a table cell's are addressed, a field's cached result is not",
    ),
    ("edit_docx_after_empty", "after must not be empty"),
    (
        "edit_docx_anchor_after",
        "an anchored picture needs an after paragraph to stand in",
    ),
    (
        "edit_docx_anchor_axis",
        "the {axis} anchor must be an object carrying relative and offset",
    ),
    (
        "edit_docx_anchor_behind",
        "wrap none needs behind stated as true or false",
    ),
    (
        "edit_docx_anchor_behind_kind",
        "behind must be true or false, got: {value}",
    ),
    (
        "edit_docx_anchor_distance",
        "text distance {side} must be a number of points between 0 and {max}, got: {value}",
    ),
    (
        "edit_docx_anchor_distance_shape",
        "distances must be an object naming left, right, top or bottom",
    ),
    (
        "edit_docx_anchor_offset",
        "the {axis} anchor offset must be a number of points between {min} and {max}, got: {value}",
    ),
    (
        "edit_docx_anchor_relative",
        "the {axis} anchor must be relative to {values}, got: {value}",
    ),
    ("edit_docx_anchor_shape", "anchor must be an object"),
    (
        "edit_docx_anchor_side",
        "wrap side must be one of {values}, got: {value}",
    ),
    (
        "edit_docx_anchor_side_unused",
        "wrap {wrap} takes no side, got: {value}",
    ),
    (
        "edit_docx_anchor_text_box",
        "the text {after} is inside a text box: an {op} after anchors in the document's own paragraphs (a table cell's counts), and a text box's paragraph is a nested one",
    ),
    (
        "edit_docx_anchor_wrap",
        "wrap must be one of {values}, got: {value}",
    ),
    (
        "edit_docx_body_number",
        "the body story has no number other than 1",
    ),
    (
        "edit_docx_bridged",
        "the text {find} reaches across a {markup} in the file: a {markup} is markup of its own, not text an edit addresses, so writing across it would leave it with nothing to belong to — name a fragment on one side of it",
    ),
    (
        "edit_docx_cell_outside",
        "table {table} has no cell at row {row}, column {column}",
    ),
    (
        "edit_docx_cell_scope",
        "{story}, table {table}, row {row}, column {column}",
    ),
    (
        "edit_docx_cell_shape",
        "cell must be an object carrying table, row and column",
    ),
    (
        "edit_docx_cell_story",
        "the named cell is not in the named story — name a cell of the story the edit targets",
    ),
    (
        "edit_docx_column_width",
        "column width must be {bounds} points, got: {value}",
    ),
    (
        "edit_docx_comment_missing",
        "no comment {n}: the document has {count} comment{s}",
    ),
    (
        "edit_docx_comment_story",
        "{op} addresses comments across the whole document, not {story}",
    ),
    (
        "edit_docx_container_last",
        "removing every paragraph holding {find} would leave a {container} with no paragraph — a {container} must keep one",
    ),
    (
        "edit_docx_edited_block",
        "the body's own paragraphs, a table cell's included",
    ),
    (
        "edit_docx_edited_text",
        "the body's own text, a text box's and a table cell's included",
    ),
    (
        "edit_docx_find_absent",
        "the text {find} is not in {story} — {addressed}",
    ),
    (
        "edit_docx_find_across",
        "the text {find} is not in {story}: the fragment reaches across a paragraph boundary, and an edit addresses one paragraph at a time",
    ),
    (
        "edit_docx_find_break",
        "the text {find} is not in {story}: {reason}",
    ),
    (
        "edit_docx_find_contents",
        "the text {find} is not in {story}: it is in this document's table of contents, which an edit does not change — its entries and their page numbers are the table's own field result, and an edit addresses {edited}",
    ),
    ("edit_docx_find_empty", "find must not be empty"),
    (
        "edit_docx_find_equation",
        "the text {find} is not in {story}: it is an equation's own text, which the reading prints as the equation it states and an edit does not address",
    ),
    (
        "edit_docx_find_indent",
        "the text {find} is not in {story}: the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for {trimmed}",
    ),
    (
        "edit_docx_find_label",
        "the text {find} is not in {story}: {mark} is a label the reader prints, not text in the file",
    ),
    (
        "edit_docx_find_revised",
        "the text {find} is not in {story}: it is text a tracked revision holds, which the reading prints as revised rather than as live text, and an edit addresses the runs it holds today",
    ),
    (
        "edit_docx_font_control",
        "a font name must not contain control characters, got: {value}",
    ),
    (
        "edit_docx_font_table_root",
        "the document's font table cannot be written into: it has no <fonts> root element",
    ),
    (
        "edit_docx_font_theme",
        "a theme reference is not a font name: {value}",
    ),
    (
        "edit_docx_format_no_property",
        "format_text needs at least one of bold, italic, underline, strike, size, color or font",
    ),
    (
        "edit_docx_headers_shape",
        "table headers must be a list of cells",
    ),
    ("edit_docx_insert_empty", "insert must not be empty"),
    (
        "edit_docx_level",
        "level must be a whole number from 0 to {max}, got: {value}",
    ),
    (
        "edit_docx_level_without_list",
        "level needs a list to belong to — name \"list\" as {values} beside it",
    ),
    (
        "edit_docx_list_value",
        "list must be {values}, or false to take the paragraph's list away, got: {value}",
    ),
    (
        "edit_docx_listed_heading",
        "the text {find} is in a heading this document's table of contents lists — an edit cannot rewrite the table's own entries, so changing the heading would leave the table disagreeing with it; leave that heading as it is, and have a document this tool creates write the table from the headings you want",
    ),
    (
        "edit_docx_nested",
        "the document holds {depth} paragraphs open at once, and the engine walks at most {max}",
    ),
    (
        "edit_docx_no_body",
        "{story} has no root element to add a paragraph to",
    ),
    (
        "edit_docx_no_body_anchor",
        "{story} has no root element, so there is nothing to place an {op} after",
    ),
    (
        "edit_docx_no_property",
        "format_paragraph needs at least one of align, style, indent_left, indent_right, indent_first_line, spacing_before, spacing_after, line_spacing or list",
    ),
    (
        "edit_docx_no_style",
        "the document defines no paragraph style named {name} — it defines {names} — hint: a built-in name such as Normal or Heading 1 always works",
    ),
    (
        "edit_docx_no_styles",
        "the document defines no paragraph styles, so {name} cannot be resolved — hint: a built-in name such as Normal or Heading 1 always works",
    ),
    (
        "edit_docx_numbering_root",
        "the document's numbering part cannot be written into: its <w:numbering> root is missing or never closed",
    ),
    (
        "edit_docx_occurrence_absent",
        "{find} occurs {count} time{s}, so occurrence {number} does not exist",
    ),
    (
        "edit_docx_occurrence_outside_cell",
        "{find} occurrence {number} is in {story}, outside the selected cell",
    ),
    (
        "edit_docx_occurrence_shape",
        "occurrence must be a whole number of at least 1 or \"all\", got: {value}",
    ),
    (
        "edit_docx_page_break",
        "the paragraph holding {find} holds a page break, and removing it would delete the page break — remove its text instead, with remove_text",
    ),
    (
        "edit_docx_page_cell",
        "{op} addresses the document's sections, not a table cell",
    ),
    (
        "edit_docx_page_columns",
        "columns must be a whole number of at least 1, got: {value}",
    ),
    (
        "edit_docx_page_columns_max",
        "a section may state at most {max} columns, got: {count}",
    ),
    (
        "edit_docx_page_dimensions",
        "page width and height must be positive numbers of points",
    ),
    (
        "edit_docx_page_margin",
        "{side} margin must be a number between 0 and {max} {unit}, got: {value}",
    ),
    (
        "edit_docx_page_no_area",
        "the page size and margins leave no text area",
    ),
    (
        "edit_docx_page_orientation",
        "orientation must be portrait or landscape, got: {value}",
    ),
    ("edit_docx_page_shape", "{what} must be an object"),
    (
        "edit_docx_page_size",
        "unknown paper size {value} — hint: use {names}",
    ),
    (
        "edit_docx_page_size_shape",
        "size must be a paper name or an object carrying width and height",
    ),
    (
        "edit_docx_page_start",
        "section start must be one of {values}, got: {value}",
    ),
    (
        "edit_docx_page_story",
        "{op} addresses the document's body, not {story}",
    ),
    (
        "edit_docx_page_unit",
        "margin unit must be one of {units}, got: {value}",
    ),
    (
        "edit_docx_picture_carrier",
        "picture {number} sits in a {carrier} whose markup cannot be rewritten safely",
    ),
    (
        "edit_docx_picture_missing",
        "there is no picture {number} in {story}: it has {count} picture{s} ({list})",
    ),
    (
        "edit_docx_picture_outside",
        "picture {number} is not inside {story}",
    ),
    (
        "edit_docx_points",
        "{key} must be {bounds} points, got: {value}",
    ),
    (
        "edit_docx_position",
        "position must be \"after\" or \"before\", got: {value}",
    ),
    (
        "edit_docx_row_shape",
        "every table row must be a list of cells",
    ),
    (
        "edit_docx_section_break",
        "the paragraph holding {find} ends a section, and removing it would delete the section break — remove its text instead, with remove_text",
    ),
    (
        "edit_docx_section_break_after",
        "a section break needs an after anchor in the document",
    ),
    (
        "edit_docx_section_break_table",
        "the text {after} is inside a table: a section break after anchors in the document's own paragraphs, not a table cell",
    ),
    (
        "edit_docx_section_missing",
        "there is no section {number}: the document has {count}",
    ),
    (
        "edit_docx_selector_cell",
        "{op} does not take a cell selector",
    ),
    (
        "edit_docx_selector_occurrence",
        "{op} does not take an occurrence selector",
    ),
    (
        "edit_docx_story_kind",
        "story kind must be one of {kinds}, got: {value}",
    ),
    (
        "edit_docx_story_missing",
        "there is no {kind} story {number}: the document has {count}",
    ),
    (
        "edit_docx_story_no_body",
        "the document has no body to attach {kind} to",
    ),
    (
        "edit_docx_story_number",
        "story number must be a whole number of at least 1, got: {value}",
    ),
    (
        "edit_docx_story_root",
        "the story part cannot be written into: it has no <{name}> root element",
    ),
    (
        "edit_docx_story_shape",
        "story must be an object carrying kind and, optionally, number",
    ),
    (
        "edit_docx_style_not_paragraph",
        "{name} is the document's {kind} style, and paragraph formatting needs a paragraph style",
    ),
    (
        "edit_docx_table_column_merged",
        "column {column} is inside a merged cell",
    ),
    (
        "edit_docx_table_column_missing",
        "table {table} has no column {column}: it has {count}",
    ),
    (
        "edit_docx_table_column_span",
        "column {column} is inside a cell that spans more than one column",
    ),
    (
        "edit_docx_table_contents",
        "that would remove the document's table of contents",
    ),
    (
        "edit_docx_table_dangling",
        "that would remove {what} the document still references: {names}",
    ),
    (
        "edit_docx_table_empty",
        "a table needs at least one row or one heading",
    ),
    (
        "edit_docx_table_empty_result",
        "that would leave the table with no {what}",
    ),
    (
        "edit_docx_table_last_column",
        "the table already has {count} columns, so adding one would pass the cap of {max}",
    ),
    (
        "edit_docx_table_merge_overlap",
        "the merge overlaps a merge the table already states",
    ),
    (
        "edit_docx_table_merge_reversed",
        "the merge's first cell comes after its last",
    ),
    (
        "edit_docx_table_merge_single",
        "a merge needs at least two cells",
    ),
    (
        "edit_docx_table_missing",
        "there is no table {number}: the document has {count} table{s}",
    ),
    (
        "edit_docx_table_range_shape",
        "the merge must name from and to as {row, column} objects",
    ),
    (
        "edit_docx_table_row_missing",
        "table {table} has no row {row}: it has {count}",
    ),
    (
        "edit_docx_table_split_unmerged",
        "the cell at row {row}, column {column} is not merged",
    ),
    ("edit_docx_table_story", "table {table} is not in {story}"),
    (
        "edit_docx_table_toc_heading",
        "that would remove a heading the table of contents lists: {find}",
    ),
    ("edit_docx_unknown", "unknown docx edit: {op}"),
    (
        "edit_drawing_no_close",
        "the drawing part {part} has no </xdr:wsDr> to place a picture in",
    ),
    (
        "edit_element_unclosed",
        "{what} holds <{name}> opened and never closed, so it cannot be edited safely",
    ),
    (
        "edit_filter_column_outside",
        "filter column {column} is outside the range {range}",
    ),
    (
        "edit_filter_criteria",
        "a filter criterion must be a value list, a custom comparison or a top-N, got: {value}",
    ),
    (
        "edit_filter_duplicate_column",
        "filter column {column} appears more than once in the range {range}",
    ),
    (
        "edit_filter_removed_note",
        "the filter was removed; rows it hid stay hidden",
    ),
    ("edit_filter_shape", "a filter needs a range or a table"),
    (
        "edit_filter_table_missing",
        "no table on {sheet} has the range {range}",
    ),
    (
        "edit_filter_table_name_missing",
        "no table on {sheet} is named {name}",
    ),
    ("edit_find_field", "a field's cached result"),
    ("edit_find_layout", "layout or master text"),
    (
        "edit_find_unaddressed",
        "the text {find} is not in {story}: it is {what}, which an edit does not address",
    ),
    ("edit_font_empty", "font must not be empty"),
    (
        "edit_font_too_long",
        "font must be at most {max} characters, got: {length}",
    ),
    (
        "edit_format_column_no_property",
        "a format_cells column target names no width_chars or style property — hint: name width_chars or at least one of {properties}",
    ),
    (
        "edit_format_no_property",
        "a format_cells range target names no property — hint: name at least one of font, size, bold, italic, underline, strike, color, fill, border, align, vertical, wrap or number_format",
    ),
    (
        "edit_format_row_no_property",
        "a format_cells row target names no height_points or style property — hint: name height_points or at least one of {properties}",
    ),
    (
        "edit_format_target_many",
        "a format_cells edit names more than one target ({targets}), but takes exactly one",
    ),
    (
        "edit_format_target_missing",
        "a format_cells edit needs one of range, column or row",
    ),
    (
        "edit_format_widened",
        "[the range {range} was widened to {widened}: {merge}]",
    ),
    (
        "edit_format_widened_many",
        "those cells are covered by {count} merged cells",
    ),
    ("edit_format_widened_one", "those cells are one merged cell"),
    (
        "edit_formula_malformed",
        "the formula input is not a moment and a seed: {reason}",
    ),
    (
        "edit_formula_shape",
        "cell {reference}: an object value must be {\"formula\": \"SUM(A1:A2)\"}",
    ),
    (
        "edit_formula_uncomputed",
        "{count} formula value{s} could not be computed; the workbook asks for a recalculation",
    ),
    (
        "edit_formula_unwritten",
        "a computed value could not be written, so the workbook asks for a recalculation",
    ),
    (
        "edit_freeze_shape",
        "a freeze needs a cell, rows and columns, or split offsets",
    ),
    (
        "edit_height_span",
        "height_points must be {bounds} points, got: {value}",
    ),
    (
        "edit_hidden_columns_limit",
        "hiding {count} columns passes the {max} columns one edit may hide",
    ),
    (
        "edit_hidden_rows_limit",
        "hiding {count} rows passes the {max} rows one edit may hide",
    ),
    (
        "edit_hidden_selection",
        "set_hidden needs rows or columns, got none",
    ),
    (
        "edit_hide_all_rows",
        "hiding these rows would leave every row of {sheet} hidden",
    ),
    (
        "edit_hyperlink_alone",
        "a created cell with a hyperlink also needs a value or a formula",
    ),
    (
        "edit_hyperlink_kind",
        "hyperlink kind must be external, file or location, got: {kind}",
    ),
    (
        "edit_hyperlink_range_partial",
        "a hyperlink covering {range} must name the whole range, got: {target}",
    ),
    (
        "edit_hyperlink_shape",
        "a hyperlink must be an object carrying kind and target, got: {value}",
    ),
    (
        "edit_hyperlink_split",
        "clearing {cell} split link {range} into {count} hyperlink(s) over {ranges}",
    ),
    (
        "edit_hyperlink_target_control",
        "a hyperlink target cannot carry a control character",
    ),
    (
        "edit_hyperlink_target_empty",
        "a hyperlink target cannot be empty",
    ),
    (
        "edit_hyperlink_target_file_path",
        "an external hyperlink target cannot start with '/': that spelling is a file target",
    ),
    (
        "edit_image_extension",
        "only PNG, JPEG or WebP images can be embedded, got: {name}",
    ),
    (
        "edit_image_implied_span",
        "an image's {side} implied by its {other} must be {bounds} points, got: {points}",
    ),
    ("edit_image_label_jpeg", "JPEG"),
    ("edit_image_label_png", "PNG"),
    ("edit_image_label_webp", "WebP"),
    (
        "edit_image_no_drawing",
        "sheet {sheet} names a drawing part the package does not hold, so the picture was not added",
    ),
    (
        "edit_image_not_whole",
        "cannot embed {name} as a {label} image: the file's bytes are not a whole {label} image",
    ),
    (
        "edit_image_side_span",
        "an image's width and height must be {bounds} points, got: {side}",
    ),
    (
        "edit_image_unreadable",
        "cannot read {name} — the file is not readable",
    ),
    (
        "edit_input_missing",
        "the {operation} operation needs an \"input\"",
    ),
    (
        "edit_kind_absolute_anchors",
        "the absolutely anchored objects",
    ),
    ("edit_kind_chart_series", "the charts' series"),
    ("edit_kind_defined_names", "the workbook's defined names"),
    ("edit_kind_external", "the external-workbook references"),
    ("edit_kind_formulas", "the workbook's {count} formula{s}"),
    ("edit_kind_links", "the sheets' links"),
    (
        "edit_kind_other_sheets",
        "the other sheets' formulas naming this sheet",
    ),
    ("edit_kind_pivot_cache", "the pivot caches"),
    ("edit_kind_pivot_tables", "the pivot tables' locations"),
    (
        "edit_kind_rule_formulas",
        "the sheets' conditional-format and data-validation formulas",
    ),
    ("edit_kind_sparklines", "the sheets' sparklines"),
    ("edit_kind_table_formulas", "the sheets' table formulas"),
    ("edit_kind_table_ranges", "the sheet's table ranges"),
    (
        "edit_kind_three_dimensional",
        "the three-dimensional references",
    ),
    (
        "edit_kind_unreadable_formulas",
        "the formulas it cannot read",
    ),
    (
        "edit_left_note",
        "[the {what} left {kinds} as the document states]",
    ),
    (
        "edit_list_too_many",
        "a call may carry at most {max} edits, got: {count}",
    ),
    (
        "edit_merge_already",
        "sheet {sheet} already has {label} merged — hint: unmerge {ref} first, or name a range that is not merged",
    ),
    ("edit_merge_none", "none"),
    (
        "edit_merge_one_cell",
        "the range {label} covers one cell, and a merge needs at least two — hint: name a range like A1:B2",
    ),
    (
        "edit_merge_overlaps",
        "the range {label} overlaps {ref}, which sheet {sheet} already has merged — hint: unmerge {ref} first",
    ),
    (
        "edit_merge_unreadable",
        "sheet {sheet} holds a merge whose range cannot be read, so a merge into it was refused rather than written over it",
    ),
    (
        "edit_move_no_close",
        "the workbook's sheet list has no close to place the moved sheet before",
    ),
    (
        "edit_move_no_position",
        "no position {to}: this workbook has {count} sheet{s}",
    ),
    (
        "edit_move_same_position",
        "sheet {sheet} is already at position {to} — moving it there would change nothing",
    ),
    (
        "edit_name_collision",
        "a defined name cannot be named {name}: it would collide with {what}",
    ),
    ("edit_name_column", "a structured-reference column"),
    (
        "edit_name_dangling",
        "[the defined name {name} was removed, leaving {kinds} naming it]",
    ),
    ("edit_name_function", "a function name"),
    ("edit_name_in_scope", " on sheet {sheet}"),
    (
        "edit_name_in_use",
        "the defined name {name} is used by {kinds} — hint: pass force: true to remove it anyway",
    ),
    (
        "edit_name_missing",
        "there is no defined name {name}{scope}: this workbook has {names}",
    ),
    ("edit_name_none", "none"),
    (
        "edit_name_ref_error",
        "[the defined name{s} {names} became #REF!]",
    ),
    (
        "edit_name_reference",
        "a defined name's reference must be formula text, got: {reference}",
    ),
    ("edit_name_same_scope", "a defined name in the same scope"),
    ("edit_name_scope", "another scope's name"),
    ("edit_name_scoped", "{name} (sheet \"{sheet}\")"),
    (
        "edit_name_shape",
        "a defined name must start with a letter, an underscore or a backslash, hold only letters, digits, periods and underscores beyond that, and not be a cell reference or a reserved name, got: {name}",
    ),
    ("edit_name_sheet", "a sheet name"),
    ("edit_name_table", "a table name"),
    (
        "edit_no_content_types",
        "cannot edit {name}: it has no [Content_Types].xml part",
    ),
    (
        "edit_no_family_part",
        "cannot edit {name}: it holds no document, workbook or presentation part, so it is not a .{family} package",
    ),
    ("edit_null_value", "null"),
    (
        "edit_number_format_empty",
        "number_format must not be empty",
    ),
    (
        "edit_number_format_too_long",
        "a number format must be at most {max} characters, got: {length}",
    ),
    (
        "edit_number_minimum",
        "{what} must be a whole number of at least 1, got: {value}",
    ),
    (
        "edit_only_sheet",
        "sheet {sheet} is the workbook's only sheet, and a workbook keeps at least one",
    ),
    (
        "edit_only_visible_sheet",
        "sheet {sheet} is the workbook's only visible sheet, and a workbook keeps at least one",
    ),
    (
        "edit_open_unreadable",
        "{name} is not a readable .{kind} package: {message}",
    ),
    (
        "edit_part_rewrite_unsafe",
        "the part {name} cannot be rewritten to the engine's spelling: {reason}",
    ),
    (
        "edit_pivot_aggregation_unknown",
        "unknown pivot aggregation {aggregation}: the aggregations are {aggregations}",
    ),
    (
        "edit_pivot_cache_shared",
        "[the pivot cache is also used by {pivots}, so it was kept]",
    ),
    (
        "edit_pivot_columns_list",
        "columns must be a list of field names, got: {value}",
    ),
    (
        "edit_pivot_default_cell",
        "a pivot table needs a cell to sit at",
    ),
    (
        "edit_pivot_display_occupied",
        "a pivot table cannot be created over {cells}, which holds values",
    ),
    (
        "edit_pivot_display_cells_max",
        "the pivot table display would cover {count} cells, more than the {max} one pivot may cover",
    ),
    (
        "edit_pivot_field_unknown",
        "the source range {range} has no field {field}: it has {fields}",
    ),
    (
        "edit_pivot_fields_max",
        "a pivot table may state at most {max} fields, got {count}",
    ),
    (
        "edit_pivot_fields_none",
        "a pivot table needs at least one field in rows, columns or values",
    ),
    (
        "edit_pivot_filter_shape",
        "a pivot filter must be a field name or a {field, items} object, got: {value}",
    ),
    (
        "edit_pivot_filters_list",
        "filters must be a list, got: {value}",
    ),
    ("edit_pivot_grand_total", "Grand Total"),
    (
        "edit_pivot_grow_occupied",
        "changing the pivot table {name} would grow its displayed area into {cells}, which holds values",
    ),
    (
        "edit_pivot_inside_display",
        "the cell {cell} is inside the displayed area {range} of the pivot table {name}; change the pivot table instead",
    ),
    (
        "edit_pivot_item_ambiguous",
        "field {field} has more than one value shortened to {item}; name the whole value: its values are {items}",
    ),
    (
        "edit_pivot_item_unknown",
        "field {field} has no value {item}: its values are {items}",
    ),
    (
        "edit_pivot_items_shape",
        "a pivot filter's items must be a list, got: {value}",
    ),
    (
        "edit_pivot_layout_missing",
        "a pivot change states rows, columns and values",
    ),
    (
        "edit_pivot_missing",
        "there is no pivot table {pivot} on {where}: it has {names}",
    ),
    (
        "edit_pivot_name_duplicate",
        "a pivot table named {name} already exists: the workbook has {names}",
    ),
    (
        "edit_pivot_name_empty",
        "a pivot table name must not be empty",
    ),
    (
        "edit_pivot_note",
        "[pivot tables this call did not change kept their cached values — the changed cells are not recomputed into them, so a pivot that reads those cells keeps the values it had]",
    ),
    (
        "edit_pivot_recompute_skipped",
        "[the pivot table {name} was not recomputed: {reason}]",
    ),
    (
        "edit_pivot_records_max",
        "the pivot source {range} holds {count} records, more than the {max} one pivot may hold",
    ),
    (
        "edit_pivot_rows_list",
        "rows must be a list of field names, got: {value}",
    ),
    (
        "edit_pivot_selection_max",
        "a pivot filter may select at most {max} items, got {count}",
    ),
    (
        "edit_pivot_sheet_deleted",
        "[the pivot table {name} was removed with its sheet {sheet}]",
    ),
    (
        "edit_pivot_shrink_cleared",
        "[the pivot table {name} no longer displays {range}; the cells it covered were cleared]",
    ),
    (
        "edit_pivot_source_cells_max",
        "the pivot source {range} covers {count} cells, more than the {max} one pivot may read",
    ),
    (
        "edit_pivot_source_deleted",
        "[the pivot table {name} on {sheet} was removed because its source sheet {source} was deleted; its displayed values in {range} were removed]",
    ),
    (
        "edit_pivot_source_missing",
        "a pivot table needs a source range",
    ),
    (
        "edit_pivot_tables_max",
        "the workbook would hold {count} pivot tables, more than the {max} one package may hold",
    ),
    (
        "edit_pivot_unsupported",
        "cannot change the pivot table {name}: it carries {features}, which the engine does not compute; it can be removed",
    ),
    (
        "edit_pivot_value_shape",
        "a pivot value needs a field and an aggregation, got: {value}",
    ),
    (
        "edit_pivot_values_list",
        "values must be a list of field and aggregation objects, got: {value}",
    ),
    (
        "edit_pptx_add_after_unlisted",
        "a slide cannot be placed after slide {after}: the presentation's slide list does not number its slides the way the reader shows them",
    ),
    (
        "edit_pptx_after_table",
        "the text {find} is inside a table on slide {slide}: after names the slide's own text, so address the cell with table, row and cell",
    ),
    (
        "edit_pptx_already_there",
        "slide {slide} is already at position {to} — moving it there would change nothing",
    ),
    (
        "edit_pptx_bullets_many",
        "a slide may hold at most {max} bullets, got: {count}",
    ),
    ("edit_pptx_bullets_not_list", "bullets must be a list"),
    (
        "edit_pptx_cell_address",
        "a table cell is addressed by table, row and cell together",
    ),
    (
        "edit_pptx_cell_after",
        "a cell is addressed by table, row and cell, and after names the slide's own text, so the two cannot be given together",
    ),
    (
        "edit_pptx_cell_no_body",
        "the cell in row {row}, cell {cell} of table {table} has no text body to write into",
    ),
    (
        "edit_pptx_cell_op",
        "a table cell is addressed by add_paragraph and remove_paragraph; this operation addresses every match on the slide, table cells included",
    ),
    (
        "edit_pptx_comment_initials",
        "a deck comment's initials need an author",
    ),
    (
        "edit_pptx_comment_missing",
        "no comment {n} on slide {slide}: the slide has {count} comment{s}",
    ),
    (
        "edit_pptx_copy_outside",
        "slide {slide} is stored outside {directory}, so a copy of it cannot be placed among the presentation's other slides",
    ),
    (
        "edit_pptx_delete_unlisted",
        "slide {slide} cannot be deleted: the presentation's slide list does not name it",
    ),
    (
        "edit_pptx_duplicate_unlisted",
        "the presentation's slide list does not number its slides the way the reader shows them, so a slide cannot be duplicated",
    ),
    ("edit_pptx_find_absent", "the text {find} is not {where}"),
    (
        "edit_pptx_find_across",
        "the text {find} is not {where}: the fragment reaches across a paragraph boundary, and {what} addresses one paragraph at a time",
    ),
    (
        "edit_pptx_find_break",
        "the text {find} is not {where}: {reason}",
    ),
    (
        "edit_pptx_find_diagram",
        "the text {find} is inside a diagram on slide {slide}, whose text a presentation edit does not change",
    ),
    (
        "edit_pptx_find_equation",
        "the text {find} is not {where}: it is an equation's own text, which the reading prints as the equation it states and an edit does not address",
    ),
    (
        "edit_pptx_find_indent",
        "the text {find} is not {where}: the fragment's leading whitespace is either the indentation the reader prints under a block or whitespace the file's text does not hold — search for {trimmed}",
    ),
    (
        "edit_pptx_find_label",
        "the text {find} is not {where}: {label} is a label the reader prints, not {not_text}",
    ),
    (
        "edit_pptx_find_notes",
        "the text {find} is in the speaker notes of slide {slide}, which a slide text op does not edit (replace_notes and remove_notes do)",
    ),
    (
        "edit_pptx_format_no_property",
        "format_text needs at least one of bold, italic, underline, strike, size, color or align",
    ),
    (
        "edit_pptx_fraction",
        "{name} must be {bounds}, got: {value}",
    ),
    (
        "edit_pptx_layout_duplicate",
        "the name {name} names {count} layouts; the first, {position}, is used",
    ),
    (
        "edit_pptx_layout_frame",
        "neither layout {layout} nor its master states a frame for the {placeholder} placeholder, so the slide places it itself",
    ),
    (
        "edit_pptx_layout_no_body",
        "layout {layout} has no placeholder that holds bullets: its placeholders are {placeholders}",
    ),
    (
        "edit_pptx_layout_no_title",
        "layout {layout} has no title placeholder, so a title cannot be placed on it: its placeholders are {placeholders}",
    ),
    (
        "edit_pptx_layout_none",
        "the presentation carries no slide layout, so the slide is placed by the engine itself",
    ),
    (
        "edit_pptx_layout_spare",
        "layout {layout} has {count} content placeholders: the bullets went in the first, and it leaves {rest} empty",
    ),
    (
        "edit_pptx_layout_type",
        "layout must be the name a layout states or its position, got: {value}",
    ),
    (
        "edit_pptx_layout_used",
        "the slide was built on layout {position} {name}, the presentation's default",
    ),
    ("edit_pptx_miss_not_text_notes", "text in the notes"),
    ("edit_pptx_miss_not_text_slide", "text on the slide"),
    ("edit_pptx_miss_what_notes", "a notes edit"),
    ("edit_pptx_miss_what_slide", "a slide text op"),
    (
        "edit_pptx_miss_where_cell",
        "in row {row}, cell {cell} of table {table} on slide {slide}",
    ),
    (
        "edit_pptx_miss_where_notes",
        "in the speaker notes of slide {slide}",
    ),
    ("edit_pptx_miss_where_slide", "on slide {slide}"),
    (
        "edit_pptx_move_unlisted",
        "the presentation's slide list does not number its slides the way the reader shows them, so a slide cannot be moved",
    ),
    (
        "edit_pptx_no_cell",
        "no cell {cell} in row {row} of table {table}: it has {count} cell(s)",
    ),
    (
        "edit_pptx_no_layout",
        "the presentation has no slide layout, so no layout can be named for the new slide",
    ),
    (
        "edit_pptx_no_layout_named",
        "no layout named {name}: this presentation has {layouts}",
    ),
    (
        "edit_pptx_no_layout_position",
        "no layout {position}: this presentation has {count} layout(s)",
    ),
    (
        "edit_pptx_no_notes",
        "slide {slide} has no speaker notes to {action}",
    ),
    (
        "edit_pptx_no_notes_master",
        "the presentation has no notes master, so a notes slide cannot be created for it",
    ),
    (
        "edit_pptx_no_position",
        "no position {to}: this presentation has {count} slide(s)",
    ),
    (
        "edit_pptx_no_row",
        "no row {row} in table {table}: it has {count} row(s)",
    ),
    (
        "edit_pptx_no_shape_tree_chart",
        "the slide has no shape tree to place a chart in",
    ),
    (
        "edit_pptx_no_shape_tree_image",
        "the slide has no shape tree to place an image in",
    ),
    (
        "edit_pptx_no_shape_tree_table",
        "the slide has no shape tree to place a table in",
    ),
    (
        "edit_pptx_no_slide",
        "no slide {number}: this presentation has {count} slide(s)",
    ),
    (
        "edit_pptx_no_slide_list",
        "the presentation has no slide list to add a slide to",
    ),
    (
        "edit_pptx_no_table",
        "no table {table}: slide {slide} has {count} table(s)",
    ),
    (
        "edit_pptx_no_text_body",
        "the slide has no text body to add a paragraph to",
    ),
    (
        "edit_pptx_not_whole",
        "{key} must be a whole number, and {value} is not one",
    ),
    (
        "edit_pptx_notes_missing",
        "slide {slide} declares speaker notes ({part}) the presentation does not hold, so a copy of it cannot have notes of its own",
    ),
    (
        "edit_pptx_notes_no_body",
        "the notes of slide {slide} have no body to add a paragraph to",
    ),
    (
        "edit_pptx_only_slide",
        "the presentation's only slide cannot be deleted",
    ),
    (
        "edit_pptx_remove_last",
        "removing {find} would leave a shape's text body with no paragraph — a text body must keep one",
    ),
    (
        "edit_pptx_rows_not_arrays",
        "a table's rows must be arrays of cells",
    ),
    (
        "edit_pptx_table_empty",
        "the table states no rows and no headers — hint: give it at least one row or one header",
    ),
    ("edit_pptx_unknown", "unknown pptx edit: {op}"),
    (
        "edit_print_area_empty",
        "print_area must name at least one A1:B2 range, got: {value}",
    ),
    (
        "edit_print_area_range",
        "print_area range must be an A1:B2 range on sheet {sheet}, got: {value}",
    ),
    (
        "edit_print_area_shape",
        "print_area must be an A1:B2 range or a list of them",
    ),
    (
        "edit_print_area_sheet",
        "print_area must name cells on sheet {sheet}, got: {value}",
    ),
    ("edit_property_unknown", "{what} has no property {name}"),
    (
        "edit_range_cap",
        "the range {label} covers {cells} cells, more than the {max} one format may name",
    ),
    (
        "edit_range_conditional_format",
        "conditional format's range",
    ),
    ("edit_range_data_validation", "data validation's range"),
    (
        "edit_range_extended_conditional_format",
        "extended conditional format's range",
    ),
    (
        "edit_range_extended_data_validation",
        "extended data validation's range",
    ),
    ("edit_range_ignored_error", "ignored error"),
    ("edit_range_protected", "protected range"),
    ("edit_range_selection", "selection"),
    (
        "edit_range_shape",
        "range must be an A1 address or an A1:B2 range, got: {range}",
    ),
    ("edit_reached_bookmark", "a bookmark"),
    ("edit_reached_comment", "a comment"),
    ("edit_reached_endnote", "an endnote reference"),
    ("edit_reached_footnote", "a footnote reference"),
    ("edit_reached_hyperlink", "a hyperlink"),
    ("edit_reached_page_break", "a page break"),
    ("edit_reached_revision", "an unaccepted tracked change"),
    ("edit_reached_section_break", "a section break"),
    (
        "edit_ref_error_note",
        "[the {what} turned {kinds} into #REF!]",
    ),
    (
        "edit_relationships_unreadable",
        "the relationships of {part} are not readable",
    ),
    (
        "edit_revision_bad",
        "revisions must be a list of positive whole numbers, got: {value}",
    ),
    (
        "edit_revision_empty",
        "revisions must name at least one revision; omit it to resolve every revision",
    ),
    (
        "edit_revision_inside",
        "the edit would land inside {count} unaccepted tracked change{s}: {kinds}",
    ),
    (
        "edit_revision_missing",
        "no revision {n}: {story} has {count} unaccepted tracked change{s}",
    ),
    ("edit_row_address", "the row {number}"),
    (
        "edit_row_number",
        "row must be a whole number between 1 and {max}, got: {value}",
    ),
    (
        "edit_row_past_range",
        "row {row} is past the sheet's used range (1-{max})",
    ),
    (
        "edit_rows_not_ordered",
        "{where} are not in address order and one of them states no address of its own, so reordering them would move what it holds",
    ),
    (
        "edit_rows_unclosed",
        "the sheet part holds a <row> opened and never closed, so its rows cannot be read",
    ),
    (
        "edit_scoped_names_gone",
        "[the workbook's sheet-scoped names for {sheet} went with the sheet]",
    ),
    ("edit_selector_changed", "[changed {count} {unit}]"),
    (
        "edit_set_cell_no_value",
        "set_cell needs a value — hint: use the format_cells op to change only a cell's formatting",
    ),
    (
        "edit_set_cell_range",
        "set_cell names one cell; a range needs a hyperlink, got: {cell}",
    ),
    (
        "edit_sheet_exists",
        "a sheet named {name} already exists — hint: pick a name no sheet uses, ignoring case",
    ),
    (
        "edit_sheet_fit",
        "fit_to_width and fit_to_height must be whole numbers between 1 and {max}, got: {value}",
    ),
    (
        "edit_sheet_fit_boolean",
        "fit_to_page must be true or false, got: {value}",
    ),
    (
        "edit_sheet_fit_combination",
        "fit_to_width and fit_to_height need fit_to_page on: leave fit_to_page out or state it as true",
    ),
    (
        "edit_sheet_is_chart",
        "the sheet {name} is a chart sheet, and this tool edits worksheets only",
    ),
    (
        "edit_sheet_last_column",
        "sheet {sheet} reaches the last column ({last}), so an insert would push a column past the sheet's grid",
    ),
    (
        "edit_sheet_last_row",
        "sheet {sheet} reaches the last row ({max}), so an insert would push a row past the sheet's grid",
    ),
    (
        "edit_sheet_list_missing",
        "the workbook has no sheet list to add a sheet to",
    ),
    (
        "edit_sheet_margin",
        "{side} margin must be a number between {min} and {max} {unit}, got: {value}",
    ),
    (
        "edit_sheet_margins_shape",
        "margins must be an object naming sides",
    ),
    (
        "edit_sheet_missing",
        "there is no sheet named {name}: this workbook has {sheets}",
    ),
    (
        "edit_sheet_name_forbidden",
        "{where}: a sheet name must not contain any of {forbidden}, got: {name}",
    ),
    (
        "edit_sheet_name_length",
        "{where}: a sheet name must be 1 to {max} characters, got: {name}",
    ),
    (
        "edit_sheet_name_text",
        "{where}: a sheet name must be text, got: {value}",
    ),
    ("edit_sheet_no_columns", "sheet {sheet} has no columns"),
    (
        "edit_sheet_no_columns_insert",
        "sheet {sheet} has no columns to insert into",
    ),
    (
        "edit_sheet_no_part",
        "the sheet {name} has no worksheet part: the workbook's relationships do not name one and the package has no {part}",
    ),
    ("edit_sheet_no_rows", "sheet {sheet} has no rows"),
    (
        "edit_sheet_no_rows_insert",
        "sheet {sheet} has no rows to insert into",
    ),
    ("edit_sheet_none", "no sheets"),
    (
        "edit_sheet_not_worksheet",
        "the sheet {name} is not a worksheet, and this tool edits worksheets only",
    ),
    (
        "edit_sheet_page_no_area",
        "the page size and margins leave no text area",
    ),
    (
        "edit_sheet_page_orientation",
        "orientation must be portrait or landscape, got: {value}",
    ),
    (
        "edit_sheet_page_size",
        "unknown paper size {value} — hint: use {names}",
    ),
    (
        "edit_sheet_page_unit",
        "margin unit must be one of {units}, got: {value}",
    ),
    (
        "edit_sheet_part_missing",
        "the sheet {name} names the part {part}, which the package does not have",
    ),
    (
        "edit_sheet_protected",
        "sheet {name} is protected and refuses content edits",
    ),
    (
        "edit_sheet_repeat_address",
        "{address} would be stated twice in the sheet part — two elements claiming one address is a part a reader offers to repair, so this edit was refused rather than written",
    ),
    (
        "edit_sheet_rows_outside",
        "the sheet part states a <row> outside its <sheetData>, or a second <sheetData>: a worksheet holds its rows in one body, which this tool does not edit around",
    ),
    (
        "edit_sheet_scale",
        "scale must be a whole percentage between {min} and {max}, got: {value}",
    ),
    (
        "edit_shift_cut",
        "the {kind} shift at {at} would cut the shared or array formula over {range} — hint: shift outside the formula's range or clear it first",
    ),
    (
        "edit_shift_range_gone",
        "[the deleted {kind} covered the whole {what}, {range}, which is gone with it]",
    ),
    (
        "edit_shift_shared_part",
        "the shift cannot move the shared part {name}: more than one sheet references it, so its comments cannot be attributed",
    ),
    (
        "edit_shift_split_pane",
        "the sheet's split pane keeps its {x} by {y} twip offsets: a row or column count does not move them",
    ),
    (
        "edit_signature_note",
        "[the input carries a digital signature, which was carried through unchanged — the file changed, so the signature no longer matches it]",
    ),
    (
        "edit_size_span",
        "size must be {bounds} points, got: {value}",
    ),
    ("edit_span_above", "greater than {min} and at most {max}"),
    ("edit_span_between", "between {min} and {max}"),
    (
        "edit_styles_no_entry_element",
        "STYLE_BLOCKS states no entry element for the {block} block",
    ),
    (
        "edit_styles_no_relationship",
        "cannot edit {name}: the workbook's relationships cannot name a styles part, so the formatting would sit in a part no reader reads",
    ),
    (
        "edit_styles_no_root_to_write",
        "there is no <styleSheet> root to write a <{name}> block into",
    ),
    (
        "edit_styles_root",
        "the workbook's styles part cannot be written into: its <styleSheet> root is missing or never closed",
    ),
    (
        "edit_table_cell_kind",
        "{what} must be text, a number, a boolean, or an object carrying text, fill or vertical",
    ),
    (
        "edit_table_columns",
        "a table may hold at most {max} columns, got: {count}",
    ),
    ("edit_text_not_text", "{what} must be text"),
    (
        "edit_text_too_long",
        "{what} must be at most {max} characters",
    ),
    ("edit_toggle_boolean", "{toggle} must be true or false"),
    (
        "edit_unmerge_not_merge",
        "the range {label} is not a merge in sheet {sheet}: it has {refs}",
    ),
    (
        "edit_validation_criteria",
        "a {type} validation needs {needs}",
    ),
    (
        "edit_validation_index",
        "no validation {index} on {range}: the range has {count} validation(s)",
    ),
    (
        "edit_validation_limit",
        "the sheet already states {count} validation(s), at the {max} one sheet may state",
    ),
    (
        "edit_validation_operator",
        "validation operator must be one of {operators}, got: {operator}",
    ),
    (
        "edit_validation_type",
        "validation type must be one of {types}, got: {type}",
    ),
    (
        "edit_value_kind",
        "{what} must be text, a number or a boolean",
    ),
    (
        "edit_vertical_value",
        "vertical must be {values}, got: {value}",
    ),
    (
        "edit_width_span",
        "width_chars must be {bounds} characters, got: {value}",
    ),
    (
        "edit_work_over_budget",
        "the edits rewrite about {megabytes} MB of the document's parts, more than one call applies (limit {limit_megabytes} MB) — hint: split the edits into several calls",
    ),
    (
        "edit_worksheet_no_close",
        "the sheet part has no </worksheet> to write a <{name}> into",
    ),
    (
        "edit_worksheet_order",
        "<{name}> has no place in the engine's worksheet order, so nothing was written",
    ),
    (
        "edit_worksheet_root",
        "the sheet part's <worksheet> root is missing or is not the root element",
    ),
    ("edit_wrap_boolean", "wrap must be true or false"),
    (
        "edit_write_failed",
        "the edited package could not be written: {message}",
    ),
    (
        "edit_wrong_family",
        "the {noun} is really a .{family} package, not the .{expected} one its name says — hint: {hint}",
    ),
    ("edit_wrong_family_hint", "use {family}_edit to edit it"),
    (
        "edit_xlsx_comment_initials",
        "a workbook comment does not store initials",
    ),
    (
        "edit_xlsx_comment_missing",
        "no comment {n} on {cell}: the cell has {count} comment{s}",
    ),
    ("engine_failed", "the document engine failed unexpectedly"),
    (
        "fill_closing_mismatch",
        "The tag \"{open}\" is closed by the tag \"{close}\"",
    ),
    (
        "fill_compile_failed",
        "the sample cannot be filled: {reason}",
    ),
    (
        "fill_corrupt_characters",
        "There are some corrupt characters for the field \"{tag}\"",
    ),
    ("fill_delimiters_invalid", "New Delimiters cannot be parsed"),
    (
        "fill_delimiters_repeat",
        "the sample holds delimiter changes that never close and name delimiters an earlier change already restarted the scan with, so filling it would never finish",
    ),
    ("fill_empty_zip", "Empty zip file"),
    (
        "fill_filetype_not_identified",
        "The filetype for this file could not be identified, is this file corrupted ? {message}",
    ),
    ("fill_invalid_xml", "An XML file has invalid xml"),
    (
        "fill_loop_position",
        "The tags \"{tag}\" are misplaced in the document, for example one of them is in a table and the other one outside the table",
    ),
    (
        "fill_loop_unclosed",
        "The loop with tag \"{tag}\" is unclosed",
    ),
    (
        "fill_loop_unopened",
        "The loop with tag \"{tag}\" is unopened",
    ),
    ("fill_malformed_xml", "Malformed xml"),
    (
        "fill_missing_copies",
        "{name} (missing from {copies} copies)",
    ),
    ("fill_missing_more", "{name} (missing from {more} more)"),
    (
        "fill_nested",
        "the sample nests sections {depth} deep, and the engine reads at most {max}",
    ),
    (
        "fill_raw_not_alone",
        "The raw tag \"{tag}\" should be the only text in this paragraph. This means that this tag should not be surrounded by any text or spaces.",
    ),
    (
        "fill_raw_not_in_paragraph",
        "The tag \"{tag}\" is not inside a paragraph, putting raw tags inside an inline loop is disallowed.",
    ),
    (
        "fill_raw_not_text",
        "The value of the raw tag : \"{tag}\" is not a string",
    ),
    (
        "fill_repeat_max",
        "the values add more than {max} copies of the sample's sections",
    ),
    (
        "fill_size_max",
        "the values add more text to the sample's parts than one call fills (limit {limit_megabytes} MB) — hint: fill fewer items at a time",
    ),
    (
        "fill_tag_duplicate_close",
        "The tag ending with \"{tag}\" has duplicate close tags",
    ),
    (
        "fill_tag_duplicate_open",
        "The tag beginning with \"{tag}\" has duplicate open tags",
    ),
    (
        "fill_tag_not_found",
        "No tag \"{element}\" was found at the {side}",
    ),
    (
        "fill_tag_unclosed",
        "The tag beginning with \"{tag}\" is unclosed",
    ),
    (
        "fill_tag_unopened",
        "The tag beginning with \"{tag}\" is unopened",
    ),
    ("fill_unbalanced_loops", "Unbalanced loop tags {tags}"),
    (
        "fill_workbook_sample",
        "its content types name a workbook, so a Word or presentation fill cannot carry the values into it",
    ),
    (
        "fill_write_failed",
        "the filled package could not be written: {message}",
    ),
    ("fill_wrong_family_hint", "rename it to match its content"),
    ("fill_zip_contains", "Zip file contains : {files}"),
    (
        "formula_not_computed",
        "the workbook's formulas were not computed, so no cell shows a computed value, only what the file states",
    ),
    (
        "formula_seed_derived",
        "the random functions used a seed derived from the shape of the document's formulas",
    ),
    (
        "note_box_past_edge",
        "[the {what}'s box reaches past {where} — the part beyond {where}'s edge is not shown on it]",
    ),
    (
        "note_contents_empty",
        "[the table of contents is empty — the document has no headings]",
    ),
    (
        "note_contents_gap_one",
        "[the table of contents has one entry with no page number — the writer could not work out the page it starts on]",
    ),
    (
        "note_contents_gaps",
        "[the table of contents has {count} entries with no page number — the writer could not work out the pages they start on]",
    ),
    (
        "note_docx_added_heading",
        "[the paragraph added after a heading is a heading of its own, and this document's table of contents does not list it]",
    ),
    (
        "note_docx_added_section",
        "[the paragraph the new one follows ends a section, so the new one does not carry its section break]",
    ),
    (
        "note_docx_anchor_flow",
        "[the page view cannot place an anchored picture at its anchor in a note, comment, footer or table cell]",
    ),
    (
        "note_docx_anchor_unresolved",
        "[the picture's {axis} anchor is relative to {relative}, which this answer cannot place without the page view]",
    ),
    (
        "note_docx_contents_stale",
        "[the document's cached table of contents and page references were left as they hold them — an edit does not recompute them]",
    ),
    (
        "note_docx_heading_unlisted",
        "[the paragraph is a heading this document's table of contents does not list]",
    ),
    (
        "note_docx_layout_sections",
        "[the page numbers were computed without some of the document's sections — the layout pass does not lay out columns]",
    ),
    (
        "note_docx_matched_paragraphs",
        "[the fragment matched {count} paragraphs — every one was formatted]",
    ),
    (
        "note_docx_matched_times",
        "[the fragment matched {count} times — every one was formatted]",
    ),
    (
        "note_docx_partial_run",
        "[the fragment covers only part of a run, and a run is the smallest unit formatting is stated on — the rest of that run's text took the formatting too]",
    ),
    (
        "note_docx_picture_rect",
        "[picture {n} lands at ({x}, {y}) points from the page's top-left corner, {width} by {height} points]",
    ),
    (
        "note_docx_reached",
        "[the edit also reached {kinds}, which the call did not name]",
    ),
    (
        "note_docx_replacement_formatting",
        "[the replaced text spanned several differently formatted runs — it took the formatting of the first one]",
    ),
    (
        "note_docx_tracked_on",
        "[the document has tracked changes turned on, and what this call changed is written as plain content, not as a recorded revision]",
    ),
    (
        "note_fill_description_request",
        "[description fields from the request: {fields}]",
    ),
    (
        "note_fill_description_template",
        "[description fields from the template: {fields}]",
    ),
    (
        "note_fill_empty_list",
        "[the section \"{name}\" produced nothing — its value is an empty list]",
    ),
    (
        "note_page_break_after",
        "[a page break after the last block was left out — it would leave the document with an empty last page]",
    ),
    (
        "note_page_break_before",
        "[a page break before the first block was left out — a document does not begin with an empty page]",
    ),
    (
        "note_page_count_gap",
        "[the page count a header or a footer states could not be worked out — {pages} is left blank rather than filled with a number that may be wrong]",
    ),
    ("note_page_noun_many", "pages"),
    ("note_page_noun_one", "page"),
    (
        "note_pdf_past_area",
        "[the {what}'s box reaches past the visible area of {named} — the part beyond is not shown on it]",
    ),
    (
        "note_pptx_paragraph_align",
        "[a paragraph's alignment is the whole paragraph's, so the text beside the named fragment was aligned too]",
    ),
    (
        "note_pptx_partial_run",
        "[the named text is part of a longer run, so the formatting also applied to the rest of that run]",
    ),
    ("note_slide_unreadable", "slide {n} could not be read"),
    (
        "office_metadata_date",
        "\"{key}\" must be a date in the form {form}, got: {value}",
    ),
    (
        "office_metadata_refused",
        "\"{key}\" is not a property an Office document states",
    ),
    (
        "office_metadata_shape",
        "metadata must be an object of document properties, got: {value}",
    ),
    ("office_metadata_text", "\"{key}\" must be text"),
    (
        "office_metadata_too_long",
        "\"{key}\" is longer than {max} characters",
    ),
    (
        "package_part_too_large",
        "the part {name} expands past the {max} bytes one part may hold",
    ),
    (
        "package_too_large",
        "the package's parts together expand past the {max} bytes one package may hold",
    ),
    ("package_unreadable", "the archive could not be read"),
    (
        "part_cut",
        "the part {name} is cut short, so what it states after that point is not read",
    ),
    (
        "part_lost_chunk",
        "the part {name} holds a chunk that is not valid UTF-8, so what it states around it is delivered without it",
    ),
    (
        "part_malformed",
        "the part {name} is not readable XML: {reason}",
    ),
    (
        "part_too_deep",
        "the part {name} nests past the {max} levels a part may hold",
    ),
    ("part_unreadable", "the part {name} could not be read"),
    ("pdf_form_catalogue_field", "{name} ({kind})"),
    ("pdf_form_catalogue_more", ", and more"),
    ("pdf_form_catalogue_none", "no fillable fields"),
    (
        "pdf_form_catalogue_options",
        "{name} ({kind}; options: {options})",
    ),
    (
        "pdf_form_checkbox_value",
        "form field \"{name}\" is a checkbox and takes true or false, got: {value}",
    ),
    (
        "pdf_form_combed_layout",
        "Failed to layout combed text as lineLength={length} is greater than cellCount={cells}",
    ),
    (
        "pdf_form_max_length",
        "Attempted to set text with length={length} for TextField with maxLength={max} and name={name}",
    ),
    (
        "pdf_form_no_choice",
        "form field \"{name}\" offers no choice to select; this document has: {catalogue}",
    ),
    (
        "pdf_form_no_field",
        "no such form field: {name}; this document has: {catalogue}",
    ),
    (
        "pdf_form_not_fillable",
        "form field \"{name}\" cannot take a value — it is not a fillable field; this document has: {catalogue}",
    ),
    (
        "pdf_form_option",
        "form field \"{name}\" takes one of: {options}; got: {value}",
    ),
    (
        "pdf_form_option_failed",
        "form field \"{name}\" cannot take \"{value}\": Attempted to set invalid field value",
    ),
    (
        "pdf_image_unreadable",
        "cannot read {name} as an image: {message}",
    ),
    (
        "pdf_image_webp",
        "a PDF cannot embed {name}: a PDF holds a picture as PNG or JPEG — convert the WebP picture first",
    ),
    (
        "pdf_page_area_inside",
        "\"area\" must lie inside the page and be non-degenerate: its x and y must leave room for its width and height, and both must be positive",
    ),
    (
        "pdf_page_area_shape",
        "\"area\" must be an object of x, y, width and height, as fractions of the page",
    ),
    (
        "pdf_page_area_side",
        "\"area.{side}\" must be {bounds} of the page, got: {value}",
    ),
    (
        "pdf_page_count_limit",
        "the request names {count} pages, more than one call takes (limit {limit})",
    ),
    (
        "pdf_page_degrees",
        "\"degrees\" must be a multiple of {step}, got: {degrees}",
    ),
    (
        "pdf_page_encrypted",
        "{name} is password-protected — the tool cannot open an encrypted PDF",
    ),
    ("pdf_page_metadata_text", "\"{key}\" must be text"),
    (
        "pdf_page_no_area_crop",
        "page {page} has no visible area to crop",
    ),
    (
        "pdf_page_no_area_resize",
        "page {page} has no visible area to resize",
    ),
    (
        "pdf_page_no_page",
        "no page {page}: this document has {count} page(s)",
    ),
    (
        "pdf_page_objects_lost",
        "{objects} object(s) the produced file does not hold as an object",
    ),
    (
        "pdf_page_objects_unread",
        "{objects} object(s) stated in a container that could not be read are not in the produced file",
    ),
    (
        "pdf_page_objects_unread_over",
        "more objects are stated in containers that could not be read than this engine can count, and the produced file holds none of them",
    ),
    (
        "pdf_page_point",
        "\"{name}\" must be within ±{max} points, got {value}",
    ),
    (
        "pdf_page_references_lost",
        "{references} reference(s) the produced file states no longer name what the input named",
    ),
    (
        "pdf_page_side",
        "\"{side}\" must be {bounds} points, and a resize names both sides, got: {value}",
    ),
    (
        "pdf_page_stuck",
        "[{total} annotation(s) could not follow the resized content on {pages}]",
    ),
    (
        "pdf_page_unparseable",
        "cannot read {name} as a PDF — its bytes do not form a PDF this tool can read",
    ),
    (
        "pdf_page_unreadable_file",
        "cannot read {name} — the file is not readable",
    ),
    (
        "pdf_page_write_failed",
        "the produced PDF could not be written: {message}",
    ),
    (
        "pdf_text_opacity",
        "\"opacity\" must be {bounds}, got: {value}",
    ),
    (
        "pdf_text_size",
        "\"size\" must be {bounds} points, got {value}",
    ),
    ("pivot_aggregation_average", "average value"),
    ("pivot_aggregation_count", "count of values"),
    ("pivot_aggregation_count_numbers", "count of numbers"),
    ("pivot_aggregation_maximum", "maximum"),
    ("pivot_aggregation_minimum", "minimum"),
    ("pivot_aggregation_product", "product value"),
    ("pivot_aggregation_sum", "sum"),
    ("list_none", "(none)"),
    ("pivot_noun_item", "item(s)"),
    ("pivot_reason_cache", "a cache the engine cannot read"),
    ("pivot_reason_calculated_fields", "calculated fields"),
    ("pivot_reason_grouping", "field grouping"),
    (
        "pivot_reason_part",
        "a pivot table part that cannot be read",
    ),
    ("pivot_reason_sorting", "sorting"),
    (
        "pivot_reason_source",
        "a source that is not a worksheet range",
    ),
    (
        "pivot_reason_source_sheet",
        "a source sheet the workbook does not hold",
    ),
    (
        "pivot_reason_source_columns",
        "a source range whose columns no longer match the cache's fields",
    ),
    ("pivot_reason_subtotals", "field subtotals"),
    ("pivot_reason_value_filters", "value or label filters"),
    ("pivot_selection_excess", ", {count} more {noun}"),
    ("pivot_value_item", "{field} ({aggregation})"),
    ("pptx_layout_entry", "{position}. {name}"),
    ("pptx_layout_unnamed", "(no name)"),
    (
        "rewrite_default_two_namespaces",
        "the part binds the default declaration to two namespaces, {first} and {second}",
    ),
    (
        "rewrite_default_undeclared",
        "one tag both declares a default namespace and undeclares it",
    ),
    (
        "rewrite_element_loses_namespace",
        "the element {element} would stand in no namespace, though its own is {uri}",
    ),
    (
        "rewrite_element_moves_default",
        "the element {element} would move into the default namespace {uri}, which is not its own",
    ),
    (
        "rewrite_prefix_two_namespaces",
        "the prefix {prefix} is bound to two namespaces in one tag",
    ),
    (
        "rewrite_prefix_unknown_namespace",
        "the prefix {prefix} is bound to the namespace {uri}, which the engine does not know",
    ),
    (
        "surface_base_not_a_name",
        "\"{base}\" is not one file-name component",
    ),
    (
        "surface_destination_missing",
        "the destination directory {directory} does not exist",
    ),
    (
        "surface_destination_not_directory",
        "the destination {directory} is not a directory",
    ),
    (
        "surface_destination_symlink",
        "the destination {directory} is a symlink: document output needs a real directory",
    ),
    (
        "surface_destination_unreadable",
        "the destination directory {directory} could not be read",
    ),
    ("surface_edit_unnamed", "edit {index} names no operation"),
    (
        "surface_edits_missing",
        "the {family}_edit operation needs an \"edits\" array",
    ),
    ("surface_format_missing", "the operation needs a \"format\""),
    (
        "surface_groups_empty",
        "the pdf_split operation needs at least one group",
    ),
    (
        "surface_groups_missing",
        "the pdf_split operation needs a \"groups\" array",
    ),
    (
        "surface_groups_too_many",
        "the pdf_split operation takes at most {max} groups",
    ),
    (
        "surface_image_missing",
        "the pdf_image operation needs \"image\" to be a file path",
    ),
    (
        "surface_inputs_missing",
        "the pdf_merge operation needs \"inputs\" to be a list of file paths",
    ),
    (
        "surface_merge_bytes_too_many",
        "the pdf_merge inputs hold {megabytes} MB together, more than one call loads (limit {limit_megabytes} MB)",
    ),
    (
        "surface_merge_inputs_too_many",
        "the pdf_merge operation takes at most {max} inputs",
    ),
    ("surface_object_value", "[object Object]"),
    (
        "surface_output_taken",
        "the destination already holds {path}",
    ),
    (
        "surface_reserved_output",
        "the request carries \"{name}\": the destination names the outputs",
    ),
    (
        "surface_text_missing",
        "the pdf_text operation needs \"text\" to be a string",
    ),
    ("surface_unknown_edit", "unknown {family} edit: \"{name}\""),
    ("surface_unknown_format", "unknown format \"{format}\""),
    ("surface_unknown_operation", "unknown operation \"{name}\""),
    (
        "surface_value_structure",
        "the value for \"{name}\" must be text, a number or a boolean, not a structure",
    ),
    (
        "write_face_bitmap_only",
        "the produced file does not draw {face}'s text: the face states it may be embedded only as a bitmap",
    ),
    ("write_face_drawn", "the produced file draws text in {face}"),
    (
        "write_face_no_subset",
        "the produced file does not draw {face}'s text: the face's licence forbids embedding a subset of it",
    ),
    (
        "write_face_preview",
        "the produced file does not draw {face}'s text: the face's licence allows it only for preview or printing",
    ),
    (
        "write_face_restricted",
        "the produced file does not draw {face}'s text: the face's licence forbids embedding it",
    ),
    (
        "write_face_unembedded",
        "the produced file does not draw {face}'s text: {reason}",
    ),
    (
        "write_faces_more",
        "{count} more face{s} the produced file states",
    ),
    (
        "write_leftover",
        "the call failed ({message}) and what it had already written could not be removed: {files}",
    ),
    (
        "write_part_duplicate",
        "the package states the part {name} twice",
    ),
    ("xlsx_none", "none"),
    ("xlsx_phrase_alert_message", "text alert message"),
    ("xlsx_phrase_alert_object", "an alert object"),
    ("xlsx_phrase_alert_style", "an alert style of {styles}"),
    ("xlsx_phrase_alert_title", "a text alert title"),
    ("xlsx_phrase_bool", "a true or false {name}"),
    ("xlsx_phrase_color", "a color"),
    ("xlsx_phrase_count", "a count"),
    ("xlsx_phrase_formula", "a formula"),
    ("xlsx_phrase_icon_set_name", "an icon_set name"),
    (
        "xlsx_phrase_input_message_object",
        "an input_message object",
    ),
    ("xlsx_phrase_input_message_text", "text input_message text"),
    (
        "xlsx_phrase_input_message_title",
        "a text input_message title",
    ),
    ("xlsx_phrase_list", "a list"),
    ("xlsx_phrase_list_values", "a list of values"),
    ("xlsx_phrase_one_or_two_operands", "one or two operands"),
    (
        "xlsx_phrase_operator_operands",
        "operator and one or two operands",
    ),
    ("xlsx_phrase_period", "a period"),
    ("xlsx_phrase_text", "a text"),
    ("xlsx_phrase_thresholds", "thresholds"),
    ("xlsx_phrase_thresholds_colors", "thresholds and colors"),
    ("xlsx_phrase_what_alert", "the alert"),
    (
        "xlsx_phrase_what_conditional_format",
        "the conditional format",
    ),
    ("xlsx_phrase_what_format", "the format"),
    ("xlsx_phrase_what_hyperlink", "the hyperlink"),
    ("xlsx_phrase_what_hyperlink_target", "a hyperlink target"),
    ("xlsx_phrase_what_input_message", "the input_message"),
    ("xlsx_phrase_what_validation", "the validation"),
];

/// Sentences two keys state word for word, with why that is legitimate.
///
/// The vocabulary's own rule is that a wording stated twice is one mark shared rather than two
/// (`edit_align_value`, `edit_size_span`), so a repeated sentence is a finding unless it is
/// reviewed here. Both keys must still state the same words: the test checks the pair in both
/// directions, so an entry whose halves drift apart fails rather than rots into silence.
const SHARED: &[(&str, &str, &str)] = &[
    (
        "edit_image_unreadable",
        "pdf_page_unreadable_file",
        "two surfaces refuse the same condition — a picture an edit cannot read and a file a PDF page \
         action cannot read — and the sentence names only the file, so it reads the same for both",
    ),
    (
        "edit_merge_none",
        "edit_name_none",
        "both list an empty set as `none` — a sheet with no merges and a workbook with no defined names",
    ),
    (
        "xlsx_none",
        "edit_merge_none",
        "both list an empty set as `none` — a selection with no items and a sheet with no merges",
    ),
    (
        "xlsx_none",
        "edit_name_none",
        "both list an empty set as `none` — a selection with no items and a workbook with no defined names",
    ),
    (
        "office_metadata_text",
        "pdf_page_metadata_text",
        "both refuse a description value that is not text — the PDF and Office description surfaces state the same sentence",
    ),
    (
        "edit_docx_page_size",
        "edit_sheet_page_size",
        "a Word page and a sheet page refuse the same unknown paper name",
    ),
    (
        "edit_docx_page_orientation",
        "edit_sheet_page_orientation",
        "a Word page and a sheet page refuse the same unknown orientation",
    ),
    (
        "edit_docx_page_unit",
        "edit_sheet_page_unit",
        "a Word page and a sheet page refuse the same unknown margin unit",
    ),
    (
        "edit_docx_page_no_area",
        "edit_sheet_page_no_area",
        "a Word page and a sheet page refuse the same empty text area",
    ),
];

/// Whether `key` is a mark the `rules` section states: the vocabulary's `marks` section does not
/// carry it, and `derived_marks` says which half prints the section it comes from.
fn is_derived(key: &str) -> bool {
    document_engine::vocabulary::json()["marks"]
        .get(key)
        .is_none()
}

#[test]
fn the_table_is_the_vocabularys_own_writing_marks_in_both_directions() {
    let printed: Vec<(&str, &str)> = vocabulary().marks.printed(Producer::Writing).collect();
    for (key, text) in SENTENCES {
        let stated = printed
            .iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| {
                panic!("the table states `{key}`, and the writing half does not print it")
            });
        assert_eq!(
            *text, stated.1,
            "`{key}` states one sentence in the table and another in the vocabulary"
        );
    }
    for (key, text) in &printed {
        let stated = SENTENCES
            .iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| panic!("the writing half prints `{key}`, and the table omits it"));
        assert_eq!(
            stated.1, *text,
            "`{key}` states one sentence in the table and another in the vocabulary"
        );
    }
    assert_eq!(
        SENTENCES.len(),
        printed.len(),
        "the table states a key twice, or one the writing half does not print"
    );
}

#[test]
fn every_sentence_is_printed_once_unless_the_vocabulary_says_otherwise() {
    for (key, text) in SENTENCES {
        assert!(
            !text.trim().is_empty(),
            "`{key}` states an empty sentence, which the engine would print as nothing"
        );
    }
    for (index, (key, text)) in SENTENCES.iter().enumerate() {
        for (other, same) in &SENTENCES[index + 1..] {
            if text != same {
                continue;
            }
            let derived = is_derived(key) && is_derived(other);
            let shared = SHARED.iter().any(|(left, right, _)| {
                (*left == *key && *right == *other) || (*left == *other && *right == *key)
            });
            assert!(
                derived || shared,
                "`{key}` and `{other}` print the same sentence `{text}` without sharing one mark"
            );
        }
    }
    for (left, right, reason) in SHARED {
        let sentence = |key: &str| {
            SENTENCES
                .iter()
                .find(|(name, _)| *name == key)
                .unwrap_or_else(|| panic!("`{key}` is not a sentence the writing half prints"))
                .1
        };
        assert_eq!(
            sentence(left),
            sentence(right),
            "`{left}` and `{right}` no longer print the same sentence ({reason})"
        );
    }
}
