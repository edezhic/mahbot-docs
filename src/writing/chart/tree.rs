//! A byte-span tree over one chart part, so an edit replaces exactly what its operation names and
//! carries every other byte through untouched.

use std::collections::HashMap;

use super::super::xml;
use crate::names::uri_in_namespace;
use crate::operation::Failure;
use crate::support::too_deep_note;
use crate::vocabulary::vocabulary;

/// One element of a parsed part, with the offsets its open tag, body and close tag occupy in the
/// part's text and the namespace URI its name resolves to.
pub(super) struct Element<'a> {
    pub(super) name: &'a str,
    namespace: Option<String>,
    pub(super) start: usize,
    pub(super) open_end: usize,
    pub(super) body_end: usize,
    pub(super) end: usize,
    pub(super) self_closing: bool,
    pub(super) children: Vec<Element<'a>>,
}

impl<'a> Element<'a> {
    pub(super) fn local(&self) -> &'a str {
        xml::local_of(self.name)
    }

    pub(super) fn namespace_uri(&self) -> Option<&str> {
        self.namespace.as_deref()
    }

    /// Whether the element is in the chart or chartEx namespace.
    pub(super) fn in_chart_namespace(&self) -> bool {
        self.namespace
            .as_deref()
            .is_some_and(|uri| uri_in_namespace(uri, "c") || uri_in_namespace(uri, "cx"))
    }

    pub(super) fn matches(&self, local: &str) -> bool {
        self.local() == local && self.in_chart_namespace()
    }

    pub(super) fn attr(&self, xml_text: &str, name: &str) -> Option<String> {
        let tag = &xml_text[self.start..self.open_end];
        xml::attribute_value(tag, name).map(xml::xml_unescape)
    }

    pub(super) fn child(&self, local: &str) -> Option<&Element<'a>> {
        self.children.iter().find(|child| child.matches(local))
    }

    pub(super) fn children_named<'b>(
        &'b self,
        local: &'b str,
    ) -> impl Iterator<Item = &'b Element<'a>> {
        self.children
            .iter()
            .filter(move |child| child.matches(local))
    }

    /// The text one leaf or subtree states, entities unescaped, trimmed at the ends.
    pub(super) fn text(&self, xml_text: &str) -> String {
        let mut out = String::new();
        self.text_into(xml_text, &mut out);
        xml::xml_unescape(out.trim())
    }

    fn text_into(&self, xml_text: &str, out: &mut String) {
        if self.children.is_empty() {
            if !self.self_closing {
                out.push_str(&xml_text[self.open_end..self.body_end]);
            }
            return;
        }
        let mut cursor = self.open_end;
        for child in &self.children {
            out.push_str(&xml_text[cursor..child.start]);
            child.text_into(xml_text, out);
            cursor = child.end;
        }
        out.push_str(&xml_text[cursor..self.body_end]);
    }

    /// The given element's replacement edit.
    pub(super) fn replace(&self, text: String) -> Edit {
        Edit {
            start: self.start,
            end: self.end,
            text,
        }
    }

    /// The edit removing this element.
    pub(super) fn remove(&self) -> Edit {
        Edit {
            start: self.start,
            end: self.end,
            text: String::new(),
        }
    }
}

/// One replacement of a byte span in a part.
pub(super) struct Edit {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
}

/// Apply non-overlapping edits to `xml_text`, from the last span to the first so earlier offsets
/// stay valid. An edit whose span overlaps an applied one is skipped rather than corrupting the
/// tree.
pub(super) fn apply(xml_text: &str, edits: Vec<Edit>) -> String {
    let mut merged: Vec<Edit> = Vec::with_capacity(edits.len());
    for edit in edits {
        if edit.start == edit.end
            && let Some(last) = merged.last_mut()
            && last.start == last.end
            && last.start == edit.start
        {
            last.text.push_str(&edit.text);
        } else {
            merged.push(edit);
        }
    }
    let mut edits = merged;
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.start));
    let mut out = xml_text.to_string();
    let mut floor = xml_text.len();
    for edit in edits {
        if edit.end > floor || edit.start > edit.end || edit.end > xml_text.len() {
            continue;
        }
        out.replace_range(edit.start..edit.end, &edit.text);
        floor = edit.start;
    }
    out
}

fn namespace_of(
    layer: &[(String, String)],
    bindings: &HashMap<String, String>,
    name: &str,
) -> Option<String> {
    let prefix = name.split_once(':').map_or("", |(prefix, _)| prefix);
    layer
        .iter()
        .rev()
        .find(|(bound, _)| bound == prefix)
        .map(|(_, uri)| uri.clone())
        .or_else(|| bindings.get(prefix).cloned())
}

fn enter_bindings(
    bindings: &mut HashMap<String, String>,
    layer: &[(String, String)],
) -> Vec<(String, Option<String>)> {
    let mut previous = Vec::with_capacity(layer.len());
    for (prefix, uri) in layer {
        let old = bindings.insert(prefix.clone(), uri.clone());
        previous.push((prefix.clone(), old));
    }
    previous
}

fn leave_bindings(bindings: &mut HashMap<String, String>, previous: Vec<(String, Option<String>)>) {
    for (prefix, old) in previous.into_iter().rev() {
        match old {
            Some(uri) => {
                bindings.insert(prefix, uri);
            }
            None => {
                bindings.remove(&prefix);
            }
        }
    }
}

/// Parse one chart part into its element tree. The walk is bounded by the vocabulary's element
/// depth and charges nothing of its own: the caller charged the part's read.
pub(super) fn parse<'a>(xml_text: &'a str, part: &str) -> Result<Element<'a>, Failure> {
    let max_depth = vocabulary().limits.xml_element_depth_max;
    let mut stack: Vec<Element<'a>> = Vec::new();
    let mut bindings: HashMap<String, String> = HashMap::new();
    let mut saved: Vec<Vec<(String, Option<String>)>> = Vec::new();
    let mut root: Option<Element<'a>> = None;
    for token in xml::tag_token_iter(xml_text) {
        let tag = &xml_text[token.start..token.end];
        let layer = xml::namespace_layer(tag);
        match token.kind {
            xml::TagKind::Open => {
                if stack.len() >= max_depth {
                    return Err(Failure::internal(too_deep_note(part)));
                }
                let namespace = namespace_of(&layer, &bindings, token.name);
                stack.push(Element {
                    name: token.name,
                    namespace,
                    start: token.start,
                    open_end: token.end,
                    body_end: token.end,
                    end: token.end,
                    self_closing: false,
                    children: Vec::new(),
                });
                saved.push(enter_bindings(&mut bindings, &layer));
            }
            xml::TagKind::Empty => {
                let namespace = namespace_of(&layer, &bindings, token.name);
                let node = Element {
                    name: token.name,
                    namespace,
                    start: token.start,
                    open_end: token.end,
                    body_end: token.end,
                    end: token.end,
                    self_closing: true,
                    children: Vec::new(),
                };
                attach(&mut stack, &mut root, node);
            }
            xml::TagKind::Close => {
                let closing = xml::local_of(token.name);
                let closing_namespace = namespace_of(&layer, &bindings, token.name);
                let Some(position) = stack.iter().rposition(|node| {
                    node.local() == closing && node.namespace == closing_namespace
                }) else {
                    continue;
                };
                while stack.len() > position + 1 {
                    let mut unclosed = stack.pop().expect("a node above the matched one");
                    if let Some(previous) = saved.pop() {
                        leave_bindings(&mut bindings, previous);
                    }
                    unclosed.body_end = token.start.min(xml_text.len());
                    unclosed.end = unclosed.body_end;
                    attach(&mut stack, &mut root, unclosed);
                }
                let mut node = stack.pop().expect("the matched node");
                if let Some(previous) = saved.pop() {
                    leave_bindings(&mut bindings, previous);
                }
                node.body_end = token.start;
                node.end = token.end;
                attach(&mut stack, &mut root, node);
            }
        }
    }
    while let Some(mut unclosed) = stack.pop() {
        unclosed.body_end = xml_text.len();
        unclosed.end = xml_text.len();
        attach(&mut stack, &mut root, unclosed);
    }
    root.ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_chart_unreadable", &[("part", part)]),
        )
    })
}

fn attach<'a>(stack: &mut Vec<Element<'a>>, root: &mut Option<Element<'a>>, node: Element<'a>) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    }
}
