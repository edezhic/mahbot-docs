//! Cell hyperlinks: the caller's link form, the sheet's hyperlink list and the external
//! relationships it needs, shrinking a link when a cell leaves it.

use std::collections::HashSet;
use std::fmt::Write as _;

use serde_json::Value;

use super::super::{Dialect, Editor, opc, refuse_unknown_properties, stringified};
use super::part_too_deep;
use super::{rect_label, rects_contain, rects_overlap, reference_rect};
use crate::formula::Error;
use crate::operation::Failure;
use crate::package::family::REL_HYPERLINK;
use crate::package::rels::parse_any;
use crate::support::{escaped_x_string_attribute, next_free_number, rels_part_for};
use crate::vocabulary::{vocabulary, xlsx_link_kind, xlsx_phrase};
use crate::writing::xml;

/// A hyperlink the caller named.
#[derive(Clone, Debug)]
pub(super) struct LinkSpec {
    pub(super) kind: &'static str,
    pub(super) target: String,
    pub(super) tooltip: Option<String>,
}

/// What an edit says about one cell's link.
pub(super) enum LinkChange {
    /// An explicit null: remove the link.
    Remove,
    /// A link to write.
    Set(LinkSpec),
}

/// The note a clear that split one link over several rectangles leaves.
pub(super) struct SplitNote {
    pub(super) range: String,
    pub(super) count: usize,
    pub(super) ranges: String,
}

/// The caller's hyperlink value on a `set_cell` edit; `None` when the edit states none.
pub(super) fn read_change(edit: &Value) -> Result<Option<LinkChange>, Failure> {
    let Some(value) = edit.get("hyperlink") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(Some(LinkChange::Remove));
    }
    parse(value).map(|spec| Some(LinkChange::Set(spec)))
}

/// The caller's hyperlink form, validated.
pub(super) fn parse(value: &Value) -> Result<LinkSpec, Failure> {
    let marks = &vocabulary().marks;
    let shape = || {
        Failure::usage(marks.format(
            "edit_hyperlink_shape",
            &[("value", &stringified(Some(value)))],
        ))
    };
    let Some(object) = value.as_object() else {
        return Err(shape());
    };
    refuse_unknown_properties(
        object,
        &["kind", "target", "tooltip"],
        xlsx_phrase("what_hyperlink"),
    )?;
    let kind_text = match object.get("kind") {
        Some(Value::String(text)) => text.as_str(),
        _ => return Err(shape()),
    };
    let external = xlsx_link_kind("external");
    let file = xlsx_link_kind("file");
    let location = xlsx_link_kind("location");
    let kind = if kind_text == external {
        external
    } else if kind_text == file {
        file
    } else if kind_text == location {
        location
    } else {
        return Err(Failure::usage(
            marks.format("edit_hyperlink_kind", &[("kind", kind_text)]),
        ));
    };
    let Some(raw) = object.get("target").and_then(Value::as_str) else {
        return Err(shape());
    };
    if raw.trim().is_empty() {
        return Err(Failure::usage(
            marks.get("edit_hyperlink_target_empty").to_string(),
        ));
    }
    let target = if kind == file {
        if raw.starts_with('/') {
            raw.to_string()
        } else {
            format!("/{raw}")
        }
    } else if kind == location {
        if raw.starts_with('#') && Error::from_literal(raw).is_none() {
            raw[1..].to_string()
        } else {
            raw.to_string()
        }
    } else {
        raw.to_string()
    };
    if target.trim().is_empty() {
        return Err(Failure::usage(
            marks.get("edit_hyperlink_target_empty").to_string(),
        ));
    }
    if target.chars().any(char::is_control) {
        return Err(Failure::usage(
            marks.get("edit_hyperlink_target_control").to_string(),
        ));
    }
    if kind == external && target.starts_with('/') {
        return Err(Failure::usage(
            marks.get("edit_hyperlink_target_file_path").to_string(),
        ));
    }
    let max = vocabulary().limits.xlsx_hyperlink_target_chars_max;
    if target.chars().count() > max {
        return Err(Failure::usage(marks.format(
            "edit_text_too_long",
            &[
                ("what", xlsx_phrase("what_hyperlink_target")),
                ("max", &max.to_string()),
            ],
        )));
    }
    let tooltip = match object.get("tooltip") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return Err(shape()),
    };
    Ok(LinkSpec {
        kind,
        target,
        tooltip,
    })
}

/// The link element a spec writes over `reference`, with the relationship `id` an external or file
/// link needs under `prefix`; a prefix the worksheet root does not declare for the link is declared
/// by the link itself through `declaration`.
fn link_element(
    reference: &str,
    spec: &LinkSpec,
    id: Option<&str>,
    prefix: &str,
    declaration: &str,
) -> String {
    let mut out = format!("<hyperlink ref=\"{reference}\"{declaration}");
    if spec.kind == xlsx_link_kind("location") {
        let _ = write!(
            out,
            " location=\"{}\"",
            escaped_x_string_attribute(&spec.target)
        );
    } else if let Some(id) = id {
        let _ = write!(out, " {prefix}:id=\"{}\"", escaped_x_string_attribute(id));
    }
    if let Some(tooltip) = &spec.tooltip {
        let _ = write!(out, " tooltip=\"{}\"", escaped_x_string_attribute(tooltip));
    }
    out.push_str("/>");
    out
}

/// The `<Relationship>` element for an external target of `rel_type`.
fn external_relationship(id: &str, target: &str, rel_type: &str) -> String {
    format!(
        "<Relationship Id=\"{id}\" Type=\"{rel_type}\" Target=\"{}\" TargetMode=\"External\"/>",
        escaped_x_string_attribute(target)
    )
}

/// The relationship id a spec writes in `rels` for the sheet, adding the relationship when no
/// external hyperlink already names the same target.
fn relationship_for(
    rels: &mut Option<String>,
    spec: &LinkSpec,
    sheet: &str,
    part: &str,
    rel_type: &str,
) -> Result<String, Failure> {
    if let Some(text) = rels.as_deref()
        && let Some(rel) = opc::relationships(text).into_iter().find(|rel| {
            rel.external && rel.kind.ends_with(REL_HYPERLINK) && rel.target == spec.target
        })
    {
        return Ok(rel.id);
    }
    let mut used = opc::prefixed_relationship_id_numbers(sheet);
    if let Some(text) = rels.as_deref() {
        used.extend(opc::relationship_id_numbers(text));
    }
    let id = format!("rId{}", next_free_number(&used, u64::MAX, 1));
    let element = external_relationship(&id, &spec.target, rel_type);
    match rels.as_deref() {
        Some(text) => {
            let Some(added) = opc::with_relationship_element(text, &element) else {
                return Err(unreadable_rels(part));
            };
            *rels = Some(added);
        }
        None => *rels = Some(opc::fresh_rels(&element)),
    }
    Ok(id)
}

fn unreadable_rels(part: &str) -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .format("edit_relationships_unreadable", &[("part", part)]),
    )
}

/// The sheet's relationship list, read once and refused when it is not one this writer can keep.
pub(super) fn read_rels(editor: &mut Editor, sheet_part: &str) -> Result<Option<String>, Failure> {
    let rels_part = rels_part_for(sheet_part);
    if !editor.holds(&rels_part) {
        return Ok(None);
    }
    let Some(text) = editor.read(&rels_part)? else {
        return Ok(None);
    };
    let readable = parse_any(text.as_bytes(), None)
        .is_ok_and(|declared| declared.entries.is_some() && !declared.cut && !declared.lost_chunk)
        && opc::rels_writable(Some(&text));
    if !readable {
        return Err(unreadable_rels(&rels_part));
    }
    Ok(Some(text))
}

/// Write the relationship part back when it changed.
pub(super) fn commit_rels(
    editor: &mut Editor,
    sheet_part: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<(), Failure> {
    if before == after {
        return Ok(());
    }
    let Some(after) = after else {
        return Ok(());
    };
    editor.write_text(&rels_part_for(sheet_part), after.to_string())
}

/// One `<hyperlink>` in a sheet's own list, its range when the ref parses, and its raw element.
struct ExistingLink {
    rect: Option<super::Rect>,
    text: String,
}

/// Every link in `sheet` in document order, with its range where its `ref` parses.
///
/// # Errors
///
/// The sheet opens a `<hyperlinks>` or `<hyperlink>` element and never closes it, or nests past the
/// element-depth bound.
fn existing_links(sheet: &str, part: &str) -> Result<Vec<ExistingLink>, Failure> {
    xml::ensure_local_closed(sheet, "hyperlinks", "the sheet part")?;
    xml::ensure_local_closed(sheet, "hyperlink", "the sheet part")?;
    let root_prefix = xml::root_prefix(sheet);
    let Some(block) = xml::root_child_in_scope(sheet, "hyperlinks", "spreadsheetml", &root_prefix)
    else {
        return Ok(Vec::new());
    };
    let outer = xml::namespace_layers_at(sheet, block.start).map_err(|_| part_too_deep(part))?;
    Ok(xml::child_elements_in_scope(
        &block.text,
        "hyperlinks",
        "hyperlink",
        &outer,
        "spreadsheetml",
        &root_prefix,
    )
    .into_iter()
    .map(|text| {
        let open = xml::open_of_local(text, "hyperlink");
        let rect = xml::attribute_value(open, "ref").and_then(reference_rect);
        ExistingLink {
            rect,
            text: text.to_string(),
        }
    })
    .collect())
}

/// The sheet with a new `<hyperlinks>` block or rebuilt block holding `links`; an empty list
/// removes the block.
fn with_links(sheet: &str, links: &[String], part: &str) -> Result<String, Failure> {
    let prefix = xml::root_prefix(sheet);
    let block = xml::writable_root_child_in_scope(
        sheet,
        "hyperlinks",
        "spreadsheetml",
        &prefix,
        "the sheet part",
    )?;
    let current: Vec<String> = existing_links(sheet, part)?
        .into_iter()
        .map(|link| link.text)
        .collect();
    if current == links {
        return Ok(sheet.to_string());
    }
    if links.is_empty() {
        return Ok(match block {
            Some(block) => format!("{}{}", &sheet[..block.start], &sheet[block.end..]),
            None => sheet.to_string(),
        });
    }
    let name = block
        .as_ref()
        .and_then(|block| xml::first_tag_name(&block.text))
        .map_or_else(
            || xml::qualified_local(&prefix, "hyperlinks"),
            str::to_string,
        );
    let open = block.as_ref().map_or_else(
        || format!("<{name}>"),
        |block| xml::open_to_paired(xml::open_of_local(&block.text, "hyperlinks")),
    );
    let element = format!("{open}{}</{name}>", links.join(""));
    if let Some(block) = block {
        return Ok(format!(
            "{}{element}{}",
            &sheet[..block.start],
            &sheet[block.end..]
        ));
    }
    super::insert_worksheet_child(sheet, "hyperlinks", &element)
}

/// The relationships namespace a link's ids are written under: the prefix to use and the
/// relationship type of the sheet's dialect.
#[derive(Debug)]
struct RelNamespace {
    prefix: opc::NamespaceUse,
    rel_type: String,
}

/// The sheet with its worksheet root checked and the relationships namespace of its dialect
/// resolved: the prefix to write its ids under, with the declaration the link carries when the root
/// cannot state it, and the relationship type.
fn ensure_rel_prefix(editor: &mut Editor, sheet: &str) -> Result<(String, RelNamespace), Failure> {
    let root = xml::root_element(sheet)
        .filter(|root| {
            xml::local_of(root.name) == "worksheet"
                && xml::root_namespace_prefix_of(root, "spreadsheetml").is_some()
        })
        .ok_or_else(|| Failure::usage(vocabulary().marks.get("edit_worksheet_root").to_string()))?;
    let dialect = Dialect::of_root(&root);
    let (updated, prefix) =
        opc::with_namespace_on_root_charged(editor, sheet, &root, "r", dialect.relationship_ns())?;
    Ok((
        updated,
        RelNamespace {
            prefix,
            rel_type: dialect.relationship_type(REL_HYPERLINK),
        },
    ))
}

/// Whether `rect` covers exactly one cell.
fn single_cell(rect: &super::Rect) -> bool {
    rect.first_row == rect.last_row && rect.first_column == rect.last_column
}

/// The rectangles left of `rect` after removing `(row, column)`, in a stable order: rows above
/// full width, the remaining cells of the removed row, and rows below full width.
fn remaining_rects(rect: &super::Rect, row: u64, column: usize) -> Vec<super::Rect> {
    let mut out = Vec::new();
    if rect.first_row < row {
        out.push(super::Rect {
            first_row: rect.first_row,
            last_row: row - 1,
            first_column: rect.first_column,
            last_column: rect.last_column,
        });
    }
    if rect.first_column < column {
        out.push(super::Rect {
            first_row: row,
            last_row: row,
            first_column: rect.first_column,
            last_column: column - 1,
        });
    }
    if column < rect.last_column {
        out.push(super::Rect {
            first_row: row,
            last_row: row,
            first_column: column + 1,
            last_column: rect.last_column,
        });
    }
    if row < rect.last_row {
        out.push(super::Rect {
            first_row: row + 1,
            last_row: rect.last_row,
            first_column: rect.first_column,
            last_column: rect.last_column,
        });
    }
    out
}

/// The sheet with the link at `element` replaced by copies over `rects`.
fn replace_link_with_rects(element: &str, rects: &[super::Rect]) -> Vec<String> {
    rects
        .iter()
        .map(|rect| xml::set_xml_attribute(element, "ref", Some(&rect_label(rect))))
        .collect()
}

/// Remove the sheet's hyperlink relationships no hyperlink references any longer.
fn prune_relationships(rels: &mut Option<String>, links: &[String]) {
    let Some(text) = rels.as_deref() else {
        return;
    };
    let used: HashSet<String> = links
        .iter()
        .filter_map(|link| {
            xml::local_attribute_value(xml::open_of_local(link, "hyperlink"), "id")
                .map(str::to_string)
        })
        .collect();
    let next = opc::without_relationships(text, |rel| {
        rel.kind.ends_with(REL_HYPERLINK) && !used.contains(&rel.id)
    });
    if next != text {
        *rels = Some(next);
    }
}

/// Write or remove a link over `rect` on `sheet_text`, updating `rels` in place.
pub(super) fn apply_change(
    editor: &mut Editor,
    sheet_text: &str,
    rect: &super::Rect,
    change: &LinkChange,
    rels: &mut Option<String>,
    sheet_part: &str,
) -> Result<String, Failure> {
    let reference = rect_label(rect);
    xml::ensure_local_closed(sheet_text, "hyperlink", "the sheet part")?;
    let (sheet, namespace) = match change {
        LinkChange::Set(spec) if spec.kind != xlsx_link_kind("location") => {
            let (sheet, namespace) = ensure_rel_prefix(editor, sheet_text)?;
            (sheet, Some(namespace))
        }
        _ => (sheet_text.to_string(), None),
    };
    let links = existing_links(&sheet, sheet_part)?;
    let overlapping: Vec<usize> = links
        .iter()
        .enumerate()
        .filter(|(_, link)| link.rect.is_some_and(|range| rects_overlap(&range, rect)))
        .map(|(index, _)| index)
        .collect();
    for index in &overlapping {
        if let Some(range) = links[*index].rect
            && !single_cell(&range)
            && range != *rect
        {
            return Err(Failure::usage(vocabulary().marks.format(
                "edit_hyperlink_range_partial",
                &[("range", &rect_label(&range)), ("target", &reference)],
            )));
        }
    }
    let mut texts: Vec<String> = links.iter().map(|link| link.text.clone()).collect();
    let original = texts.clone();
    if matches!(change, LinkChange::Remove) {
        for index in overlapping.iter().rev() {
            texts.remove(*index);
        }
    }
    if let LinkChange::Set(spec) = change {
        let id = if spec.kind == xlsx_link_kind("location") {
            None
        } else {
            let namespace = namespace.as_ref().ok_or_else(Failure::engine)?;
            Some(relationship_for(
                rels,
                spec,
                &sheet,
                sheet_part,
                &namespace.rel_type,
            )?)
        };
        let prefix = namespace
            .as_ref()
            .map_or("r", |namespace| namespace.prefix.prefix());
        let declaration = namespace
            .as_ref()
            .map_or_else(String::new, |namespace| namespace.prefix.declaration());
        let link = link_element(&reference, spec, id.as_deref(), prefix, &declaration);
        let element = xml::qualify_elements(&xml::root_prefix(&sheet), &link);
        if let Some(&first) = overlapping.first() {
            texts[first] = element;
            for index in overlapping.iter().skip(1).rev() {
                texts.remove(*index);
            }
        } else {
            texts.push(element);
        }
    }
    let updated = with_links(&sheet, &texts, sheet_part)?;
    if texts != original {
        prune_relationships(rels, &texts);
    }
    Ok(updated)
}

/// Whether a link in `sheet` covers any cell of `rect`.
///
/// # Errors
///
/// The sheet opens a `<hyperlinks>` or `<hyperlink>` element and never closes it, or nests past the
/// element-depth bound.
pub(super) fn covers_rect(sheet: &str, rect: &super::Rect, part: &str) -> Result<bool, Failure> {
    Ok(existing_links(sheet, part)?
        .iter()
        .any(|link| link.rect.is_some_and(|range| rects_overlap(&range, rect))))
}

/// A cell whose value was cleared: a single-cell link goes, a multi-cell link shrinks to the
/// rectangles that remain, one per rectangle and named when there is more than one.
pub(super) fn clear_link(
    sheet_text: &str,
    rect: &super::Rect,
    rels: &mut Option<String>,
    part: &str,
) -> Result<(String, Option<SplitNote>), Failure> {
    let links = existing_links(sheet_text, part)?;
    let mut texts: Vec<String> = links.iter().map(|link| link.text.clone()).collect();
    let mut split = None;
    for (index, link) in links.iter().enumerate().rev() {
        let Some(range) = link.rect else {
            continue;
        };
        if !rects_overlap(&range, rect) {
            continue;
        }
        if range == *rect || rects_contain(rect, &range) {
            texts.remove(index);
        } else if single_cell(rect) {
            let rects = remaining_rects(&range, rect.first_row, rect.first_column);
            let replacements = replace_link_with_rects(&link.text, &rects);
            if replacements.len() > 1 {
                let ranges: Vec<String> = rects.iter().map(rect_label).collect();
                split = Some(SplitNote {
                    range: rect_label(&range),
                    count: replacements.len(),
                    ranges: ranges.join(", "),
                });
            }
            texts.splice(index..=index, replacements);
        } else {
            return Err(Failure::usage(vocabulary().marks.format(
                "edit_hyperlink_range_partial",
                &[
                    ("range", &rect_label(&range)),
                    ("target", &rect_label(rect)),
                ],
            )));
        }
    }
    let updated = with_links(sheet_text, &texts, part)?;
    prune_relationships(rels, &texts);
    Ok((updated, split))
}

/// The hyperlinks block and relationship list a created sheet carries for `links`, in order. The
/// worksheet root must declare the relationships prefix when `links` holds a non-location link.
pub(super) fn created_parts(links: &[(String, LinkSpec)]) -> (String, String) {
    if links.is_empty() {
        return (String::new(), String::new());
    }
    let mut rels = String::new();
    let mut elements = Vec::new();
    let rel_type = Dialect::Transitional.relationship_type(REL_HYPERLINK);
    for (index, (reference, spec)) in links.iter().enumerate() {
        let id = if spec.kind == xlsx_link_kind("location") {
            None
        } else {
            let id = format!("rId{}", index + 1);
            let element = external_relationship(&id, &spec.target, &rel_type);
            rels = if rels.is_empty() {
                opc::fresh_rels(&element)
            } else {
                opc::with_relationship_element(&rels, &element)
                    .expect("a fresh relationships part accepts another relationship")
            };
            Some(id)
        };
        elements.push(link_element(reference, spec, id.as_deref(), "r", ""));
    }
    (
        format!("<hyperlinks>{}</hyperlinks>", elements.join("")),
        rels,
    )
}

/// Whether any link in `links` needs the relationships namespace declared on the worksheet root.
pub(super) fn needs_relationship_namespace(links: &[(String, LinkSpec)]) -> bool {
    links
        .iter()
        .any(|(_, spec)| spec.kind != xlsx_link_kind("location"))
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{SHEET_OPEN, part, produced, refused, with_parts};
    use super::*;
    use crate::testing::scratch;
    use serde_json::json;

    #[test]
    fn a_link_declares_the_relationship_namespace_and_reads_back() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "Site",
                "hyperlink": {
                    "kind": "external",
                    "target": "https://example.com",
                    "tooltip": "Open"
                }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(
                r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#
            ),
            "{sheet}"
        );
        assert!(
            sheet.contains(r#"<hyperlink ref="C1" r:id="rId1" tooltip="Open"/>"#),
            "{sheet}"
        );
        let rels = part(&directory, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(rels.contains(r#"Target="https://example.com""#), "{rels}");
        let out = scratch();
        let reading = crate::reading::read(
            &directory.path().join("edited.xlsx"),
            "edited.xlsx",
            out.path(),
        );
        let text = match reading {
            crate::reading::Reading::Text { text, .. } => text,
            other => panic!("expected text reading, got {other:?}"),
        };
        assert!(text.contains("https://example.com"), "{text}");
    }

    #[test]
    fn an_unclosed_hyperlink_refuses_clearing_the_cell() {
        let sheet = format!(
            "{SHEET_OPEN}<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><hyperlinks><hyperlink ref=\"A1\">"
        );
        assert!(existing_links(&sheet, "xl/worksheets/sheet1.xml").is_err());
        let (outcome, _) = produced(
            with_parts(&sheet, None),
            json!([{ "op": "clear_cell", "sheet": "First", "cell": "A1" }]),
        );
        assert!(outcome.failure.is_some());
    }

    #[test]
    fn an_empty_file_target_is_refused_and_a_plain_one_is_absolute() {
        let (outcome, _) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "file", "target": "" }
            }]),
        );
        assert!(
            refused(&outcome).contains("cannot be empty"),
            "{:?}",
            outcome.failure
        );
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "x",
                "hyperlink": { "kind": "file", "target": "data.csv" }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let rels = part(&directory, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(rels.contains(r#"Target="/data.csv""#), "{rels}");
    }

    #[test]
    fn a_whitespace_only_target_is_refused() {
        for kind in ["external", "file", "location"] {
            let (outcome, _directory) = produced(
                crate::test_support::build::xlsx_basic(),
                json!([{
                    "op": "set_cell",
                    "sheet": "First",
                    "cell": "C1",
                    "value": "x",
                    "hyperlink": { "kind": kind, "target": "  " }
                }]),
            );
            assert!(
                refused(&outcome).contains("cannot be empty"),
                "{kind}: {:?}",
                outcome.failure
            );
        }
    }

    #[test]
    fn the_relationship_prefix_and_root_are_read_from_the_real_root() {
        let strict = "http://purl.oclc.org/ooxml/officeDocument/relationships";
        let transitional = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{strict}"><sheetData/></worksheet>"#
        );
        let (mut editor, _directory) =
            crate::testing::opened_workbook_bytes(with_parts(&sheet, None));
        let (updated, namespace) = ensure_rel_prefix(&mut editor, &sheet).expect("a prefix");
        assert_eq!(namespace.prefix.prefix(), "r");
        assert!(
            namespace
                .prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{transitional}""#))
        );
        assert_eq!(namespace.rel_type, format!("{transitional}/hyperlink"));
        assert_eq!(updated, sheet);
        let strict_main = "http://purl.oclc.org/ooxml/spreadsheetml/main";
        let strict_sheet = format!(
            r#"<worksheet xmlns="{strict_main}" xmlns:r="{transitional}"><sheetData/></worksheet>"#
        );
        let (updated, namespace) = ensure_rel_prefix(&mut editor, &strict_sheet).expect("a prefix");
        assert_eq!(namespace.prefix.prefix(), "r");
        assert!(
            namespace
                .prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{strict}""#))
        );
        assert_eq!(namespace.rel_type, format!("{strict}/hyperlink"));
        assert_eq!(updated, strict_sheet);
        let bound = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:rel="{transitional}"><sheetData/></worksheet>"#
        );
        let (same, namespace) = ensure_rel_prefix(&mut editor, &bound).expect("a prefix");
        assert_eq!(namespace.prefix.prefix(), "rel");
        assert_eq!(namespace.prefix.declaration(), "");
        assert_eq!(same, bound);
        let commented = r#"<!-- <worksheet/> --><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#;
        let (updated, namespace) = ensure_rel_prefix(&mut editor, commented).expect("a prefix");
        assert_eq!(namespace.prefix.prefix(), "r");
        assert_eq!(namespace.prefix.declaration(), "");
        assert!(
            updated.starts_with("<!-- <worksheet/> --><worksheet "),
            "{updated}"
        );
        assert!(updated.contains(r#"xmlns:r=""#), "{updated}");
        let foreign = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="urn:other"><sheetData/></worksheet>"#;
        let (same, namespace) = ensure_rel_prefix(&mut editor, foreign).expect("a prefix");
        assert_eq!(namespace.prefix.prefix(), "r");
        assert!(
            namespace
                .prefix
                .declaration()
                .contains(&format!(r#"xmlns:r="{transitional}""#))
        );
        assert_eq!(same, foreign);
        let failure =
            ensure_rel_prefix(&mut editor, "<!-- <worksheet/> --><foo/>").expect_err("a refusal");
        assert!(
            failure
                .reason
                .contains("the sheet part's <worksheet> root is missing"),
            "{}",
            failure.reason
        );
    }

    #[test]
    fn a_hyperlink_in_a_block_shadowing_the_relationship_prefix_round_trips() {
        let rel = vocabulary().namespaces.uri("r", 0);
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{rel}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><hyperlinks xmlns:r="urn:other"><hyperlink ref="A1" location="Sheet2!A1"/></hyperlinks></worksheet>"#
        );
        let (outcome, directory) = produced(
            with_parts(&sheet, None),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "Site",
                "hyperlink": { "kind": "external", "target": "https://example.com" }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(&format!(
                r#"<hyperlink ref="C1" xmlns:r="{rel}" r:id="rId1"/>"#
            )),
            "{written}"
        );
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("output");
        let (outcome2, directory2) = produced(
            bytes,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "D1", "value": 2 }]),
        );
        assert!(outcome2.failure.is_none(), "{}", refused(&outcome2));
        let written2 = part(&directory2, "xl/worksheets/sheet1.xml");
        assert!(written2.contains(r"<v>2</v>"), "{written2}");
    }

    #[test]
    fn an_external_relationship_states_the_sheet_dialects_namespace() {
        let strict = "http://purl.oclc.org/ooxml/officeDocument/relationships";
        let rel_type = Dialect::Strict.relationship_type(REL_HYPERLINK);
        let element = external_relationship("rId1", "https://example.com", &rel_type);
        assert!(
            element.contains(&format!(r#"Type="{strict}/hyperlink""#)),
            "{element}"
        );
    }

    #[test]
    fn a_strict_worksheet_hyperlink_relationship_uses_the_strict_namespace() {
        let strict_main = "http://purl.oclc.org/ooxml/spreadsheetml/main";
        let strict = "http://purl.oclc.org/ooxml/officeDocument/relationships";
        let sheet = format!(
            r#"<worksheet xmlns="{strict_main}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let (outcome, directory) = produced(
            with_parts(&sheet, None),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "Site",
                "hyperlink": { "kind": "external", "target": "https://example.com" }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(&format!(r#"xmlns:r="{strict}""#)),
            "{written}"
        );
        let rels = part(&directory, "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(
            rels.contains(&format!(r#"Type="{strict}/hyperlink""#)),
            "{rels}"
        );
    }

    #[test]
    fn a_location_target_keeps_an_error_literal_and_drops_a_plain_marker() {
        let spec = parse(&json!({ "kind": "location", "target": "#REF!" })).expect("a spec");
        assert_eq!(spec.target, "#REF!");
        let spec = parse(&json!({ "kind": "location", "target": "#Other!A1" })).expect("a spec");
        assert_eq!(spec.target, "Other!A1");
    }

    #[test]
    fn an_external_target_starting_with_a_slash_is_refused_and_a_relationship_id_is_escaped() {
        let failure = parse(&json!({ "kind": "external", "target": "/tmp/site.html" }))
            .expect_err("a prefix that reads as a file target");
        assert!(
            failure
                .reason
                .contains("an external hyperlink target cannot start with '/'"),
            "{}",
            failure.reason
        );
        let spec = LinkSpec {
            kind: "external",
            target: "https://example.com".to_string(),
            tooltip: None,
        };
        let element = link_element("A1", &spec, Some("r\"1"), "r", "");
        assert!(element.contains("r:id=\"r&quot;1\""), "{element}");
    }

    #[test]
    fn a_null_hyperlink_removal_needs_no_value_and_keeps_the_cell_value() {
        let sheet = format!(
            "{SHEET_OPEN}<sheetData><row r=\"1\"><c r=\"A1\"><v>7</v></c></row></sheetData><hyperlinks><hyperlink ref=\"A1\" location=\"Other!A1\"/></hyperlinks></worksheet>"
        );
        let (outcome, directory) = produced(
            with_parts(&sheet, None),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "A1",
                "hyperlink": null
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("<hyperlink "), "{written}");
        assert!(written.contains("<v>7</v>"), "{written}");
    }

    #[test]
    fn rebuilding_the_hyperlinks_block_keeps_its_open_tag_and_declarations() {
        let sheet = format!(
            "{SHEET_OPEN}<sheetData><row r=\"1\"><c r=\"A1\"><v>7</v></c></row></sheetData><hyperlinks note=\"keep\" xmlns:u=\"urn:u\"><hyperlink ref=\"A1\" location=\"Other!A1\"/></hyperlinks></worksheet>"
        );
        let (outcome, directory) = produced(
            with_parts(&sheet, None),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "A1",
                "value": "7",
                "hyperlink": { "kind": "location", "target": "Other!A2" }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<hyperlinks note="keep" xmlns:u="urn:u">"#),
            "{written}"
        );
        assert!(written.contains("Other!A2"), "{written}");
    }

    #[test]
    fn a_hyperlink_under_a_foreign_r_binding_round_trips() {
        let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="urn:other"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#;
        let (outcome, directory) = produced(
            with_parts(sheet, None),
            json!([{
                "op": "set_cell",
                "sheet": "First",
                "cell": "C1",
                "value": "Site",
                "hyperlink": { "kind": "external", "target": "https://example.com" }
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            written.contains(r#"<hyperlink ref="C1" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/>"#),
            "{written}"
        );
        assert!(written.contains(r#"xmlns:r="urn:other""#), "{written}");
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("output");
        let (outcome2, directory2) = produced(
            bytes,
            json!([{ "op": "set_cell", "sheet": "First", "cell": "D1", "value": 2 }]),
        );
        assert!(outcome2.failure.is_none(), "{}", refused(&outcome2));
        let written2 = part(&directory2, "xl/worksheets/sheet1.xml");
        assert!(written2.contains(r"<v>2</v>"), "{written2}");
    }
}
