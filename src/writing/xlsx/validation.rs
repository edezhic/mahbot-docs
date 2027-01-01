//! Data-validation rules: add, edit and remove a validation on a worksheet, keeping base and
//! extended copies in one model and one base spelling.
//!
//! # Invariants
//!
//! - Every validation on the sheet — base or extended — is read once, deduplicated with the base
//!   copy kept, and written in one base `<dataValidations>` block.
//! - `dropdown: false` writes the inverted OOXML `showDropDown="1"`; the default true omits it.

use std::fmt::Write as _;

use serde_json::Value;

use super::super::refuse_unknown_properties;
use super::Editor;
use super::rules::{self, VALIDATION, scalar_text_value};
use super::{reference_rect, stored_formula};
use crate::operation::Failure;
use crate::support::{escaped_x_string, escaped_x_string_attribute};
use crate::vocabulary::{
    canonical_word, vocabulary, xlsx_phrase, xlsx_validation_alert_styles, xlsx_validation_types,
};
use crate::writing::xml;
use crate::xlsx_rule::canonical_comparison_operator;

/// The keys an input message and an alert may name.
const INPUT_MESSAGE_KEYS: [&str; 2] = ["title", "text"];
const ALERT_KEYS: [&str; 3] = ["style", "title", "message"];

fn canonical_type(raw: &str) -> Option<&'static str> {
    canonical_word(xlsx_validation_types(), raw)
}

fn alert_style_phrase(type_name: &str) -> Failure {
    let listed = xml::listed(xlsx_validation_alert_styles(), "or");
    let needs = vocabulary()
        .marks
        .format("xlsx_phrase_alert_style", &[("styles", &listed)]);
    VALIDATION.criteria(type_name, &needs)
}

fn looks_like_list_formula(text: &str) -> bool {
    if reference_rect(text).is_some() {
        return true;
    }
    text.rsplit_once('!')
        .is_some_and(|(sheet, cells)| !sheet.is_empty() && reference_rect(cells).is_some())
}

const VALIDATION_COMMON_KEYS: &[&str] = &[
    "op",
    "sheet",
    "range",
    "index",
    "type",
    "allow_blank",
    "dropdown",
    "input_message",
    "alert",
];
const VALIDATION_TYPE_KEYS: &[(&str, &[&str])] = &[
    ("list", &["list"]),
    ("custom", &["formula"]),
    ("", &["operator", "operands"]),
];

fn allowed_validation_keys(type_name: &str) -> Vec<&'static str> {
    rules::allowed_keys(
        VALIDATION_COMMON_KEYS,
        VALIDATION_TYPE_KEYS,
        type_name,
        Some(""),
    )
}

/// Every key a validation edit may name, for the edit's own shape check.
pub(super) fn validation_keys() -> Vec<&'static str> {
    rules::all_keys(VALIDATION_COMMON_KEYS, VALIDATION_TYPE_KEYS)
}

/// Every key adding a validation may name: no `index`, which only an edit addresses.
pub(super) fn add_validation_keys() -> Vec<&'static str> {
    rules::all_keys(
        &VALIDATION_COMMON_KEYS
            .iter()
            .copied()
            .filter(|key| *key != "index")
            .collect::<Vec<_>>(),
        VALIDATION_TYPE_KEYS,
    )
}

fn validation_xml(attrs: &[(&str, String)], children: &str) -> String {
    let mut element = "<dataValidation".to_string();
    for (name, value) in attrs {
        let _ = write!(element, " {name}=\"{}\"", escaped_x_string_attribute(value));
    }
    if children.is_empty() {
        element.push_str("/>");
    } else {
        element.push('>');
        element.push_str(children);
        element.push_str("</dataValidation>");
    }
    element
}

/// The `<dataValidation>` one request names.
///
/// # Errors
///
/// The type or one of its criteria is missing, unknown, or outside its rule.
#[expect(
    clippy::too_many_lines,
    reason = "every validation type is bounded in one place"
)]
fn build_validation(edit: &Value, sqref: &str) -> Result<String, Failure> {
    let type_value = edit.get("type").filter(|value| !value.is_null());
    let Some(type_raw) = type_value.and_then(Value::as_str) else {
        return Err(rules::listed_refusal(
            "edit_validation_type",
            "types",
            "type",
            xlsx_validation_types(),
            type_value,
        ));
    };
    let Some(type_name) = canonical_type(type_raw) else {
        return Err(rules::listed_refusal(
            "edit_validation_type",
            "types",
            "type",
            xlsx_validation_types(),
            type_value,
        ));
    };
    if let Some(object) = edit.as_object() {
        refuse_unknown_properties(
            object,
            &allowed_validation_keys(type_name),
            xlsx_phrase("what_validation"),
        )?;
    }
    let allow_blank = match edit.get("allow_blank").filter(|value| !value.is_null()) {
        Some(value) => value
            .as_bool()
            .ok_or_else(|| VALIDATION.bool_phrase(type_name, "allow_blank"))?,
        None => false,
    };
    let dropdown = match edit.get("dropdown").filter(|value| !value.is_null()) {
        Some(value) => value
            .as_bool()
            .ok_or_else(|| VALIDATION.bool_phrase(type_name, "dropdown"))?,
        None => true,
    };
    let mut operator = None;
    let formula1;
    let mut formula2 = None;
    match type_name {
        "list" => {
            let Some(value) = edit.get("list").filter(|value| !value.is_null()) else {
                return Err(VALIDATION.phrase(type_name, "list"));
            };
            let formula = match value {
                Value::Array(items) => {
                    if items.is_empty() {
                        return Err(VALIDATION.phrase(type_name, "list"));
                    }
                    let mut parts = Vec::with_capacity(items.len());
                    for item in items {
                        let Some(text) = scalar_text_value(item) else {
                            return Err(VALIDATION.phrase(type_name, "list_values"));
                        };
                        parts.push(text.replace('"', "\"\""));
                    }
                    format!("\"{}\"", parts.join(","))
                }
                Value::String(text) => {
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        return Err(VALIDATION.phrase(type_name, "list"));
                    }
                    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
                        trimmed.to_string()
                    } else if let Some(rest) = trimmed.strip_prefix('=') {
                        if rest.is_empty() {
                            return Err(VALIDATION.phrase(type_name, "list"));
                        }
                        stored_formula(rest)
                    } else if looks_like_list_formula(trimmed) {
                        stored_formula(trimmed)
                    } else {
                        format!("\"{}\"", trimmed.replace('"', "\"\""))
                    }
                }
                _ => return Err(VALIDATION.phrase(type_name, "list")),
            };
            formula1 = Some(formula);
        }
        "custom" => {
            let value = edit.get("formula").filter(|value| !value.is_null());
            let Some(raw) = value.and_then(Value::as_str) else {
                return Err(VALIDATION.phrase(type_name, "formula"));
            };
            let stripped = raw.strip_prefix('=').unwrap_or(raw);
            if stripped.is_empty() {
                return Err(VALIDATION.phrase(type_name, "formula"));
            }
            formula1 = Some(stored_formula(stripped));
        }
        _ => {
            let operator_value = edit.get("operator").filter(|value| !value.is_null());
            let chosen = match operator_value {
                None => "between",
                Some(value) => value
                    .as_str()
                    .and_then(canonical_comparison_operator)
                    .ok_or_else(|| VALIDATION.operator_refusal(operator_value))?,
            };
            operator = Some(chosen);
            let operands =
                rules::rule_operands(edit, VALIDATION, type_name, "one_or_two_operands")?;
            let expected = if matches!(chosen, "between" | "notBetween") {
                2
            } else {
                1
            };
            if operands.len() != expected {
                return Err(VALIDATION.phrase(type_name, "one_or_two_operands"));
            }
            formula1 = Some(operands[0].clone());
            if operands.len() > 1 {
                formula2 = Some(operands[1].clone());
            }
        }
    }
    let mut show_input = false;
    let mut prompt_title = None;
    let mut prompt = None;
    if let Some(value) = edit.get("input_message").filter(|value| !value.is_null()) {
        let Some(object) = value.as_object() else {
            return Err(VALIDATION.phrase(type_name, "input_message_object"));
        };
        refuse_unknown_properties(
            object,
            &INPUT_MESSAGE_KEYS,
            xlsx_phrase("what_input_message"),
        )?;
        show_input = true;
        if let Some(value) = object.get("title").filter(|value| !value.is_null()) {
            let Some(text) = value.as_str() else {
                return Err(VALIDATION.phrase(type_name, "input_message_title"));
            };
            prompt_title = Some(text.to_string());
        }
        if let Some(value) = object.get("text").filter(|value| !value.is_null()) {
            let Some(text) = value.as_str() else {
                return Err(VALIDATION.phrase(type_name, "input_message_text"));
            };
            prompt = Some(text.to_string());
        }
    }
    let mut show_error = false;
    let mut error_style = None;
    let mut error_title = None;
    let mut error_message = None;
    if let Some(value) = edit.get("alert").filter(|value| !value.is_null()) {
        let Some(object) = value.as_object() else {
            return Err(VALIDATION.phrase(type_name, "alert_object"));
        };
        refuse_unknown_properties(object, &ALERT_KEYS, xlsx_phrase("what_alert"))?;
        show_error = true;
        let styles = xlsx_validation_alert_styles();
        let default = styles.first().map_or("", String::as_str);
        let style = match object.get("style").filter(|value| !value.is_null()) {
            None => default,
            Some(value) => {
                let Some(text) = value.as_str() else {
                    return Err(alert_style_phrase(type_name));
                };
                let Some(style) = styles
                    .iter()
                    .map(String::as_str)
                    .find(|style| *style == text)
                else {
                    return Err(alert_style_phrase(type_name));
                };
                style
            }
        };
        error_style = Some(style);
        if let Some(value) = object.get("title").filter(|value| !value.is_null()) {
            let Some(text) = value.as_str() else {
                return Err(VALIDATION.phrase(type_name, "alert_title"));
            };
            error_title = Some(text.to_string());
        }
        if let Some(value) = object.get("message").filter(|value| !value.is_null()) {
            let Some(text) = value.as_str() else {
                return Err(VALIDATION.phrase(type_name, "alert_message"));
            };
            error_message = Some(text.to_string());
        }
    }
    let mut attrs: Vec<(&str, String)> = vec![("type", type_name.to_string())];
    if let Some(operator) = operator {
        attrs.push(("operator", operator.to_string()));
    }
    if allow_blank {
        attrs.push(("allowBlank", "1".to_string()));
    }
    if !dropdown {
        attrs.push(("showDropDown", "1".to_string()));
    }
    if show_input {
        attrs.push(("showInputMessage", "1".to_string()));
    }
    if show_error {
        let default = xlsx_validation_alert_styles()
            .first()
            .map_or("", String::as_str);
        attrs.push(("showErrorMessage", "1".to_string()));
        attrs.push(("errorStyle", error_style.unwrap_or(default).to_string()));
    }
    if let Some(title) = error_title {
        attrs.push(("errorTitle", title));
    }
    if let Some(message) = error_message {
        attrs.push(("error", message));
    }
    if let Some(title) = prompt_title {
        attrs.push(("promptTitle", title));
    }
    if let Some(prompt) = prompt {
        attrs.push(("prompt", prompt));
    }
    attrs.push(("sqref", sqref.to_string()));
    let mut children = String::new();
    if let Some(formula) = formula1 {
        let _ = write!(
            children,
            "<formula1>{}</formula1>",
            escaped_x_string(&formula)
        );
    }
    if let Some(formula) = formula2 {
        let _ = write!(
            children,
            "<formula2>{}</formula2>",
            escaped_x_string(&formula)
        );
    }
    Ok(validation_xml(&attrs, &children))
}

// ── the edits ────────────────────────────────────────────────────────────────────────────────

/// `add_validation`: append a validation to its range, widening the sheet's dimension.
///
/// # Errors
///
/// The sheet, its protection, the range, the validation's type or criteria refuse, the sheet
/// nests past the element-depth bound or a walk passes the work budget, or the sheet already holds
/// the most validations one sheet may state.
pub(super) fn add_validation(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let mut build =
        |_: &[super::Rect], labels: &[String]| build_validation(edit, &labels.join(" "));
    let mut styles_slot = None;
    rules::add_rule(editor, edit, VALIDATION, &mut styles_slot, &mut build, None)
}

/// `edit_validation`: replace one validation of a range at its 1-based index.
///
/// # Errors
///
/// The sheet, its protection, the index, the range, the validation's type or criteria refuse, or
/// the sheet nests past the element-depth bound or a walk passes the work budget.
pub(super) fn edit_validation(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let mut build =
        |_: &[super::Rect], labels: &[String]| build_validation(edit, &labels.join(" "));
    let mut styles_slot = None;
    rules::edit_rule(editor, edit, VALIDATION, &mut styles_slot, &mut build, None)
}

/// `remove_validation`: remove one validation of a range at its 1-based index.
///
/// # Errors
///
/// The sheet, its protection, the index or the range refuse, or the sheet nests past the
/// element-depth bound or a walk passes the work budget.
pub(super) fn remove_validation(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    rules::remove_rule(editor, edit, VALIDATION)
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
    fn dropdown_inverts_and_input_and_alert_flags_are_written() {
        let (outcome, directory) = produced(
            xlsx_basic(),
            json!([{
                "op": "add_validation", "sheet": "First", "range": "A1:A3",
                "type": "decimal", "operator": "lessThan", "operands": [5],
                "allow_blank": true, "dropdown": false,
                "input_message": {"title": "Pick", "text": "under five"},
                "alert": {"style": "warning", "title": "Bad", "message": "too big"}
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains(
            r#"<dataValidation type="decimal" operator="lessThan" allowBlank="1" showDropDown="1" showInputMessage="1" showErrorMessage="1" errorStyle="warning" errorTitle="Bad" error="too big" promptTitle="Pick" prompt="under five" sqref="A1:A3"><formula1>5</formula1></dataValidation>"#
        ), "{sheet}");
        let (outcome, directory) = produced(
            xlsx_basic(),
            json!([{
                "op": "add_validation", "sheet": "First", "range": "B1",
                "type": "list", "list": "\"One,Two\"", "dropdown": true
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!sheet.contains("showDropDown"), "{sheet}");
        assert!(
            sheet.contains("<formula1>&quot;One,Two&quot;</formula1>"),
            "{sheet}"
        );
    }

    #[test]
    fn canonical_values_and_keys_only_are_accepted() {
        let whole = |extra: Value| {
            let mut edit = json!({
                "op": "add_validation", "sheet": "First", "range": "A1",
                "type": "whole", "operator": "greaterThan", "operands": [1]
            });
            edit.as_object_mut()
                .expect("an edit")
                .extend(extra.as_object().expect("an object").clone());
            edit
        };
        refused_by(
            &json!({"op": "add_validation", "sheet": "First", "range": "A1", "type": "integer"}),
            "validation type must be one of",
        );
        refused_by(
            &whole(json!({"operator": "greater_than"})),
            "validation operator must be one of",
        );
        refused_by(
            &json!({"op": "add_validation", "sheet": "First", "range": "A1", "type": "list", "source": "\"Yes,No\""}),
            "the edit has no property source",
        );
        refused_by(&whole(json!({"operand1": 1})), "operand1");
        refused_by(
            &whole(json!({"input_message": {"title": "Pick", "extra": "no"}})),
            "the input_message has no property extra",
        );
        refused_by(
            &whole(json!({"alert": {"style": "warn", "extra": "no"}})),
            "the alert has no property extra",
        );
        refused_by(
            &whole(json!({"alert": {"style": "warn"}})),
            "alert style of stop, warning or information",
        );
    }

    #[test]
    fn dedupe_merges_only_full_field_identical_validations() {
        let sheet = format!(
            "{SHEET_HEAD}<dataValidations count=\"2\">\
             <dataValidation type=\"whole\" operator=\"greaterThan\" allowBlank=\"1\" promptTitle=\"Pick\" errorStyle=\"warning\" error=\"too big\" sqref=\"A1\"><formula1>1</formula1></dataValidation>\
             <dataValidation type=\"whole\" operator=\"lessThan\" allowBlank=\"1\" promptTitle=\"Pick\" errorStyle=\"warning\" error=\"too big\" sqref=\"A1\"><formula1>1</formula1></dataValidation>\
             </dataValidations>{EXT_OPEN}<x14:dataValidations count=\"3\">\
             <x14:dataValidation type=\"whole\" operator=\"greaterThan\" allowBlank=\"1\" promptTitle=\"Pick\" errorStyle=\"warning\" error=\"too big\"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             <x14:dataValidation type=\"whole\" operator=\"greaterThan\" allowBlank=\"0\" promptTitle=\"Pick\" errorStyle=\"warning\" error=\"too big\"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             <x14:dataValidation type=\"whole\" operator=\"greaterThan\" allowBlank=\"1\" promptTitle=\"Pick\" errorStyle=\"warning\" error=\"different\"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             </x14:dataValidations></ext></extLst></worksheet>"
        );
        let rules = rules::load_for_tests(&sheet, VALIDATION).expect("a loadable sheet");
        assert_eq!(rules.len(), 4, "{rules:?}");
    }

    #[test]
    fn foreign_keys_list_literals_and_missing_index_are_validated_by_shape() {
        refused_by(
            &json!({
                "op": "add_validation", "sheet": "First", "range": "A1",
                "type": "whole", "operator": "greaterThan", "operands": [1], "list": ["A"]
            }),
            "the validation has no property list",
        );
        let (outcome, directory) = produced(
            xlsx_basic(),
            json!([
                {"op": "add_validation", "sheet": "First", "range": "A1", "type": "list", "list": "9:00"},
                {"op": "add_validation", "sheet": "First", "range": "A2", "type": "list", "list": "a(b)"}
            ]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let sheet = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<formula1>&quot;9:00&quot;</formula1>"),
            "{sheet}"
        );
        assert!(
            sheet.contains("<formula1>&quot;a(b)&quot;</formula1>"),
            "{sheet}"
        );
        refused_by(
            &json!({"op": "remove_validation", "sheet": "First", "range": "A1"}),
            "index must be a whole number of at least 1, got: undefined",
        );
    }

    #[test]
    fn editing_an_extended_validation_keeps_its_index_in_the_range() {
        let sheet = format!(
            "{SHEET_HEAD}{EXT_OPEN}<x14:dataValidations count=\"2\">\
             <x14:dataValidation type=\"whole\" operator=\"greaterThan\"><x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             <x14:dataValidation type=\"whole\" operator=\"greaterThan\"><x14:formula1><xm:f>2</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             </x14:dataValidations></ext></extLst></worksheet>"
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "edit_validation", "sheet": "First", "range": "A1", "index": 2,
                "type": "list", "list": ["Yes", "No"]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        let first = written.find("<formula1>1</formula1>").unwrap_or_default();
        let second = written.find("Yes,No").unwrap_or_default();
        assert!(first > 0 && first < second, "{written}");
        assert!(!written.contains("x14:dataValidation"), "{written}");
    }

    #[test]
    fn adding_an_identical_validation_to_an_extended_only_one_leaves_one_base_copy() {
        let sheet = format!(
            "{SHEET_HEAD}{EXT_OPEN}<x14:dataValidations count=\"1\"><x14:dataValidation type=\"whole\" operator=\"greaterThan\">\
             <x14:formula1><xm:f>1</xm:f></x14:formula1><xm:sqref>A1</xm:sqref></x14:dataValidation>\
             </x14:dataValidations></ext></extLst></worksheet>"
        );
        let (outcome, directory) = produced(
            with_sheet(&sheet),
            json!([{
                "op": "add_validation", "sheet": "First", "range": "A1",
                "type": "whole", "operator": "greaterThan", "operands": [1]
            }]),
        );
        assert!(outcome.failure.is_none(), "{}", refused(&outcome));
        let written = part(&directory, "xl/worksheets/sheet1.xml");
        assert!(!written.contains("x14:dataValidation"), "{written}");
        assert!(
            written.contains(
                r#"<dataValidations count="1"><dataValidation type="whole" operator="greaterThan" sqref="A1"><formula1>1</formula1></dataValidation></dataValidations>"#
            ),
            "{written}"
        );
    }

    #[test]
    fn an_add_refuses_an_edit_only_index_and_an_empty_hidden_selection() {
        refused_by(
            &json!({
                "op": "add_validation", "sheet": "First", "range": "A1", "index": 1,
                "type": "whole", "operator": "greaterThan", "operands": [0]
            }),
            "the edit has no property index",
        );
        refused_by(
            &json!({"op": "set_hidden", "sheet": "First", "hidden": true}),
            "set_hidden needs rows or columns, got none",
        );
    }
}
