//! The writing half: opening a package, changing the parts an edit names, and writing it back; and
//! the PDF page actions, which share this module's write path and value rendering but work through
//! their own object model rather than a package.
//!
//! The engine writes files; the caller owns the tool interface. A caller hands in one [`Request`]
//! with the operation's values and a [`Destination`](crate::operation::Destination), and receives
//! an [`Outcome`] naming the files the engine wrote. The model-facing description, the argument
//! schema, the answer rendered around a result and the reserving of unique output names are the
//! caller's; the engine's own refusals, notes and losses are the engine's, and every one of them is
//! read from the vocabulary.
//!
//! An edit changes a package part by part instead of rewriting it through a writer library: a part
//! the call does not change is carried into the output with the exact content it had, which keeps a
//! chart, a comment, a macro or a media file the caller never mentioned intact. A call that moves
//! or renames references also rewrites the parts that carry them, as [`xlsx::refs`] states. The raw
//! archive bytes are not identical — a fresh DEFLATE stream re-compresses every part — but the
//! content of every part no pass rewrote is.
//!
//! The [`Editor`] writes a part only when its text really changed, every walk over a part's text is
//! charged against one call's work budget, and a part a family guards is checked by that family's
//! own invariant before it is written. A note is kept once, in the order it was first raised. A
//! loss is an entry the answer carries in its loss field, never inferred from a note's wording.
//!
//! A workbook's formula caches are refreshed from one computation of the whole workbook, as
//! [`xlsx::refresh`] states. The moment and the seed that computation uses enter here, from the
//! request's own `formula` value through [`formula_input`]: an absent value states neither, so a
//! date or time function is left uncomputed and a random one uses a seed derived from the shape of
//! the workbook's formulas; a value that is present but not a formula input is refused.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use sha2::Digest as _;

use crate::operation::{Failure, Outcome, Request};
use crate::support::{file_name_or_path, one_line, sentence_value, utf8_fault};
use crate::vocabulary::{Family, Span, vocabulary};

/// A number as JavaScript's `String()` renders it, which is the stored-value spelling
/// `crate::number` owns. Re-exported here so every writer reaches it by the same name.
pub(super) use crate::number::js_number;

/// The name a file this engine builds names itself with: the producer a created PDF states, and the
/// application a created package's properties name. It is a value written into the file, not a
/// sentence of the answer, so it is not a vocabulary mark.
pub(crate) const PRODUCER: &str = "mahbot";

pub(crate) mod chart;
pub(crate) mod comments;
pub(crate) mod create;
mod date;
pub(crate) mod description;
pub(crate) mod docx;
mod fill;
pub(crate) mod image;
pub(crate) mod opc;
pub(crate) mod package;
pub(crate) mod page;
pub(crate) mod pdf;
pub(crate) mod pptx;
mod text;
pub(crate) mod xml;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use xlsx::stored_formula;
mod xlsx;

/// The package reader, for the test scaffolding that reads a produced part the way the engine does.
#[cfg(any(test, feature = "test-support"))]
pub(crate) use package::read_package;

// ── values as JavaScript renders them ─────────────────────────────────────────────────────────

/// A value as JavaScript's own `String()` renders it: a string as it stands, an array as its
/// elements joined by commas, and anything else as its literal. The three
/// words JavaScript prints for a value that is not one — `undefined`, `null` and `[object Object]`
/// — are marks the vocabulary states rather than words this module invents.
pub(super) fn interpolated(value: Option<&Value>) -> String {
    match value {
        None => vocabulary().marks.get("edit_absent_value").to_string(),
        Some(value) => js_string(value),
    }
}

/// A value as JavaScript's `String()` renders it.
fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(values) => values
            .iter()
            .map(array_element)
            .collect::<Vec<String>>()
            .join(","),
        Value::Object(_) => vocabulary().marks.get("surface_object_value").to_string(),
        Value::Null => vocabulary().marks.get("edit_null_value").to_string(),
        other => json_literal(other),
    }
}

/// An array element as `Array.join` renders it: a null element is the empty string, not the word
/// JavaScript prints for the value on its own.
fn array_element(value: &Value) -> String {
    if value.is_null() {
        String::new()
    } else {
        js_string(value)
    }
}

/// Whether a request's value is a whole number at all, whatever its size: the test behind the
/// refusal that says a value is not one. A number that is whole but names nothing is refused by the
/// count it misses instead, which states the range the deck has.
pub(super) fn whole_number(value: &Value) -> bool {
    value.as_f64().is_some_and(whole_float)
}

/// Whether a JSON number is a whole number: finite and stating no fraction.
pub(super) fn whole_float(number: f64) -> bool {
    number.is_finite() && number.fract() == 0.0
}

/// Whether a value is one JavaScript treats as true, which is not the same as a value with content:
/// a list and a map are true however empty, and the number zero, the empty string, `false` and null
/// are not. This is the request's own reading — a flag the caller sets and a value it states — while
/// docxtemplater tests a section value with its own, narrower rule.
pub(super) fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Whether a value is one of the shared rules' scalar kinds: text, a number or a boolean. A
/// structure (and JSON's null, which the rules do not list) is not one.
fn scalar_value(value: &Value) -> bool {
    let kind = match value {
        Value::String(_) => "string",
        Value::Number(_) => "number",
        Value::Bool(_) => "boolean",
        Value::Null => "nothing",
        Value::Array(_) => "list",
        Value::Object(_) => "map",
    };
    crate::vocabulary::scalar_kinds()
        .iter()
        .any(|allowed| allowed == kind)
}

/// The pairs JavaScript's `Object.entries` visits on a request's value map: a map's members in the
/// request's own order, a string's UTF-16 code units by index, an array's elements by index, and
/// nothing at all for a number or a boolean. A null has none either, and [`checked_values`] refuses
/// one before a caller gets here.
pub(super) fn entries(value: &Value) -> Vec<(String, Cow<'_, Value>)> {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(name, value)| (name.clone(), Cow::Borrowed(value)))
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, value)| (index.to_string(), Cow::Borrowed(value)))
            .collect(),
        Value::String(text) => text
            .encode_utf16()
            .enumerate()
            .map(|(index, unit)| (index.to_string(), Cow::Owned(code_unit(unit))))
            .collect(),
        Value::Number(_) | Value::Bool(_) | Value::Null => Vec::new(),
    }
}

/// One UTF-16 code unit as the string JavaScript reads it as: an index that lands on half a
/// surrogate pair yields the lone code unit, which a Rust string cannot hold, so it becomes U+FFFD.
pub(super) fn code_unit(unit: u16) -> Value {
    Value::String(String::from_utf16_lossy(&[unit]))
}

/// The first name `Object.entries` visits whose value is not a scalar, if any: the name a value
/// check refuses. It walks the value rather than materialising the entry list [`entries`] builds,
/// because a string value map would allocate a value per code unit for an answer that is always
/// "none".
fn non_scalar(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => map
            .iter()
            .find(|(_, value)| !scalar_value(value))
            .map(|(name, _)| name.clone()),
        Value::Array(items) => items
            .iter()
            .position(|value| !scalar_value(value))
            .map(|index| index.to_string()),
        // A string's entries are its code units, every one of them a string; the other kinds have
        // no entries at all.
        Value::String(_) | Value::Number(_) | Value::Bool(_) | Value::Null => None,
    }
}

/// The request's value map, checked against the shared rule the PDF form fill and a workbook fill
/// apply: `Object.entries(values)` visited in order, the first entry that is not text, a number or
/// a boolean refused by name.
///
/// A Word or presentation fill reads [`value_map`] instead: its sections repeat over a list and take
/// a map, so a structure is a value there, and only a structure where a single value is expected is
/// refused — when the placeholder that expects one renders.
///
/// # Errors
///
/// The map is absent or null — `Object.entries(undefined)` and
/// `Object.entries(null)` both fault — or it holds a structure.
pub(super) fn checked_values(request: &Request) -> Result<&Value, Failure> {
    let values = value_map(request)?;
    if let Some(name) = non_scalar(values) {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("surface_value_structure", &[("name", &name)]),
        ));
    }
    Ok(values)
}

/// The request's `values`, or a runtime fault when it is absent or null. A fill whose
/// family has sections reads its values here: any JSON value is accepted, because a list repeats a
/// section and a map is a section's own scope.
///
/// # Errors
///
/// The map is absent or null, which faults.
pub(super) fn value_map(request: &Request) -> Result<&Value, Failure> {
    request
        .values
        .get("values")
        .filter(|value| !value.is_null())
        .ok_or_else(Failure::engine)
}

/// The moment and the seed a produced workbook's formulas are evaluated with: the request's own
/// `formula` value, or neither when the request states none.
///
/// This is the one place a request's `formula` value becomes a [`crate::FormulaInput`]: the
/// operation surface parses it once, and every writer is handed the answer rather than reading the
/// request again.
///
/// It is the writing half's one moment and one seed. A formula whose value depends on when it is
/// evaluated reads the instant stated here, and a random function uses the seed stated here rather
/// than one derived from the shape of the workbook's formulas; nothing else a produced file holds
/// depends on either. An absent value states neither, so the date and time functions are left
/// uncomputed and the seed is derived from the shape of the workbook's formulas, so one workbook
/// always answers the same way.
///
/// # Errors
///
/// The request's `formula` value is present but does not parse as a [`crate::FormulaInput`].
pub(super) fn formula_input(request: &Request) -> Result<crate::FormulaInput, Failure> {
    match request.values.get("formula") {
        // An absent object and a `null` state the same thing, as every other optional value does.
        None | Some(serde_json::Value::Null) => Ok(crate::FormulaInput::default()),
        Some(value) => serde_json::from_value(value.clone()).map_err(|error| {
            Failure::usage(vocabulary().marks.format(
                "edit_formula_malformed",
                &[("reason", &one_line(error.to_string()))],
            ))
        }),
    }
}

/// A value as `JSON.stringify` renders it, with an absent value as `undefined`.
pub(super) fn stringified(value: Option<&Value>) -> String {
    value.map_or_else(
        || vocabulary().marks.get("edit_absent_value").to_string(),
        json_literal,
    )
}

/// A value as `JSON.stringify` renders it — the spelling a refusal quotes a value by when it
/// stringifies rather than coerces: a string keeps its quotes, a number prints the way `String()`
/// prints it, and a structure is its JSON with every number inside printed that same way.
pub(super) fn json_literal(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

/// [`json_literal`]'s body. `serde_json`'s own serialiser is not used for a structure because it
/// prints a number the way it was written rather than the way JavaScript prints one:
/// a whole-valued double keeps its `.0`, and a magnitude the exponent form covers is written with
/// a bare `e`. A structure's key order is the request's own — `serde_json` is built with
/// `preserve_order`, so the map walks the order the caller wrote, which is the order JavaScript
/// keeps.
fn write_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str(vocabulary().marks.get("edit_null_value")),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number_text(number)),
        Value::String(text) => out.push_str(&quoted(text)),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&quoted(key));
                out.push(':');
                write_json(item, out);
            }
            out.push('}');
        }
    }
}

/// A number as JavaScript prints it. A request is JSON, so every number is a double before the
/// writer sees it: an integer beyond the range a double holds exactly is rounded on the way in,
/// which is why the exact 64-bit accessors are not used here. The rounding is the request parser's,
/// and `serde_json` and JavaScript can round one literal past `u64` a unit in the last
/// place apart, so a request carrying such a literal can print two ways.
pub(super) fn number_text(value: &serde_json::Number) -> String {
    js_number(value.as_f64().unwrap_or_default())
}

/// `text` without the whitespace ECMAScript's `trim` strips from both ends.
pub(super) fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// `text` without its leading whitespace, as ECMAScript's `trimStart` strips it.
pub(super) fn js_trim_start(text: &str) -> &str {
    text.trim_start_matches(is_js_whitespace)
}

/// Whether a character is one ECMAScript's `trim` strips. Its WhiteSpace and LineTerminator sets
/// differ from Rust's `char::is_whitespace` at U+0085 (Rust strips it, JavaScript does not) and
/// U+FEFF (JavaScript strips it, Rust does not).
pub(super) fn is_js_whitespace(character: char) -> bool {
    matches!(
        character,
        '\u{9}'..='\u{d}'
            | '\u{20}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// Whether `value` is a finite number inside `span`, a bound a family's rule states.
#[must_use]
pub(super) fn in_span(value: f64, span: &Span) -> bool {
    if !value.is_finite() {
        return false;
    }
    if if span.min_exclusive {
        value <= span.min
    } else {
        value < span.min
    } {
        return false;
    }
    value <= span.max
}

/// The phrase a refusal names `span` by, so a rule that flips `min_exclusive` cannot leave one
/// message saying "between" and another "greater than" about the same range.
#[must_use]
pub(super) fn span_bounds(span: &Span) -> String {
    let marks = &vocabulary().marks;
    let min = span.min.to_string();
    let max = span.max.to_string();
    if span.min_exclusive {
        marks.format("edit_span_above", &[("min", &min), ("max", &max)])
    } else {
        marks.format("edit_span_between", &[("min", &min), ("max", &max)])
    }
}

/// A string as `JSON.stringify` renders it — the spelling a refusal quotes a request value by.
pub(super) fn quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// A document name quoted as the reading prints it: folded to one line inside plain quotes, with
/// no JSON escape its printed spelling lacks.
pub(super) fn quoted_name(value: &str) -> String {
    format!("\"{}\"", sentence_value(value.to_owned()))
}

/// A JSON value as a positive whole number, as an edit address reads one: an integer in range, not
/// a fractional value or one written as a float.
pub(super) fn positive_integer(value: Option<&Value>) -> Option<u64> {
    value?.as_u64().filter(|number| *number >= 1)
}

/// One value a caller must have spelled as text, refused in the shared sentence.
///
/// # Errors
///
/// The value is not text.
pub(super) fn text_value<'a>(value: Option<&'a Value>, what: &str) -> Result<&'a str, Failure> {
    value.and_then(Value::as_str).ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_text_not_text", &[("what", what)]),
        )
    })
}

/// One string an edit names, checked against the edit-text rule.
///
/// # Errors
///
/// The value is not text, or it is longer than the edit-text rule allows.
pub(super) fn edit_text(value: Option<&Value>, what: &str) -> Result<String, Failure> {
    let text = text_value(value, what)?;
    let max = *crate::vocabulary::edit_text_max();
    if u64::try_from(text.chars().count()).unwrap_or(u64::MAX) > max {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_text_too_long",
            &[("what", what), ("max", &max.to_string())],
        )));
    }
    Ok(text.to_string())
}

/// Refuse a property an object states that the engine does not apply. A property whose value is
/// `null` counts as not stated.
///
/// # Errors
///
/// The object names a key outside `allowed` whose value is not `null`.
pub(super) fn refuse_unknown_properties(
    object: &serde_json::Map<String, Value>,
    allowed: &[&str],
    what: &str,
) -> Result<(), Failure> {
    for (key, value) in object {
        if value.is_null() || allowed.contains(&key.as_str()) {
            continue;
        }
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_property_unknown", &[("what", what), ("name", key)]),
        ));
    }
    Ok(())
}

/// Refuse a property an edit states that the operation does not apply. `keys` is `None` when the
/// operation is not one this family knows, and then the operation's own check answers; `extra`
/// names keys a particular operation accepts beside its own.
///
/// # Errors
///
/// The edit names a key outside `keys` and `extra` whose value is not `null`.
pub(super) fn refuse_edit_properties(
    edit: &Value,
    keys: Option<&[&'static str]>,
    extra: &[&'static str],
) -> Result<(), Failure> {
    let Some(object) = edit.as_object() else {
        return Ok(());
    };
    let Some(keys) = keys else {
        return Ok(());
    };
    let allowed: Vec<&str> = std::iter::once("op")
        .chain(keys.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    refuse_unknown_properties(object, &allowed, "the edit")
}

/// One value an edit names, as JavaScript's `String()` renders it: text as it stands, a number as
/// its own spelling, a boolean as `true`/`false`. A structure has no such rendering, so it is
/// refused.
///
/// # Errors
///
/// The value is not text, a number or a boolean.
pub(super) fn scalar_text(value: &Value, what: &str) -> Result<String, Failure> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number_text(number)),
        Value::Bool(value) => Ok(value.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_value_kind", &[("what", what)]),
        )),
    }
}

/// The WordprocessingML `w:vAlign` value a caller's vertical alignment states.
pub(super) fn docx_vertical(value: &str) -> &str {
    match value {
        "justify" | "distributed" => "both",
        other => other,
    }
}

/// The DrawingML `anchor` value a caller's vertical alignment states.
pub(super) fn pptx_anchor(value: &str) -> &str {
    match value {
        "top" => "t",
        "center" => "ctr",
        "bottom" => "b",
        "justify" => "just",
        "distributed" => "dist",
        other => other,
    }
}

/// The `anchor` attribute a table cell's properties state, when it states one.
pub(super) fn pptx_anchor_attr(value: Option<&str>) -> String {
    value.map_or(String::new(), |vertical| {
        format!(" anchor=\"{}\"", pptx_anchor(vertical))
    })
}

/// The `a:solidFill` a table cell's properties state, when it states a fill.
pub(super) fn pptx_solid_fill(value: Option<&str>) -> String {
    value.map_or(String::new(), |fill| {
        format!("<a:solidFill><a:srgbClr val=\"{fill}\"/></a:solidFill>")
    })
}

/// One table cell a caller states: its text and the optional fill and vertical alignment.
pub(super) struct TableCell {
    pub(super) text: String,
    pub(super) fill: Option<String>,
    pub(super) vertical: Option<String>,
}

/// One table cell, either a scalar (its text) or an object carrying `text`, `fill` and `vertical`.
///
/// # Errors
///
/// A value that is neither a scalar nor a cell object, a cell whose text is not a scalar, a fill
/// that is not six hex digits, or a vertical alignment the rules do not list.
pub(super) fn table_cell(value: &Value, what: &str) -> Result<TableCell, Failure> {
    let Value::Object(object) = value else {
        let Ok(text) = scalar_text(value, what) else {
            return Err(Failure::usage(
                vocabulary()
                    .marks
                    .format("edit_table_cell_kind", &[("what", what)]),
            ));
        };
        return Ok(TableCell {
            text,
            fill: None,
            vertical: None,
        });
    };
    if !object
        .keys()
        .any(|key| matches!(key.as_str(), "text" | "fill" | "vertical"))
    {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_table_cell_kind", &[("what", what)]),
        ));
    }
    refuse_unknown_properties(object, &["text", "fill", "vertical"], what)?;
    let text = match object.get("text") {
        None | Some(Value::Null) => String::new(),
        Some(value) => scalar_text(value, &format!("{what}'s text"))?,
    };
    let fill = match object.get("fill") {
        None | Some(Value::Null | Value::Bool(false)) => None,
        Some(value) => Some(hex_digits(Some(value))?.to_uppercase()),
    };
    let vertical = match object.get("vertical") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let allowed: Vec<&str> = crate::vocabulary::cell_verticals()
                .iter()
                .map(String::as_str)
                .collect();
            let Some(vertical) = value.as_str().filter(|text| allowed.contains(text)) else {
                return Err(Failure::usage(vocabulary().marks.format(
                    "edit_vertical_value",
                    &[
                        ("values", &xml::listed(&allowed, "or")),
                        ("value", &stringified(Some(value))),
                    ],
                )));
            };
            Some(vertical.to_string())
        }
    };
    Ok(TableCell {
        text,
        fill,
        vertical,
    })
}

/// The digits a colour must have, taken once from the shared rules.
///
/// # Errors
///
/// The value is not a string of the digits the rule states, with an optional leading `#`.
pub(super) fn hex_digits(value: Option<&Value>) -> Result<String, Failure> {
    let digits = value
        .and_then(Value::as_str)
        .map_or_default(|text| text.strip_prefix('#').unwrap_or(text));
    let wanted = *crate::vocabulary::color_digits();
    let shape = usize::try_from(wanted).unwrap_or(usize::MAX);
    if digits.chars().count() != shape || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_color_digits",
            &[
                ("digits", &wanted.to_string()),
                ("value", &interpolated(value)),
            ],
        )));
    }
    Ok(digits.to_string())
}

/// The 1024² the work budget's sentence divides by: it calls the result MB.
const MEBIBYTE: u64 = 1024 * 1024;

/// The two readings of OOXML a part may be written in.
///
/// A dialect spells the same vocabulary under its own URI; the vocabulary's `namespaces` table
/// states the transitional spelling first and the strict one second. Every prefix written has both
/// spellings, and a missing one is a vocabulary defect this lookup names rather than a silent empty
/// URI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    Transitional,
    Strict,
}

impl Dialect {
    /// The dialect `part` is written in: `Strict` when its root's namespace is the strict spelling
    /// of a vocabulary namespace.
    pub(crate) fn of(part: &str) -> Self {
        Self::of_uri(crate::names::root_uri(part).as_deref())
    }

    /// The dialect of a part whose root element is `root`.
    pub(in crate::writing) fn of_root(root: &xml::RootElement<'_>) -> Self {
        Self::of_uri(xml::root_namespace_uri(root).as_deref())
    }

    /// The dialect of a part whose root namespace URI is `uri`.
    pub(crate) fn of_uri(uri: Option<&str>) -> Self {
        let strict = uri.is_some_and(|uri| {
            vocabulary()
                .namespaces
                .iter()
                .any(|namespace| namespace.uris.get(1).is_some_and(|strict| strict == uri))
        });
        if strict {
            Self::Strict
        } else {
            Self::Transitional
        }
    }

    /// The other dialect's own spelling of a fact a part may state twice.
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Strict => Self::Transitional,
            Self::Transitional => Self::Strict,
        }
    }

    /// The URI this dialect spells the vocabulary namespace `prefix` with.
    pub(crate) fn uri(self, prefix: &str) -> &'static str {
        let index = match self {
            Self::Transitional => 0,
            Self::Strict => 1,
        };
        vocabulary().namespaces.uri(prefix, index)
    }

    /// The relationship namespace this dialect uses.
    pub(crate) fn relationship_ns(self) -> &'static str {
        self.uri("r")
    }

    /// A vocabulary namespace URI respelled in this dialect: a transitional spelling becomes the
    /// strict one when this dialect is strict; any other URI is answered as given.
    pub(crate) fn spelling(self, uri: &str) -> &str {
        if self == Self::Transitional {
            return uri;
        }
        vocabulary()
            .namespaces
            .iter()
            .find_map(|namespace| {
                (namespace.uris.first().is_some_and(|first| first == uri)
                    && namespace.uris.len() > 1)
                    .then(|| namespace.uris[1].as_str())
            })
            .unwrap_or(uri)
    }

    /// A relationship `Type` URI respelled in this dialect: a transitional relationship type, or a
    /// relationship suffix such as `/image`, is written under this dialect's relationship namespace;
    /// any other type — Microsoft's own extensions included — is answered as given.
    pub(crate) fn relationship_type(self, rel_type: &str) -> String {
        let transitional = Self::Transitional.relationship_ns();
        if let Some(suffix) = rel_type.strip_prefix(transitional) {
            return format!("{}{suffix}", self.relationship_ns());
        }
        if rel_type.starts_with('/') {
            return format!("{}{rel_type}", self.relationship_ns());
        }
        rel_type.to_string()
    }
}

/// A finished package: its bytes, and the notes and losses the call raised.
pub(crate) struct Finished {
    /// The package's bytes.
    pub(crate) bytes: Vec<u8>,
    /// The user-facing notes, once each, in the order first raised.
    pub(crate) notes: Vec<String>,
    /// The entries the answer carries in its loss field; each is a note as well.
    pub(crate) losses: Vec<String>,
}

/// A part the refresh may rewrite that the operation cannot safely read back, with the digest of
/// its bytes before the refresh and the reason.
struct HeldPart {
    name: String,
    digest: [u8; 32],
    reason: package::HeldReason,
}

/// What reading one part's text found: no part, its text, or the refusal naming a part the package
/// holds malformed or unsafe to rewrite, which a package-wide scan skips and a direct read
/// propagates.
enum PartText<'a> {
    Missing,
    Text(&'a str),
    Held(Failure),
}

/// One user-facing note: its message, and the part it was raised about when removing that part
/// retracts it.
struct Note {
    message: String,
    part: Option<String>,
}

/// A package opened for editing, with the edits' notes and the call's work budget.
pub(crate) struct Editor {
    /// The path the package was opened from, for a refusal that names the file it could not edit.
    input: PathBuf,
    /// Every part, in the archive's own order, safe XML parts in the vocabulary's conventional
    /// spelling. A folder entry is not a part and is not here.
    parts: Vec<(String, Vec<u8>)>,
    /// The parts that cannot be read back safely, with why: left as the package states them, and
    /// refused only when the operation reads or rewrites them.
    held: HashMap<String, package::HeldReason>,
    /// The user-facing notes, once each, in the order first raised, with the part each belongs to
    /// when a removal in the same call retracts it.
    notes: Vec<Note>,
    /// The entries the answer carries in its loss field; each is a note as well.
    losses: Vec<String>,
    /// Whether any part's text was really changed.
    changed: bool,
    /// The part text the call has walked, in UTF-16 code units — the unit a JavaScript string is
    /// counted in.
    work: u64,
    /// Whether the input carries a digital signature part.
    signed: bool,
    /// The file's own bytes, kept only for a presentation: a slide text op's refusal names the text
    /// a reading showed for a diagram, and that derivation reads the package as it was opened. No
    /// other family reads the archive again. Held behind an `Arc` so the derivation can outlive a
    /// borrow of the editor.
    source: Option<Arc<Vec<u8>>>,
    /// Advanced whenever a part is stored or removed, so a cached walk over the package knows when
    /// it is stale.
    generation: u64,
    /// The dialect each part was last read in, so repeated lookups for one part read its root
    /// once. A part stored or removed loses its entry.
    dialects: HashMap<String, Dialect>,
    /// The workbook's edit state.
    state: xlsx::WorkbookState,
}

impl Editor {
    /// Open `input` as a package of `family`.
    ///
    /// # Errors
    ///
    /// The file cannot be read, its archive cannot be opened, it is another family's package, or it
    /// holds no family part at all. A digital signature is recorded rather than refused: the note is
    /// added at [`Editor::finish`] when the file changed. A package with no `[Content_Types].xml` is
    /// opened rather than refused here; [`Editor::require_content_types`] states when a family asks
    /// for one.
    pub(crate) fn open(input: &Path, family: Family) -> Result<Self, Failure> {
        let marks = &vocabulary().marks;
        let opened = package::read_named(input, family)?;
        match opened.family {
            Some(real) if real != family => {
                let hint = marks.format("edit_wrong_family_hint", &[("family", real.as_str())]);
                return Err(Failure::usage(marks.format(
                    "edit_wrong_family",
                    &[
                        ("noun", "input"),
                        ("family", real.as_str()),
                        ("expected", family.as_str()),
                        ("hint", &hint),
                    ],
                )));
            }
            Some(_) => {}
            None => {
                return Err(Failure::usage(marks.format(
                    "edit_no_family_part",
                    &[("name", &opened.name), ("family", family.as_str())],
                )));
            }
        }
        let signed = opened
            .parts
            .iter()
            .any(|(part, _)| part.starts_with("_xmlsignatures/"));
        let package::Canonical { parts, held } = package::canonical_parts(opened.parts);
        Ok(Self::blank(
            input.to_path_buf(),
            parts,
            held,
            signed,
            (family == Family::Pptx).then(|| Arc::new(opened.bytes)),
        ))
    }

    /// An editor's state with no notes and no work spent.
    fn blank(
        input: PathBuf,
        parts: Vec<(String, Vec<u8>)>,
        held: HashMap<String, package::HeldReason>,
        signed: bool,
        source: Option<Arc<Vec<u8>>>,
    ) -> Self {
        Self {
            input,
            parts,
            held,
            notes: Vec::new(),
            losses: Vec::new(),
            changed: false,
            work: 0,
            signed,
            source,
            generation: 0,
            dialects: HashMap::new(),
            state: xlsx::WorkbookState::default(),
        }
    }

    /// The path the package was opened from.
    #[must_use]
    pub(crate) fn input(&self) -> &Path {
        &self.input
    }

    /// Whether the package holds a part under `name`.
    #[must_use]
    pub(crate) fn holds(&self, name: &str) -> bool {
        package::part_exists(&self.parts, name)
    }

    /// Whether the package holds `part` as text the rewrite can read back: a missing, held or
    /// non-UTF-8 part is not.
    #[must_use]
    pub(crate) fn is_text(&self, part: &str) -> bool {
        matches!(self.part_text(part), PartText::Text(_))
    }

    /// The dialect the part `part` is written in, read from its root's namespace and charging the
    /// bytes read to reach it. A part the package does not hold is transitional.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget.
    pub(crate) fn part_dialect(&mut self, part: &str) -> Result<Dialect, Failure> {
        if let Some(dialect) = self.dialects.get(part) {
            return Ok(*dialect);
        }
        let Some((_, bytes)) = self.parts.iter().find(|(name, _)| name == part) else {
            return Ok(Dialect::Transitional);
        };
        let (uri, scanned) = crate::names::root_uri_scanned_bytes(bytes);
        let dialect = Dialect::of_uri(uri.as_deref());
        self.charge(code_units_of(&bytes[..scanned]))?;
        self.dialects.insert(part.to_string(), dialect);
        Ok(dialect)
    }

    /// The file's own bytes, for a family that derives something from the package as it was opened;
    /// `None` for every other family, which keeps nothing.
    #[must_use]
    pub(crate) fn source(&self) -> Option<Arc<Vec<u8>>> {
        self.source.clone()
    }

    /// A part's bytes without charging the walk over them: what [`Editor::peek`] reads, and the raw
    /// source the addressing walk's archive and the presentation layout copy while charging their
    /// own work. A part an edit rewrites is read and refused by [`Editor::read`]; a part only looked
    /// at to address the operation is answered as the package holds it.
    #[must_use]
    pub(crate) fn peek_bytes(&self, part: &str) -> Option<&[u8]> {
        let (_, bytes) = self.parts.iter().find(|(name, _)| name == part)?;
        Some(bytes)
    }

    /// A part's text without charging the walk over it. The presentation arms read the
    /// slide, notes and presentation parts off the archive this way — their work is not charged — so
    /// the budget is short of the work they do. A part an edit
    /// rewrites is read and charged by [`Editor::part_edit`]; this is only for the parts an
    /// addressing helper looks at.
    #[must_use]
    pub(crate) fn peek(&self, part: &str) -> Option<String> {
        self.peek_bytes(part)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// Refuse a package that states no `[Content_Types].xml`, which is the only part that can
    /// declare another part's type.
    ///
    /// This is asked where a part's type is declared rather than when the package is
    /// opened: [`Editor::add`] asks before it adds a part, and the workbook's styles path asks
    /// before it declares the styles part, even one the package already holds. An edit of the Word
    /// or workbook family that declares nothing therefore still runs on such a package.
    ///
    /// The presentation arm is the exception: it is asked before the edit list is bounded,
    /// so [`run_edit`] asks up front and no presentation edit runs on a package stating none.
    ///
    /// # Errors
    ///
    /// The package states no `[Content_Types].xml`.
    pub(crate) fn require_content_types(&self) -> Result<(), Failure> {
        if self.holds(package::CONTENT_TYPES) {
            return Ok(());
        }
        let input = self.input.to_string_lossy().into_owned();
        let name = file_name_or_path(&input);
        Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_no_content_types", &[("name", name)]),
        ))
    }

    /// Every part's name, in the archive's own order, folder entries skipped.
    #[must_use]
    pub(crate) fn part_names(&self) -> Vec<String> {
        self.parts.iter().map(|(name, _)| name.clone()).collect()
    }

    /// Read a part's text and charge the walk over it. `None` for a part the package does not hold,
    /// so a caller can tell "no part" from "an empty one". A part the rewrite cannot spell safely or
    /// that is not well-formed XML is refused, naming that part.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget, or the part cannot be rewritten safely or is
    /// not well-formed XML.
    pub(crate) fn read(&mut self, part: &str) -> Result<Option<String>, Failure> {
        let Some(text) = self.text_of(part)? else {
            return Ok(None);
        };
        self.charge(code_units(&text))?;
        Ok(Some(text))
    }

    /// Read a part's text for a package-wide scan: a part the package cannot read as text (held as
    /// malformed or unsafe to rewrite, or not valid UTF-8) is noted and skipped, while a work-budget
    /// refusal still stops the call.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget.
    pub(crate) fn read_skippable(&mut self, part: &str) -> Result<Option<String>, Failure> {
        match self.part_text(part) {
            PartText::Missing => Ok(None),
            PartText::Text(text) => {
                let text = text.to_owned();
                self.charge(code_units(&text))?;
                Ok(Some(text))
            }
            PartText::Held(failure) => {
                self.note(failure.reason, false);
                Ok(None)
            }
        }
    }

    /// The refusal naming `part` when the package holds it in a state it cannot read back safely.
    #[must_use]
    pub(crate) fn held_failure(&self, part: &str) -> Option<Failure> {
        self.held.get(part).map(|reason| reason.failure(part))
    }

    /// Whether the package holds `part` as malformed XML rather than unsafe to rewrite.
    #[must_use]
    pub(crate) fn held_malformed(&self, part: &str) -> bool {
        matches!(self.held.get(part), Some(package::HeldReason::Malformed(_)))
    }

    /// The part's text after the shared held-part and UTF-8 checks.
    fn text_of(&self, part: &str) -> Result<Option<String>, Failure> {
        match self.part_text(part) {
            PartText::Missing => Ok(None),
            PartText::Text(text) => Ok(Some(text.to_owned())),
            PartText::Held(failure) => Err(failure),
        }
    }

    /// One part's text, and why it has none: missing, held malformed or unsafe, or its bytes are
    /// not valid UTF-8.
    fn part_text(&self, part: &str) -> PartText<'_> {
        if let Some(reason) = self.held.get(part) {
            return PartText::Held(reason.failure(part));
        }
        let Some((_, bytes)) = self.parts.iter().find(|(name, _)| name == part) else {
            return PartText::Missing;
        };
        match std::str::from_utf8(bytes) {
            Ok(text) => PartText::Text(text),
            Err(error) => PartText::Held(package::malformed_failure(part, &utf8_fault(error))),
        }
    }

    /// Read a part's text for a refusal check, charging the walk but not refusing a part the
    /// operation never rewrites. A part that is not valid UTF-8 is read lossily.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget.
    pub(crate) fn scan(&mut self, part: &str) -> Result<Option<String>, Failure> {
        let Some((_, bytes)) = self.parts.iter().find(|(name, _)| name == part) else {
            return Ok(None);
        };
        let text = String::from_utf8_lossy(bytes).into_owned();
        self.charge(code_units(&text))?;
        Ok(Some(text))
    }

    /// Rewrite a part only when the change really changed it; a part the family does not have is
    /// left alone. The change may refuse the part it is handed — a relationship list with no close
    /// of its own has nowhere to insert one, and the caller says so in the vocabulary's own words
    /// rather than writing a part no reader can use.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget, or the change itself refuses.
    pub(crate) fn part_edit(
        &mut self,
        part: &str,
        change: impl FnOnce(&str) -> Result<String, Failure>,
    ) -> Result<(), Failure> {
        self.part_edit_with(part, |text, _| change(text))
    }

    /// [`Editor::part_edit`] with the editor itself handed to the change, for a family whose notes
    /// and refusals are decided while the part is in hand. The part is read and charged once, and
    /// the text the change wrote is not charged again: `editor.part` charges only the read.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget, or the change itself refuses.
    pub(crate) fn part_edit_with(
        &mut self,
        part: &str,
        change: impl FnOnce(&str, &mut Self) -> Result<String, Failure>,
    ) -> Result<(), Failure> {
        let Some(text) = self.read(part)? else {
            return Ok(());
        };
        let written = change(&text, self)?;
        self.rewrite(part, &text, &written);
        Ok(())
    }

    /// Rewrite a part only when the change really changed it, then hand the part's before and after
    /// text to the caller's own guard before it is stored. The guard is the caller's invariant over
    /// the part it is about to write — a family-agnostic editor has none of its own.
    ///
    /// The change also sees the editor itself, because a `set_cell` with a number format grows the
    /// styles part from inside the sheet's own pass and a row or column shift reads the parts
    /// around the sheet it is shifting. The part is read and charged once; the text the change
    /// wrote is charged as well.
    ///
    /// # Errors
    ///
    /// The walk takes the call past its work budget, the change itself refuses, or the guard refuses
    /// the written part.
    pub(crate) fn part_edit_guarded(
        &mut self,
        part: &str,
        change: impl FnOnce(&str, &mut Self) -> Result<String, Failure>,
        check: impl FnOnce(&str, &str) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let Some(before) = self.read(part)? else {
            return Ok(());
        };
        let after = change(&before, self)?;
        if after == before {
            return Ok(());
        }
        self.charge(code_units(&after))?;
        check(&before, &after)?;
        self.rewrite(part, &before, &after);
        Ok(())
    }

    /// Write a part back as the text the caller read and charged, `from`, compared against it.
    /// [`Editor::part_edit`]/[`Editor::part_edit_guarded`] would read and charge the same text
    /// again.
    pub(crate) fn rewrite(&mut self, part: &str, from: &str, to: &str) {
        if from == to {
            return;
        }
        self.store(part, to.as_bytes().to_vec());
        self.changed = true;
    }

    /// Write `part` as `content` without charging the part again, after the caller already read
    /// it. A held part is still refused and the part's bytes are still checked as UTF-8, so the
    /// write has the same refusals as [`Editor::read`] without its second charge.
    ///
    /// # Errors
    ///
    /// The part is held or is not valid UTF-8, or a new part cannot be declared.
    pub(crate) fn write_text(&mut self, part: &str, content: String) -> Result<(), Failure> {
        if let Some(current) = self.text_of(part)? {
            self.rewrite(part, &current, &content);
            Ok(())
        } else {
            self.add(part, content)
        }
    }

    /// Add a part the input did not have, or put one back with new content. A name the package
    /// already holds with the same content is not a change.
    ///
    /// # Errors
    ///
    /// The package states no `[Content_Types].xml`, so a part added could not be declared; see
    /// [`Editor::require_content_types`].
    pub(crate) fn add(&mut self, part: &str, content: String) -> Result<(), Failure> {
        self.add_bytes(part, content.into_bytes())
    }

    /// [`Editor::add`] for a part whose content is not text — the media file a picture edit
    /// embeds. The comparison is the same rule over the bytes, since a picture is not a string a
    /// lossy read could compare.
    ///
    /// # Errors
    ///
    /// The package states no `[Content_Types].xml`; see [`Editor::require_content_types`].
    pub(crate) fn add_bytes(&mut self, part: &str, content: Vec<u8>) -> Result<(), Failure> {
        self.require_content_types()?;
        if let Some((_, bytes)) = self.parts.iter().find(|(name, _)| name == part)
            && *bytes == content
        {
            return Ok(());
        }
        self.store(part, content);
        self.changed = true;
        Ok(())
    }

    /// Remove a part the package holds. A name it does not hold is left alone.
    pub(crate) fn remove(&mut self, part: &str) {
        let before = self.parts.len();
        self.parts.retain(|(name, _)| name != part);
        self.held.remove(part);
        self.dialects.remove(part);
        if self.parts.len() != before {
            self.changed = true;
            self.generation = self.generation.wrapping_add(1);
            self.forget_part_notes(part);
        }
    }

    /// Drop the notes raised about a removed part, leaving a note another part or a plain note also
    /// holds.
    fn forget_part_notes(&mut self, part: &str) {
        let mut dropped = Vec::new();
        self.notes.retain(|note| {
            if note.part.as_deref() == Some(part) {
                dropped.push(note.message.clone());
                false
            } else {
                true
            }
        });
        self.losses.retain(|held| !dropped.contains(held));
    }

    /// The work this call has been charged, in UTF-16 code units.
    pub(crate) fn work(&self) -> u64 {
        self.work
    }

    /// The work a walk over one part's text may still spend within this call's budget.
    pub(crate) fn remaining_work(&self) -> u64 {
        vocabulary()
            .limits
            .edit_work_max_code_units
            .saturating_sub(self.work)
    }

    /// How many times the package's parts have been stored or removed.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// An editor over a package the caller already built in memory, for a creation that applies
    /// edits after its own parts are assembled.
    pub(crate) fn from_parts(parts: Vec<(String, Vec<u8>)>) -> Self {
        Self::blank(PathBuf::new(), parts, HashMap::new(), false, None)
    }

    /// The package's parts, in their order.
    pub(crate) fn into_parts(self) -> Vec<(String, Vec<u8>)> {
        self.parts
    }

    /// The notes raised so far, in order.
    #[cfg(test)]
    fn notes(&self) -> Vec<String> {
        self.notes.iter().map(|note| note.message.clone()).collect()
    }

    /// Take the notes and losses raised so far, leaving the editor's own lists empty.
    pub(crate) fn take_notes(&mut self) -> (Vec<String>, Vec<String>) {
        (
            std::mem::take(&mut self.notes)
                .into_iter()
                .map(|note| note.message)
                .collect(),
            std::mem::take(&mut self.losses),
        )
    }

    /// Attach `message` to `part`, so removing the part in the same call forgets it.
    pub(crate) fn note_for(&mut self, part: &str, message: String, loss: bool) {
        match self.notes.iter_mut().find(|note| note.message == message) {
            Some(note) => {
                if note.part.as_deref() != Some(part) {
                    note.part = None;
                }
            }
            None => self.notes.push(Note {
                message: message.clone(),
                part: Some(part.to_string()),
            }),
        }
        if loss && !self.losses.contains(&message) {
            self.losses.push(message);
        }
    }

    /// Charge one walk over a part's text against the call's budget. The budget bounds the work a
    /// call does rather than the distinct text it touches, so a part taken into hand twice is
    /// charged twice. A walk is measured in UTF-16 code units, the unit a JavaScript string is
    /// counted in.
    ///
    /// # Errors
    ///
    /// The walk takes the call past the vocabulary's edit-work bound.
    pub(crate) fn charge(&mut self, length: usize) -> Result<(), Failure> {
        self.work = self
            .work
            .saturating_add(u64::try_from(length).unwrap_or(u64::MAX));
        if self.work > vocabulary().limits.edit_work_max_code_units {
            return Err(over_budget(self.work));
        }
        Ok(())
    }

    /// Keep a user-facing note once, in the order first raised. `loss` marks a note the answer also
    /// carries in its loss field; the crate never infers one from the note's wording.
    pub(crate) fn note(&mut self, message: String, loss: bool) {
        match self.notes.iter_mut().find(|note| note.message == message) {
            Some(note) => note.part = None,
            None => self.notes.push(Note {
                message: message.clone(),
                part: None,
            }),
        }
        if loss && !self.losses.contains(&message) {
            self.losses.push(message);
        }
    }

    /// Refresh the workbook's formula caches from one computation of the whole package, state the
    /// recalculation `xlsx::refresh`'s module doc names, and drop a stale calculation chain. The
    /// answer's count and the seed the random functions used are the caller's to report; the notes
    /// they raise are kept here, once each, as notes and not as losses.
    ///
    /// The pass is handed the budget the call has left and charges what it walks as it goes, so a
    /// pass that would run past the budget stops there rather than after the whole package had been
    /// walked; what it is held to is stated once, in `xlsx::refresh`'s module doc.
    ///
    /// The moment and the seed are the surface's one parse of the request's `formula` value, through
    /// [`formula_input`].
    ///
    /// # Errors
    ///
    /// The refresh's work takes the call past the vocabulary's edit-work bound.
    pub(crate) fn refresh_formulas(
        &mut self,
        input: &crate::FormulaInput,
    ) -> Result<xlsx::Refreshed, Failure> {
        let remaining = self.remaining_work();
        let held: Vec<HeldPart> = self
            .held
            .iter()
            .filter_map(|(name, reason)| {
                let (_, bytes) = self.parts.iter().find(|(held, _)| held == name)?;
                Some(HeldPart {
                    name: name.clone(),
                    digest: sha2::Sha256::digest(bytes).into(),
                    reason: reason.clone(),
                })
            })
            .collect();
        let cached = self.take_current_computed(input);
        let refreshed = match cached {
            Some(computed) => xlsx::refresh_from(&mut self.parts, &computed, remaining)?,
            None => xlsx::refresh(&mut self.parts, input, remaining)?,
        };
        if let Some(held) = held.iter().find(|held| {
            self.parts
                .iter()
                .find(|(name, _)| *name == held.name)
                .is_some_and(|(_, after)| {
                    let digest: [u8; 32] = sha2::Sha256::digest(after).into();
                    digest != held.digest
                })
        }) {
            return Err(held.reason.failure(&held.name));
        }
        self.charge(usize::try_from(refreshed.work).unwrap_or(usize::MAX))?;
        if refreshed.changed {
            self.changed = true;
            self.dialects.clear();
            self.generation = self.generation.wrapping_add(1);
        }
        for note in refreshed.notes() {
            self.note(note, false);
        }
        Ok(refreshed)
    }

    /// The finished package, with the signature note added when the file changed, together with the
    /// notes and losses the call raised, so an operation can answer with them.
    ///
    /// # Errors
    ///
    /// The archive cannot be written.
    pub(crate) fn finish(mut self) -> Result<Finished, Failure> {
        if self.changed && self.signed {
            let note = vocabulary().marks.get("edit_signature_note").to_string();
            self.note(note, false);
        }
        let bytes = package::write_package(&self.parts).map_err(|failure| {
            Failure::internal(
                vocabulary()
                    .marks
                    .format("edit_write_failed", &[("message", &failure.to_string())]),
            )
        })?;
        Ok(Finished {
            bytes,
            notes: self.notes.into_iter().map(|note| note.message).collect(),
            losses: self.losses,
        })
    }

    /// Store `content` as the part `part`'s bytes, replacing the part in place or appending it.
    fn store(&mut self, part: &str, bytes: Vec<u8>) {
        if let Some((_, held)) = self.parts.iter_mut().find(|(name, _)| name == part) {
            *held = bytes;
        } else {
            self.parts.push((part.to_string(), bytes));
        }
        self.held.remove(part);
        self.dialects.remove(part);
        self.generation = self.generation.wrapping_add(1);
    }
}

/// A number rounded the way JavaScript's `Math.round` rounds: a half goes toward positive infinity,
/// where Rust's `f64::round` sends it away from zero. A negative half-tie is the one place the two
/// disagree, and an indent stated in points can be one.
pub(super) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// A number the object model holds as a real, as a count of entries, offsets or bits: truncated toward
/// zero, zero for anything below it, and at the host's own ceiling for anything above. What a negative
/// value means is each call site's own — no entries for a `/N`, no bits for an `/Ff`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "truncation toward zero is the reading JavaScript gives it, and neither a value past the \
              host's ceiling nor one below zero names a position, entry or bit a document can hold"
)]
pub(super) fn whole(value: f32) -> usize {
    value as usize
}

/// A text's length in UTF-16 code units, the unit the work budget counts.
pub(super) fn code_units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A text's length in the work tallies, saturating at the largest count.
pub(super) fn work_units(text: &str) -> u64 {
    u64::try_from(code_units(text)).unwrap_or(u64::MAX)
}

/// A byte slice's length in UTF-16 code units when it is UTF-8, and its byte length otherwise.
pub(super) fn code_units_of(bytes: &[u8]) -> usize {
    std::str::from_utf8(bytes).map_or(bytes.len(), code_units)
}

/// The refusal a call earns when the work it walked passes the vocabulary's edit-work bound — the
/// one sentence every walk over a part's text is refused with, whether an [`Editor`] charged it or
/// the refresh's own pass walked it.
pub(super) fn over_budget(work: u64) -> Failure {
    let limit = vocabulary().limits.edit_work_max_code_units;
    Failure::usage(vocabulary().marks.format(
        "edit_work_over_budget",
        &[
            ("megabytes", &rounded_mebibytes(work)),
            ("limit_megabytes", &rounded_mebibytes(limit)),
        ],
    ))
}

/// A count of bytes or of code units in whole mebibytes, rounded to the nearest.
fn rounded_mebibytes(count: u64) -> String {
    (count.saturating_add(MEBIBYTE / 2) / MEBIBYTE).to_string()
}

/// The function that edits one family's package: the edits list applied to an open package.
#[derive(Clone, Copy)]
pub(crate) enum Port {
    /// An edit that reads no formula input.
    Plain(fn(&mut Editor, &[Value]) -> Result<(), Failure>),
    /// An edit whose results depend on the request's formula input.
    Formula(fn(&mut Editor, &[Value], &crate::FormulaInput) -> Result<(), Failure>),
}

/// The `fill_template` operation's handler.
pub(crate) use fill::fill_operation;

/// The Word edit's port, named by the statement row for the Word edit.
pub(crate) const DOCX_PORT: Port = Port::Plain(docx::edit);
/// The workbook edit's port.
pub(crate) const XLSX_PORT: Port = Port::Formula(xlsx::edit_with);
/// The presentation edit's port.
pub(crate) const PPTX_PORT: Port = Port::Plain(pptx::edit);

/// Carry out one edit operation, writing `output`. On any failure after the write starts, the file
/// is removed: a call that fails partway leaves nothing behind.
///
/// The family decides how the package is opened and which refusals it earns; the port, which the
/// operation's statement states beside it, edits the package. `formula` is the request's own
/// `formula` value, parsed once by the operation surface through [`formula_input`].
pub(crate) fn edit_operation(
    request: &Request,
    family: Family,
    port: Port,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Outcome {
    match run_edit(request, family, port, output, formula) {
        Ok(finished) => Outcome {
            outputs: vec![output.to_path_buf()],
            notes: finished.notes,
            losses: finished.losses,
            ..Outcome::default()
        },
        Err(failure) => Outcome {
            failure: Some(failure),
            ..Outcome::default()
        },
    }
}

/// The edit operation's body, answering with the finished package on success.
fn run_edit(
    request: &Request,
    family: Family,
    port: Port,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Result<Finished, Failure> {
    let marks = &vocabulary().marks;
    refuse_unknown_properties(
        &request.values,
        &["input", "edits", "metadata", "formula"],
        "the edit request",
    )?;
    let Some(edits) = request.values.get("edits").and_then(Value::as_array) else {
        // The operation surface refuses a request without an "edits" array before dispatch, so
        // reaching this is an engine defect.
        return Err(Failure::engine());
    };
    let Some(input) = request.values.get("input").and_then(Value::as_str) else {
        return Err(Failure::usage(marks.format(
            "edit_input_missing",
            &[("operation", &request.operation)],
        )));
    };
    // The package is opened before the edit list is bounded: a request wrong
    // in both ways answers what is wrong with the input.
    let mut editor = Editor::open(Path::new(input), family)?;
    // The presentation arm asks for the content types before the edit list is bounded; the other
    // families ask later — see [`Editor::require_content_types`].
    if family == Family::Pptx {
        editor.require_content_types()?;
    }
    let max = *crate::vocabulary::edits_max();
    if u64::try_from(edits.len()).unwrap_or(u64::MAX) > max {
        return Err(Failure::usage(marks.format(
            "edit_list_too_many",
            &[
                ("max", &max.to_string()),
                ("count", &edits.len().to_string()),
            ],
        )));
    }
    let comments = edits
        .iter()
        .filter(|edit| {
            matches!(
                edit.get("op").and_then(Value::as_str),
                Some("add_comment" | "edit_comment" | "remove_comment")
            )
        })
        .count();
    let comments_max = vocabulary().engine.comments_per_call_max;
    if comments > comments_max {
        return Err(Failure::usage(marks.format(
            "edit_comment_many",
            &[
                ("max", &comments_max.to_string()),
                ("count", &comments.to_string()),
            ],
        )));
    }
    match port {
        Port::Plain(edit) => edit(&mut editor, edits)?,
        Port::Formula(edit) => edit(&mut editor, edits, formula)?,
    }
    // A workbook's formula caches are refreshed from one computation of the whole package, after
    // the edits have written what they write and before the file is finished.
    if family == Family::Xlsx {
        editor.refresh_formulas(formula)?;
    }
    description::apply_edit(&mut editor, request.values.get("metadata"))?;
    let finished = editor.finish()?;
    write_new(output, &finished.bytes, EDIT_WRITE_FAILED)?;
    Ok(finished)
}

/// Carry out one `create` operation, writing `output`: the family decides which writer makes the
/// package. The three families that hold no formula ignore `formula` — the request's own `formula`
/// value, parsed once by the operation surface through [`formula_input`]; a workbook computes the
/// values its formulas show from it.
pub(crate) fn create_operation(
    request: &Request,
    family: Family,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Outcome {
    match family {
        Family::Docx => docx::create::create(request, output),
        Family::Xlsx => xlsx::create(request, output, formula),
        Family::Pptx => pptx::create(request, output),
        Family::Pdf => pdf::create(request, output),
    }
}

/// The refusal a failed edit write is answered with.
const EDIT_WRITE_FAILED: &str = "edit_write_failed";

/// Write `bytes` to `output`, which must not already exist, answering the sentence `mark` names
/// when the write fails. A file this call created is removed when the write fails, so a failure
/// leaves nothing behind.
pub(super) fn write_new(output: &Path, bytes: &[u8], mark: &str) -> Result<(), Failure> {
    write_new_with(output, bytes, mark, &write_bytes)
}

/// [`write_new`] with the write itself injected, so a test can prove a failure removes the file the
/// call created.
fn write_new_with(
    output: &Path,
    bytes: &[u8],
    mark: &str,
    write: &dyn Fn(&mut std::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<(), Failure> {
    let mut file = create_new(output, mark)?;
    let written = write_into(&mut file, bytes, mark, write);
    // The handle is closed before anything is removed: a file still open cannot be removed
    // everywhere, and the leftover sentence would then name a file that was removable.
    drop(file);
    written.map_err(|failure| remove_and(&[output], failure))
}

/// Create `output`, which must not already exist, answering the open file. The caller owns the file
/// from here and removes it when the call fails: a call that produces several files removes them
/// all once, so what stayed behind is named once.
///
/// A name taken between the surface's own check and this write is the caller's concurrency, and is
/// answered as the surface answers it rather than as an engine failure: nothing was overwritten, and
/// the caller must hear which name is taken.
pub(super) fn create_new(output: &Path, mark: &str) -> Result<std::fs::File, Failure> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                return Failure::usage(vocabulary().marks.format(
                    "surface_output_taken",
                    &[("path", &output.display().to_string())],
                ));
            }
            write_failure(mark, &error)
        })
}

/// Write `bytes` into a file the call created, answering the sentence `mark` names when the write
/// fails. This never removes the file: the caller's cleanup owns it.
pub(super) fn write_into(
    file: &mut std::fs::File,
    bytes: &[u8],
    mark: &str,
    write: &dyn Fn(&mut std::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<(), Failure> {
    write(file, bytes).map_err(|error| write_failure(mark, &error))
}

/// The write a produced file is made with: `write_all` reports the errors it meets and `sync_all`
/// reports the ones a buffered or delayed write meets on the way out, so a produced file is never
/// reported as written while the device holds only part of it.
pub(super) fn write_bytes(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    file.write_all(bytes).and_then(|()| file.sync_all())
}

/// The refusal a write failure is answered with. The destination was a valid directory when it was
/// checked, so a permission or a read-only filesystem is a condition the engine met while carrying
/// the request out rather than a fault in the request. The sentence is the family's own, and it
/// carries the platform's message: an answer
/// that says only that the engine failed tells the caller nothing they can act on. A name taken
/// between the surface's check and the write is not one of these: [`create_new`] answers it as the
/// surface does.
fn write_failure(mark: &str, error: &std::io::Error) -> Failure {
    Failure::internal(
        vocabulary()
            .marks
            .format(mark, &[("message", &error.to_string())]),
    )
}

/// Remove every file this call created, answering `failure` — or, when a file cannot be removed,
/// the vocabulary's own sentence naming what stayed behind, since "leaves nothing behind" is a
/// promise the answer must not quietly break.
pub(super) fn remove_and(created: &[&Path], failure: Failure) -> Failure {
    let leftovers: Vec<String> = created
        .iter()
        .filter(|path| match std::fs::remove_file(path) {
            Ok(()) => false,
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        })
        .map(|path| path.display().to_string())
        .collect();
    if leftovers.is_empty() {
        failure
    } else {
        Failure::internal(vocabulary().marks.format(
            "write_leftover",
            &[
                ("message", &failure.reason),
                ("files", &leftovers.join(", ")),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::{Destination, execute};
    use crate::testing::scratch;
    use serde_json::json;

    #[test]
    fn a_peek_is_uncharged_and_a_part_edit_charges_its_read_once() {
        // The walk that takes a part into hand is charged and the one that looks is not:
        // the presentation's slide list and a slide's relationships are read with `peek`. A
        // divergence would surface only on a document near the edit-work budget.
        let directory = scratch();
        let input = workbook(directory.path(), "book.xlsx");
        let mut editor = Editor::open(&input, Family::Xlsx).expect("the workbook opens");
        let part = "xl/workbook.xml";
        let units = code_units(&editor.peek(part).expect("the part"));
        assert_eq!(editor.work(), 0, "a peek is not charged");
        editor
            .part_edit(part, |xml| Ok(format!("{xml} ")))
            .expect("a walk");
        assert_eq!(editor.work(), units as u64, "the read is charged once");
    }

    #[test]
    fn javascript_trim_strips_its_own_whitespace() {
        // U+FEFF is ECMAScript whitespace and U+0085 is not, where Rust's own `trim_start`
        // disagrees on both.
        assert_eq!(js_trim_start("\u{feff} text"), "text");
        assert_eq!(js_trim_start("\u{85}text"), "\u{85}text");
        assert_eq!(js_trim("\u{a0} padded \u{3000}"), "padded");
    }

    #[test]
    fn the_moment_and_the_seed_are_the_requests_own_or_neither() {
        let stated = |value: Value| {
            formula_input(&Request {
                operation: "xlsx_edit".to_string(),
                values: json!({ "formula": value })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                destination: Destination {
                    directory: PathBuf::new(),
                    base_name: "book".to_string(),
                },
            })
        };
        let input = stated(json!({
            "moment": { "unix_seconds": 1_700_000_000, "zone_offset_minutes": 180 },
            "seed": 7,
        }))
        .expect("a formula input");
        assert_eq!(
            input.moment,
            Some(crate::Moment {
                unix_seconds: 1_700_000_000,
                zone_offset_minutes: 180,
            })
        );
        assert_eq!(input.seed, Some(7));
        // An absent value and a `null` state neither, as every other optional value does.
        for values in [json!({}), json!({ "formula": null })] {
            let absent = formula_input(&Request {
                operation: "xlsx_edit".to_string(),
                values: values.as_object().cloned().unwrap_or_default(),
                destination: Destination {
                    directory: PathBuf::new(),
                    base_name: "book".to_string(),
                },
            })
            .expect("an absent formula input");
            assert_eq!(absent, crate::FormulaInput::default());
        }
    }

    #[test]
    fn a_malformed_formula_input_is_refused() {
        let request = |value: Value| Request {
            operation: "xlsx_edit".to_string(),
            values: json!({ "formula": value })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            destination: Destination {
                directory: PathBuf::new(),
                base_name: "book".to_string(),
            },
        };
        let failure = formula_input(&request(json!("tomorrow")))
            .expect_err("a string is not a formula input");
        assert!(failure.is_usage());
        assert!(
            failure.reason.starts_with(
                &vocabulary()
                    .marks
                    .format("edit_formula_malformed", &[("reason", "")])
            ),
            "{}",
            failure.reason
        );
        let input = formula_input(&request(json!({
            "moment": { "unix_seconds": 0, "zone_offset_minutes": 0 },
            "seed": 7,
        })))
        .expect("a well-formed formula input");
        assert_eq!(
            input,
            crate::FormulaInput {
                moment: Some(crate::Moment {
                    unix_seconds: 0,
                    zone_offset_minutes: 0,
                }),
                seed: Some(7),
            }
        );
    }

    /// `xlsx_basic` written into `directory` under `name`, answering its path.
    fn workbook(directory: &Path, name: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, crate::test_support::build::xlsx_basic()).expect("a workbook");
        path
    }

    /// A request editing `input`, writing into `directory` as `base`.
    fn request(directory: &Path, input: &Path, base: &str) -> Request {
        Request {
            operation: "xlsx_edit".to_string(),
            values: json!({
                "input": input.to_string_lossy(),
                "edits": [{ "op": "set_cell" }],
            })
            .as_object()
            .cloned()
            .unwrap_or_default(),
            destination: Destination {
                directory: directory.to_path_buf(),
                base_name: base.to_string(),
            },
        }
    }

    #[test]
    fn a_span_includes_or_excludes_its_low_end() {
        let span = Span {
            min: 0.0,
            max: 1.0,
            min_exclusive: true,
        };
        assert!(!in_span(0.0, &span));
        assert!(in_span(1.0, &span));
        assert!(!in_span(1.1, &span));
        assert!(!in_span(f64::NAN, &span));
        assert_eq!(span_bounds(&span), "greater than 0 and at most 1");
        let span = Span {
            min: -2000.0,
            max: 2000.0,
            min_exclusive: false,
        };
        assert_eq!(span_bounds(&span), "between -2000 and 2000");
    }

    #[test]
    fn an_integer_beyond_the_double_range_is_rounded_before_it_is_printed() {
        // JavaScript parses a request's number into a double, so a 64-bit integer
        // reaches the writer already rounded; the crate holds it exactly and must round it itself.
        for (value, printed) in [
            (9_007_199_254_740_993_i64, "9007199254740992"),
            (9_223_372_036_854_775_807, "9223372036854776000"),
        ] {
            assert_eq!(
                number_text(&json!(value).as_number().expect("a number").clone()),
                printed
            );
        }
        assert_eq!(
            number_text(
                &json!(18_446_744_073_709_551_615_u64)
                    .as_number()
                    .expect("a number")
                    .clone()
            ),
            "18446744073709552000"
        );
    }

    #[test]
    fn a_structure_is_its_json_with_every_number_printed_as_javascript_prints_it() {
        // `serde_json` would print `1.0` and `1e21`; JavaScript prints `1` and `1e+21`.
        assert_eq!(json_literal(&json!({ "a": 1.0 })), r#"{"a":1}"#);
        assert_eq!(json_literal(&json!([1e21_f64])), "[1e+21]");
        assert_eq!(
            json_literal(&json!([2.5, "x", true, null])),
            r#"[2.5,"x",true,null]"#
        );
        assert_eq!(
            json_literal(&json!({ "a": 9_007_199_254_740_993_i64 })),
            r#"{"a":9007199254740992}"#
        );
    }

    #[test]
    fn an_interpolated_value_is_the_one_javascript_prints() {
        // A refusal quotes the value as JavaScript interpolates it: an array is its elements joined
        // by commas — a null element is nothing rather than the word `null` — an object is
        // `[object Object]`, a null alone is `null`, and a scalar is its literal.
        assert_eq!(interpolated(Some(&json!("a"))), "a");
        assert_eq!(interpolated(Some(&json!([90]))), "90");
        assert_eq!(interpolated(Some(&json!([90, "a", null]))), "90,a,");
        assert_eq!(interpolated(Some(&json!([[1, 2], 3]))), "1,2,3");
        assert_eq!(interpolated(Some(&Value::Null)), "null");
        assert_eq!(interpolated(Some(&json!({ "x": 1 }))), "[object Object]");
        assert_eq!(interpolated(Some(&json!(90.5))), "90.5");
    }

    #[test]
    fn a_workbook_opens_and_every_part_round_trips_byte_for_byte() {
        let directory = scratch();
        let path = workbook(directory.path(), "book.xlsx");
        let original = read_package(&crate::test_support::build::xlsx_basic()).expect("a workbook");
        let editor = Editor::open(&path, Family::Xlsx).expect("a workbook");
        assert_eq!(editor.input(), path);
        assert!(editor.part_names().contains(&"xl/workbook.xml".to_string()));
        let finished = editor.finish().expect("a written workbook");
        assert_eq!(
            read_package(&finished.bytes).expect("the written workbook"),
            original,
            "every part's content survives the open and finish"
        );
    }

    #[test]
    fn a_part_is_written_only_when_its_text_really_changes() {
        let directory = scratch();
        let path = workbook(directory.path(), "book.xlsx");
        let mut editor = Editor::open(&path, Family::Xlsx).expect("a workbook");
        editor
            .part_edit("xl/workbook.xml", |xml| Ok(str::to_string(xml)))
            .expect("a walk");
        assert!(!editor.changed, "an unchanged part is not written");
        editor
            .part_edit("xl/workbook.xml", |xml| Ok(format!("{xml} ")))
            .expect("a walk");
        assert!(editor.changed, "a changed part is written");
    }

    #[test]
    fn the_work_budget_refuses_past_the_limit() {
        let directory = scratch();
        let path = workbook(directory.path(), "book.xlsx");
        let mut editor = Editor::open(&path, Family::Xlsx).expect("a workbook");
        let limit =
            usize::try_from(vocabulary().limits.edit_work_max_code_units).expect("a 64-bit bound");
        let failure = editor
            .charge(limit.saturating_add(1))
            .expect_err("a refusal");
        assert!(failure.is_usage());
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_walk_is_charged_in_utf16_code_units() {
        // The budget counts a JavaScript string's own length, which is UTF-16 code units:
        // one for `é`, two for a supplementary character. A walk charged in bytes would spend
        // more of the budget on non-ASCII text.
        let directory = scratch();
        let body = "<workbook>é𝄞</workbook>";
        let parts = vec![("xl/workbook.xml".to_string(), body.as_bytes().to_vec())];
        let bytes = crate::writing::package::write_package(&parts).expect("a package");
        let path = directory.path().join("book.xlsx");
        std::fs::write(&path, &bytes).expect("a workbook");
        let mut editor = Editor::open(&path, Family::Xlsx).expect("a workbook");
        assert_eq!(
            editor.read("xl/workbook.xml").expect("a walk").as_deref(),
            Some(body)
        );
        // 10 + 1 + 2 + 11: one code unit for `é`, two for the supplementary character, where the
        // UTF-8 bytes would be 10 + 2 + 4 + 11.
        assert_eq!(editor.work, 24);
    }

    #[test]
    fn a_part_dialect_is_read_in_code_units_and_cached() {
        let directory = scratch();
        let main = vocabulary().namespaces.uri("spreadsheetml", 0);
        let body = format!("<!-- é𝄞 --><workbook xmlns=\"{main}\"><sheets/></workbook>");
        let parts = vec![("xl/workbook.xml".to_string(), body.as_bytes().to_vec())];
        let bytes = crate::writing::package::write_package(&parts).expect("a package");
        let path = directory.path().join("book.xlsx");
        std::fs::write(&path, &bytes).expect("a workbook");
        let mut editor = Editor::open(&path, Family::Xlsx).expect("a workbook");
        let (_, scanned) = crate::names::root_uri_scanned_bytes(body.as_bytes());
        let expected = u64::try_from(code_units_of(&body.as_bytes()[..scanned])).expect("a length");
        assert!(
            expected < u64::try_from(scanned).expect("a length"),
            "the prefix has non-ASCII bytes"
        );
        assert_eq!(
            editor.part_dialect("xl/workbook.xml").expect("a dialect"),
            Dialect::Transitional
        );
        assert_eq!(editor.work, expected);
        assert_eq!(
            editor.part_dialect("xl/workbook.xml").expect("a dialect"),
            Dialect::Transitional
        );
        assert_eq!(editor.work, expected, "a cached dialect is not read again");
    }

    #[test]
    fn the_signature_note_is_added_only_when_the_file_changed() {
        let directory = scratch();
        let mut parts =
            read_package(&crate::test_support::build::xlsx_basic()).expect("a workbook");
        parts.push(("_xmlsignatures/sig1.xml".to_string(), b"<sig/>".to_vec()));
        let signed = crate::writing::package::write_package(&parts).expect("a signed workbook");
        let path = directory.path().join("signed.xlsx");
        std::fs::write(&path, &signed).expect("a signed workbook");

        let editor = Editor::open(&path, Family::Xlsx).expect("a signed workbook");
        let finished = editor.finish().expect("a written workbook");
        assert!(
            finished.notes.is_empty(),
            "an unchanged file keeps its signature"
        );

        let mut editor = Editor::open(&path, Family::Xlsx).expect("a signed workbook");
        editor
            .part_edit("xl/workbook.xml", |xml| Ok(format!("{xml} ")))
            .expect("a walk");
        let finished = editor.finish().expect("a written workbook");
        assert_eq!(
            finished.notes,
            vec![vocabulary().marks.get("edit_signature_note").to_string()]
        );
    }

    #[test]
    fn a_write_that_fails_partway_removes_the_file_it_created() {
        let directory = scratch();
        let output = directory.path().join("out.xlsx");
        let failure = write_new_with(
            &output,
            &b"bytes"[..],
            EDIT_WRITE_FAILED,
            &|_file, _bytes| Err(std::io::Error::other("injected write error")),
        )
        .expect_err("a failed write");
        assert!(!failure.is_usage());
        assert!(!output.exists(), "a failed write leaves nothing behind");
    }

    #[test]
    fn a_refused_edit_leaves_no_output() {
        let directory = scratch();
        let input = workbook(directory.path(), "book.xlsx");
        let outcome = execute(&request(directory.path(), &input, "out"));
        let failure = outcome.failure.expect("a failure");
        assert!(
            failure.is_usage(),
            "the edit names no sheet, so the refusal is the caller's to fix"
        );
        assert!(!directory.path().join("out.xlsx").exists());
    }

    #[test]
    fn a_taken_destination_name_is_refused_before_anything_is_written() {
        let directory = scratch();
        let input = workbook(directory.path(), "book.xlsx");
        let output = directory.path().join("out.xlsx");
        std::fs::write(&output, b"keep").expect("a taken name");
        let failure = execute(&request(directory.path(), &input, "out"))
            .failure
            .expect("a failure");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(failure.reason.contains("already holds"), "{failure:?}");
        assert_eq!(
            std::fs::read(&output).expect("the taken file"),
            b"keep",
            "a refused call does not touch the file it found"
        );
    }

    #[test]
    fn a_name_taken_between_the_check_and_the_write_is_the_callers_own_refusal() {
        // The surface refuses a taken name before any work. A name taken after that check is the
        // caller's own concurrency, and the write answers it as the surface does rather than as an
        // engine failure: nothing was overwritten, and the caller must hear which name is taken.
        let directory = scratch();
        let output = directory.path().join("out.docx");
        std::fs::write(&output, b"keep").expect("a taken name");
        let failure = create_new(&output, "create_write_failed").expect_err("a taken name");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(failure.reason.contains("already holds"), "{failure:?}");
        assert_eq!(
            std::fs::read(&output).expect("the taken file"),
            b"keep",
            "the refused write does not touch the file it found"
        );
    }
    #[test]
    fn an_xlsm_copy_keeps_its_extension_and_a_bin_copy_gets_xlsx() {
        for (name, expected) in [("sheet.xlsm", "out.xlsm"), ("sheet.bin", "out.xlsx")] {
            let directory = scratch();
            let input = workbook(directory.path(), name);
            std::fs::write(directory.path().join(expected), b"taken").expect("a taken name");
            let failure = execute(&request(directory.path(), &input, "out"))
                .failure
                .expect("a failure");
            assert!(failure.is_usage(), "{failure:?}");
            assert!(
                failure.reason.contains(expected),
                "a {name} copy is written as {expected}: {failure:?}"
            );
        }
    }
}
