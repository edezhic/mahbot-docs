//! Conditional-format rules: add, edit and remove a rule on a worksheet, keeping base and
//! extended copies in one model, one spelling and one unique priority order.
//!
//! # Invariants
//!
//! - Every rule on the sheet — base or extended — is read once, deduplicated with the base copy
//!   kept, and written in base spelling unless it is an untouched extended-only rule.
//! - Priorities are `1..N`, unique, and preserve the document's own priority order.
//! - A changed rule's format is a new `<dxf>` entry in the workbook's styles part; an older entry
//!   is left orphaned rather than shared or rewritten.

use std::fmt::Write as _;

use serde_json::Value;

use super::super::{interpolated, positive_integer, refuse_unknown_properties};
use super::Editor;
use super::rules::{self, CONDITIONAL, scalar_text_value};
use super::styles::{
    CellFormat, STYLE_PROPERTIES, StyleChange, append_dxf, range_format, styles_source,
};
use super::{Rect, stored_formula};
use crate::operation::Failure;
use crate::support::{column_letters, escaped_x_string, escaped_x_string_attribute};
use crate::vocabulary::{
    canonical_word, color_digits, vocabulary, xlsx_conditional_icon_sets,
    xlsx_conditional_icon_sets_extended, xlsx_conditional_kinds, xlsx_conditional_periods,
    xlsx_conditional_text_operators, xlsx_conditional_threshold, xlsx_conditional_thresholds,
    xlsx_data_bar_color_default, xlsx_phrase,
};
use crate::writing::xml;
use crate::xlsx_rule::canonical_comparison_operator;

/// One threshold of a colour scale, data bar or icon set.
struct CfvoSpec {
    type_name: &'static str,
    value: Option<String>,
}

fn threshold_refusal(value: Option<&Value>) -> Failure {
    let words: Vec<String> = xlsx_conditional_thresholds()
        .iter()
        .map(|pair| pair[0].clone())
        .collect();
    rules::listed_refusal(
        "edit_conditional_format_threshold",
        "thresholds",
        "value",
        &words,
        value,
    )
}

fn icon_set_refusal(value: Option<&Value>) -> Failure {
    let mut names: Vec<String> = xlsx_conditional_icon_sets()
        .iter()
        .map(|pair| pair[0].clone())
        .collect();
    for pair in xlsx_conditional_icon_sets_extended() {
        if !names.contains(&pair[0]) {
            names.push(pair[0].clone());
        }
    }
    rules::listed_refusal(
        "edit_conditional_format_icon_set",
        "sets",
        "value",
        &names,
        value,
    )
}

fn canonical_icon_set(raw: &str) -> Option<(&'static str, usize, bool)> {
    let base = xlsx_conditional_icon_sets()
        .iter()
        .find(|pair| pair[0] == raw)
        .map(|pair| (pair[0].as_str(), pair[1].as_str(), false));
    let extended = xlsx_conditional_icon_sets_extended()
        .iter()
        .find(|pair| pair[0] == raw)
        .map(|pair| (pair[0].as_str(), pair[1].as_str(), true));
    base.or(extended).and_then(|(name, count, extended)| {
        count
            .parse::<usize>()
            .ok()
            .map(|count| (name, count, extended))
    })
}

fn canonical_kind(raw: &str) -> Option<&'static str> {
    canonical_word(xlsx_conditional_kinds(), raw)
}

fn canonical_text_operator(raw: &str) -> Option<&'static str> {
    canonical_word(xlsx_conditional_text_operators(), raw)
}

fn canonical_period(raw: &str) -> Option<&'static str> {
    canonical_word(xlsx_conditional_periods(), raw)
}

fn canonical_threshold(raw: &str) -> Option<&'static str> {
    xlsx_conditional_threshold(raw)
}

const RULE_COMMON_KEYS: &[&str] = &["op", "sheet", "range", "position", "kind", "format"];
const RULE_KIND_KEYS: &[(&str, &[&str])] = &[
    ("comparison", &["operator", "operands"]),
    ("top", &["count", "percent"]),
    ("bottom", &["count", "percent"]),
    ("average", &["above", "equal_average"]),
    ("text", &["operator", "text"]),
    ("date", &["period"]),
    ("formula", &["formula"]),
    ("color_scale", &["thresholds", "colors"]),
    ("data_bar", &["thresholds", "color", "colors", "show_value"]),
    (
        "icon_set",
        &["icon_set", "thresholds", "reverse", "show_value"],
    ),
];

fn allowed_rule_keys(kind: &str) -> Vec<&'static str> {
    rules::allowed_keys(RULE_COMMON_KEYS, RULE_KIND_KEYS, kind, None)
}

/// Every key a conditional-format edit may name, for the edit's own shape check.
pub(super) fn rule_keys() -> Vec<&'static str> {
    rules::all_keys(RULE_COMMON_KEYS, RULE_KIND_KEYS)
}

/// Every key adding a conditional format may name: no `position`, which only an edit addresses.
pub(super) fn add_rule_keys() -> Vec<&'static str> {
    rules::all_keys(
        &RULE_COMMON_KEYS
            .iter()
            .copied()
            .filter(|key| *key != "position")
            .collect::<Vec<_>>(),
        RULE_KIND_KEYS,
    )
}

fn require_bool(value: &Value, kind: &str, key: &str) -> Result<bool, Failure> {
    value
        .as_bool()
        .ok_or_else(|| CONDITIONAL.bool_phrase(kind, key))
}

fn rule_xml(type_name: &str, attrs: &[(&str, String)], children: &str) -> String {
    let mut element = format!("<cfRule type=\"{}\"", escaped_x_string_attribute(type_name));
    for (name, value) in attrs {
        let _ = write!(element, " {name}=\"{}\"", escaped_x_string_attribute(value));
    }
    element.push_str(" priority=\"0\"");
    if children.is_empty() {
        element.push_str("/>");
    } else {
        element.push('>');
        element.push_str(children);
        element.push_str("</cfRule>");
    }
    element
}

fn parse_color(value: &Value) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let raw = value.as_str().map(str::trim).unwrap_or_default();
    let mut digits = raw.strip_prefix('#').unwrap_or(raw);
    if digits.len() == 8
        && digits
            .get(..2)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ff"))
    {
        digits = &digits[2..];
    }
    let wanted = *color_digits();
    let shape = usize::try_from(wanted).unwrap_or(usize::MAX);
    if digits.chars().count() != shape
        || !digits
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        let shown = interpolated(Some(value));
        return Err(Failure::usage(marks.format(
            "edit_color_digits",
            &[("digits", &wanted.to_string()), ("value", &shown)],
        )));
    }
    Ok(digits.to_ascii_uppercase())
}

fn parse_thresholds(
    edit: &Value,
    kind: &str,
    needs: &str,
    min: usize,
    max: Option<usize>,
) -> Result<Vec<CfvoSpec>, Failure> {
    let value = edit.get("thresholds").filter(|value| !value.is_null());
    let Some(value) = value else {
        return Err(CONDITIONAL.phrase(kind, needs));
    };
    let Some(items) = value.as_array() else {
        return Err(CONDITIONAL.phrase(kind, needs));
    };
    if items.len() < min || max.is_some_and(|limit| items.len() > limit) {
        return Err(CONDITIONAL.phrase(kind, needs));
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            return Err(threshold_refusal(Some(item)));
        };
        refuse_unknown_properties(
            object,
            &["type", "value"],
            xlsx_phrase("what_conditional_format"),
        )?;
        let type_value = object.get("type").filter(|value| !value.is_null());
        let Some(type_raw) = type_value.and_then(Value::as_str) else {
            return Err(threshold_refusal(type_value));
        };
        let Some(type_name) = canonical_threshold(type_raw) else {
            return Err(threshold_refusal(type_value));
        };
        let value = if matches!(type_name, "min" | "max") {
            None
        } else {
            let raw = object.get("value").filter(|value| !value.is_null());
            let Some(raw) = raw else {
                return Err(threshold_refusal(object.get("value")));
            };
            let Some(text) = scalar_text_value(raw) else {
                return Err(threshold_refusal(Some(raw)));
            };
            let stripped = text.strip_prefix('=').unwrap_or(&text);
            Some(if type_name == "formula" {
                stored_formula(stripped)
            } else {
                stripped.to_string()
            })
        };
        out.push(CfvoSpec { type_name, value });
    }
    Ok(out)
}

fn parse_colors(
    edit: &Value,
    kind: &str,
    count: usize,
    needs: &str,
) -> Result<Vec<String>, Failure> {
    let Some(value) = edit.get("colors").filter(|value| !value.is_null()) else {
        return Err(CONDITIONAL.phrase(kind, needs));
    };
    let Some(items) = value.as_array() else {
        return Err(CONDITIONAL.phrase(kind, needs));
    };
    if items.len() != count {
        return Err(CONDITIONAL.phrase(kind, needs));
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(parse_color(item)?);
    }
    Ok(out)
}

fn cfvo_xml(specs: &[CfvoSpec], prefix: &str) -> String {
    let xm = &vocabulary().namespaces.get("xm").prefix;
    let mut out = String::new();
    for spec in specs {
        let _ = write!(
            out,
            "<{prefix}cfvo type=\"{}\"",
            escaped_x_string_attribute(spec.type_name)
        );
        match &spec.value {
            Some(value) if prefix.is_empty() => {
                let _ = write!(out, " val=\"{}\"/>", escaped_x_string_attribute(value));
            }
            Some(value) => {
                let _ = write!(
                    out,
                    "><{xm}:f>{}</{xm}:f></{prefix}cfvo>",
                    escaped_x_string(value)
                );
            }
            None => out.push_str("/>"),
        }
    }
    out
}

/// The rule XML one request names, with `priority="0"` as the placeholder the sheet walk replaces.
///
/// # Errors
///
/// The kind or one of its criteria is missing, unknown, or outside its rule.
#[expect(
    clippy::too_many_lines,
    reason = "every conditional format kind is bounded in one place"
)]
fn build_rule(edit: &Value, first_rect: &Rect) -> Result<String, Failure> {
    let kind_value = edit.get("kind").filter(|value| !value.is_null());
    let Some(kind_raw) = kind_value.and_then(Value::as_str) else {
        return Err(rules::listed_refusal(
            "edit_conditional_format_kind",
            "kinds",
            "kind",
            xlsx_conditional_kinds(),
            kind_value,
        ));
    };
    let Some(kind) = canonical_kind(kind_raw) else {
        return Err(rules::listed_refusal(
            "edit_conditional_format_kind",
            "kinds",
            "kind",
            xlsx_conditional_kinds(),
            kind_value,
        ));
    };
    if let Some(object) = edit.as_object() {
        refuse_unknown_properties(
            object,
            &allowed_rule_keys(kind),
            xlsx_phrase("what_conditional_format"),
        )?;
    }
    match kind {
        "comparison" => {
            let operator_value = edit.get("operator").filter(|value| !value.is_null());
            let operator = operator_value
                .and_then(Value::as_str)
                .and_then(canonical_comparison_operator)
                .ok_or_else(|| CONDITIONAL.operator_refusal(operator_value))?;
            let operands =
                rules::rule_operands(edit, CONDITIONAL, "comparison", "operator_operands")?;
            let expected = if matches!(operator, "between" | "notBetween") {
                2
            } else {
                1
            };
            if operands.len() != expected {
                return Err(CONDITIONAL.phrase("comparison", "operator_operands"));
            }
            let mut children = String::new();
            for operand in &operands {
                let _ = write!(children, "<formula>{}</formula>", escaped_x_string(operand));
            }
            Ok(rule_xml(
                "cellIs",
                &[("operator", operator.to_string())],
                &children,
            ))
        }
        "top" | "bottom" => {
            let count_value = edit.get("count").filter(|value| !value.is_null());
            let Some(count) = positive_integer(count_value) else {
                return Err(CONDITIONAL.phrase(kind, "count"));
            };
            let mut attrs = vec![("rank", count.to_string())];
            if let Some(value) = edit.get("percent").filter(|value| !value.is_null())
                && require_bool(value, kind, "percent")?
            {
                attrs.push(("percent", "1".to_string()));
            }
            if kind == "bottom" {
                attrs.push(("bottom", "1".to_string()));
            }
            Ok(rule_xml("top10", &attrs, ""))
        }
        "average" => {
            let mut above = true;
            if let Some(value) = edit.get("above").filter(|value| !value.is_null()) {
                above = require_bool(value, "average", "above")?;
            }
            let mut attrs = Vec::new();
            if !above {
                attrs.push(("aboveAverage", "0".to_string()));
            }
            if let Some(value) = edit.get("equal_average").filter(|value| !value.is_null())
                && require_bool(value, "average", "equal_average")?
            {
                attrs.push(("equalAverage", "1".to_string()));
            }
            Ok(rule_xml("aboveAverage", &attrs, ""))
        }
        "duplicates" => Ok(rule_xml("duplicateValues", &[], "")),
        "unique" => Ok(rule_xml("uniqueValues", &[], "")),
        "text" => {
            let text_value = edit.get("text").filter(|value| !value.is_null());
            let Some(text) = text_value.and_then(Value::as_str) else {
                return Err(CONDITIONAL.phrase("text", "text"));
            };
            let operator_value = edit.get("operator").filter(|value| !value.is_null());
            let operator = match operator_value {
                None => "containsText",
                Some(value) => value
                    .as_str()
                    .and_then(canonical_text_operator)
                    .ok_or_else(|| {
                        rules::listed_refusal(
                            "edit_conditional_format_operator",
                            "operators",
                            "operator",
                            xlsx_conditional_text_operators(),
                            operator_value,
                        )
                    })?,
            };
            let cell = format!(
                "{}{}",
                column_letters(first_rect.first_column),
                first_rect.first_row
            );
            let literal = format!("\"{}\"", text.replace('"', "\"\""));
            let (rule_type, operator_attr, pattern) = match operator {
                "containsText" => (
                    "containsText",
                    "containsText",
                    format!("NOT(ISERROR(SEARCH({literal},{cell})))"),
                ),
                "notContains" => (
                    "notContainsText",
                    "notContains",
                    format!("ISERROR(SEARCH({literal},{cell}))"),
                ),
                "beginsWith" => (
                    "beginsWith",
                    "beginsWith",
                    format!("LEFT({cell},LEN({literal}))={literal}"),
                ),
                _ => (
                    "endsWith",
                    "endsWith",
                    format!("RIGHT({cell},LEN({literal}))={literal}"),
                ),
            };
            let children = format!("<formula>{}</formula>", escaped_x_string(&pattern));
            Ok(rule_xml(
                rule_type,
                &[
                    ("operator", operator_attr.to_string()),
                    ("text", text.to_string()),
                ],
                &children,
            ))
        }
        "date" => {
            let period_value = edit.get("period").filter(|value| !value.is_null());
            let Some(period) = period_value
                .and_then(Value::as_str)
                .and_then(canonical_period)
            else {
                return Err(CONDITIONAL.phrase("date", "period"));
            };
            Ok(rule_xml(
                "timePeriod",
                &[("timePeriod", period.to_string())],
                "",
            ))
        }
        "formula" => {
            let formula_value = edit.get("formula").filter(|value| !value.is_null());
            let Some(raw) = formula_value.and_then(Value::as_str) else {
                return Err(CONDITIONAL.phrase("formula", "formula"));
            };
            let stripped = raw.strip_prefix('=').unwrap_or(raw);
            if stripped.is_empty() {
                return Err(CONDITIONAL.phrase("formula", "formula"));
            }
            let children = format!(
                "<formula>{}</formula>",
                escaped_x_string(&stored_formula(stripped))
            );
            Ok(rule_xml("expression", &[], &children))
        }
        "color_scale" => {
            let thresholds =
                parse_thresholds(edit, "color_scale", "thresholds_colors", 2, Some(3))?;
            let colours = parse_colors(edit, "color_scale", thresholds.len(), "thresholds_colors")?;
            let mut inner = cfvo_xml(&thresholds, "");
            for colour in &colours {
                let _ = write!(inner, "<color rgb=\"FF{colour}\"/>");
            }
            Ok(rule_xml(
                "colorScale",
                &[],
                &format!("<colorScale>{inner}</colorScale>"),
            ))
        }
        "data_bar" => {
            let thresholds = parse_thresholds(edit, "data_bar", "thresholds", 2, Some(2))?;
            let colour = if let Some(value) = edit.get("color").filter(|value| !value.is_null()) {
                parse_color(value)?
            } else if let Some(value) = edit.get("colors").filter(|value| !value.is_null()) {
                let Some(items) = value.as_array().filter(|items| !items.is_empty()) else {
                    return Err(CONDITIONAL.phrase("data_bar", "color"));
                };
                parse_color(&items[0])?
            } else {
                xlsx_data_bar_color_default().clone()
            };
            let mut open = String::from("<dataBar");
            if let Some(value) = edit.get("show_value").filter(|value| !value.is_null())
                && !require_bool(value, "data_bar", "show_value")?
            {
                open.push_str(" showValue=\"0\"");
            }
            let inner = format!("{}<color rgb=\"FF{colour}\"/>", cfvo_xml(&thresholds, ""));
            let wrapper = format!("{open}>{inner}</dataBar>");
            Ok(rule_xml("dataBar", &[], &wrapper))
        }
        "icon_set" => {
            let name_value = edit.get("icon_set").filter(|value| !value.is_null());
            let Some(raw_name) = name_value
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
            else {
                return Err(CONDITIONAL.phrase("icon_set", "icon_set_name"));
            };
            let Some((set_name, icon_count, extended)) = canonical_icon_set(raw_name) else {
                return Err(icon_set_refusal(name_value));
            };
            let thresholds =
                parse_thresholds(edit, "icon_set", "thresholds", icon_count, Some(icon_count))?;
            let x14 = &vocabulary().namespaces.get("x14").prefix;
            let element = if extended {
                format!("{x14}:iconSet")
            } else {
                "iconSet".to_string()
            };
            let mut open = format!(
                "<{element} iconSet=\"{}\"",
                escaped_x_string_attribute(set_name)
            );
            if let Some(value) = edit.get("reverse").filter(|value| !value.is_null())
                && require_bool(value, "icon_set", "reverse")?
            {
                open.push_str(" reverse=\"1\"");
            }
            if let Some(value) = edit.get("show_value").filter(|value| !value.is_null())
                && !require_bool(value, "icon_set", "show_value")?
            {
                open.push_str(" showValue=\"0\"");
            }
            if extended {
                let prefix = format!("{x14}:");
                let wrapper = format!("{open}>{}</{element}>", cfvo_xml(&thresholds, &prefix));
                Ok(format!(
                    "<{x14}:cfRule type=\"iconSet\" priority=\"0\">{wrapper}</{x14}:cfRule>"
                ))
            } else {
                let wrapper = format!("{open}>{}</iconSet>", cfvo_xml(&thresholds, ""));
                Ok(rule_xml("iconSet", &[], &wrapper))
            }
        }
        _ => Err(Failure::engine()),
    }
}

/// The rule's `format` object as a `CellFormat`, with unknown keys refused.
///
/// # Errors
///
/// The object names a property outside `STYLE_PROPERTIES`, or a property is outside its rule.
fn conditional_format(value: &Value) -> Result<CellFormat, Failure> {
    if let Some(object) = value.as_object() {
        refuse_unknown_properties(object, STYLE_PROPERTIES, xlsx_phrase("what_format"))?;
    }
    range_format(value)
}

/// Attach the rule's `format` as a new `<dxf>` entry, returning the styles change to commit.
fn attach_format(
    editor: &mut Editor,
    edit: &Value,
    mut raw: String,
    styles_slot: &mut Option<String>,
) -> Result<(String, Option<StyleChange>), Failure> {
    let Some(value) = edit.get("format").filter(|value| !value.is_null()) else {
        return Ok((raw, None));
    };
    let format = conditional_format(value)?;
    let (name, before) = styles_source(editor, styles_slot)?;
    let (after, dxf_id) = append_dxf(&before, &format)?;
    raw = xml::set_xml_attribute(&raw, "dxfId", Some(&dxf_id.to_string()));
    Ok((raw, Some((name, before, after))))
}

// ── the edits ────────────────────────────────────────────────────────────────────────────────

/// `add_conditional_format`: append a rule to its range, widening the sheet's dimension.
///
/// # Errors
///
/// The sheet, its protection, the range, the rule's criteria or its format refuse, the sheet
/// nests past the element-depth bound or a walk passes the work budget, or the sheet already holds the
/// most rules one sheet may state.
pub(super) fn add_conditional_format(
    editor: &mut Editor,
    edit: &Value,
    styles_slot: &mut Option<String>,
) -> Result<(), Failure> {
    conditional_rule(editor, edit, styles_slot, true)
}

/// `edit_conditional_format`: replace one rule of a range at its 1-based position.
///
/// # Errors
///
/// The sheet, its protection, the position, the range, the rule's criteria or its format refuse, or the
/// sheet nests past the element-depth bound or a walk passes the work budget.
pub(super) fn edit_conditional_format(
    editor: &mut Editor,
    edit: &Value,
    styles_slot: &mut Option<String>,
) -> Result<(), Failure> {
    conditional_rule(editor, edit, styles_slot, false)
}

fn conditional_rule(
    editor: &mut Editor,
    edit: &Value,
    styles_slot: &mut Option<String>,
    add: bool,
) -> Result<(), Failure> {
    let mut build = |rects: &[Rect], _: &[String]| build_rule(edit, &rects[0]);
    let mut attach = |editor: &mut Editor, raw: String, styles_slot: &mut Option<String>| {
        attach_format(editor, edit, raw, styles_slot)
    };
    if add {
        rules::add_rule(
            editor,
            edit,
            CONDITIONAL,
            styles_slot,
            &mut build,
            Some(&mut attach),
        )
    } else {
        rules::edit_rule(
            editor,
            edit,
            CONDITIONAL,
            styles_slot,
            &mut build,
            Some(&mut attach),
        )
    }
}

/// `remove_conditional_format`: remove one rule of a range at its 1-based position.
///
/// # Errors
///
/// The sheet, its protection, the position or the range refuse, or the sheet nests past the
/// element-depth bound or a walk passes the work budget.
pub(super) fn remove_conditional_format(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    rules::remove_rule(editor, edit, CONDITIONAL)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{
        EXT_OPEN, SHEET_HEAD, part, produced, refused, refused_by, with_sheet,
    };
    use super::*;
    use crate::test_support::build::xlsx_basic;
    use serde_json::json;

    #[test]
    fn canonical_values_and_text_rules_are_written() {
        refused_by(
            &json!({"op": "add_conditional_format", "sheet": "First", "range": "A1", "kind": "top10"}),
            "conditional format kind must be one of",
        );
        refused_by(
            &json!({
                "op": "add_conditional_format", "sheet": "First", "range": "A1",
                "kind": "comparison", "operator": "greater_than", "operands": [1]
            }),
            "conditional format operator must be one of",
        );
        refused_by(
            &json!({
                "op": "add_conditional_format", "sheet": "First", "range": "A1",
                "kind": "color_scale",
                "thresholds": [{"type": "min"}, {"type": "maximum"}],
                "colors": ["FF0000", "00FF00"]
            }),
            "a conditional format threshold must be one of",
        );
        let cases = [
            (None, "containsText", "containsText", "a"),
            (Some("notContains"), "notContainsText", "notContains", "b"),
            (Some("beginsWith"), "beginsWith", "beginsWith", "c"),
            (Some("endsWith"), "endsWith", "endsWith", "d"),
        ];
        let edits: Vec<Value> = cases
            .iter()
            .map(|(operator, _, _, text)| {
                let mut edit = json!({
                    "op": "add_conditional_format", "sheet": "First", "range": "A1",
                    "kind": "text", "text": text
                });
                if let Some(operator) = operator {
                    edit["operator"] = json!(operator);
                }
                edit
            })
            .collect();
        let (outcome, directory) = produced(xlsx_basic(), Value::Array(edits));
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        for (_, rule_type, operator, text) in cases {
            let expected =
                format!(r#"<cfRule type="{rule_type}" operator="{operator}" text="{text}""#);
            assert!(sheet.contains(&expected), "{sheet}");
        }
        let (outcome, directory) = produced(
            xlsx_basic(),
            json!([{"op": "add_conditional_format", "sheet": "First", "range": "A1", "kind": "duplicates"}]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains(r#"type="duplicateValues""#), "{sheet}");
    }

    #[test]
    fn extended_copies_merge_regardless_of_priority() {
        let sheet = format!(
            "{SHEET_HEAD}<conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"cellIs\" operator=\"greaterThan\"><formula>5</formula></cfRule>\
             </conditionalFormatting>{EXT_OPEN}<x14:conditionalFormattings><x14:conditionalFormatting>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><xm:f>5</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"2\"><xm:f>6</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let rules = rules::load_for_tests(&sheet, CONDITIONAL).expect("a loadable sheet");
        assert_eq!(rules.len(), 2, "{rules:?}");
    }

    #[test]
    fn icon_sets_and_threshold_counts_are_validated() {
        for (edit, expected) in [
            (
                json!({
                    "op": "add_conditional_format", "sheet": "First", "range": "A1",
                    "kind": "icon_set", "icon_set": "3Starz",
                    "thresholds": [{"type": "percent", "value": 0}, {"type": "percent", "value": 33}, {"type": "percent", "value": 67}]
                }),
                "icon set name must be one of",
            ),
            (
                json!({
                    "op": "add_conditional_format", "sheet": "First", "range": "A1",
                    "kind": "icon_set", "icon_set": "3Arrows",
                    "thresholds": [{"type": "percent", "value": 0}, {"type": "percent", "value": 67}]
                }),
                "the icon_set conditional format needs thresholds",
            ),
            (
                json!({
                    "op": "add_conditional_format", "sheet": "First", "range": "A1",
                    "kind": "data_bar",
                    "thresholds": [{"type": "min"}, {"type": "number", "value": 5}, {"type": "max"}]
                }),
                "the data_bar conditional format needs thresholds",
            ),
        ] {
            refused_by(&edit, expected);
        }
    }

    #[test]
    fn editing_an_extended_rule_keeps_its_place_in_the_range() {
        let sheet = format!(
            "{SHEET_HEAD}{EXT_OPEN}<x14:conditionalFormattings><x14:conditionalFormatting sqref=\"A1\">\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"1\"><xm:f>5</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             <x14:cfRule type=\"cellIs\" operator=\"greaterThan\" priority=\"2\"><xm:f>6</xm:f><xm:sqref>A1</xm:sqref></x14:cfRule>\
             </x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>"
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "edit_conditional_format", "sheet": "First", "range": "A1",
                "position": 2, "kind": "comparison", "operator": "greaterThan", "operands": ["9"]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        let five = written.find("<formula>5</formula>").unwrap_or_default();
        let nine = written.find("<formula>9</formula>").unwrap_or_default();
        assert!(five > 0 && five < nine, "{written}");
        assert!(!written.contains("x14:conditionalFormatting"), "{written}");
    }

    #[test]
    fn editing_a_rule_without_a_format_keeps_its_previous_dxf_id() {
        let (outcome, directory) = produced(
            crate::test_support::build::xlsx_basic(),
            json!([
                {
                    "op": "add_conditional_format", "sheet": "First", "range": "A1",
                    "kind": "duplicates", "format": { "bold": true }
                },
                {
                    "op": "edit_conditional_format", "sheet": "First", "range": "A1",
                    "position": 1, "kind": "duplicates"
                }
            ]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains(r#"dxfId="0""#), "{written}");
    }

    #[test]
    fn a_root_foreign_xm_binding_reexpanded_on_the_extensions_part_is_rewritten() {
        let sheet = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<q:worksheet xmlns:q="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:xm="urn:other"><q:sheetData><q:row r="1"><q:c r="A1"><q:v>1</q:v></q:c></q:row></q:sheetData>"#,
            r#"<q:extLst><q:ext uri="x" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" "#,
            r#"xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
            r#"<x14:conditionalFormattings><x14:conditionalFormatting sqref="A1">"#,
            r#"<x14:cfRule type="expression" priority="1"><xm:f>1</xm:f></x14:cfRule>"#,
            r#"</x14:conditionalFormatting></x14:conditionalFormattings></q:ext></q:extLst></q:worksheet>"#
        );
        let (outcome, directory) = produced(
            with_sheet(sheet),
            json!([{
                "op": "edit_conditional_format", "sheet": "First", "range": "A1",
                "position": 1, "kind": "duplicates"
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(written.contains("<worksheet"), "{written}");
        assert!(written.contains(r#"xmlns:xm="urn:other""#), "{written}");
        assert!(written.contains("duplicateValues"), "{written}");
    }

    #[test]
    fn a_threshold_object_refuses_an_unknown_property() {
        refused_by(
            &json!({
                "op": "add_conditional_format", "sheet": "First", "range": "A1",
                "kind": "color_scale",
                "thresholds": [{"type": "min", "bogus": 1}, {"type": "max"}],
                "colors": ["FF0000", "00FF00"]
            }),
            "has no property bogus",
        );
    }

    #[test]
    fn editing_a_rule_checks_protection_before_its_format() {
        let sheet = format!(
            "{SHEET_HEAD}<sheetProtection sheet=\"true\"/><conditionalFormatting sqref=\"A1\">\
             <cfRule type=\"uniqueValues\" priority=\"1\"/></conditionalFormatting></worksheet>"
        );
        let (outcome, _) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "edit_conditional_format", "sheet": "First", "range": "A1",
                "position": 1, "kind": "duplicates", "format": { "bogus": true }
            }]),
        );
        assert!(
            refused(&outcome).contains("is protected and refuses content edits"),
            "{:?}",
            outcome.failure
        );
    }
}
