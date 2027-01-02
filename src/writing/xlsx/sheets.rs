//! Merges, the workbook's sheet list, and a picture.
//!
//! The picture a sheet embeds is read and sized by [`super::super::image`].
//!
//! # Invariants
//!
//! - A merge never touches the cells it covers: it changes what the sheet says about them, not what
//!   they hold.
//! - A sheet delete removes the worksheet part, its relationships and its content-type override, and
//!   leaves drawings, media and charts in the package: a part nothing points at is a valid OPC
//!   part, and removing one another part still names is not this edit's to do.
//! - A rename or a delete rewrites references through [`refs`].
//! - A sheet move remaps the workbook's own indices and nothing else: parts and `sheetId`s keep
//!   their numbers.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::super::Dialect;
use super::super::image::{PX_TO_EMU, Pixels, image_size, read_image};
use super::super::js_round;
use super::super::opc::{
    NamespaceUse, add_relationship, drawing_ns, next_media_part, rel_ns, relationship_id,
    relationship_map, remove_override, with_namespaces_charged, with_override,
    with_relationship_namespace_charged, without_relationship,
};
use super::super::package::CONTENT_TYPES;
use super::Editor;
use super::part_too_deep;
use super::refs::{self, Edit};
use super::{
    DRAWING_CONTENT_TYPE, DRAWING_REL_TYPE, DRAWINGS_DIRECTORY, MEDIA_DIRECTORY, RANGE, SheetList,
    WORKBOOK, WORKBOOK_RELS, WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE, WorkbookSheet,
    check_sheet_name, grid_rect, insert_worksheet_child, js_number, merge_rect, quoted_name,
    rect_label, rects_overlap, same_rect, sheet_edit, sheet_merges, sheet_part, stringified,
    xdr_ns,
};
use crate::operation::Failure;
use crate::package::family::{REL_BASE, REL_IMAGE, XLSX_WORKSHEETS_PREFIX};
use crate::support::{
    escaped_x_string_attribute, numbered_parts, part_directory, plural, rels_part_for, resolve_part,
};
use crate::vocabulary::{dimension_points, vocabulary};
use crate::writing::xml;

/// The workbook's sheet list close, the picture id a drawing numbers, and the drawing root's close:
/// the three patterns the sheet arms read a position or an identifier out of.
static SHEETS_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&xml::close_tag("sheets")).expect("the sheet list's close must be a pattern")
});
static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<xdr:cNvPr\b[^>]*\bid="(\d+)""#).expect("a picture's own id must be a pattern")
});
static DRAWING_CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&xml::close_tag("xdr:wsDr")).expect("the drawing root's close must be a pattern")
});

/// The worksheet part a sheet this edit adds is written with, in the workbook's own dialect: a
/// created workbook's sheet holds only `<sheetData>`, and this is the same shape.
fn new_worksheet(dialect: Dialect) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"{}\"><sheetData/></worksheet>",
        dialect.uri("spreadsheetml")
    )
}

/// `merge_cells`: the range normalized to its top-left corner and written as one `<mergeCell>` at
/// the end of the sheet's own block, or as a block of its own at the element's `CT_Worksheet` place.
///
/// # Errors
///
/// The sheet cannot be read, the range covers one cell, or it overlaps a merge the sheet already
/// has.
pub(super) fn merge_cells(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let rect = merge_rect(edit.get(RANGE), "")?;
    let label = rect_label(&rect);
    let name = sheet.name;
    sheet_edit(editor, &sheet.part, &name, |sheet_text, _| {
        let marks = &vocabulary().marks;
        xml::ensure_local_closed(sheet_text, "mergeCells", "the sheet part")?;
        xml::ensure_local_closed(sheet_text, "mergeCell", "the sheet part")?;
        let merges = sheet_merges(sheet_text);
        if let Some(overlap) = merges
            .merges
            .iter()
            .find(|merge| merge.rect.is_some_and(|held| rects_overlap(&held, &rect)))
        {
            let held = overlap.rect.unwrap_or(rect);
            let reference = overlap.reference.clone().unwrap_or_default();
            return Err(Failure::usage(if same_rect(&held, &rect) {
                marks.format(
                    "edit_merge_already",
                    &[
                        ("sheet", &quoted_name(&name)),
                        ("label", &label),
                        ("ref", &reference),
                    ],
                )
            } else {
                marks.format(
                    "edit_merge_overlaps",
                    &[
                        ("label", &label),
                        ("ref", &reference),
                        ("sheet", &quoted_name(&name)),
                    ],
                )
            }));
        }
        if merges.unreadable > 0 {
            return Err(Failure::usage(marks.format(
                "edit_merge_unreadable",
                &[("sheet", &quoted_name(&name))],
            )));
        }
        let Some(block) = merges.block else {
            return insert_worksheet_child(
                sheet_text,
                "mergeCells",
                &format!("<mergeCells count=\"1\"><mergeCell ref=\"{label}\"/></mergeCells>"),
            );
        };
        let parts = xml::element_parts_local(&block.text, "mergeCells").ok_or_else(|| {
            Failure::internal(marks.format("edit_worksheet_no_close", &[("name", "mergeCells")]))
        })?;
        let count = xml::attribute_value(&parts.open, "count")
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u64>().ok());
        let next_open = count.map_or_else(
            || parts.open.clone(),
            |count| {
                xml::set_xml_attribute(
                    &parts.open,
                    "count",
                    Some(&count.saturating_add(1).to_string()),
                )
            },
        );
        let cell_name = xml::qualified_local(&xml::root_prefix(sheet_text), "mergeCell");
        let close = xml::first_tag_name(&parts.open).unwrap_or("mergeCells");
        Ok(format!(
            "{}{next_open}{}<{cell_name} ref=\"{label}\"/></{close}>{}",
            &sheet_text[..block.start],
            parts.body,
            &sheet_text[block.end..]
        ))
    })
}

/// `unmerge_cells`: the `<mergeCell>` naming the range, after the same normalization the merge was
/// written with. A ref this crate cannot parse can never be the match and is left as it stands.
///
/// # Errors
///
/// The sheet cannot be read, nests past the element-depth bound, or the range is not a merge in it.
pub(super) fn unmerge_cells(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let rect = grid_rect(edit.get(RANGE)).map_err(Failure::usage)?;
    let label = rect_label(&rect);
    let name = sheet.name;
    sheet_edit(editor, &sheet.part, &name, |sheet_text, _| {
        let marks = &vocabulary().marks;
        xml::ensure_local_closed(sheet_text, "mergeCells", "the sheet part")?;
        xml::ensure_local_closed(sheet_text, "mergeCell", "the sheet part")?;
        let merges = sheet_merges(sheet_text);
        let target = merges
            .merges
            .iter()
            .find(|merge| merge.rect.is_some_and(|held| same_rect(&held, &rect)));
        let Some(target) = target else {
            let refs: Vec<&str> = merges
                .merges
                .iter()
                .filter_map(|merge| merge.reference.as_deref())
                .collect();
            let has = if refs.is_empty() {
                marks.get("edit_merge_none").to_string()
            } else {
                refs.join(", ")
            };
            return Err(Failure::usage(marks.format(
                "edit_unmerge_not_merge",
                &[
                    ("label", &label),
                    ("sheet", &quoted_name(&name)),
                    ("refs", &has),
                ],
            )));
        };
        let Some(block) = &merges.block else {
            return Ok(sheet_text.to_string());
        };
        let target_text = target.text.clone();
        let mut gone = false;
        let root_prefix = xml::root_prefix(sheet_text);
        let outer = xml::namespace_layers_at(sheet_text, block.start)
            .map_err(|_| part_too_deep(&sheet.part))?;
        let rewritten = xml::counted_container_in_scope(
            &block.text,
            "mergeCells",
            "mergeCell",
            &outer,
            "spreadsheetml",
            &root_prefix,
            |entry| {
                if !gone && entry == target_text {
                    gone = true;
                    return None;
                }
                Some(entry.to_string())
            },
        );
        Ok(format!(
            "{}{rewritten}{}",
            &sheet_text[..block.start],
            &sheet_text[block.end..]
        ))
    })
}

/// `add_sheet`: a fresh worksheet part, declared in the content types, named by a workbook
/// relationship and written last in the workbook's own sheet list. The part number is one past the
/// highest the package uses, so an existing sheet and the references to it are never renamed.
///
/// # Errors
///
/// The name is one ECMA-376 refuses, a sheet already uses it, the workbook has no sheet list, or a
/// part cannot be written.
pub(super) fn add_sheet(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let name = check_sheet_name(edit.get("name"), "the new sheet")?;
    let SheetList { workbook, sheets } = super::workbook_sheet_list(editor)?;
    if sheets
        .iter()
        .any(|entry| entry.name.to_lowercase() == name.to_lowercase())
    {
        return Err(Failure::usage(
            marks.format("edit_sheet_exists", &[("name", &quoted_name(&name))]),
        ));
    }
    let workbook = workbook.unwrap_or_default();
    let dialect = Dialect::of(&workbook);
    let (workbook, rel_prefix) =
        with_relationship_namespace_charged(editor, &workbook, "workbook")?;
    let list = xml::first_element(&workbook, "sheets");
    let Some(list) = list else {
        return Err(Failure::usage(
            marks.get("edit_sheet_list_missing").to_string(),
        ));
    };
    let names = editor.part_names();
    let number = numbered_parts(&names, &format!("{XLSX_WORKSHEETS_PREFIX}sheet"))
        .iter()
        .map(|(number, _)| *number)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let part = format!("{XLSX_WORKSHEETS_PREFIX}sheet{number}.xml");
    editor.add(&part, new_worksheet(dialect))?;
    editor.part_edit(CONTENT_TYPES, |types| {
        with_override(types, &part, WORKSHEET_CONTENT_TYPE)
    })?;
    let id = add_relationship(editor, WORKBOOK, WORKSHEET_REL_TYPE, &part)?.id;
    let sheet_id = sheets
        .iter()
        .map(|entry| entry.sheet_id.unwrap_or(0))
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let parts = xml::element_parts(&list.text, "sheets").ok_or_else(|| {
        Failure::internal(marks.format("edit_worksheet_no_close", &[("name", "sheets")]))
    })?;
    let element = format!(
        "<sheet name=\"{}\" sheetId=\"{sheet_id}\"{} {rel_prefix}:id=\"{id}\"/>",
        escaped_x_string_attribute(&name),
        rel_prefix.declaration()
    );
    let written = format!(
        "{}{}{}{element}</sheets>{}",
        &workbook[..list.start],
        parts.open,
        parts.body,
        &workbook[list.end..]
    );
    editor.rewrite(WORKBOOK, &workbook, &written);
    Ok(())
}

/// `rename_sheet`: the `<sheet>` element's own `name` attribute, then every reference carrier
/// rewritten to the new name.
///
/// # Errors
///
/// The sheet or the new name cannot be read, or another sheet already uses the name.
pub(super) fn rename_sheet(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let next = check_sheet_name(edit.get("name"), "the new sheet")?;
    let target = sheet.sheets[sheet.index].clone();
    let clash = sheet.sheets.iter().enumerate().any(|(index, entry)| {
        index != sheet.index && entry.name.to_lowercase() == next.to_lowercase()
    });
    if clash {
        return Err(Failure::usage(
            marks.format("edit_sheet_exists", &[("name", &quoted_name(&next))]),
        ));
    }
    if next == sheet.name {
        return Ok(());
    }
    let renamed = format!(
        "{}{}{}",
        &sheet.workbook[..target.start],
        xml::set_xml_attribute(
            &target.text,
            "name",
            Some(&escaped_x_string_attribute(&next))
        ),
        &sheet.workbook[target.end..]
    );
    editor.rewrite(WORKBOOK, &sheet.workbook, &renamed);
    let outcome = refs::rewrite_workbook(
        editor,
        &Edit::Rename {
            from: &sheet.name,
            to: &next,
        },
        None,
    )?;
    outcome.emit(editor, "sheet rename");
    Ok(())
}

/// A `<sheet>` is hidden when its `state` says so: `hidden` and `veryHidden` are the two ECMA-376
/// spells, and a visible sheet states nothing or `visible`.
fn sheet_hidden(entry: &WorkbookSheet) -> bool {
    matches!(entry.state.as_deref(), Some("hidden" | "veryHidden"))
}

/// The workbook's own indices, moved.
struct Remapped {
    xml: String,
    dropped: bool,
}

/// The workbook's own indices into its sheet list, moved: a `<workbookView>`'s `activeTab` and
/// `firstSheet` through `sheet_index`, and each `<definedName localSheetId>` through `name_index`,
/// where `None` drops the name with the sheet it was scoped to.
fn remap_workbook_indices(
    xml_text: &str,
    sheet_index: &dyn Fn(u64) -> u64,
    name_index: &dyn Fn(u64) -> Option<u64>,
) -> Remapped {
    let attribute = |tag: &str, name: &str, remap: &dyn Fn(u64) -> Option<u64>| -> String {
        let Some(value) = xml::attribute_value(tag, name) else {
            return tag.to_string();
        };
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return tag.to_string();
        }
        let Some(moved) = value.parse::<u64>().ok().and_then(remap) else {
            return tag.to_string();
        };
        xml::set_xml_attribute(tag, name, Some(&moved.to_string()))
    };
    let views = xml::element_pattern("workbookView")
        .replace_all(xml_text, |captures: &regex::Captures<'_>| {
            let tag = captures.get(0).map_or("", |found| found.as_str());
            let active = attribute(tag, "activeTab", &|index| Some(sheet_index(index)));
            attribute(&active, "firstSheet", &|index| Some(sheet_index(index)))
        })
        .into_owned();
    let mut dropped = false;
    let remapped = xml::element_pattern("definedNames")
        .replace_all(&views, |captures: &regex::Captures<'_>| {
            let block = captures.get(0).map_or("", |found| found.as_str());
            xml::counted_container(block, &xml::element_pattern("definedName"), |element| {
                let open = xml::open_tag_of(element, "definedName");
                let Some(scope) = super::names::defined_name_scope(open) else {
                    return Some(element.to_string());
                };
                match u64::try_from(scope).ok().and_then(name_index) {
                    None => {
                        dropped = true;
                        None
                    }
                    Some(moved) => Some(xml::set_xml_attribute(
                        element,
                        "localSheetId",
                        Some(&moved.to_string()),
                    )),
                }
            })
        })
        .into_owned();
    Remapped {
        xml: remapped,
        dropped,
    }
}

/// `delete_sheet`: the `<sheet>` element, the workbook relationship and the worksheet part that
/// belong to it alone, and the workbook's own indices kept pointing at the sheets they named.
///
/// # Errors
///
/// The sheet cannot be read, it is the workbook's only sheet or its only visible one, or a part
/// cannot be removed.
pub(super) fn delete_sheet(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let at = sheet.index;
    let entries = sheet.sheets;
    let order: Vec<String> = entries.iter().map(|entry| entry.name.clone()).collect();
    let part = sheet.part;
    let name = sheet.name;
    if entries.len() <= 1 {
        return Err(Failure::usage(
            marks.format("edit_only_sheet", &[("sheet", &quoted_name(&name))]),
        ));
    }
    let rest: Vec<&WorkbookSheet> = entries
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != at)
        .map(|(_, entry)| entry)
        .collect();
    if !sheet_hidden(&entries[at]) && rest.iter().all(|entry| sheet_hidden(entry)) {
        return Err(Failure::usage(marks.format(
            "edit_only_visible_sheet",
            &[("sheet", &quoted_name(&name))],
        )));
    }
    // The first visible sheet an index landing on a hidden one moves to; a workbook whose remaining
    // sheets are all hidden keeps index 0.
    let visible = rest
        .iter()
        .position(|entry| !sheet_hidden(entry))
        .unwrap_or(0);
    let total = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    let remaining = u64::try_from(rest.len()).unwrap_or(u64::MAX);
    let position = u64::try_from(at).unwrap_or(u64::MAX);
    let sheet_index = |index: u64| -> u64 {
        if index >= total {
            return index;
        }
        let moved = if index > position {
            index.saturating_sub(1)
        } else {
            index
        }
        .min(remaining.saturating_sub(1));
        let landed = rest.get(usize::try_from(moved).unwrap_or(usize::MAX));
        if landed.is_some_and(|entry| sheet_hidden(entry)) {
            u64::try_from(visible).unwrap_or(u64::MAX)
        } else {
            moved
        }
    };
    let name_index = |index: u64| -> Option<u64> {
        match index.cmp(&position) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(index.saturating_sub(1)),
            std::cmp::Ordering::Less => Some(index),
        }
    };
    let without = format!(
        "{}{}",
        &sheet.workbook[..entries[at].start],
        &sheet.workbook[entries[at].end..]
    );
    let remapped = remap_workbook_indices(&without, &sheet_index, &name_index);
    editor.rewrite(WORKBOOK, &sheet.workbook, &remapped.xml);
    if remapped.dropped {
        editor.note(
            marks.format("edit_scoped_names_gone", &[("sheet", &quoted_name(&name))]),
            false,
        );
    }
    if let Some(id) = &entries[at].id
        && !rest.iter().any(|entry| entry.id.as_ref() == Some(id))
    {
        editor.part_edit(WORKBOOK_RELS, |rels| Ok(without_relationship(rels, id)))?;
    }
    super::comments::delete_sheet_parts(editor, &part, &rest)?;
    super::pivot::on_sheet_deleted(editor, &name, &part)?;
    super::chart::delete_sheet_charts(editor, &part)?;
    if !rest.iter().any(|entry| entry.part == part) {
        editor.remove(&part);
        editor.remove(&rels_part_for(&part));
        remove_override(editor, &part)?;
    }
    // Values left the workbook, so a chart or a pivot reading them keeps what it had.
    editor.mark_cells();
    let outcome =
        refs::rewrite_workbook(editor, &Edit::DeleteSheet { sheet: &name }, Some(&order))?;
    outcome.emit(editor, "sheet deletion");
    Ok(())
}

/// `move_sheet`: the `<sheet>` element taken out of the workbook's list and put back at the
/// position the caller names in the RESULTING order, so the order is the only thing that changes.
/// The workbook's own indices are remapped through the same move, so the active sheet stays the
/// active sheet.
///
/// # Errors
///
/// The sheet cannot be read, the position is outside the list, or the list has no close.
pub(super) fn move_sheet(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let from = sheet.index;
    let entries = sheet.sheets;
    let total = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    let to = edit
        .get("to")
        .and_then(Value::as_u64)
        .filter(|to| (1..=total).contains(to));
    let Some(to) = to else {
        return Err(Failure::usage(marks.format(
            "edit_move_no_position",
            &[
                ("to", &stringified(edit.get("to"))),
                ("count", &total.to_string()),
                ("s", plural(entries.len())),
            ],
        )));
    };
    let from_u64 = u64::try_from(from).unwrap_or(u64::MAX);
    if to == from_u64.saturating_add(1) {
        return Err(Failure::usage(marks.format(
            "edit_move_same_position",
            &[
                ("sheet", &quoted_name(&sheet.name)),
                ("to", &to.to_string()),
            ],
        )));
    }
    let remap = |index: u64| -> u64 {
        if index >= total {
            return index;
        }
        if index == from_u64 {
            return to.saturating_sub(1);
        }
        let rest = if index < from_u64 {
            index
        } else {
            index.saturating_sub(1)
        };
        if rest < to.saturating_sub(1) {
            rest
        } else {
            rest.saturating_add(1)
        }
    };
    let moved = entries[from].clone();
    let rest: Vec<&WorkbookSheet> = entries
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != from)
        .map(|(_, entry)| entry)
        .collect();
    let without = format!(
        "{}{}",
        &sheet.workbook[..moved.start],
        &sheet.workbook[moved.end..]
    );
    // A span after the removed element moved up by the element's own length.
    let at = |position: usize| {
        if position > moved.start {
            position.saturating_sub(moved.text.len())
        } else {
            position
        }
    };
    let next = usize::try_from(to)
        .ok()
        .and_then(|to| rest.get(to.saturating_sub(1)).copied());
    let close = SHEETS_CLOSE.find(&without);
    let Some(position) = next
        .map(|entry| at(entry.start))
        .or_else(|| close.map(|found| found.start()))
    else {
        return Err(Failure::usage(marks.get("edit_move_no_close").to_string()));
    };
    let inserted = format!(
        "{}{}{}",
        &without[..position.min(without.len())],
        moved.text,
        &without[position.min(without.len())..]
    );
    let remapped = remap_workbook_indices(&inserted, &remap, &|index| Some(remap(index)));
    editor.rewrite(WORKBOOK, &sheet.workbook, &remapped.xml);
    Ok(())
}

/// `add_image`: the picture becomes a media part, declared in the content types, and is anchored at
/// the cell the caller names by the SHEET'S OWN drawing — the one the sheet already declares, or a
/// new part the sheet gains a relationship and a `<drawing>` element for.
///
/// # Errors
///
/// The sheet, the cell or the picture cannot be read, the sheet names a drawing part the package
/// does not have, or a part cannot be written.
pub(super) fn add_image(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let address = super::cell_address(edit.get("cell"), "cell")?;
    let image = read_image(edit.get("image"))?;
    let span = dimension_points();
    let size = image_size(
        Pixels {
            width: f64::from(image.width),
            height: f64::from(image.height),
        },
        edit.get("width"),
        edit.get("height"),
        span,
        None,
    )?;
    let cx = js_number(js_round(size.width * PX_TO_EMU).max(1.0));
    let cy = js_number(js_round(size.height * PX_TO_EMU).max(1.0));
    let sheet_xml = editor.read(&sheet.part)?.unwrap_or_default();
    super::ensure_unprotected(&sheet_xml, &sheet.name)?;
    let names = editor.part_names();
    let media = next_media_part(&names, MEDIA_DIRECTORY, image.kind);
    editor.add_bytes(&media, image.bytes)?;
    editor.part_edit(CONTENT_TYPES, |types| {
        with_override(types, &media, image.content_type)
    })?;
    let drawing_part = ensure_drawing(
        editor,
        &sheet.name,
        &sheet.part,
        &sheet_xml,
        "edit_image_no_drawing",
    )?;
    let relationship = add_relationship(
        editor,
        &drawing_part,
        &format!("{REL_BASE}{REL_IMAGE}"),
        &media,
    )?
    .id;
    let existing = editor.read(&drawing_part)?.unwrap_or_default();
    // One past the highest picture id the drawing already numbers, so the picture never renames one
    // the part holds.
    let picture_id = PICTURE
        .captures_iter(&existing)
        .filter_map(|captures| captures.get(1))
        .filter_map(|found| found.as_str().parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(2);
    let requests = [("xdr", xdr_ns()), ("r", rel_ns()), ("a", drawing_ns())];
    let (namespaced, prefixes) = with_namespaces_charged(editor, &existing, "xdr:wsDr", &requests)?;
    let [xdr, rel, a]: [NamespaceUse; 3] = prefixes.try_into().map_err(|_| Failure::engine())?;
    let declarations = format!(
        "{}{}{}",
        xdr.declaration(),
        rel.declaration(),
        a.declaration()
    );
    let column = address.column;
    let row = address.row.saturating_sub(1);
    let anchor = format!(
        "<{xdr}:oneCellAnchor{declarations}><{xdr}:from><{xdr}:col>{column}</{xdr}:col><{xdr}:colOff>0</{xdr}:colOff><{xdr}:row>{row}</{xdr}:row><{xdr}:rowOff>0</{xdr}:rowOff></{xdr}:from><{xdr}:ext cx=\"{cx}\" cy=\"{cy}\"/><{xdr}:pic><{xdr}:nvPicPr><{xdr}:cNvPr id=\"{picture_id}\" name=\"Picture {picture_id}\"/><{xdr}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{xdr}:cNvPicPr></{xdr}:nvPicPr><{xdr}:blipFill><{a}:blip {rel}:embed=\"{relationship}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{xdr}:blipFill><{xdr}:spPr><{a}:xfrm><{a}:off x=\"0\" y=\"0\"/><{a}:ext cx=\"{cx}\" cy=\"{cy}\"/></{a}:xfrm><{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{xdr}:spPr></{xdr}:pic><{xdr}:clientData/></{xdr}:oneCellAnchor>"
    );
    let Some(close) = DRAWING_CLOSE.find(&namespaced) else {
        return Err(Failure::usage(
            marks.format("edit_drawing_no_close", &[("part", &drawing_part)]),
        ));
    };
    let written = format!(
        "{}{anchor}{}",
        &namespaced[..close.start()],
        &namespaced[close.start()..]
    );
    editor.rewrite(&drawing_part, &existing, &written);
    Ok(())
}

/// The drawing part the sheet declares, or a new part the sheet gains a relationship and a
/// `<drawing>` element for.
pub(super) fn ensure_drawing(
    editor: &mut Editor,
    sheet_name: &str,
    sheet_part: &str,
    sheet_xml: &str,
    no_drawing_mark: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let declared = xml::writable_root_child_in_scope(
        sheet_xml,
        "drawing",
        "spreadsheetml",
        &xml::root_prefix(sheet_xml),
        "the sheet part",
    )?;
    if let Some(declared) = &declared {
        let target = match relationship_id(&declared.text) {
            Some(id) => {
                let rels = editor.read(&rels_part_for(sheet_part))?.unwrap_or_default();
                relationship_map(&rels).get(id).cloned()
            }
            None => None,
        };
        let resolved = target.map(|target| resolve_part(part_directory(sheet_part), &target));
        return match resolved.filter(|part| editor.holds(part)) {
            Some(part) => Ok(part),
            None => Err(Failure::usage(
                marks.format(no_drawing_mark, &[("sheet", &quoted_name(sheet_name))]),
            )),
        };
    }
    let names = editor.part_names();
    let number = numbered_parts(&names, &format!("{DRAWINGS_DIRECTORY}drawing"))
        .iter()
        .map(|(number, _)| *number)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let part = format!("{DRAWINGS_DIRECTORY}drawing{number}.xml");
    editor.part_edit(CONTENT_TYPES, |types| {
        with_override(types, &part, DRAWING_CONTENT_TYPE)
    })?;
    editor.add(&part, new_drawing_root(sheet_xml))?;
    let drawing_id = add_relationship(editor, sheet_part, DRAWING_REL_TYPE, &part)?.id;
    let (namespaced, rel_prefix) =
        with_relationship_namespace_charged(editor, sheet_xml, "worksheet")?;
    let with_element = insert_worksheet_child(
        &namespaced,
        "drawing",
        &format!(
            "<drawing{} {rel_prefix}:id=\"{drawing_id}\"/>",
            rel_prefix.declaration()
        ),
    )?;
    let with_element = super::rules::normalize_sheet_charged(editor, &with_element, sheet_part)?;
    editor.rewrite(sheet_part, sheet_xml, &with_element);
    Ok(part)
}

/// An empty drawing root in the sheet's own dialect, so a picture added to a sheet that has no
/// drawing yet writes its relationship and its markup in the same spelling.
pub(super) fn new_drawing_root(sheet_xml: &str) -> String {
    let (xdr_uri, a_uri, rel_uri) = match xml::root_element(sheet_xml) {
        Some(root) => {
            let dialect = Dialect::of_root(&root);
            (dialect.uri("xdr"), dialect.uri("a"), dialect.uri("r"))
        }
        None => (xdr_ns(), drawing_ns(), rel_ns()),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><xdr:wsDr xmlns:xdr=\"{xdr_uri}\" xmlns:a=\"{a_uri}\" xmlns:r=\"{rel_uri}\"></xdr:wsDr>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::Failure;

    #[test]
    fn a_hidden_sheet_is_recognised_by_both_spellings_of_its_state() {
        let hidden = |state: Option<&str>| WorkbookSheet {
            name: "S".to_string(),
            state: state.map(str::to_string),
            sheet_id: None,
            id: None,
            rel_type: None,
            part: String::new(),
            named: false,
            text: String::new(),
            start: 0,
            end: 0,
        };
        assert!(sheet_hidden(&hidden(Some("hidden"))));
        assert!(sheet_hidden(&hidden(Some("veryHidden"))));
        assert!(!sheet_hidden(&hidden(Some("visible"))));
        assert!(!sheet_hidden(&hidden(None)));
    }

    #[test]
    fn a_refusal_is_a_usage_failure() {
        // The signature the arms above rely on: a refusal is the caller's to fix.
        let failure = Failure::usage("a reason");
        assert!(failure.is_usage());
    }
}
