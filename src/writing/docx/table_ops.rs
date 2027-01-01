//! Structural edits on a Word table: inserting and deleting rows and columns, merging cells and
//! splitting a merged cell back.

use crate::writing::xml;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::Value;

use super::super::{
    Editor, in_span, js_round, quoted, refuse_unknown_properties, span_bounds, stringified,
};
use super::contents;
use super::target::{self, CellRef, MergeState, RowRef, TableRef};
use super::text;
use crate::operation::Failure;
use crate::vocabulary::{dimension_points, table_columns_max, vocabulary};

/// One table-structure operation.
#[derive(Clone, Copy)]
enum TableOp {
    InsertRow,
    DeleteRow,
    InsertColumn,
    DeleteColumn,
    MergeCells,
    SplitCell,
}

impl TableOp {
    fn parse(op: &str) -> Option<Self> {
        Some(match op {
            "insert_table_row" => Self::InsertRow,
            "delete_table_row" => Self::DeleteRow,
            "insert_table_column" => Self::InsertColumn,
            "delete_table_column" => Self::DeleteColumn,
            "merge_table_cells" => Self::MergeCells,
            "split_table_cell" => Self::SplitCell,
            _ => return None,
        })
    }
}

const TCPR_ORDER: &[&str] = &[
    "cnfStyle",
    "tcW",
    "gridSpan",
    "hMerge",
    "vMerge",
    "tcBorders",
    "shd",
    "noWrap",
    "tcMar",
    "textDirection",
    "tcFitText",
    "vAlign",
    "hideMark",
    "headers",
    "cellIns",
    "cellDel",
    "cellMerge",
    "tcPrChange",
];

/// Apply one table-structure edit to the full part text it lives in, answering `None` when `op`
/// is not a table-structure operation.
pub(super) fn apply(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
    story: &str,
    scope: Option<(usize, usize)>,
    edit: &Value,
) -> Result<Option<String>, Failure> {
    let marks = &vocabulary().marks;
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    let Some(kind) = TableOp::parse(op) else {
        return Ok(None);
    };
    let number = positive_field(edit, "table")?;
    let table = target::table_by_number(editor, working, number)?;
    let outside_story = table.part != part
        || scope.is_some_and(|(start, end)| table.span.0 < start || table.span.1 > end);
    if outside_story {
        return Err(Failure::usage(marks.format(
            "edit_docx_table_story",
            &[("table", &number.to_string()), ("story", story)],
        )));
    }
    let table_xml = &part_text[table.span.0..table.span.1];
    let new_table = match kind {
        TableOp::InsertRow => insert_row(&table, table_xml, edit)?,
        TableOp::DeleteRow => delete_row(part_text, &table, table_xml, edit)?,
        TableOp::InsertColumn => insert_column(&table, table_xml, edit)?,
        TableOp::DeleteColumn => delete_column(part_text, &table, table_xml, edit)?,
        TableOp::MergeCells => merge_cells(part_text, &table, table_xml, edit)?,
        TableOp::SplitCell => split_cell(part_text, &table, table_xml, edit)?,
    };
    Ok(Some(xml::replace_span(part_text, table.span, &new_table)))
}

// ── parsing ─────────────────────────────────────────────────────────────────────────────────────

fn positive_field(edit: &Value, key: &str) -> Result<u64, Failure> {
    let value = edit.get(key).filter(|value| !value.is_null());
    match value {
        Some(Value::Number(number)) => number.as_u64().filter(|value| *value >= 1),
        _ => None,
    }
    .ok_or_else(|| {
        Failure::usage(vocabulary().marks.format(
            "edit_number_minimum",
            &[("what", key), ("value", &stringified(value))],
        ))
    })
}

fn parse_range_point(value: Option<&Value>, what: &str) -> Result<(u64, u64), Failure> {
    let marks = &vocabulary().marks;
    let Some(Value::Object(object)) = value else {
        return Err(Failure::usage(
            marks.get("edit_docx_table_range_shape").to_string(),
        ));
    };
    refuse_unknown_properties(object, &["row", "column"], what)?;
    let field = |name: &str| match object.get(name).filter(|value| !value.is_null()) {
        Some(Value::Number(number)) => number.as_u64().filter(|value| *value >= 1),
        _ => None,
    };
    let (Some(row), Some(column)) = (field("row"), field("column")) else {
        return Err(Failure::usage(
            marks.get("edit_docx_table_range_shape").to_string(),
        ));
    };
    Ok((row, column))
}

// ── geometry and failures ───────────────────────────────────────────────────────────────────────

fn index_of(one_based: u64) -> Option<usize> {
    usize::try_from(one_based.checked_sub(1)?).ok()
}

fn relative(span: (usize, usize), table: &TableRef) -> (usize, usize) {
    (
        span.0.saturating_sub(table.span.0),
        span.1.saturating_sub(table.span.0),
    )
}

fn is_merged(table: &TableRef, cell: &CellRef) -> bool {
    if cell.width > 1 || cell.origin != (cell.row, cell.column) {
        return true;
    }
    table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .any(|other| other.origin == (cell.row, cell.column) && other.span != cell.span)
}

fn table_child_span(table_xml: &str, name: &str) -> Option<(usize, usize)> {
    let edges = xml::element_edges_local(table_xml, "tbl")?;
    let close = edges.close.unwrap_or(table_xml.len());
    let body = &table_xml[edges.body_start..close];
    let found = xml::direct_child(body, name)?;
    Some((
        edges.body_start.saturating_add(found.start),
        edges.body_start.saturating_add(found.end),
    ))
}

fn grid_col_spans(table_xml: &str) -> Vec<(usize, usize)> {
    let Some((grid_start, grid_end)) = table_child_span(table_xml, "tblGrid") else {
        return Vec::new();
    };
    let mut spans: Vec<(usize, usize)> =
        text::tag_spans(table_xml, &xml::local_tag_pattern("gridCol"))
            .into_iter()
            .filter(|span| span.start >= grid_start && span.end <= grid_end)
            .map(|span| (span.start, span.end))
            .collect();
    spans.sort_unstable();
    spans
}

fn grid_col_width(table_xml: &str, span: (usize, usize)) -> Option<u64> {
    let tag = table_xml.get(span.0..span.1)?;
    xml::local_attribute_value(tag, "w").and_then(|value| value.trim().parse::<u64>().ok())
}

fn column_count(table_xml: &str, table: &TableRef) -> u64 {
    let grid = u64::try_from(grid_col_spans(table_xml).len()).unwrap_or(0);
    let cells = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .map(|cell| cell.column.saturating_add(cell.width).saturating_sub(1))
        .max()
        .unwrap_or(0);
    grid.max(cells).max(1)
}

fn row_missing(table: u64, row: u64, count: u64) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_docx_table_row_missing",
        &[
            ("table", &table.to_string()),
            ("row", &row.to_string()),
            ("count", &count.to_string()),
        ],
    ))
}

fn column_missing(table: u64, column: u64, count: u64) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_docx_table_column_missing",
        &[
            ("table", &table.to_string()),
            ("column", &column.to_string()),
            ("count", &count.to_string()),
        ],
    ))
}

fn cell_outside(table: u64, row: u64, column: u64) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_docx_cell_outside",
        &[
            ("table", &table.to_string()),
            ("row", &row.to_string()),
            ("column", &column.to_string()),
        ],
    ))
}

fn merge_overlap() -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .get("edit_docx_table_merge_overlap")
            .to_string(),
    )
}

fn empty_result(what: &str) -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .format("edit_docx_table_empty_result", &[("what", what)]),
    )
}

fn column_span(column: u64) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_docx_table_column_span",
        &[("column", &column.to_string())],
    ))
}

fn column_merged(column: u64) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_docx_table_column_merged",
        &[("column", &column.to_string())],
    ))
}

// ── cell and row XML ────────────────────────────────────────────────────────────────────────────

fn split_cell_parts(cell_xml: &str, prefix: &str) -> (String, String, String) {
    let Some(parts) = xml::element_parts_local(cell_xml, "tc") else {
        return (format!("<{prefix}tc>"), String::new(), cell_xml.to_string());
    };
    let mut body = parts.body;
    let tc_pr = match xml::direct_child(&body, "tcPr") {
        Some(found) => {
            let properties = body[found.start..found.end].to_string();
            body.replace_range(found.start..found.end, "");
            properties
        }
        None => String::new(),
    };
    (parts.open, tc_pr, body)
}

/// Whether cell content holds nothing beyond empty paragraphs and their properties: text, symbols,
/// equations, tabs, breaks, fields, pictures and markers all make a cell non-empty.
fn content_is_empty(content: &str) -> bool {
    if !text::run_text(content, &xml::local_text_pattern("t")).is_empty() {
        return false;
    }
    let mut property_depth = 0usize;
    for token in xml::tag_token_iter(content) {
        if property_depth > 0 {
            match token.kind {
                xml::TagKind::Open => property_depth += 1,
                xml::TagKind::Close => property_depth -= 1,
                xml::TagKind::Empty => {}
            }
            continue;
        }
        let local = xml::local_of(token.name);
        match token.kind {
            xml::TagKind::Open | xml::TagKind::Empty if matches!(local, "pPr" | "rPr") => {
                if token.kind == xml::TagKind::Open {
                    property_depth = 1;
                }
            }
            xml::TagKind::Open | xml::TagKind::Empty | xml::TagKind::Close
                if matches!(local, "p" | "r" | "t") => {}
            _ => return false,
        }
    }
    true
}

fn open_prefix(open: &str, fallback: &str) -> String {
    let prefix = xml::tag_prefix(open);
    if prefix.is_empty() {
        fallback.to_string()
    } else {
        prefix
    }
}

fn cell_with(open: &str, tc_pr: &str, content: &str, fallback: &str) -> String {
    let prefix = open_prefix(open, fallback);
    let content = if content.trim().is_empty() {
        format!("<{prefix}p/>")
    } else {
        content.to_string()
    };
    format!("{open}{tc_pr}{content}</{prefix}tc>")
}

fn tcpr_set(
    tc_pr: &str,
    name: &str,
    value: Option<&str>,
    inserted: &str,
    fallback: &str,
) -> String {
    if tc_pr.is_empty() {
        return if inserted.is_empty() {
            String::new()
        } else {
            format!("<{fallback}tcPr>{inserted}</{fallback}tcPr>")
        };
    }
    let Some(parts) = xml::element_parts_local(tc_pr, "tcPr") else {
        return tc_pr.to_string();
    };
    let prefix = open_prefix(&parts.open, fallback);
    let mut body = parts.body;
    if let Some(found) = xml::direct_child(&body, name) {
        let updated = xml::set_local_attribute(&found.text, "val", &prefix, value);
        body.replace_range(found.start..found.end, &updated);
    } else if !inserted.is_empty() {
        body = xml::insert_ordered_child(&body, name, inserted, TCPR_ORDER);
    }
    format!("{}{body}</{prefix}tcPr>", parts.open)
}

fn tcpr_remove(tc_pr: &str, name: &str, fallback: &str) -> String {
    if tc_pr.is_empty() {
        return String::new();
    }
    let Some(parts) = xml::element_parts_local(tc_pr, "tcPr") else {
        return tc_pr.to_string();
    };
    let prefix = open_prefix(&parts.open, fallback);
    let mut body = parts.body;
    if let Some(found) = xml::direct_child(&body, name) {
        body.replace_range(found.start..found.end, "");
    }
    if body.trim().is_empty() {
        String::new()
    } else {
        format!("{}{body}</{prefix}tcPr>", parts.open)
    }
}

fn continuation_cell(prefix: &str, width: u64) -> String {
    let mut properties = String::new();
    if width > 1 {
        let _ = write!(properties, "<{prefix}gridSpan {prefix}val=\"{width}\"/>");
    }
    let _ = write!(properties, "<{prefix}vMerge/>");
    format!("<{prefix}tc><{prefix}tcPr>{properties}</{prefix}tcPr><{prefix}p/></{prefix}tc>")
}

fn merged_origin_cell(
    cell_xml: &str,
    width: u64,
    height: u64,
    content: &str,
    prefix: &str,
) -> String {
    let (open, mut tc_pr, _) = split_cell_parts(cell_xml, prefix);
    let prefix = open_prefix(&open, prefix);
    if width > 1 {
        let span = width.to_string();
        let element = format!("<{prefix}gridSpan {prefix}val=\"{width}\"/>");
        tc_pr = tcpr_set(&tc_pr, "gridSpan", Some(&span), &element, &prefix);
    }
    if height > 1 {
        let element = format!("<{prefix}vMerge {prefix}val=\"restart\"/>");
        tc_pr = tcpr_set(&tc_pr, "vMerge", Some("restart"), &element, &prefix);
    }
    cell_with(&open, &tc_pr, content, &prefix)
}

fn split_origin_cell(cell_xml: &str, prefix: &str) -> String {
    let (open, tc_pr, content) = split_cell_parts(cell_xml, prefix);
    let tc_pr = tcpr_remove(
        &tcpr_remove(&tcpr_remove(&tc_pr, "gridSpan", prefix), "vMerge", prefix),
        "hMerge",
        prefix,
    );
    cell_with(&open, &tc_pr, &content, prefix)
}

fn apply_edits(
    mut text: String,
    mut edits: Vec<(usize, usize, String)>,
) -> Result<String, Failure> {
    edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    let mut limit = text.len();
    for (start, end, replacement) in edits {
        if start > end || end > limit {
            return Err(Failure::engine());
        }
        text.replace_range(start..end, &replacement);
        limit = start;
    }
    Ok(text)
}

// ── removed content ─────────────────────────────────────────────────────────────────────────────

fn collect_ids(cells: &[&str], tags: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for cell in cells {
        for tag in tags {
            for found in xml::local_tag_pattern(tag).find_iter(cell) {
                let text = found.as_str();
                if text.starts_with("</") {
                    continue;
                }
                if let Some(value) = xml::local_attribute_value(text, "id")
                    && !names.iter().any(|existing| existing.as_str() == value)
                {
                    names.push(value.to_string());
                }
            }
        }
    }
    names
}

fn bookmark_ids(text: &str, tag: &str, into: &mut HashSet<String>, order: &mut Vec<String>) {
    for found in xml::local_tag_pattern(tag).find_iter(text) {
        let open = found.as_str();
        if open.starts_with("</") {
            continue;
        }
        if let Some(id) = xml::local_attribute_value(open, "id")
            && into.insert(id.to_string())
            && !order.iter().any(|existing| existing == id)
        {
            order.push(id.to_string());
        }
    }
}

fn dangling_bookmarks(part_text: &str, cells: &[&str]) -> Vec<String> {
    let mut starts_anywhere = HashSet::new();
    let mut ends_anywhere = HashSet::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for found in xml::local_tag_pattern("bookmarkStart").find_iter(part_text) {
        let open = found.as_str();
        if open.starts_with("</") {
            continue;
        }
        if let Some(id) = xml::local_attribute_value(open, "id") {
            starts_anywhere.insert(id.to_string());
            let name = xml::local_attribute_value(open, "name").unwrap_or(id);
            names
                .entry(id.to_string())
                .or_insert_with(|| name.to_string());
        }
    }
    for found in xml::local_tag_pattern("bookmarkEnd").find_iter(part_text) {
        let open = found.as_str();
        if open.starts_with("</") {
            continue;
        }
        if let Some(id) = xml::local_attribute_value(open, "id") {
            ends_anywhere.insert(id.to_string());
        }
    }
    let mut starts_inside = HashSet::new();
    let mut ends_inside = HashSet::new();
    let mut inside_order = Vec::new();
    for cell in cells {
        bookmark_ids(cell, "bookmarkStart", &mut starts_inside, &mut inside_order);
        bookmark_ids(cell, "bookmarkEnd", &mut ends_inside, &mut inside_order);
    }
    inside_order
        .into_iter()
        .filter(|id| {
            let start_removed = starts_inside.contains(id);
            let end_removed = ends_inside.contains(id);
            (start_removed && !end_removed && ends_anywhere.contains(id))
                || (end_removed && !start_removed && starts_anywhere.contains(id))
        })
        .map(|id| names.get(&id).cloned().unwrap_or(id))
        .collect()
}

fn listed_heading(cells: &[&str]) -> Option<String> {
    for cell in cells {
        for (start, end) in text::docx_paragraphs(cell) {
            let paragraph = &cell[start..end];
            if contents::toc_listed(paragraph) {
                return Some(text::spelled_text(paragraph));
            }
        }
    }
    None
}

fn cell_xmls<'a>(part_text: &'a str, cells: &[&CellRef]) -> Vec<&'a str> {
    cells
        .iter()
        .map(|cell| &part_text[cell.span.0..cell.span.1])
        .collect()
}

fn refuse_dangling_bookmarks(part_text: &str, xmls: &[&str]) -> Result<(), Failure> {
    let bookmarks = dangling_bookmarks(part_text, xmls);
    if bookmarks.is_empty() {
        return Ok(());
    }
    Err(Failure::usage(vocabulary().marks.format(
        "edit_docx_table_dangling",
        &[("what", "a bookmark"), ("names", &bookmarks.join(", "))],
    )))
}

fn refuse_removed_cells(part_text: &str, cells: &[&CellRef]) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let xmls = cell_xmls(part_text, cells);
    if xmls.iter().any(|cell| contents::docx_has_contents(cell)) {
        return Err(Failure::usage(
            marks.get("edit_docx_table_contents").to_string(),
        ));
    }
    if let Some(heading) = listed_heading(&xmls) {
        return Err(Failure::usage(marks.format(
            "edit_docx_table_toc_heading",
            &[("find", &quoted(&heading))],
        )));
    }
    refuse_dangling_bookmarks(part_text, &xmls)?;
    let comments = collect_ids(
        &xmls,
        &["commentRangeStart", "commentRangeEnd", "commentReference"],
    );
    if !comments.is_empty() {
        return Err(Failure::usage(marks.format(
            "edit_docx_table_dangling",
            &[("what", "a comment"), ("names", &comments.join(", "))],
        )));
    }
    let notes = collect_ids(&xmls, &["footnoteReference", "endnoteReference"]);
    if !notes.is_empty() {
        return Err(Failure::usage(marks.format(
            "edit_docx_table_dangling",
            &[("what", "a note"), ("names", &notes.join(", "))],
        )));
    }
    Ok(())
}

// ── rows ────────────────────────────────────────────────────────────────────────────────────────

fn crossing_merges(table: &TableRef, before: u64) -> Vec<(u64, u64)> {
    let Some(next) = usize::try_from(before)
        .ok()
        .and_then(|index| table.rows.get(index))
    else {
        return Vec::new();
    };
    next.cells
        .iter()
        .filter(|cell| cell.origin.0 <= before)
        .map(|cell| (cell.column, cell.width.max(1)))
        .collect()
}

fn insert_row(table: &TableRef, table_xml: &str, edit: &Value) -> Result<String, Failure> {
    let row = positive_field(edit, "row")?;
    let position = super::edit_position(edit.get("position"))?;
    let count = u64::try_from(table.rows.len()).unwrap_or(u64::MAX);
    let index = index_of(row)
        .filter(|index| *index < table.rows.len())
        .ok_or_else(|| row_missing(table.number, row, count))?;
    let columns = column_count(table_xml, table);
    let max = *table_columns_max();
    if columns > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_table_columns",
            &[("max", &max.to_string()), ("count", &columns.to_string())],
        )));
    }
    let before = if position.is_before() {
        u64::try_from(index).unwrap_or(u64::MAX)
    } else {
        u64::try_from(index.saturating_add(1)).unwrap_or(u64::MAX)
    };
    let prefix = &table.prefix;
    let crossing = crossing_merges(table, before);
    let mut cells = String::new();
    let mut column = 1_u64;
    while column <= columns {
        let step = if let Some(width) = crossing
            .iter()
            .find(|(at, _)| *at == column)
            .map(|(_, width)| *width)
        {
            cells.push_str(&continuation_cell(prefix, width));
            width.max(1)
        } else {
            let _ = write!(cells, "<{prefix}tc><{prefix}p/></{prefix}tc>");
            1
        };
        let Some(next) = column.checked_add(step) else {
            break;
        };
        column = next;
    }
    let new_row = format!("<{prefix}tr>{cells}</{prefix}tr>");
    let (start, end) = relative(table.rows[index].span, table);
    let at = if position.is_before() { start } else { end };
    Ok(format!(
        "{}{}{}",
        &table_xml[..at],
        new_row,
        &table_xml[at..]
    ))
}

fn starts_vertical_merge(cell_xml: &str) -> bool {
    let Some(cell) = xml::element_parts_local(cell_xml, "tc") else {
        return false;
    };
    let Some(properties) = xml::direct_child(&cell.body, "tcPr") else {
        return false;
    };
    let Some(properties) = xml::element_parts_local(&properties.text, "tcPr") else {
        return false;
    };
    let Some(merge) = xml::direct_child(&properties.body, "vMerge") else {
        return false;
    };
    xml::local_attribute_value(&merge.text, "val") == Some("restart")
}

fn delete_row(
    part_text: &str,
    table: &TableRef,
    table_xml: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let row = positive_field(edit, "row")?;
    let count = u64::try_from(table.rows.len()).unwrap_or(u64::MAX);
    let index = index_of(row)
        .filter(|index| *index < table.rows.len())
        .ok_or_else(|| row_missing(table.number, row, count))?;
    if table.rows.len() <= 1 {
        return Err(empty_result("rows"));
    }
    let row_ref = &table.rows[index];
    let cells: Vec<&CellRef> = row_ref.cells.iter().collect();
    refuse_removed_cells(part_text, &cells)?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let (start, end) = relative(row_ref.span, table);
    edits.push((start, end, String::new()));
    if let Some(next) = table.rows.get(index.saturating_add(1)) {
        for deleted in &row_ref.cells {
            let (cell_start, cell_end) = relative(deleted.span, table);
            if !starts_vertical_merge(&table_xml[cell_start..cell_end]) {
                continue;
            }
            let origin = (deleted.row, deleted.column);
            for next_cell in &next.cells {
                if next_cell.origin != origin {
                    continue;
                }
                let (next_start, next_end) = relative(next_cell.span, table);
                let cell_xml = &table_xml[next_start..next_end];
                let (open, tc_pr, content) = split_cell_parts(cell_xml, &table.prefix);
                let prefix = open_prefix(&open, &table.prefix);
                let element = format!("<{prefix}vMerge {prefix}val=\"restart\"/>");
                let tc_pr = tcpr_set(&tc_pr, "vMerge", Some("restart"), &element, &prefix);
                let promoted = cell_with(&open, &tc_pr, &content, &prefix);
                if promoted != cell_xml {
                    edits.push((next_start, next_end, promoted));
                }
            }
        }
    }
    apply_edits(table_xml.to_string(), edits)
}

// ── columns ─────────────────────────────────────────────────────────────────────────────────────

fn column_is_spanning(table: &TableRef, column: u64) -> bool {
    table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|cell| cell.column <= column && column < cell.column.saturating_add(cell.width))
        .any(|cell| cell.width > 1)
}

fn column_is_merged(table: &TableRef, column: u64) -> bool {
    table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|cell| cell.column <= column && column < cell.column.saturating_add(cell.width))
        .any(|cell| is_merged(table, cell))
}

fn column_cell_offset(
    table_xml: &str,
    table: &TableRef,
    row: &RowRef,
    column: u64,
    before: bool,
) -> usize {
    let covering = row
        .cells
        .iter()
        .find(|cell| cell.column <= column && column < cell.column.saturating_add(cell.width));
    if let Some(cell) = covering {
        let absolute = if before { cell.span.0 } else { cell.span.1 };
        return absolute.saturating_sub(table.span.0);
    }
    if let Some(next) = row.cells.iter().find(|cell| cell.column > column) {
        return next.span.0.saturating_sub(table.span.0);
    }
    let (start, end) = relative(row.span, table);
    let row_xml = &table_xml[start..end];
    let close = xml::element_edges_local(row_xml, "tr")
        .and_then(|edges| edges.close)
        .unwrap_or(row_xml.len());
    start.saturating_add(close)
}

/// An edit setting a row's own `w:gridBefore` or `w:gridAfter` value, or `None` when the row does
/// not state that element or its row properties cannot be read.
fn row_grid_edit(
    table_xml: &str,
    table: &TableRef,
    row: &RowRef,
    name: &str,
    value: u64,
    fallback: &str,
) -> Option<(usize, usize, String)> {
    let (row_start, row_end) = relative(row.span, table);
    let row_xml = &table_xml[row_start..row_end];
    let row_parts = xml::element_parts_local(row_xml, "tr")?;
    let open_len = row_parts.open.len();
    let trpr_span = xml::direct_child(&row_parts.body, "trPr")?;
    let trpr = &row_parts.body[trpr_span.start..trpr_span.end];
    let trpr_parts = xml::element_parts_local(trpr, "trPr")?;
    let child_span = xml::direct_child(&trpr_parts.body, name)?;
    let prefix = open_prefix(&trpr_parts.open, fallback);
    let updated = xml::set_local_attribute(
        &trpr_parts.body[child_span.start..child_span.end],
        "val",
        &prefix,
        Some(&value.to_string()),
    );
    let base = row_start + open_len + trpr_span.start + trpr_parts.open.len();
    Some((base + child_span.start, base + child_span.end, updated))
}

fn grid_insert_edits(
    table_xml: &str,
    grid: &[(usize, usize)],
    column: u64,
    before: bool,
    width: u64,
    columns: u64,
    prefix: &str,
) -> Vec<(usize, usize, String)> {
    let new_col = format!("<{prefix}gridCol {prefix}w=\"{width}\"/>");
    let index = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
    let Some((grid_start, grid_end)) = table_child_span(table_xml, "tblGrid") else {
        let new_index = if before {
            index
        } else {
            index.saturating_add(1)
        };
        let total = usize::try_from(columns.saturating_add(1)).unwrap_or(0);
        let mut grid_xml = format!("<{prefix}tblGrid>");
        for at in 0..total {
            let column_width = if at == new_index { width } else { 0 };
            let _ = write!(grid_xml, "<{prefix}gridCol {prefix}w=\"{column_width}\"/>");
        }
        let _ = write!(grid_xml, "</{prefix}tblGrid>");
        let at = table_child_span(table_xml, "tblPr")
            .map(|(_, end)| end)
            .or_else(|| xml::open_tag_end(table_xml))
            .unwrap_or(0);
        return vec![(at, at, grid_xml)];
    };
    let element_text = &table_xml[grid_start..grid_end];
    let edges = xml::element_edges_local(element_text, "tblGrid");
    if edges.is_some_and(|edges| edges.self_closing) {
        let grid_xml = format!(
            "{}{new_col}</{prefix}tblGrid>",
            xml::open_to_paired(element_text)
        );
        return vec![(grid_start, grid_end, grid_xml)];
    }
    let close = edges
        .and_then(|edges| edges.close)
        .unwrap_or(element_text.len());
    let close_at = grid_start.saturating_add(close);
    let at = if before {
        grid.get(index).map_or(close_at, |span| span.0)
    } else {
        grid.get(index).map_or(close_at, |span| span.1)
    };
    vec![(at, at, new_col)]
}

fn insert_column(table: &TableRef, table_xml: &str, edit: &Value) -> Result<String, Failure> {
    let column = positive_field(edit, "column")?;
    let position = super::edit_position(edit.get("position"))?;
    let actual = column_count(table_xml, table);
    let max = *table_columns_max();
    if column > actual {
        return Err(column_missing(table.number, column, actual));
    }
    if actual >= max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_docx_table_last_column",
            &[("count", &actual.to_string()), ("max", &max.to_string())],
        )));
    }
    let columns = actual;
    let grid = grid_col_spans(table_xml);
    let width = match edit.get("width").filter(|value| !value.is_null()) {
        Some(value) => {
            let span = dimension_points();
            let Some(points) = value.as_f64().filter(|points| in_span(*points, span)) else {
                return Err(Failure::usage(vocabulary().marks.format(
                    "edit_docx_column_width",
                    &[
                        ("bounds", &span_bounds(span)),
                        ("value", &stringified(Some(value))),
                    ],
                )));
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "twips are a whole number the writer rounds to"
            )]
            let twips = js_round(points * 20.0) as u64;
            twips
        }
        None => index_of(column)
            .and_then(|index| grid.get(index))
            .and_then(|span| grid_col_width(table_xml, *span))
            .unwrap_or(0),
    };
    if column_is_spanning(table, column) {
        return Err(column_span(column));
    }
    if column_is_merged(table, column) {
        return Err(column_merged(column));
    }
    let prefix = &table.prefix;
    let new_cell = format!("<{prefix}tc><{prefix}p/></{prefix}tc>");
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let insert_before = position.is_before();
    let position_in_grid = if insert_before {
        column
    } else {
        column.saturating_add(1)
    };
    for row in &table.rows {
        let (row_start, row_end) = relative(row.span, table);
        let row_xml = &table_xml[row_start..row_end];
        let before = target::row_grid_before(row_xml);
        let after = target::row_grid_after(row_xml);
        let leading = before > 0 && position_in_grid <= before;
        let trailing = !leading && after > 0 && position_in_grid > columns.saturating_sub(after);
        let grid_edit = if leading {
            row_grid_edit(
                table_xml,
                table,
                row,
                "gridBefore",
                before.saturating_add(1),
                prefix,
            )
        } else if trailing {
            row_grid_edit(
                table_xml,
                table,
                row,
                "gridAfter",
                after.saturating_add(1),
                prefix,
            )
        } else {
            None
        };
        if let Some(edit) = grid_edit {
            edits.push(edit);
        } else if !leading && !trailing {
            let at = column_cell_offset(table_xml, table, row, column, insert_before);
            edits.push((at, at, new_cell.clone()));
        }
    }
    edits.extend(grid_insert_edits(
        table_xml,
        &grid,
        column,
        insert_before,
        width,
        columns,
        prefix,
    ));
    apply_edits(table_xml.to_string(), edits)
}

fn delete_column(
    part_text: &str,
    table: &TableRef,
    table_xml: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let column = positive_field(edit, "column")?;
    let columns = column_count(table_xml, table);
    if column > columns {
        return Err(column_missing(table.number, column, columns));
    }
    if columns <= 1 {
        return Err(empty_result("columns"));
    }
    if column_is_spanning(table, column) {
        return Err(column_span(column));
    }
    if column_is_merged(table, column) {
        return Err(column_merged(column));
    }
    let cells: Vec<&CellRef> = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|cell| cell.column <= column && column < cell.column.saturating_add(cell.width))
        .collect();
    refuse_removed_cells(part_text, &cells)?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let grid = grid_col_spans(table_xml);
    if let Some(index) = index_of(column)
        && let Some(span) = grid.get(index)
    {
        edits.push((span.0, span.1, String::new()));
    }
    for row in &table.rows {
        let (row_start, row_end) = relative(row.span, table);
        let row_xml = &table_xml[row_start..row_end];
        let before = target::row_grid_before(row_xml);
        let after = target::row_grid_after(row_xml);
        let leading = before > 0 && column <= before;
        let trailing = !leading && after > 0 && column > columns.saturating_sub(after);
        if let Some(edit) = if leading {
            row_grid_edit(
                table_xml,
                table,
                row,
                "gridBefore",
                before.saturating_sub(1),
                &table.prefix,
            )
        } else if trailing {
            row_grid_edit(
                table_xml,
                table,
                row,
                "gridAfter",
                after.saturating_sub(1),
                &table.prefix,
            )
        } else {
            None
        } {
            edits.push(edit);
        }
    }
    for cell in cells {
        let (start, end) = relative(cell.span, table);
        edits.push((start, end, String::new()));
    }
    apply_edits(table_xml.to_string(), edits)
}

// ── merges ──────────────────────────────────────────────────────────────────────────────────────

fn merge_cells(
    part_text: &str,
    table: &TableRef,
    table_xml: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let from = parse_range_point(edit.get("from"), "the merge")?;
    let to = parse_range_point(edit.get("to"), "the merge")?;
    let (first_row, first_column) = from;
    let (last_row, last_column) = to;
    for (row, column) in [from, to] {
        if table.cell(row, column).is_none() {
            return Err(cell_outside(table.number, row, column));
        }
    }
    let marks = &vocabulary().marks;
    if first_row > last_row || first_column > last_column {
        return Err(Failure::usage(
            marks.get("edit_docx_table_merge_reversed").to_string(),
        ));
    }
    let width = last_column.saturating_sub(first_column).saturating_add(1);
    let height = last_row.saturating_sub(first_row).saturating_add(1);
    if width == 1 && height == 1 {
        return Err(Failure::usage(
            marks.get("edit_docx_table_merge_single").to_string(),
        ));
    }
    let cells: Vec<&CellRef> = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|cell| {
            cell.row >= first_row
                && cell.row <= last_row
                && cell.column >= first_column
                && cell.column <= last_column
        })
        .collect();
    if cells.iter().any(|cell| is_merged(table, cell)) {
        return Err(merge_overlap());
    }
    let expected = width.saturating_mul(height);
    if u64::try_from(cells.len()).unwrap_or(u64::MAX) < expected {
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                if table.cell(row, column).is_none() {
                    return Err(cell_outside(table.number, row, column));
                }
            }
        }
        return Err(merge_overlap());
    }
    let origin = table
        .cell(first_row, first_column)
        .ok_or_else(|| cell_outside(table.number, first_row, first_column))?;
    if !merge_rectangle_valid(
        table,
        (first_row, first_column),
        width,
        height,
        &cells,
        origin,
    ) {
        return Err(merge_overlap());
    }
    let xmls = cell_xmls(part_text, &cells);
    let mut combined = String::new();
    for xml in &xmls {
        let (_, _, content) = split_cell_parts(xml, &table.prefix);
        if !content_is_empty(&content) {
            combined.push_str(&content);
        }
    }
    let prefix = &table.prefix;
    if combined.trim().is_empty() {
        let _ = write!(combined, "<{prefix}p/>");
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let (start, end) = relative(origin.span, table);
    edits.push((
        start,
        end,
        merged_origin_cell(&table_xml[start..end], width, height, &combined, prefix),
    ));
    for cell in cells {
        if cell.row == first_row && cell.column == first_column {
            continue;
        }
        let (start, end) = relative(cell.span, table);
        let replacement = if cell.column == first_column {
            continuation_cell(prefix, width)
        } else {
            String::new()
        };
        edits.push((start, end, replacement));
    }
    apply_edits(table_xml.to_string(), edits)
}

/// Whether a merge's member cells form the rectangle they claim, with no other cell or unresolved
/// continuation overlapping it.
fn merge_rectangle_valid(
    table: &TableRef,
    origin: (u64, u64),
    width: u64,
    height: u64,
    members: &[&CellRef],
    origin_cell: &CellRef,
) -> bool {
    if members.iter().any(|member| member.unresolved_merge) {
        return false;
    }
    let last_row = origin.0.saturating_add(height).saturating_sub(1);
    let last_column = origin.1.saturating_add(width).saturating_sub(1);
    for row in origin.0..=last_row {
        let mut spans: Vec<(u64, u64)> = members
            .iter()
            .filter(|member| member.row == row)
            .map(|member| (member.column, member.column.saturating_add(member.width)))
            .collect();
        if spans.is_empty() {
            return false;
        }
        spans.sort_unstable();
        let mut cursor = origin.1;
        for (start, end) in spans {
            if start != cursor {
                return false;
            }
            cursor = end;
        }
        if cursor != origin.1.saturating_add(width) {
            return false;
        }
    }
    for cell in table.rows.iter().flat_map(|row| row.cells.iter()) {
        if members.iter().any(|member| member.span == cell.span) {
            continue;
        }
        if cell.row >= origin.0
            && cell.row <= last_row
            && cell.column <= last_column
            && cell.column.saturating_add(cell.width) > origin.1
        {
            return false;
        }
    }
    if origin_cell.v_merge == MergeState::Restart {
        let last = u64::try_from(table.rows.len()).unwrap_or(u64::MAX);
        for row in origin.0.saturating_add(1)..=last {
            let covering = table
                .rows
                .iter()
                .flat_map(|candidate| candidate.cells.iter())
                .find(|cell| {
                    cell.row == row
                        && cell.column <= origin.1
                        && origin.1 < cell.column.saturating_add(cell.width)
                });
            match covering {
                Some(cell) if cell.origin == origin => {}
                Some(cell) if cell.v_merge == MergeState::Continue => return false,
                _ => break,
            }
        }
    }
    true
}

fn split_cell(
    part_text: &str,
    table: &TableRef,
    table_xml: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let row = positive_field(edit, "row")?;
    let column = positive_field(edit, "column")?;
    let Some(cell) = table.cell(row, column) else {
        return Err(cell_outside(table.number, row, column));
    };
    let origin = cell.origin;
    let members: Vec<&CellRef> = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|candidate| candidate.origin == origin)
        .collect();
    let width = members
        .iter()
        .map(|member| {
            member
                .column
                .saturating_add(member.width)
                .saturating_sub(origin.1)
        })
        .max()
        .unwrap_or(1)
        .max(1);
    let height = members
        .iter()
        .map(|member| member.row)
        .max()
        .unwrap_or(origin.0)
        .saturating_sub(origin.0)
        .saturating_add(1);
    let origin_cell = members
        .iter()
        .find(|member| member.row == origin.0 && member.column == origin.1)
        .copied()
        .ok_or_else(|| cell_outside(table.number, origin.0, origin.1))?;
    if !merge_rectangle_valid(table, origin, width, height, &members, origin_cell) {
        return Err(merge_overlap());
    }
    if width == 1 && height == 1 {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_docx_table_split_unmerged",
            &[("row", &row.to_string()), ("column", &column.to_string())],
        )));
    }
    let discarded: Vec<&CellRef> = members
        .iter()
        .copied()
        .filter(|member| member.row != origin.0 || member.column != origin.1)
        .collect();
    refuse_removed_cells(part_text, &discarded)?;
    let mut rows: Vec<u64> = members.iter().map(|member| member.row).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for member_row in rows {
        let in_row: Vec<&CellRef> = members
            .iter()
            .copied()
            .filter(|member| member.row == member_row)
            .collect();
        let Some(first) = in_row.iter().min_by_key(|member| member.column) else {
            continue;
        };
        let last = in_row
            .iter()
            .max_by_key(|member| member.column)
            .unwrap_or(first);
        let start = relative(first.span, table).0;
        let end = relative(last.span, table).1;
        let prefix = &table.prefix;
        let empty_cell = format!("<{prefix}tc><{prefix}p/></{prefix}tc>");
        let mut replacement = String::new();
        if member_row == origin.0 {
            let (origin_start, origin_end) = relative(origin_cell.span, table);
            replacement.push_str(&split_origin_cell(
                &table_xml[origin_start..origin_end],
                prefix,
            ));
            for _ in 1..width {
                replacement.push_str(&empty_cell);
            }
        } else {
            for _ in 0..width {
                replacement.push_str(&empty_cell);
            }
        }
        edits.push((start, end, replacement));
    }
    apply_edits(table_xml.to_string(), edits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SIMPLE: &str = concat!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
    );

    fn table_of(xml: &str) -> TableRef {
        target::part_tables("word/document.xml", xml, &[])
            .into_iter()
            .next()
            .expect("a table")
    }

    fn rows_of(xml: &str) -> Vec<RowRef> {
        table_of(xml).rows
    }

    #[test]
    fn an_edit_outside_the_table_is_an_engine_failure() {
        let failure = apply_edits("abc".to_string(), vec![(2, 5, String::new())])
            .expect_err("an out-of-bounds edit");
        assert_eq!(failure.class, "internal");
        let failure = apply_edits(
            "abcdef".to_string(),
            vec![(0, 4, "x".to_string()), (2, 5, "y".to_string())],
        )
        .expect_err("an overlapping edit");
        assert_eq!(failure.class, "internal");
    }

    #[test]
    fn a_table_edit_keeps_a_non_w_prefix() {
        let xml = concat!(
            r#"<x:tbl xmlns:x="urn:w"><x:tblGrid><x:gridCol x:w="100"/><x:gridCol x:w="100"/></x:tblGrid>"#,
            r#"<x:tr><x:tc><x:p><x:r><x:t>A</x:t></x:r></x:p></x:tc><x:tc><x:p/></x:tc></x:tr></x:tbl>"#,
        );
        let table = table_of(xml);
        let out = insert_row(&table, xml, &json!({ "row": 1 })).expect("an inserted row");
        assert!(!out.contains("<w:"), "{out}");
        let rows = xml::local_tag_pattern("tr")
            .find_iter(&out)
            .filter(|found| !found.as_str().starts_with("</"))
            .count();
        assert_eq!(rows, 2, "{out}");
    }

    #[test]
    fn an_inserted_row_shifts_existing_rows_and_adds_one_empty_cell_per_column() {
        let table = table_of(SIMPLE);
        let out = insert_row(
            &table,
            SIMPLE,
            &json!({"table": 1, "row": 1, "position": "after"}),
        )
        .expect("an inserted row");
        let rows = rows_of(&out);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].cells.len(), 2);
        let inserted = &out[rows[1].span.0..rows[1].span.1];
        assert_eq!(text::spelled_text(inserted), "");
        assert_eq!(text::spelled_text(&out), "ABCD");
    }

    #[test]
    fn an_inserted_row_continues_a_vertical_merge_it_lands_inside() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>M</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let out = insert_row(
            &table,
            xml,
            &json!({"table": 1, "row": 1, "position": "after"}),
        )
        .expect("an inserted row");
        let rows = rows_of(&out);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].cells[0].origin, (1, 1));
        assert_eq!(rows[2].cells[0].origin, (1, 1));
    }

    #[test]
    fn deleting_the_only_row_is_refused() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let failure = delete_row(xml, &table, xml, &json!({"table": 1, "row": 1}))
            .expect_err("an empty table");
        assert!(failure.reason.contains("no rows"), "{failure:?}");
        let columns = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(columns);
        let failure = delete_column(columns, &table, columns, &json!({"table": 1, "column": 1}))
            .expect_err("an empty table");
        assert!(failure.reason.contains("no columns"), "{failure:?}");
    }

    #[test]
    fn deleting_a_vertical_merge_origin_promotes_the_next_row() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>M</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let out =
            delete_row(xml, &table, xml, &json!({"table": 1, "row": 1})).expect("a repaired merge");
        let rows = rows_of(&out);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cells[0].origin, (1, 1));
        assert_eq!(rows[0].cells[0].v_merge, MergeState::Restart);
        assert_eq!(text::spelled_text(&out), "BC");
    }

    #[test]
    fn deleting_a_row_holding_a_bookmark_is_refused_by_name() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:bookmarkStart w:id="7" w:name="mark"/><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>B</w:t></w:r><w:bookmarkEnd w:id="7"/></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let failure = delete_row(xml, &table, xml, &json!({"table": 1, "row": 1}))
            .expect_err("a dangling bookmark");
        assert!(failure.reason.contains("bookmark"), "{failure:?}");
        assert!(failure.reason.contains("mark"), "{failure:?}");
        assert!(!failure.reason.contains("7,"), "{failure:?}");

        let whole = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:bookmarkStart w:id="7" w:name="mark"/><w:r><w:t>A</w:t></w:r><w:bookmarkEnd w:id="7"/></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(whole);
        delete_row(whole, &table, whole, &json!({"table": 1, "row": 1}))
            .expect("a bookmark wholly inside the row goes with it");
    }

    #[test]
    fn deleting_a_row_holding_contents_or_a_listed_heading_is_refused() {
        let contents = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(contents);
        let failure = delete_row(contents, &table, contents, &json!({"table": 1, "row": 1}))
            .expect_err("a table of contents");
        assert!(failure.reason.contains("table of contents"), "{failure:?}");

        let heading = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:bookmarkStart w:id="1" w:name="_Toc1"/><w:r><w:t>Title</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(heading);
        let failure = delete_row(heading, &table, heading, &json!({"table": 1, "row": 1}))
            .expect_err("a listed heading");
        assert!(failure.reason.contains("Title"), "{failure:?}");
    }

    #[test]
    fn an_inserted_column_adds_its_grid_column_and_a_cell_to_every_row() {
        let table = table_of(SIMPLE);
        let out = insert_column(
            &table,
            SIMPLE,
            &json!({"table": 1, "column": 1, "position": "after", "width": 50}),
        )
        .expect("an inserted column");
        assert_eq!(grid_col_spans(&out).len(), 3);
        assert_eq!(grid_col_width(&out, grid_col_spans(&out)[1]), Some(1000));
        for row in rows_of(&out) {
            assert_eq!(row.cells.len(), 3);
        }
        assert_eq!(text::spelled_text(&out), "ABCD");
    }

    #[test]
    fn a_column_width_outside_the_bound_is_refused() {
        let table = table_of(SIMPLE);
        let failure = insert_column(
            &table,
            SIMPLE,
            &json!({"table": 1, "column": 1, "width": 0}),
        )
        .expect_err("an out-of-range width");
        assert!(failure.reason.contains("column width"), "{failure:?}");
    }

    #[test]
    fn a_column_inside_a_span_is_refused_for_insert_and_delete() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let failure = insert_column(&table, xml, &json!({"table": 1, "column": 1}))
            .expect_err("a spanning cell");
        assert!(
            failure.reason.contains("spans more than one column"),
            "{failure:?}"
        );
        let table = table_of(xml);
        let failure = delete_column(xml, &table, xml, &json!({"table": 1, "column": 2}))
            .expect_err("a spanning cell");
        assert!(
            failure.reason.contains("spans more than one column"),
            "{failure:?}"
        );

        let merged = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(merged);
        let failure = delete_column(merged, &table, merged, &json!({"table": 1, "column": 1}))
            .expect_err("a merged cell");
        assert!(failure.reason.contains("merged cell"), "{failure:?}");
    }

    #[test]
    fn a_deleted_column_removes_its_grid_column_and_every_cell_covering_it() {
        let table = table_of(SIMPLE);
        let out = delete_column(SIMPLE, &table, SIMPLE, &json!({"table": 1, "column": 1}))
            .expect("a deleted column");
        assert_eq!(grid_col_spans(&out).len(), 1);
        for row in rows_of(&out) {
            assert_eq!(row.cells.len(), 1);
        }
        assert_eq!(text::spelled_text(&out), "BD");
    }

    #[test]
    fn merging_cells_keeps_both_texts_in_reading_order_and_splitting_restores_them() {
        let table = table_of(SIMPLE);
        let merged = merge_cells(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 1, "column": 2}}),
        )
        .expect("a merged row");
        assert_eq!(text::spelled_text(&merged), "ABCD");
        let rows = rows_of(&merged);
        assert_eq!(rows[0].cells.len(), 1);
        assert_eq!(rows[0].cells[0].width, 2);

        let table = table_of(&merged);
        let split = split_cell(
            &merged,
            &table,
            &merged,
            &json!({"table": 1, "row": 1, "column": 1}),
        )
        .expect("a split cell");
        let rows = rows_of(&split);
        assert_eq!(rows[0].cells.len(), 2);
        assert_eq!(rows[0].cells[0].width, 1);
        assert_eq!(text::spelled_text(&split), "ABCD");
    }

    #[test]
    fn merging_a_rectangle_starts_a_vertical_merge_and_split_clears_it() {
        let table = table_of(SIMPLE);
        let merged = merge_cells(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 2, "column": 1}}),
        )
        .expect("a merged column");
        let rows = rows_of(&merged);
        assert_eq!(rows[0].cells[0].v_merge, MergeState::Restart);
        assert_eq!(rows[1].cells[0].origin, (1, 1));
        assert_eq!(text::spelled_text(&merged), "ACBD");

        let table = table_of(&merged);
        let split = split_cell(
            &merged,
            &table,
            &merged,
            &json!({"table": 1, "row": 2, "column": 1}),
        )
        .expect("a split cell");
        let rows = rows_of(&split);
        assert_eq!(rows[0].cells[0].v_merge, MergeState::None);
        assert_eq!(rows[1].cells[0].origin, (2, 1));
    }

    #[test]
    fn an_unmerged_cell_cannot_be_split() {
        let table = table_of(SIMPLE);
        let failure = split_cell(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "row": 1, "column": 1}),
        )
        .expect_err("an unmerged cell");
        assert!(failure.reason.contains("is not merged"), "{failure:?}");
    }

    #[test]
    fn a_merge_names_two_cells_in_order() {
        let table = table_of(SIMPLE);
        let failure = merge_cells(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 1, "column": 1}}),
        )
        .expect_err("a single cell");
        assert!(failure.reason.contains("at least two cells"), "{failure:?}");
        let table = table_of(SIMPLE);
        let failure = merge_cells(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "from": {"row": 2, "column": 1}, "to": {"row": 1, "column": 1}}),
        )
        .expect_err("a reversed range");
        assert!(failure.reason.contains("comes after"), "{failure:?}");
        let table = table_of(SIMPLE);
        let failure = merge_cells(
            SIMPLE,
            &table,
            SIMPLE,
            &json!({"table": 1, "from": {"row": 1}, "to": {"row": 1, "column": 2}}),
        )
        .expect_err("a malformed range");
        assert!(failure.reason.contains("from and to"), "{failure:?}");
    }

    #[test]
    fn a_legacy_horizontal_merge_splits_into_its_columns() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:hMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:hMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let out = split_cell(
            xml,
            &table,
            xml,
            &json!({"table": 1, "row": 1, "column": 1}),
        )
        .expect("a split");
        let rows = rows_of(&out);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells.len(), 3);
        assert_eq!(rows[0].cells[0].origin, (1, 1));
        assert_eq!(rows[0].cells[1].origin, (1, 2));
        assert_eq!(rows[0].cells[2].origin, (1, 3));
        assert_eq!(text::spelled_text(&out), "AB");
    }

    #[test]
    fn an_overlapping_merge_is_refused_when_split() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p/></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let failure = split_cell(
            xml,
            &table,
            xml,
            &json!({"table": 1, "row": 1, "column": 1}),
        )
        .expect_err("an overlapping merge");
        assert!(failure.reason.contains("overlaps a merge"), "{failure:?}");
    }

    #[test]
    fn a_nested_cell_property_is_not_the_outer_cell_s() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p/><w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="5"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl></w:tc>"#,
            r#"<w:tc><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        assert_eq!(table.rows[0].cells[0].width, 1);
        assert_eq!(table.rows[0].cells[1].column, 2);
    }

    #[test]
    fn inserting_a_row_into_a_table_past_the_column_cap_is_refused() {
        let columns = *table_columns_max() + 1;
        let mut xml = String::from("<w:tbl><w:tblGrid>");
        for _ in 0..columns {
            xml.push_str(r#"<w:gridCol w:w="100"/>"#);
        }
        xml.push_str("</w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>");
        let table = table_of(&xml);
        let failure = insert_row(&table, &xml, &json!({"table": 1, "row": 1}))
            .expect_err("a table past the cap");
        assert!(failure.reason.contains("at most"), "{failure:?}");
    }

    #[test]
    fn deleting_a_column_adjusts_a_row_s_omitted_columns() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:gridBefore w:val="1"/><w:gridAfter w:val="1"/></w:trPr><w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let out = delete_column(xml, &table, xml, &json!({"table": 1, "column": 1}))
            .expect("a deleted first column");
        let rows = rows_of(&out);
        assert_eq!(rows[1].cells[0].column, 1);
        let second_row = &out[rows[1].span.0..rows[1].span.1];
        assert_eq!(target::row_grid_before(second_row), 0);
        assert_eq!(target::row_grid_after(second_row), 1);

        let table = table_of(xml);
        let out = delete_column(xml, &table, xml, &json!({"table": 1, "column": 3}))
            .expect("a deleted last column");
        let rows = rows_of(&out);
        assert_eq!(rows[1].cells[0].column, 2);
        let second_row = &out[rows[1].span.0..rows[1].span.1];
        assert_eq!(target::row_grid_before(second_row), 1);
        assert_eq!(target::row_grid_after(second_row), 0);
    }

    #[test]
    fn a_cell_holding_a_prefixed_drawing_or_table_is_not_empty() {
        assert!(content_is_empty("<w:p/>"));
        assert!(content_is_empty(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr></w:r></w:p>"#
        ));
        for content in [
            "<x:drawing/>",
            "<x:pict/>",
            "<x:tbl/>",
            "<x:object/>",
            r#"<w:p><w:r><w:sym w:font="Symbol" w:char="F0B7"/></w:r></w:p>"#,
            r"<w:p><m:oMath/></w:p>",
            r"<w:p><w:r><w:tab/></w:r></w:p>",
            r"<w:p><w:r><w:br/></w:r></w:p>",
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:p>"#,
            r#"<w:p><w:bookmarkStart w:id="1" w:name="mark"/></w:p>"#,
        ] {
            assert!(!content_is_empty(content), "{content}");
        }
    }

    #[test]
    fn merging_cells_keeps_symbols_and_markers() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:sym w:font="Symbol" w:char="F0B7"/></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:bookmarkStart w:id="1" w:name="m"/><w:bookmarkEnd w:id="1"/></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let merged = merge_cells(
            xml,
            &table,
            xml,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 1, "column": 2}}),
        )
        .expect("a merged row");
        assert!(merged.contains("<w:sym"), "{merged}");
        assert!(merged.contains("bookmarkStart"), "{merged}");
    }

    #[test]
    fn merging_cells_keeps_a_bookmark_that_spans_beyond_the_merge() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:bookmarkStart w:id="1" w:name="m"/></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><w:bookmarkEnd w:id="1"/></w:p>"#,
        );
        let table = table_of(xml);
        let merged = merge_cells(
            xml,
            &table,
            xml,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 1, "column": 2}}),
        )
        .expect("a merge preserving the bookmark");
        assert!(merged.contains("bookmarkStart"), "{merged}");
        assert!(merged.contains("bookmarkEnd"), "{merged}");
    }

    #[test]
    fn splitting_a_merge_that_would_leave_a_dangling_bookmark_is_refused() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:bookmarkStart w:id="1" w:name="m"/><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:bookmarkEnd w:id="1"/></w:p></w:tc></w:tr>"#,
            r#"</w:tbl>"#,
        );
        let table = table_of(xml);
        let failure = split_cell(
            xml,
            &table,
            xml,
            &json!({"table": 1, "row": 1, "column": 1}),
        )
        .expect_err("a dangling bookmark");
        assert!(failure.reason.contains("bookmark"), "{failure:?}");
    }

    #[test]
    fn merging_cells_keeps_the_contents_markers_and_mixed_prefix_text_it_relocates() {
        let xml = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:bookmarkStart w:id="1" w:name="_Toc1"/><w:r><w:t>Heading</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Commented</w:t></w:r><w:commentRangeEnd w:id="1"/></w:p>"#,
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>TOC \o "1-3"</w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Entry</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            r#"<w:p><w:r><x:t>Mixed</x:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let table = table_of(xml);
        let merged = merge_cells(
            xml,
            &table,
            xml,
            &json!({"table": 1, "from": {"row": 1, "column": 1}, "to": {"row": 1, "column": 2}}),
        )
        .expect("a merge preserving its content");
        for kept in [
            "Heading",
            "Commented",
            "TOC",
            "Entry",
            "Mixed",
            "commentRangeStart",
            "fldChar",
        ] {
            assert!(merged.contains(kept), "{kept}: {merged}");
        }
    }
}
