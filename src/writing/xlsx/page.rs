//! A worksheet's page setup and print area, stated by an edit.

use serde_json::Value;

use super::super::{
    Editor, js_number, js_round, quoted, quoted_name, refuse_unknown_properties, stringified,
};
use super::part_too_deep;
use super::{ensure_sheet_unprotected, grid_rect, insert_worksheet_child, sheet_edit, sheet_part};
use crate::operation::Failure;
use crate::support::column_letters;
use crate::vocabulary::vocabulary;
use crate::writing::page;
use crate::writing::xml;

/// The sides a `pageMargins` element states.
const SIDES: [&str; 6] = ["left", "right", "top", "bottom", "header", "footer"];

/// A whole, finite, non-negative number within the safe-integer range as `u64`: a JSON `2.0` is the
/// whole number `2`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a whole, finite, non-negative number within the safe-integer range is an exact integer"
)]
fn whole_u64(value: &Value) -> Option<u64> {
    let number = value.as_f64()?;
    (number.is_finite()
        && number.fract() == 0.0
        && (0.0..=9_007_199_254_740_992.0).contains(&number))
    .then_some(number as u64)
}

fn paper_code(value: &Value) -> Option<u32> {
    match value {
        Value::String(name) => page::named(name).map(|paper| paper.code),
        Value::Number(_) => whole_u64(value)
            .and_then(|code| u32::try_from(code).ok())
            .filter(|code| page::size_pt(*code).is_some()),
        _ => None,
    }
}

/// The margin `side` takes when neither the request nor the document states it, in inches.
fn default_margin_inches(side: &str) -> f64 {
    let page = &vocabulary().page;
    match side {
        "left" => page.sheet_margin_left_pt / 72.0,
        "right" => page.sheet_margin_right_pt / 72.0,
        "top" => page.sheet_margin_top_pt / 72.0,
        "bottom" => page.sheet_margin_bottom_pt / 72.0,
        "header" => page.sheet_header_pt / 72.0,
        _ => page.sheet_footer_pt / 72.0,
    }
}

/// A margin in inches as the element states it.
fn margin_text(inches: f64) -> String {
    js_number(js_round(inches * 10_000.0) / 10_000.0)
}

/// One margin side of an existing `pageMargins` element, in inches.
fn existing_margin_inches(element: &str, side: &str) -> Option<f64> {
    let open = xml::open_of_local(element, "pageMargins");
    let value = xml::attribute_value(open, side)?.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

/// The paper code an existing `pageSetup` element states, when the shared table knows it.
fn existing_paper_code(element: &str) -> Option<u32> {
    let open = xml::open_of_local(element, "pageSetup");
    let code = xml::attribute_value(open, "paperSize")?
        .parse::<u32>()
        .ok()?;
    page::size_pt(code).map(|_| code)
}

/// Whether an existing `pageSetup` element states landscape.
fn existing_landscape(element: &str) -> bool {
    let open = xml::open_of_local(element, "pageSetup");
    xml::attribute_value(open, "orientation") == Some("landscape")
}

/// `set_page_setup`: a sheet's paper, orientation, scale, fit-to-page and margins.
#[expect(
    clippy::too_many_lines,
    reason = "every page setup property is bounded in one place"
)]
pub(super) fn set_page_setup(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let paper = match edit.get("paper_size").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => Some(paper_code(value).ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_sheet_page_size",
                &[
                    ("value", &stringified(Some(value))),
                    ("names", &page::names()),
                ],
            ))
        })?),
    };
    let orientation = match edit.get("orientation").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => match value.as_str().and_then(page::orientation_landscape) {
            Some(landscape) => Some(landscape),
            None => {
                return Err(Failure::usage(marks.format(
                    "edit_sheet_page_orientation",
                    &[("value", &stringified(Some(value)))],
                )));
            }
        },
    };
    let scale = match edit.get("scale").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => {
            let limits = &vocabulary().limits;
            let (min, max) = (
                limits.sheet_scale_percent_min,
                limits.sheet_scale_percent_max,
            );
            let Some(scale) = value.as_f64().filter(|scale| {
                scale.is_finite() && scale.fract() == 0.0 && *scale >= min && *scale <= max
            }) else {
                return Err(Failure::usage(marks.format(
                    "edit_sheet_scale",
                    &[
                        ("min", &min.to_string()),
                        ("max", &max.to_string()),
                        ("value", &stringified(Some(value))),
                    ],
                )));
            };
            Some(scale)
        }
    };
    let fit = match edit.get("fit_to_page").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => Some(value.as_bool().ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_sheet_fit_boolean",
                &[("value", &stringified(Some(value)))],
            ))
        })?),
    };
    let fit_to = |key: &str| -> Result<Option<u64>, Failure> {
        let max = vocabulary().limits.sheet_fit_max;
        match edit.get(key).filter(|value| !value.is_null()) {
            None => Ok(None),
            Some(value) => whole_u64(value)
                .filter(|count| (1..=max).contains(count))
                .map(Some)
                .ok_or_else(|| {
                    Failure::usage(marks.format(
                        "edit_sheet_fit",
                        &[
                            ("max", &max.to_string()),
                            ("value", &stringified(Some(value))),
                        ],
                    ))
                }),
        }
    };
    let fit_to_width = fit_to("fit_to_width")?;
    let fit_to_height = fit_to("fit_to_height")?;
    if (fit_to_width.is_some() || fit_to_height.is_some()) && fit == Some(false) {
        return Err(Failure::usage(
            marks.get("edit_sheet_fit_combination").to_string(),
        ));
    }
    let fit = fit.or_else(|| (fit_to_width.is_some() || fit_to_height.is_some()).then_some(true));
    let margins = match edit.get("margins").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => {
            let Value::Object(object) = value else {
                return Err(Failure::usage(
                    marks.get("edit_sheet_margins_shape").to_string(),
                ));
            };
            refuse_unknown_properties(
                object,
                &["unit", "left", "right", "top", "bottom", "header", "footer"],
                "the margins",
            )?;
            let units = page::margin_unit_names(true);
            let unit = match object.get("unit").filter(|value| !value.is_null()) {
                None => page::default_margin_unit(true).to_string(),
                Some(Value::String(unit)) => unit.clone(),
                Some(value) => {
                    return Err(Failure::usage(marks.format(
                        "edit_sheet_page_unit",
                        &[("units", &units), ("value", &stringified(Some(value)))],
                    )));
                }
            };
            let Some(margin_unit) = page::margin_unit(&unit, true) else {
                return Err(Failure::usage(marks.format(
                    "edit_sheet_page_unit",
                    &[("units", &units), ("value", &quoted(&unit))],
                )));
            };
            let factor = margin_unit.twips / 1440.0;
            let max_in = vocabulary().limits.sheet_margin_max_in;
            let max_text = js_number(js_round((max_in / factor) * 10_000.0) / 10_000.0);
            let mut stated = Vec::new();
            for side in SIDES {
                let Some(value) = object.get(side).filter(|value| !value.is_null()) else {
                    continue;
                };
                let refuse = || {
                    Failure::usage(marks.format(
                        "edit_sheet_margin",
                        &[
                            ("side", side),
                            ("min", "0"),
                            ("max", &max_text),
                            ("unit", &unit),
                            ("value", &stringified(Some(value))),
                        ],
                    ))
                };
                let Some(amount) = value
                    .as_f64()
                    .filter(|amount| amount.is_finite() && *amount >= 0.0)
                else {
                    return Err(refuse());
                };
                let inches = amount * factor;
                if !inches.is_finite() || inches > max_in {
                    return Err(refuse());
                }
                stated.push((side, inches));
            }
            Some(stated)
        }
    };
    let name = sheet.name;
    let part = sheet.part;
    sheet_edit(editor, &part, &name, |sheet_xml, _| {
        let mut out = sheet_xml.to_string();
        if let Some(fit_to_page) = fit {
            out = set_fit_to_page(&out, fit_to_page, &part)?;
        }
        let existing_margins = xml::writable_root_child_in_scope(
            &out,
            "pageMargins",
            "spreadsheetml",
            &xml::root_prefix(&out),
            "the sheet part",
        )?;
        let existing_setup = xml::writable_root_child_in_scope(
            &out,
            "pageSetup",
            "spreadsheetml",
            &xml::root_prefix(&out),
            "the sheet part",
        )?;
        let page = &vocabulary().page;
        let (paper_width, paper_height) = paper
            .or_else(|| {
                existing_setup
                    .as_ref()
                    .and_then(|span| existing_paper_code(&span.text))
            })
            .and_then(page::size_pt)
            .unwrap_or((page.width_pt, page.height_pt));
        let landscape = orientation.unwrap_or_else(|| {
            existing_setup
                .as_ref()
                .is_some_and(|span| existing_landscape(&span.text))
        });
        let (paper_width, paper_height) = if landscape {
            (paper_height, paper_width)
        } else {
            (paper_width, paper_height)
        };
        let mut sides = [0.0; 4];
        for (index, side) in ["left", "right", "top", "bottom"].iter().enumerate() {
            let stated = margins
                .as_ref()
                .and_then(|stated| stated.iter().find(|(name, _)| name == side))
                .map(|(_, amount)| *amount);
            sides[index] = stated.unwrap_or_else(|| {
                existing_margins
                    .as_ref()
                    .and_then(|span| existing_margin_inches(&span.text, side))
                    .unwrap_or_else(|| default_margin_inches(side))
            });
        }
        if paper_width - (sides[0] + sides[1]) * 72.0 <= 0.0
            || paper_height - (sides[2] + sides[3]) * 72.0 <= 0.0
        {
            return Err(Failure::usage(
                marks.get("edit_sheet_page_no_area").to_string(),
            ));
        }
        if let Some(stated) = margins.as_ref() {
            let element = write_page_margins(existing_margins.as_ref(), stated);
            out = set_worksheet_child(&out, "pageMargins", &element)?;
        }
        if paper.is_some()
            || orientation.is_some()
            || scale.is_some()
            || fit_to_width.is_some()
            || fit_to_height.is_some()
        {
            let current = xml::writable_root_child_in_scope(
                &out,
                "pageSetup",
                "spreadsheetml",
                &xml::root_prefix(&out),
                "the sheet part",
            )?;
            let element = write_page_setup(
                current.as_ref(),
                paper,
                orientation.map(page::orientation_word),
                scale,
                fit_to_width,
                fit_to_height,
            );
            out = set_worksheet_child(&out, "pageSetup", &element)?;
        }
        Ok(out)
    })
}

fn set_fit_to_page(sheet: &str, on: bool, part: &str) -> Result<String, Failure> {
    let value = if on { "1" } else { "0" };
    let prefix = xml::root_prefix(sheet);
    let raw = format!("<pageSetUpPr fitToPage=\"{value}\"/>");
    let element = xml::qualify_elements(&prefix, &raw);
    if let Some(properties) = xml::writable_root_child_in_scope(
        sheet,
        "sheetPr",
        "spreadsheetml",
        &prefix,
        "the sheet part",
    )? {
        let Some(parts) = xml::element_parts_local(&properties.text, "sheetPr") else {
            return Err(Failure::engine());
        };
        xml::ensure_local_closed(&properties.text, "pageSetUpPr", "the sheet part")?;
        let outer =
            xml::namespace_layers_at(sheet, properties.start).map_err(|_| part_too_deep(part))?;
        let children = xml::child_element_spans_in_scope(
            &properties.text,
            "sheetPr",
            "pageSetUpPr",
            &outer,
            "spreadsheetml",
            &prefix,
        );
        let text = if let Some((start, end)) = children.first().copied() {
            let updated =
                xml::set_xml_attribute(&properties.text[start..end], "fitToPage", Some(value));
            format!(
                "{}{updated}{}",
                &properties.text[..start],
                &properties.text[end..]
            )
        } else {
            let body = xml::insert_ordered_child(
                &parts.body,
                "pageSetUpPr",
                &element,
                &["tabColor", "outlinePr", "pageSetUpPr", "extLst"],
            );
            let name = xml::first_tag_name(&parts.open)
                .map_or_else(|| xml::qualified_local(&prefix, "sheetPr"), str::to_string);
            format!("{}{body}</{name}>", parts.open)
        };
        return Ok(format!(
            "{}{}{}",
            &sheet[..properties.start],
            text,
            &sheet[properties.end..]
        ));
    }
    insert_sheet_pr(sheet, &format!("<sheetPr>{raw}</sheetPr>"))
}

/// `sheet` with a `<sheetPr>` as the worksheet's first child, opening a self-closing root if it
/// has one.
fn insert_sheet_pr(sheet: &str, element: &str) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    if xml::root_element(sheet).is_none_or(|root| xml::local_of(root.name) != "worksheet")
        || xml::root_namespace_prefix(sheet, "spreadsheetml").is_none()
    {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", "sheetPr")]),
        ));
    }
    let Some(found) = xml::writable_local_element(sheet, "worksheet", "the sheet part")? else {
        return Err(Failure::usage(
            marks.format("edit_worksheet_no_close", &[("name", "sheetPr")]),
        ));
    };
    let Some(edges) = xml::element_edges_local(&found.text, "worksheet") else {
        return Err(Failure::engine());
    };
    let element = xml::qualify_elements(&xml::root_prefix(sheet), element);
    if edges.self_closing {
        let name = xml::first_tag_name(&found.text).unwrap_or("worksheet");
        let rebuilt = format!("{}{element}</{name}>", xml::open_to_paired(edges.open));
        return Ok(format!(
            "{}{}{}",
            &sheet[..found.start],
            rebuilt,
            &sheet[found.end..]
        ));
    }
    if edges.close.is_none() {
        return Err(Failure::usage(marks.format(
            "edit_element_unclosed",
            &[("what", "the sheet part"), ("name", "worksheet")],
        )));
    }
    let at = found.start + edges.body_start;
    Ok(format!("{}{element}{}", &sheet[..at], &sheet[at..]))
}

/// A `pageMargins` element carrying all six sides: the request's stated sides, the existing
/// element's own sides where it states them, and the vocabulary's defaults for the rest.
fn write_page_margins(existing: Option<&xml::ElementSpan>, stated: &[(&str, f64)]) -> String {
    let mut element =
        existing.map_or_else(|| "<pageMargins/>".to_string(), |span| span.text.clone());
    for side in SIDES {
        let stated = stated
            .iter()
            .find(|(name, _)| *name == side)
            .map(|(_, amount)| *amount);
        if let Some(amount) = stated {
            element = xml::set_xml_attribute(&element, side, Some(&margin_text(amount)));
        } else if xml::attribute_value(xml::open_of_local(&element, "pageMargins"), side).is_none()
        {
            element = xml::set_xml_attribute(
                &element,
                side,
                Some(&margin_text(default_margin_inches(side))),
            );
        }
    }
    element
}

/// A `pageSetup` element carrying the stated attributes and every attribute it already held.
fn write_page_setup(
    existing: Option<&xml::ElementSpan>,
    paper: Option<u32>,
    orientation: Option<&str>,
    scale: Option<f64>,
    fit_to_width: Option<u64>,
    fit_to_height: Option<u64>,
) -> String {
    let mut element = existing.map_or_else(|| "<pageSetup/>".to_string(), |span| span.text.clone());
    if let Some(paper) = paper {
        element = xml::set_xml_attribute(&element, "paperSize", Some(&paper.to_string()));
    }
    if let Some(orientation) = orientation {
        element = xml::set_xml_attribute(&element, "orientation", Some(orientation));
    }
    if let Some(scale) = scale {
        element = xml::set_xml_attribute(&element, "scale", Some(&js_number(scale)));
    }
    if let Some(width) = fit_to_width {
        element = xml::set_xml_attribute(&element, "fitToWidth", Some(&width.to_string()));
    }
    if let Some(height) = fit_to_height {
        element = xml::set_xml_attribute(&element, "fitToHeight", Some(&height.to_string()));
    }
    element
}

fn set_worksheet_child(sheet: &str, name: &str, element: &str) -> Result<String, Failure> {
    let prefix = xml::root_prefix(sheet);
    if let Some(existing) =
        xml::writable_root_child_in_scope(sheet, name, "spreadsheetml", &prefix, "the sheet part")?
    {
        return Ok(format!(
            "{}{}{}",
            &sheet[..existing.start],
            element,
            &sheet[existing.end..]
        ));
    }
    insert_worksheet_child(sheet, name, element)
}

/// `set_print_area`: a sheet's `_xlnm.Print_Area` defined name.
pub(super) fn set_print_area(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let marks = &vocabulary().marks;
    let sheet = sheet_part(editor, edit.get("sheet").and_then(Value::as_str))?;
    let value = edit.get("print_area").filter(|value| !value.is_null());
    let Some(value) = value else {
        return Err(Failure::usage(
            marks.get("edit_print_area_shape").to_string(),
        ));
    };
    let empty = || {
        Failure::usage(marks.format(
            "edit_print_area_empty",
            &[("value", &stringified(Some(value)))],
        ))
    };
    let ranges: Vec<&str> = match value {
        Value::String(range) => vec![range.as_str()],
        Value::Array(list) if !list.is_empty() => {
            let mut out = Vec::new();
            for item in list {
                let Some(range) = item.as_str() else {
                    return Err(Failure::usage(
                        marks.get("edit_print_area_shape").to_string(),
                    ));
                };
                out.push(range);
            }
            out
        }
        Value::Array(_) => return Err(empty()),
        _ => {
            return Err(Failure::usage(
                marks.get("edit_print_area_shape").to_string(),
            ));
        }
    };
    if ranges.iter().any(|range| range.trim().is_empty()) {
        return Err(empty());
    }
    let mut parts = Vec::new();
    for range in ranges {
        let (sheet_part_name, cells) = match range.rsplit_once('!') {
            Some((name, cells)) => (Some(super::refs::unquote_sheet(name)), cells.to_string()),
            None => (None, range.to_string()),
        };
        if let Some(name) = sheet_part_name
            && name.to_lowercase() != sheet.name.to_lowercase()
        {
            return Err(Failure::usage(marks.format(
                "edit_print_area_sheet",
                &[
                    ("sheet", &quoted_name(&sheet.name)),
                    ("value", &quoted(range)),
                ],
            )));
        }
        let rect = grid_rect(Some(&Value::String(cells))).map_err(|_failure| {
            Failure::usage(marks.format(
                "edit_print_area_range",
                &[
                    ("sheet", &quoted_name(&sheet.name)),
                    ("value", &quoted(range)),
                ],
            ))
        })?;
        let absolute = format!(
            "${}${}:${}${}",
            column_letters(rect.first_column),
            rect.first_row,
            column_letters(rect.last_column),
            rect.last_row
        );
        parts.push(absolute);
    }
    let quoted_sheet = super::refs::sheet_qualifier(&sheet.name);
    let formula = parts
        .iter()
        .map(|cells| format!("{quoted_sheet}!{cells}"))
        .collect::<Vec<_>>()
        .join(",");
    let local = sheet.index;
    ensure_sheet_unprotected(editor, &sheet.part, &sheet.name)?;
    editor.part_edit(super::WORKBOOK, |workbook| {
        super::names::set_print_area_name(workbook, local, &formula)
    })
}

#[cfg(test)]
mod tests {
    use super::super::edit as run_edit;
    use super::*;
    use crate::testing::opened_workbook;
    use serde_json::json;

    /// The attribute `attr` of the first `element` in `xml_text`, read back.
    fn attribute(xml_text: &str, element: &str, attr: &str) -> Option<String> {
        xml::first_element(xml_text, element)
            .and_then(|found| xml::attribute_value(&found.text, attr).map(str::to_string))
    }

    /// The text of every defined name called `name` in the workbook.
    fn defined_names(workbook: &str, name: &str) -> Vec<String> {
        xml::element_pattern("definedName")
            .find_iter(workbook)
            .filter(|found| xml::attribute_value(found.as_str(), "name") == Some(name))
            .filter_map(|found| {
                let parts = xml::element_parts(found.as_str(), "definedName")?;
                Some(xml::element_text(&parts.body).into_owned())
            })
            .collect()
    }

    #[test]
    fn a_sheet_states_its_page_setup_and_print_area() {
        let (mut editor, _directory) =
            crate::testing::opened_workbook_bytes(crate::test_support::build::xlsx_edit());
        let edits = [
            json!({
                "op": "set_page_setup",
                "sheet": "First",
                "paper_size": "A4",
                "orientation": "landscape",
                "margins": { "unit": "in", "left": 0.5 },
            }),
            json!({
                "op": "set_print_area",
                "sheet": "First",
                "print_area": "A1:B2",
            }),
        ];
        run_edit(&mut editor, &edits).expect("a page setup and a print area");
        let sheet = editor
            .peek("xl/worksheets/sheet1.xml")
            .expect("the sheet part");
        assert_eq!(
            attribute(&sheet, "pageSetup", "paperSize").as_deref(),
            Some("9")
        );
        assert_eq!(
            attribute(&sheet, "pageSetup", "orientation").as_deref(),
            Some("landscape")
        );
        assert_eq!(
            attribute(&sheet, "pageMargins", "left").as_deref(),
            Some("0.5")
        );
        let workbook = editor.peek("xl/workbook.xml").expect("the workbook part");
        assert_eq!(
            defined_names(&workbook, "_xlnm.Print_Area"),
            ["First!$A$1:$B$2"]
        );
    }

    #[test]
    fn a_page_setup_keeps_the_attributes_and_sides_it_does_not_state() {
        let (mut editor, _directory) = opened_workbook();
        let edits = [
            json!({
                "op": "set_page_setup",
                "sheet": "People",
                "paper_size": "A4",
                "orientation": "landscape",
                "scale": 120,
                "margins": { "unit": "cm", "left": 2.54 },
            }),
            json!({
                "op": "set_page_setup",
                "sheet": "People",
                "fit_to_page": true,
            }),
        ];
        run_edit(&mut editor, &edits).expect("page setups");
        let sheet = editor
            .peek("xl/worksheets/sheet1.xml")
            .expect("the sheet part");
        assert_eq!(
            attribute(&sheet, "pageSetup", "paperSize").as_deref(),
            Some("9")
        );
        assert_eq!(
            attribute(&sheet, "pageSetup", "orientation").as_deref(),
            Some("landscape")
        );
        assert_eq!(
            attribute(&sheet, "pageSetup", "scale").as_deref(),
            Some("120")
        );
        assert_eq!(
            attribute(&sheet, "pageMargins", "left").as_deref(),
            Some("1")
        );
        assert_eq!(
            attribute(&sheet, "pageMargins", "right").as_deref(),
            Some("0.7")
        );
        assert_eq!(
            attribute(&sheet, "pageMargins", "header").as_deref(),
            Some("0.3")
        );
        assert_eq!(
            attribute(&sheet, "pageSetUpPr", "fitToPage").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn fit_to_page_expands_a_self_closing_sheet_properties_element() {
        let updated = set_fit_to_page(
            "<worksheet><sheetPr/></worksheet>",
            true,
            "xl/worksheets/sheet1.xml",
        )
        .expect("a self-closing sheetPr");
        let sheet_pr = xml::first_element(&updated, "sheetPr").expect("a sheetPr");
        let body = xml::element_parts(&sheet_pr.text, "sheetPr")
            .expect("the sheetPr body")
            .body;
        assert!(xml::direct_child(&body, "pageSetUpPr").is_some());
        assert_eq!(
            attribute(&updated, "pageSetUpPr", "fitToPage").as_deref(),
            Some("1")
        );
        let existing = set_fit_to_page(
            "<worksheet><sheetPr><tabColor rgb=\"FF0000\"/><pageSetUpPr showGridLines=\"1\"/></sheetPr></worksheet>",
            false,
            "xl/worksheets/sheet1.xml",
        )
        .expect("an existing pageSetUpPr");
        assert_eq!(
            attribute(&existing, "tabColor", "rgb").as_deref(),
            Some("FF0000")
        );
        assert_eq!(
            attribute(&existing, "pageSetUpPr", "showGridLines").as_deref(),
            Some("1")
        );
        assert_eq!(
            attribute(&existing, "pageSetUpPr", "fitToPage").as_deref(),
            Some("0")
        );
    }

    #[test]
    fn a_page_setup_refuses_a_fractional_scale_a_non_boolean_fit_and_an_out_of_bounds_margin() {
        let (mut editor, _directory) = opened_workbook();
        for (edit, expected) in [
            (
                json!({"op": "set_page_setup", "sheet": "People", "scale": 120.5}),
                "whole percentage",
            ),
            (
                json!({"op": "set_page_setup", "sheet": "People", "fit_to_page": "yes"}),
                "fit_to_page must be true or false",
            ),
            (
                json!({
                    "op": "set_page_setup",
                    "sheet": "People",
                    "margins": { "unit": "pt", "header": 3529 },
                }),
                "between 0 and 3528 pt",
            ),
            (
                json!({
                    "op": "set_page_setup",
                    "sheet": "People",
                    "margins": { "unit": 5, "left": 1 },
                }),
                "margin unit must be one of",
            ),
            (
                json!({"op": "set_page_setup", "sheet": "People", "paper_size": "B5"}),
                "unknown paper size",
            ),
            (
                json!({"op": "set_page_setup", "sheet": "People", "fit_to_width": 2, "fit_to_page": false}),
                "fit_to_width and fit_to_height need fit_to_page on",
            ),
        ] {
            let failure = run_edit(&mut editor, &[edit]).expect_err("a refusal");
            assert!(failure.reason.contains(expected), "{}", failure.reason);
        }
        let edits = [
            json!({
                "op": "set_page_setup",
                "sheet": "People",
                "margins": { "unit": "pt", "header": 3528, "left": 50 },
            }),
            json!({
                "op": "set_page_setup",
                "sheet": "People",
                "margins": { "unit": "in", "footer": 49 },
            }),
            json!({
                "op": "set_page_setup",
                "sheet": "People",
                "fit_to_width": 2,
            }),
        ];
        run_edit(&mut editor, &edits).expect("the inclusive bound");
        let sheet = editor
            .peek("xl/worksheets/sheet1.xml")
            .expect("the sheet part");
        assert_eq!(
            attribute(&sheet, "pageSetUpPr", "fitToPage").as_deref(),
            Some("1")
        );
        assert_eq!(
            attribute(&sheet, "pageSetup", "fitToWidth").as_deref(),
            Some("2")
        );
    }

    #[test]
    fn a_print_area_takes_a_large_range_and_a_quoted_sheet_name() {
        let (mut editor, _directory) = opened_workbook();
        run_edit(
            &mut editor,
            &[json!({
                "op": "set_print_area",
                "sheet": "People",
                "print_area": "People!A1:Z1000",
            })],
        )
        .expect("a large print area");
        let workbook = editor.peek("xl/workbook.xml").expect("the workbook part");
        assert_eq!(
            defined_names(&workbook, "_xlnm.Print_Area"),
            ["People!$A$1:$Z$1000"]
        );
        run_edit(
            &mut editor,
            &[json!({
                "op": "set_print_area",
                "sheet": "People",
                "print_area": "'People'!A1:B2",
            })],
        )
        .expect("a quoted sheet name");
        let workbook = editor.peek("xl/workbook.xml").expect("the workbook part");
        assert_eq!(
            defined_names(&workbook, "_xlnm.Print_Area"),
            ["People!$A$1:$B$2"]
        );
    }

    #[test]
    fn a_print_area_refuses_an_empty_or_malformed_range_and_replaces_its_own_name() {
        let (mut editor, _directory) = opened_workbook();
        for (value, expected) in [
            (json!(""), "at least one A1:B2 range"),
            (json!("   "), "at least one A1:B2 range"),
            (json!([]), "at least one A1:B2 range"),
            (json!(["A1:B2", ""]), "at least one A1:B2 range"),
            (
                json!("not-a-range"),
                "print_area range must be an A1:B2 range on sheet \"People\"",
            ),
        ] {
            let failure = run_edit(
                &mut editor,
                &[json!({"op": "set_print_area", "sheet": "People", "print_area": value})],
            )
            .expect_err("a refusal");
            assert!(failure.reason.contains(expected), "{}", failure.reason);
        }
        let edits = [
            json!({"op": "set_print_area", "sheet": "People", "print_area": "A1:B2"}),
            json!({"op": "set_print_area", "sheet": "People", "print_area": "C3:D4"}),
        ];
        run_edit(&mut editor, &edits).expect("a replaced print area");
        let workbook = editor.peek("xl/workbook.xml").expect("the workbook part");
        assert_eq!(
            defined_names(&workbook, "_xlnm.Print_Area"),
            ["People!$C$3:$D$4"]
        );
    }

    #[test]
    fn a_malformed_worksheet_is_refused_rather_than_losing_fit_to_page() {
        let failure = set_fit_to_page("<foo/>", true, "xl/worksheets/sheet1.xml")
            .expect_err("no worksheet root");
        assert!(failure.reason.contains("no </worksheet>"), "{failure:?}");
        let failure = set_fit_to_page("<worksheet>", true, "xl/worksheets/sheet1.xml")
            .expect_err("an unclosed worksheet");
        assert!(
            failure.reason.contains("opened and never closed"),
            "{failure:?}"
        );
    }
}
