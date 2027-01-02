//! Reading a workbook cell and the shared strings its text may reference, shared by the chart,
//! pivot and filter arms so all three read a cell the same way.

use super::super::Editor;
use super::super::xml;
use crate::operation::Failure;
use crate::package::family::{REL_SHARED_STRINGS, SHARED_STRINGS_PART, WORKBOOK_RELS_PART};
use crate::support::{one_line, unescaped_x_string};

/// The cell text the reading prints: XML markup and `_xHHHH_` escape undone, trimmed before the
/// escape, then folded to one line.
fn cell_text(body: &str) -> String {
    one_line(unescaped_x_string(xml::element_xml_text(body).trim()).into_owned())
}

/// A numeric cell's text: trimmed before its `_xHHHH_` escape is undone, as the reading reads it.
fn numeric_text(body: &str) -> String {
    let decoded = xml::element_xml_text(body);
    unescaped_x_string(decoded.trim()).into_owned()
}

/// One cell's scalar value, before a consumer maps it to its own model.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Scalar {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

/// The shared strings part's texts, each its runs' concatenation.
pub(super) fn shared_strings(editor: &mut Editor, part: &str) -> Result<Vec<String>, Failure> {
    let Some(text) = editor.read(part)? else {
        return Ok(Vec::new());
    };
    let root_prefix = xml::root_prefix(&text);
    let elements = xml::scoped_named_elements(
        &text,
        "si",
        "spreadsheetml",
        &root_prefix,
        &xml::ScopeChain::default(),
    )
    .map_err(|_| super::part_too_deep(part))?;
    Ok(elements
        .into_iter()
        .map(|element| {
            decoded(&run_text(
                &text[element.start..element.end],
                "si",
                &element.scope,
                &root_prefix,
            ))
        })
        .collect())
}

/// The workbook's shared strings, resolved through its relationships.
pub(super) fn workbook_shared_strings(editor: &mut Editor) -> Result<Vec<String>, Failure> {
    let rels = editor.read(WORKBOOK_RELS_PART)?.unwrap_or_default();
    let part = super::workbook_related_target(&rels, REL_SHARED_STRINGS, SHARED_STRINGS_PART);
    shared_strings(editor, &part)
}

/// Read a cell element's scalar value, resolving its text under the cell namespace and the part's
/// root prefix.
pub(super) fn scalar(
    cell_xml: &str,
    shared: &[String],
    outer: &xml::ScopeChain,
    root_prefix: &str,
) -> Result<Scalar, xml::TooDeep> {
    let open = xml::open_of_local(cell_xml, "c");
    let kind = xml::attribute_value(open, "t")
        .map(|raw| xml::decoded_x_string(raw).into_owned())
        .unwrap_or_default();
    let value = xml::first_main_element_in(cell_xml, "v", outer, root_prefix)?;
    let body = value.map(|element| {
        xml::element_parts_local(&element.text, "v")
            .map(|parts| parts.body)
            .unwrap_or_default()
    });
    // The reading's order for a cell's value: its XML markup undone, trimmed, then its `_xHHHH_`
    // escape, folded to one line.
    let text = |body: Option<&str>| {
        body.map(cell_text)
            .filter(|text| !text.is_empty())
            .map_or(Scalar::Empty, Scalar::Text)
    };
    match kind.as_str() {
        "s" => {
            let Some(index) = body
                .as_deref()
                .and_then(|body| xml::element_xml_text(body).trim().parse::<usize>().ok())
            else {
                return Ok(Scalar::Empty);
            };
            return Ok(shared.get(index).cloned().map_or(Scalar::Empty, |text| {
                if text.is_empty() {
                    Scalar::Empty
                } else {
                    Scalar::Text(text)
                }
            }));
        }
        "b" => {
            return Ok(body.as_deref().map_or(Scalar::Empty, |body| {
                let value = cell_text(body);
                match value.to_ascii_lowercase().as_str() {
                    "1" | "true" => Scalar::Bool(true),
                    "0" | "false" => Scalar::Bool(false),
                    _ => Scalar::Empty,
                }
            }));
        }
        "e" => {
            return Ok(match text(body.as_deref()) {
                Scalar::Text(text) => Scalar::Error(text),
                _ => Scalar::Empty,
            });
        }
        "str" | "d" => return Ok(text(body.as_deref())),
        "inlineStr" => {
            let Some(is) = xml::first_main_element_in(cell_xml, "is", outer, root_prefix)? else {
                return Ok(Scalar::Empty);
            };
            let cell_scope = outer.push(xml::namespace_layer(open));
            let value = decoded(&run_text(&is.text, "is", &cell_scope, root_prefix));
            return Ok(if value.is_empty() {
                Scalar::Empty
            } else {
                Scalar::Text(value)
            });
        }
        _ => {}
    }
    let Some(body) = body else {
        return Ok(Scalar::Empty);
    };
    let raw = numeric_text(&body);
    Ok(match raw.parse::<f64>() {
        Ok(number) if number.is_finite() => Scalar::Number(number),
        _ if raw.is_empty() => Scalar::Empty,
        _ => Scalar::Text(one_line(raw)),
    })
}

/// `text` folded to one line as the reader shows a cell. The XML and `ST_Xstring` layers are
/// already undone by [`xml::element_text`] and [`xml::decoded_x_string`].
fn decoded(text: &str) -> String {
    one_line(text.to_owned())
}

/// The text of `element`'s `<t>` runs in the spreadsheetml namespace, skipping phonetic `<rPh>`
/// runs. The walk stops silently at the vocabulary's element-depth bound.
pub(super) fn run_text(
    element: &str,
    local: &str,
    outer: &xml::ScopeChain,
    root_prefix: &str,
) -> String {
    let Some(edges) = xml::element_edges_local(element, local) else {
        return String::new();
    };
    if edges.self_closing {
        return String::new();
    }
    let Some(close) = edges.close else {
        return String::new();
    };
    let mut text = String::new();
    let scope = outer.push(xml::namespace_layer(edges.open));
    collect_run_text(
        &element[edges.body_start..close],
        &scope,
        root_prefix,
        &mut text,
    );
    text
}

/// Walk `body` once, appending the text of every `<t>` run its matching `<r>` runs enclose. The walk
/// stops silently at the vocabulary's element-depth bound.
fn collect_run_text(body: &str, outer: &xml::ScopeChain, root_prefix: &str, out: &mut String) {
    let Ok(mut walk) = xml::ScopeWalk::of_chain(outer) else {
        return;
    };
    let mut ignored = 0usize;
    let mut skip_until = 0usize;
    for token in xml::tag_token_iter(body) {
        if token.start < skip_until {
            continue;
        }
        if matches!(token.kind, xml::TagKind::Close) {
            walk.leave();
            ignored = ignored.saturating_sub(1);
            continue;
        }
        let tag = &body[token.start..token.end];
        if ignored > 0 {
            if matches!(token.kind, xml::TagKind::Open) {
                if walk.enter(Vec::new()).is_err() {
                    return;
                }
                ignored += 1;
            } else if walk.check_depth().is_err() {
                return;
            }
            continue;
        }
        let empty = matches!(token.kind, xml::TagKind::Empty);
        if walk.enter(xml::namespace_layer(tag)).is_err() {
            return;
        }
        let local = xml::local_of(token.name);
        let matching = walk.matches(token.name, "spreadsheetml", root_prefix);
        if matching && local == "t" {
            let Some(end) = xml::element_end_from_open(body, &token) else {
                walk.leave();
                continue;
            };
            skip_until = end;
            if !empty
                && let Some(edges) = xml::element_edges_local(&body[token.start..end], local)
                && let Some(close) = edges.close
            {
                out.push_str(&xml::element_text(
                    &body[token.start + edges.body_start..token.start + close],
                ));
            }
            walk.leave();
            continue;
        }
        if empty {
            walk.leave();
        } else if !(matching && local == "r") {
            ignored += 1;
        }
    }
}
