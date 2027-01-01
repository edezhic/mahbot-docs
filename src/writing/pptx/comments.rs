//! Presentation comment edits: the legacy and 2018 encodings, the author registries and slide
//! upgrade.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use quick_xml::events::{BytesStart, Event};
use regex::Regex;
use serde_json::Value;

use super::super::comments::{self, UsedIds, guid, remove_relationships};
use super::super::opc;
use super::super::positive_integer;
use super::super::{Dialect, Editor, in_span, js_number, js_round, span_bounds, stringified};
use super::{addressed_slide, slide_parts, slide_size};
use crate::names::Scopes;
use crate::operation::Failure;
use crate::package::family::{
    PPT_BASE, PPTX_COMMENT_AUTHORS_CONTENT_TYPE, PPTX_COMMENT_AUTHORS_PART,
    PPTX_COMMENT_AUTHORS_REL_TYPE, PPTX_LEGACY_COMMENTS_CONTENT_TYPE, PPTX_LEGACY_COMMENTS_PREFIX,
    PPTX_MODERN_AUTHORS_CONTENT_TYPE, PPTX_MODERN_AUTHORS_PART, PPTX_MODERN_AUTHORS_REL_TYPE,
    PPTX_MODERN_COMMENTS_CONTENT_TYPE, PPTX_MODERN_COMMENTS_PREFIX, PPTX_MODERN_COMMENTS_REL_TYPE,
    PRESENTATION, REL_AUTHORS, REL_COMMENT_AUTHORS, REL_COMMENTS,
};
use crate::package::rels::Relationship;
use crate::support::{
    Step, any_prefix, append_entity, attr, next_free_number, part_directory, reader_position,
    rels_part_for, resolve_part, step, tag_start, value,
};
use crate::vocabulary::{slide_position_fraction, vocabulary};
use crate::writing::xml;

const P188_NS: &str = "http://schemas.microsoft.com/office/powerpoint/2018/8/main";

fn p_ns() -> &'static str {
    vocabulary().namespaces.uri("p", 0)
}

fn a_ns() -> &'static str {
    vocabulary().namespaces.uri("a", 0)
}

static A_T_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    let name = any_prefix("t");
    Regex::new(&format!("<{name}\\b[^>]*>([\\s\\S]*?)</{name}\\s*>"))
        .expect("an a:t run must be a pattern")
});
static STRIP_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^>]*>").expect("a tag must be a pattern"));

#[derive(Clone, Default)]
struct LegacyAuthor {
    id: String,
    name: String,
    initials: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    children: String,
}
type LegacyAuthors = comments::Rooted<LegacyAuthor>;
#[derive(Clone, Default)]
struct ModernAuthor {
    id: String,
    name: String,
    initials: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    children: String,
}

type ModernAuthors = comments::Rooted<ModernAuthor>;

#[derive(Clone, Default)]
struct LegacyEntry {
    author_id: Option<String>,
    idx: Option<String>,
    date: Option<String>,
    pos: Option<(String, String)>,
    text: String,
    text_inner: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    extra_children: String,
}

type LegacyPart = comments::Rooted<LegacyEntry>;

#[derive(Clone, Default)]
struct ModernEntry {
    author_id: Option<String>,
    idx: Option<String>,
    date: Option<String>,
    pos: Option<(String, String)>,
    tx_body: String,
    tx_body_generated: bool,
    text: String,
    parent: Option<usize>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    extra_children: String,
}

type ModernPart = comments::Rooted<ModernEntry>;

#[derive(Clone)]
enum CommentsPart {
    Legacy {
        rel_id: Option<String>,
        part: String,
        entries: LegacyPart,
        readable: bool,
    },
    Modern {
        rel_id: Option<String>,
        part: String,
        comments: ModernPart,
        readable: bool,
    },
}

impl CommentsPart {
    fn part(&self) -> &str {
        match self {
            Self::Legacy { part, .. } | Self::Modern { part, .. } => part,
        }
    }

    fn rel_id(&self) -> Option<&str> {
        match self {
            Self::Legacy { rel_id, .. } | Self::Modern { rel_id, .. } => rel_id.as_deref(),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Legacy { entries, .. } => entries.is_empty(),
            Self::Modern { comments, .. } => comments.is_empty(),
        }
    }

    fn is_readable(&self) -> bool {
        match self {
            Self::Legacy { readable, .. } | Self::Modern { readable, .. } => *readable,
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool states whether one author registry or comment part is readable or changed"
)]
struct SlideState {
    slide_part: String,
    parts: Vec<CommentsPart>,
    legacy_authors_part: Option<String>,
    legacy_authors: LegacyAuthors,
    legacy_authors_readable: bool,
    legacy_authors_dirty: bool,
    modern_authors_part: Option<String>,
    modern_authors: ModernAuthors,
    modern_authors_readable: bool,
    modern_authors_dirty: bool,
}

#[derive(Clone)]
enum Addressable {
    Legacy { part: usize, entry: usize },
    Modern { part: usize, index: usize },
}

fn extract_text(body: &str) -> String {
    let mut out = String::new();
    for captures in A_T_TEXT.captures_iter(body) {
        if let Some(text) = captures.get(1) {
            out.push_str(&xml::xml_unescape(text.as_str()));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let stripped = STRIP_TAGS.replace_all(body, "");
    xml::xml_unescape(&stripped)
}

fn modern_txbody_with(text: &str, p188_prefix: &str, a_prefix: &str) -> String {
    format!(
        "<{p188_prefix}txBody><{a_prefix}p><{a_prefix}r><{a_prefix}t>{}</{a_prefix}t></{a_prefix}r></{a_prefix}p></{p188_prefix}txBody>",
        xml::xml_escape(text)
    )
}

fn modern_txbody(text: &str) -> String {
    modern_txbody_with(text, "p188:", "a:")
}

/// Insert `paragraph` before the close of `tx_body`'s root element, found from the parsed events
/// so whitespace in the close tag and nested elements do not misplace it. A self-closing root is
/// opened. `None` when `tx_body` has no readable root element.
fn insert_before_root_close(tx_body: &str, paragraph: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_reader(tx_body.as_bytes());
    let mut buffer = Vec::new();
    let mut previous = 0usize;
    let mut depth = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) | Step::Cut => return None,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(tx_body, previous, end_pos);
        match &event {
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::Empty(start) if depth == 0 => {
                let open = tx_body.get(start_pos..end_pos)?;
                return Some(format!(
                    "{}{}{}</{}>{}",
                    tx_body.get(..start_pos)?,
                    xml::open_to_paired(open),
                    paragraph,
                    start.name().as_ref(),
                    tx_body.get(end_pos..)?
                ));
            }
            Event::End(_) if depth == 1 => {
                let mut out = tx_body.to_string();
                out.insert_str(start_pos, paragraph);
                return Some(out);
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Eof => return None,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
}

fn entry_txbody(entry: &ModernEntry, p188_prefix: &str, a_prefix: &str) -> String {
    if entry.tx_body_generated {
        modern_txbody_with(&entry.text, p188_prefix, a_prefix)
    } else {
        entry.tx_body.clone()
    }
}

fn tx_body_prefix_for(tx_body: &str, uri: &str, fallback: &str) -> (String, bool) {
    let mut reader = quick_xml::Reader::from_str(tx_body);
    let Ok(Event::Start(start) | Event::Empty(start)) = reader.read_event() else {
        return (fallback.to_string(), false);
    };
    let fallback_name = fallback.strip_suffix(':').unwrap_or(fallback);
    let mut found: Option<String> = None;
    let mut fallback_shadowed = false;
    for attribute in start.attributes().with_checks(false).flatten() {
        let key = attribute.key.as_ref();
        let Some(prefix) = key.strip_prefix("xmlns:") else {
            continue;
        };
        if value(&attribute).as_deref() == Some(uri) {
            found.get_or_insert_with(|| format!("{prefix}:"));
        } else if prefix == fallback_name {
            fallback_shadowed = true;
        }
    }
    match found {
        Some(prefix) => (prefix, false),
        None => (fallback.to_string(), fallback_shadowed),
    }
}

fn pos_of(scopes: &Scopes, start: &BytesStart<'_>) -> (String, String) {
    (
        attr(scopes, start, "x").unwrap_or_else(|| "0".to_string()),
        attr(scopes, start, "y").unwrap_or_else(|| "0".to_string()),
    )
}

fn modern_namespaces(scopes: &Scopes, name: &str, root_ns: Option<&str>) -> (bool, bool) {
    let ns = scopes.namespace_uri(name);
    let ns_ok = ns == root_ns || ns == Some(P188_NS);
    let text_ok = ns == Some(p_ns()) || (root_ns != Some(P188_NS) && ns == root_ns);
    (ns_ok, text_ok)
}

#[expect(
    clippy::too_many_lines,
    reason = "the single pass over a modern comments part reads plainly as it stands"
)]
fn parse_modern_part_checked(xml_text: &str) -> Option<ModernPart> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut entries: Vec<ModernEntry> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut open_depths: Vec<usize> = Vec::new();
    let mut tx_bodies: Vec<Option<(usize, usize)>> = Vec::new();
    let mut previous = 0usize;
    let mut kind_seen = false;
    let mut legacy_texts: Vec<String> = Vec::new();
    let mut legacy_capture: Option<usize> = None;
    let mut legacy_depth = 0usize;
    let mut legacy_text = String::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut unknown_owner: Option<(usize, usize)> = None;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) => return None,
            Step::Cut => break,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(xml_text, previous, end_pos);
        if scopes.advance(&event).is_err() {
            return None;
        }
        match &event {
            Event::Start(start) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let name = start.local_name();
                let local = name.as_ref();
                let qname = start.name();
                let (ns_ok, text_ok) =
                    modern_namespaces(&scopes, qname.as_ref(), root_ns.as_deref());
                if parent_depth == 0 {
                    if local == "cmLst" {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                        kind_seen = true;
                    }
                } else if !unknown.is_empty() {
                    unknown.push(local.to_string());
                } else if parent_depth == 1 && kind_seen && ns_ok && local == "cm" {
                    let author_id =
                        attr(&scopes, start, "authorId").filter(|value| !value.is_empty());
                    let idx = attr(&scopes, start, "idx");
                    let date = attr(&scopes, start, "dt").filter(|value| !value.is_empty());
                    entries.push(ModernEntry {
                        author_id,
                        idx,
                        date,
                        pos: None,
                        tx_body: modern_txbody(""),
                        tx_body_generated: true,
                        text: String::new(),
                        parent: None,
                        extra_attrs: comments::extra_attributes(
                            &scopes,
                            start,
                            &["authorId", "idx", "dt"],
                            None,
                        ),
                        extra_children: String::new(),
                    });
                    legacy_texts.push(String::new());
                    open.push(entries.len() - 1);
                    open_depths.push(depth);
                    unknown_owner = None;
                } else if let Some(&entry_depth) = open_depths.last() {
                    let entry = open.last().copied().unwrap_or_default();
                    if ns_ok && local == "reply" && parent_depth > entry_depth {
                        let parent = open.last().copied();
                        let author_id =
                            attr(&scopes, start, "authorId").filter(|value| !value.is_empty());
                        let date = attr(&scopes, start, "dt").filter(|value| !value.is_empty());
                        entries.push(ModernEntry {
                            author_id,
                            idx: None,
                            date,
                            pos: None,
                            tx_body: modern_txbody(""),
                            tx_body_generated: true,
                            text: String::new(),
                            parent,
                            extra_attrs: comments::extra_attributes(
                                &scopes,
                                start,
                                &["authorId", "dt"],
                                None,
                            ),
                            extra_children: String::new(),
                        });
                        legacy_texts.push(String::new());
                        open.push(entries.len() - 1);
                        open_depths.push(depth);
                        unknown_owner = None;
                    } else if parent_depth == entry_depth {
                        match local {
                            "txBody" if ns_ok => {
                                tx_bodies.push(open.last().map(|&entry| (entry, start_pos)));
                            }
                            "pos" if ns_ok => {
                                if let Some(target) = entries.get_mut(entry)
                                    && target.parent.is_none()
                                    && target.pos.is_none()
                                {
                                    target.pos = Some(pos_of(&scopes, start));
                                }
                            }
                            "text" if text_ok => {
                                legacy_capture = Some(entry);
                                legacy_depth = depth;
                                legacy_text.clear();
                            }
                            "replyLst" if ns_ok => {}
                            _ if unknown.is_empty() => {
                                unknown_owner = Some((entry, start_pos));
                                unknown.push(local.to_string());
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::Empty(start) => {
                let parent_depth = depth;
                let name = start.local_name();
                let local = name.as_ref();
                let qname = start.name();
                let (ns_ok, text_ok) =
                    modern_namespaces(&scopes, qname.as_ref(), root_ns.as_deref());
                if parent_depth == 0 {
                    if local == "cmLst" {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                        kind_seen = true;
                    }
                } else if unknown.is_empty()
                    && let Some(&entry_depth) = open_depths.last()
                    && parent_depth == entry_depth
                {
                    let entry = open.last().copied().unwrap_or_default();
                    match local {
                        "txBody" if ns_ok => {
                            if let Some(target) = entries.get_mut(entry)
                                && let Some(raw) = xml_text.get(start_pos..end_pos)
                            {
                                target.tx_body = raw.to_string();
                                target.tx_body_generated = false;
                                target.text = extract_text(&target.tx_body);
                            }
                        }
                        "pos" if ns_ok => {
                            if let Some(target) = entries.get_mut(entry)
                                && target.parent.is_none()
                                && target.pos.is_none()
                            {
                                target.pos = Some(pos_of(&scopes, start));
                            }
                        }
                        "text" if text_ok => {}
                        "replyLst" if ns_ok => {}
                        _ => {
                            if let Some(target) = entries.get_mut(entry) {
                                target
                                    .extra_children
                                    .push_str(&xml_text[start_pos..end_pos]);
                            }
                        }
                    }
                }
            }
            Event::Text(text) => {
                if legacy_capture.is_some() {
                    legacy_text.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                if legacy_capture.is_some() {
                    append_entity(&mut legacy_text, reference);
                }
            }
            Event::End(end) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                let name = end.local_name();
                let local = name.as_ref();
                if !unknown.is_empty() && unknown.last().is_some_and(|held| held == local) {
                    unknown.pop();
                    if unknown.is_empty()
                        && let Some((entry, start)) = unknown_owner.take()
                        && let Some(target) = entries.get_mut(entry)
                    {
                        target.extra_children.push_str(&xml_text[start..end_pos]);
                    }
                } else if let Some(&entry_depth) = open_depths.last() {
                    if local == "txBody" && closing_depth == entry_depth.saturating_add(1) {
                        if let Some(Some((entry, start))) = tx_bodies.pop() {
                            let tx_body =
                                xml_text.get(start..end_pos).unwrap_or_default().to_string();
                            if let Some(target) = entries.get_mut(entry) {
                                target.text = extract_text(&tx_body);
                                target.tx_body = tx_body;
                                target.tx_body_generated = false;
                            }
                        }
                    } else if local == "text"
                        && closing_depth == legacy_depth
                        && legacy_capture.is_some()
                    {
                        if let Some(entry) = legacy_capture.take() {
                            if let Some(held) = legacy_texts.get_mut(entry) {
                                held.push_str(&legacy_text);
                            }
                            legacy_text.clear();
                        }
                    } else if (local == "cm" || local == "reply") && closing_depth == entry_depth {
                        open.pop();
                        open_depths.pop();
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    if !kind_seen {
        return None;
    }
    let mut root = comments::PartRoot::capture(xml_text, "cmLst", P188_NS, &["cm"])?;
    let has_legacy = legacy_texts.iter().any(|text| !text.is_empty());
    let (p188_prefix, a_prefix) = if has_legacy {
        (root.prefix(P188_NS, "p188"), root.prefix(a_ns(), "a"))
    } else {
        (String::new(), String::new())
    };
    for (index, entry) in entries.iter_mut().enumerate() {
        let Some(legacy) = legacy_texts.get(index).filter(|text| !text.is_empty()) else {
            continue;
        };
        if entry.text.is_empty() {
            entry.text.clone_from(legacy);
        } else {
            entry.text.push_str(legacy);
        }
        entry.tx_body = if entry.tx_body_generated {
            modern_txbody_with(&entry.text, &p188_prefix, &a_prefix)
        } else {
            let (paragraph_prefix, shadowed) =
                tx_body_prefix_for(&entry.tx_body, a_ns(), &a_prefix);
            let declaration = if shadowed {
                let name = paragraph_prefix
                    .strip_suffix(':')
                    .unwrap_or(&paragraph_prefix);
                format!(" xmlns:{name}=\"{}\"", a_ns())
            } else {
                String::new()
            };
            let paragraph = format!(
                "<{paragraph_prefix}p{declaration}><{paragraph_prefix}r><{paragraph_prefix}t>{}</{paragraph_prefix}t></{paragraph_prefix}r></{paragraph_prefix}p>",
                xml::xml_escape(legacy)
            );
            insert_before_root_close(&entry.tx_body, &paragraph)
                .unwrap_or_else(|| modern_txbody_with(&entry.text, &p188_prefix, &a_prefix))
        };
        entry.tx_body_generated = false;
    }
    Some(ModernPart { root, entries })
}

#[cfg(test)]
fn parse_modern_part(xml_text: &str) -> ModernPart {
    parse_modern_part_checked(xml_text).unwrap_or_default()
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over a legacy comments part captures its entries and unknown children"
)]
fn parse_legacy_part_checked(xml_text: &str) -> Option<LegacyPart> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut entries: Vec<LegacyEntry> = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    let mut in_text = false;
    let mut text_depth = 0usize;
    let mut text_start = 0usize;
    let mut kind_seen = false;
    let mut unknown: Vec<String> = Vec::new();
    let mut unknown_owner: Option<(usize, usize)> = None;
    let mut previous = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) => return None,
            Step::Cut => break,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(xml_text, previous, end_pos);
        if scopes.advance(&event).is_err() {
            return None;
        }
        match &event {
            Event::Start(start) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let name = start.local_name();
                let local = name.as_ref();
                let qname = start.name();
                let ns_ok =
                    comments::in_namespace(&scopes, qname.as_ref(), root_ns.as_deref(), p_ns());
                if parent_depth == 0 {
                    if local == "cmLst" {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                        kind_seen = true;
                    }
                } else if !unknown.is_empty() {
                    unknown.push(local.to_string());
                } else if parent_depth == 1 && kind_seen && ns_ok && local == "cm" {
                    entries.push(LegacyEntry {
                        author_id: attr(&scopes, start, "authorId")
                            .filter(|value| !value.is_empty()),
                        idx: attr(&scopes, start, "idx"),
                        date: attr(&scopes, start, "dt").filter(|value| !value.is_empty()),
                        pos: None,
                        text: String::new(),
                        text_inner: None,
                        extra_attrs: comments::extra_attributes(
                            &scopes,
                            start,
                            &["authorId", "idx", "dt"],
                            None,
                        ),
                        extra_children: String::new(),
                    });
                    current = Some((entries.len() - 1, depth));
                    unknown_owner = None;
                } else if let Some((entry, entry_depth)) = current
                    && !in_text
                    && parent_depth == entry_depth
                {
                    if ns_ok && local == "pos" {
                        if let Some(target) = entries.get_mut(entry)
                            && target.pos.is_none()
                        {
                            target.pos = Some(pos_of(&scopes, start));
                        }
                    } else if ns_ok && local == "text" {
                        text_start = end_pos;
                        text_depth = depth;
                        in_text = true;
                    } else if unknown.is_empty() {
                        unknown_owner = Some((entry, start_pos));
                        unknown.push(local.to_string());
                    }
                }
            }
            Event::Empty(start) => {
                let parent_depth = depth;
                let name = start.local_name();
                let local = name.as_ref();
                let qname = start.name();
                let ns_ok =
                    comments::in_namespace(&scopes, qname.as_ref(), root_ns.as_deref(), p_ns());
                if parent_depth == 0 {
                    if local == "cmLst" {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                        kind_seen = true;
                    }
                } else if unknown.is_empty()
                    && let Some((entry, entry_depth)) = current
                    && parent_depth == entry_depth
                {
                    if ns_ok && local == "pos" {
                        if let Some(target) = entries.get_mut(entry)
                            && target.pos.is_none()
                        {
                            target.pos = Some(pos_of(&scopes, start));
                        }
                    } else if !(ns_ok && local == "text")
                        && let Some(target) = entries.get_mut(entry)
                    {
                        target
                            .extra_children
                            .push_str(&xml_text[start_pos..end_pos]);
                    }
                }
            }
            Event::Text(text) if in_text => {
                if let Some((entry, _)) = current
                    && let Some(target) = entries.get_mut(entry)
                {
                    target.text.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) if in_text => {
                if let Some((entry, _)) = current
                    && let Some(target) = entries.get_mut(entry)
                {
                    append_entity(&mut target.text, reference);
                }
            }
            Event::End(end) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                let name = end.local_name();
                let local = name.as_ref();
                if let Some((entry, entry_depth)) = current {
                    if in_text && closing_depth == text_depth && local == "text" {
                        let close = tag_start(xml_text, previous, end_pos);
                        if let Some(raw) = xml_text.get(text_start..close)
                            && raw.contains('<')
                            && let Some(target) = entries.get_mut(entry)
                        {
                            target.text_inner = Some(raw.to_string());
                        }
                        in_text = false;
                    } else if !in_text
                        && !unknown.is_empty()
                        && unknown.last().is_some_and(|held| held == local)
                    {
                        unknown.pop();
                        if unknown.is_empty()
                            && let Some((entry, start)) = unknown_owner.take()
                            && let Some(target) = entries.get_mut(entry)
                        {
                            target.extra_children.push_str(&xml_text[start..end_pos]);
                        }
                    } else if closing_depth == entry_depth && local == "cm" {
                        current = None;
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    if !kind_seen {
        return None;
    }
    let root = comments::PartRoot::capture(xml_text, "cmLst", p_ns(), &["cm"])?;
    Some(LegacyPart { root, entries })
}

#[cfg(test)]
fn parse_legacy_part(xml_text: &str) -> LegacyPart {
    parse_legacy_part_checked(xml_text).unwrap_or_default()
}

struct ParsedAuthor {
    id: String,
    name: String,
    initials: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    children: String,
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over an author list captures its entries and unknown children"
)]
fn parse_author_entries(
    xml_text: &str,
    root_local: &str,
    local: &str,
    canonical_ns: &str,
) -> Option<Vec<ParsedAuthor>> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut entries = Vec::new();
    let mut pending: Vec<(usize, ParsedAuthor, usize)> = Vec::new();
    let mut previous = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) => return None,
            Step::Cut => break,
        };
        let end_pos = reader_position(&reader);
        if scopes.advance(&event).is_err() {
            return None;
        }
        match &event {
            Event::Start(start) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let name = start.local_name();
                let qname = start.name();
                let ns_ok = comments::in_namespace(
                    &scopes,
                    qname.as_ref(),
                    root_ns.as_deref(),
                    canonical_ns,
                );
                if parent_depth == 0 {
                    if name.as_ref() == root_local {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                    }
                } else if parent_depth == 1
                    && ns_ok
                    && name.as_ref() == local
                    && let Some(id) = attr(&scopes, start, "id")
                {
                    pending.push((
                        end_pos,
                        ParsedAuthor {
                            id,
                            name: attr(&scopes, start, "name").unwrap_or_default(),
                            initials: attr(&scopes, start, "initials")
                                .filter(|value| !value.is_empty()),
                            extra_attrs: comments::extra_attributes(
                                &scopes,
                                start,
                                &["id", "name", "initials"],
                                None,
                            ),
                            children: String::new(),
                        },
                        depth,
                    ));
                }
            }
            Event::Empty(start) => {
                let parent_depth = depth;
                let name = start.local_name();
                let qname = start.name();
                let ns_ok = comments::in_namespace(
                    &scopes,
                    qname.as_ref(),
                    root_ns.as_deref(),
                    canonical_ns,
                );
                if parent_depth == 0 {
                    if name.as_ref() == root_local {
                        root_ns = scopes.namespace_uri(qname.as_ref()).map(str::to_string);
                    }
                } else if parent_depth == 1
                    && ns_ok
                    && name.as_ref() == local
                    && let Some(id) = attr(&scopes, start, "id")
                {
                    entries.push(ParsedAuthor {
                        id,
                        name: attr(&scopes, start, "name").unwrap_or_default(),
                        initials: attr(&scopes, start, "initials")
                            .filter(|value| !value.is_empty()),
                        extra_attrs: comments::extra_attributes(
                            &scopes,
                            start,
                            &["id", "name", "initials"],
                            None,
                        ),
                        children: String::new(),
                    });
                }
            }
            Event::End(end) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                if end.local_name().as_ref() == local
                    && pending
                        .last()
                        .is_some_and(|(_, _, author_depth)| *author_depth == closing_depth)
                    && let Some((open_end, mut author, _)) = pending.pop()
                {
                    let close = tag_start(xml_text, previous, end_pos);
                    author.children = xml_text.get(open_end..close).unwrap_or("").to_string();
                    entries.push(author);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    Some(entries)
}

fn parse_legacy_authors_checked(xml_text: &str) -> Option<LegacyAuthors> {
    let entries = parse_author_entries(xml_text, "cmAuthorLst", "cmAuthor", p_ns())?;
    let root = comments::PartRoot::capture(xml_text, "cmAuthorLst", p_ns(), &["cmAuthor"])?;
    Some(LegacyAuthors {
        root,
        entries: entries
            .into_iter()
            .map(|author| LegacyAuthor {
                id: author.id,
                name: author.name,
                initials: author.initials,
                extra_attrs: author.extra_attrs,
                children: author.children,
            })
            .collect(),
    })
}

#[cfg(test)]
fn parse_legacy_authors(xml_text: &str) -> LegacyAuthors {
    parse_legacy_authors_checked(xml_text).unwrap_or_default()
}

fn parse_modern_authors_checked(xml_text: &str) -> Option<ModernAuthors> {
    let entries = parse_author_entries(xml_text, "authorLst", "author", P188_NS)?;
    let root = comments::PartRoot::capture(xml_text, "authorLst", P188_NS, &["author"])?;
    Some(ModernAuthors {
        root,
        entries: entries
            .into_iter()
            .map(|author| ModernAuthor {
                id: author.id,
                name: author.name,
                initials: author.initials,
                extra_attrs: author.extra_attrs,
                children: author.children,
            })
            .collect(),
    })
}

#[cfg(test)]
fn parse_modern_authors(xml_text: &str) -> ModernAuthors {
    parse_modern_authors_checked(xml_text).unwrap_or_default()
}

fn author_element(
    prefix: &str,
    local: &str,
    id: &str,
    name: &str,
    initials: Option<&str>,
    extra_attrs: &[comments::ExtraAttribute],
    children: &str,
) -> String {
    let mut attrs = format!(
        " id=\"{}\" name=\"{}\"",
        xml::xml_escape(id),
        xml::xml_escape(name)
    );
    if let Some(initials) = initials {
        let _ = write!(attrs, " initials=\"{}\"", xml::xml_escape(initials));
    }
    attrs.push_str(&comments::extra_attributes_xml(extra_attrs));
    if children.is_empty() {
        format!("<{prefix}:{local}{attrs}/>")
    } else {
        format!("<{prefix}:{local}{attrs}>{children}</{prefix}:{local}>")
    }
}

fn legacy_authors_xml_in(authors: &LegacyAuthors, dialect: Dialect) -> String {
    let name = dialect.uri("p");
    let mut root = authors.root.clone().or_fresh(
        &format!("<p:cmAuthorLst xmlns:p=\"{name}\">"),
        "p:cmAuthorLst",
    );
    let prefix = root.prefix(name, "p");
    let prefix = prefix.trim_end_matches(':');
    let mut out = String::new();
    for author in &authors.entries {
        out.push_str(&author_element(
            prefix,
            "cmAuthor",
            &author.id,
            &author.name,
            author.initials.as_deref(),
            &author.extra_attrs,
            &author.children,
        ));
    }
    root.render(&out)
}

fn modern_authors_xml(authors: &ModernAuthors) -> String {
    let mut root = authors.root.clone().or_fresh(
        &format!("<p188:authorLst xmlns:p188=\"{P188_NS}\">"),
        "p188:authorLst",
    );
    let prefix = root.prefix(P188_NS, "p188");
    let prefix = prefix.trim_end_matches(':');
    let mut out = String::new();
    for author in &authors.entries {
        out.push_str(&author_element(
            prefix,
            "author",
            &author.id,
            &author.name,
            author.initials.as_deref(),
            &author.extra_attrs,
            &author.children,
        ));
    }
    root.render(&out)
}

#[expect(
    clippy::format_push_string,
    reason = "the legacy comment markup reads plainly as it stands"
)]
fn legacy_part_xml_in(part: &LegacyPart, dialect: Dialect) -> String {
    let name = dialect.uri("p");
    let mut root = part
        .root
        .clone()
        .or_fresh(&format!("<p:cmLst xmlns:p=\"{name}\">"), "p:cmLst");
    let prefix = root.ensure("p", name);
    let mut out = String::new();
    for entry in &part.entries {
        let mut attrs = String::new();
        if let Some(author) = entry.author_id.as_deref() {
            attrs.push_str(&format!(" authorId=\"{}\"", xml::xml_escape(author)));
        }
        if let Some(idx) = entry.idx.as_deref() {
            attrs.push_str(&format!(" idx=\"{}\"", xml::xml_escape(idx)));
        }
        if let Some(date) = entry.date.as_deref() {
            attrs.push_str(&format!(" dt=\"{}\"", xml::xml_escape(date)));
        }
        attrs.push_str(&comments::extra_attributes_xml(&entry.extra_attrs));
        let (x, y) = entry
            .pos
            .clone()
            .unwrap_or_else(|| ("0".to_string(), "0".to_string()));
        let inner = entry
            .text_inner
            .clone()
            .unwrap_or_else(|| xml::xml_escape(&entry.text));
        out.push_str(&format!(
            "<{prefix}cm{attrs}><{prefix}pos x=\"{}\" y=\"{}\"/><{prefix}text>{inner}</{prefix}text>{}</{prefix}cm>",
            xml::xml_escape(&x),
            xml::xml_escape(&y),
            entry.extra_children
        ));
    }
    root.render(&out)
}

#[expect(
    clippy::format_push_string,
    reason = "the reply markup reads plainly as it stands"
)]
fn append_replies_xml(
    comments: &[ModernEntry],
    children: &[Vec<usize>],
    replies: &[usize],
    prefix: &str,
    a_prefix: &str,
    out: &mut String,
) {
    enum Step {
        Reply(usize),
        CloseList,
        CloseReply,
    }
    let mut stack: Vec<Step> = Vec::new();
    for reply in replies.iter().rev() {
        stack.push(Step::Reply(*reply));
    }
    while let Some(step) = stack.pop() {
        match step {
            Step::Reply(index) => {
                let reply = &comments[index];
                let mut attrs = String::new();
                if let Some(author) = reply.author_id.as_deref() {
                    attrs.push_str(&format!(" authorId=\"{}\"", xml::xml_escape(author)));
                }
                if let Some(date) = reply.date.as_deref() {
                    attrs.push_str(&format!(" dt=\"{}\"", xml::xml_escape(date)));
                }
                attrs.push_str(&comments::extra_attributes_xml(&reply.extra_attrs));
                out.push_str(&format!(
                    "<{prefix}reply{attrs}>{}{}",
                    entry_txbody(reply, prefix, a_prefix),
                    reply.extra_children
                ));
                if children[index].is_empty() {
                    out.push_str(&format!("</{prefix}reply>"));
                } else {
                    out.push_str(&format!("<{prefix}replyLst>"));
                    stack.push(Step::CloseReply);
                    stack.push(Step::CloseList);
                    for child in children[index].iter().rev() {
                        stack.push(Step::Reply(*child));
                    }
                }
            }
            Step::CloseList => out.push_str(&format!("</{prefix}replyLst>")),
            Step::CloseReply => out.push_str(&format!("</{prefix}reply>")),
        }
    }
}

#[expect(
    clippy::format_push_string,
    reason = "the comment markup reads plainly as it stands"
)]
fn modern_part_xml_in(part: &ModernPart, dialect: Dialect) -> String {
    let comments = &part.entries;
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); comments.len()];
    let mut roots = Vec::new();
    for (index, entry) in comments.iter().enumerate() {
        match entry.parent {
            Some(parent) if parent < index => children[parent].push(index),
            _ => roots.push(index),
        }
    }
    let a_name = dialect.uri("a");
    let mut root = part.root.clone().or_fresh(
        &format!("<p188:cmLst xmlns:p188=\"{P188_NS}\" xmlns:a=\"{a_name}\">"),
        "p188:cmLst",
    );
    let prefix = root.ensure("p188", P188_NS);
    let a_prefix = root.ensure("a", a_name);
    let mut out = String::new();
    for index in roots {
        let comment = &comments[index];
        let mut attrs = String::new();
        if let Some(author) = comment.author_id.as_deref() {
            attrs.push_str(&format!(" authorId=\"{}\"", xml::xml_escape(author)));
        }
        if let Some(idx) = comment.idx.as_deref() {
            attrs.push_str(&format!(" idx=\"{}\"", xml::xml_escape(idx)));
        }
        if let Some(date) = comment.date.as_deref() {
            attrs.push_str(&format!(" dt=\"{}\"", xml::xml_escape(date)));
        }
        attrs.push_str(&comments::extra_attributes_xml(&comment.extra_attrs));
        let (x, y) = comment
            .pos
            .clone()
            .unwrap_or_else(|| ("0".to_string(), "0".to_string()));
        out.push_str(&format!(
            "<{prefix}cm{attrs}><{prefix}pos x=\"{}\" y=\"{}\"/>{}{}",
            xml::xml_escape(&x),
            xml::xml_escape(&y),
            entry_txbody(comment, &prefix, &a_prefix),
            comment.extra_children
        ));
        if !children[index].is_empty() {
            out.push_str(&format!("<{prefix}replyLst>"));
            append_replies_xml(
                comments,
                &children,
                &children[index],
                &prefix,
                &a_prefix,
                &mut out,
            );
            out.push_str(&format!("</{prefix}replyLst>"));
        }
        out.push_str(&format!("</{prefix}cm>"));
    }
    root.render(&out)
}

fn resolve_presentation_part(
    editor: &Editor,
    rels: &[Relationship],
    matches: impl Fn(&str) -> bool,
    conventional: &str,
) -> Option<String> {
    if let Some(rel) = rels.iter().find(|rel| matches(&rel.kind)) {
        return Some(resolve_part(PPT_BASE, &rel.target));
    }
    editor.holds(conventional).then(|| conventional.to_string())
}

fn load_state(editor: &mut Editor, slide_part: &str) -> Result<SlideState, Failure> {
    let slide_rels_text = editor.read(&rels_part_for(slide_part))?.unwrap_or_default();
    let slide_rels = opc::relationships(&slide_rels_text);
    let base = part_directory(slide_part);
    let mut parts = Vec::new();
    for rel in slide_rels
        .iter()
        .filter(|rel| rel.kind.ends_with(REL_COMMENTS))
    {
        let part = resolve_part(base, &rel.target);
        let xml_text = editor.read(&part)?.unwrap_or_default();
        if crate::package::comments::pptx_comments_modern(xml_text.as_bytes()) {
            let (comments, readable) = match parse_modern_part_checked(&xml_text) {
                Some(comments) => (comments, true),
                None => (ModernPart::default(), false),
            };
            parts.push(CommentsPart::Modern {
                rel_id: Some(rel.id.clone()),
                part,
                comments,
                readable,
            });
        } else {
            let (entries, readable) = match parse_legacy_part_checked(&xml_text) {
                Some(entries) => (entries, true),
                None => (LegacyPart::default(), false),
            };
            parts.push(CommentsPart::Legacy {
                rel_id: Some(rel.id.clone()),
                part,
                entries,
                readable,
            });
        }
    }
    let presentation_rels_text = editor
        .read(&rels_part_for(PRESENTATION))?
        .unwrap_or_default();
    let presentation_rels = opc::relationships(&presentation_rels_text);
    let legacy_authors_part = resolve_presentation_part(
        editor,
        &presentation_rels,
        |kind| kind.ends_with(REL_COMMENT_AUTHORS),
        PPTX_COMMENT_AUTHORS_PART,
    );
    let (legacy_authors, legacy_authors_readable) = match legacy_authors_part.as_deref() {
        Some(part) => match editor.read(part)? {
            Some(text) => match parse_legacy_authors_checked(&text) {
                Some(authors) => (authors, true),
                None => (LegacyAuthors::default(), false),
            },
            None => (LegacyAuthors::default(), true),
        },
        None => (LegacyAuthors::default(), true),
    };
    let modern_authors_part = resolve_presentation_part(
        editor,
        &presentation_rels,
        |kind| kind.contains("2018/10") && kind.ends_with(REL_AUTHORS),
        PPTX_MODERN_AUTHORS_PART,
    );
    let (modern_authors, modern_authors_readable) = match modern_authors_part.as_deref() {
        Some(part) => match editor.read(part)? {
            Some(text) => match parse_modern_authors_checked(&text) {
                Some(authors) => (authors, true),
                None => (ModernAuthors::default(), false),
            },
            None => (ModernAuthors::default(), true),
        },
        None => (ModernAuthors::default(), true),
    };
    Ok(SlideState {
        slide_part: slide_part.to_string(),
        parts,
        legacy_authors_part,
        legacy_authors,
        legacy_authors_readable,
        legacy_authors_dirty: false,
        modern_authors_part,
        modern_authors,
        modern_authors_readable,
        modern_authors_dirty: false,
    })
}

fn refuse_unreadable(state: &SlideState) -> Result<(), Failure> {
    if let Some(part) = state.parts.iter().find(|part| !part.is_readable()) {
        return Err(super::super::package::unreadable_failure(part.part()));
    }
    Ok(())
}

fn addressable(state: &SlideState) -> Vec<Addressable> {
    let mut out = Vec::new();
    for (part_index, part) in state.parts.iter().enumerate() {
        if let CommentsPart::Legacy { entries, .. } = part {
            for entry in 0..entries.len() {
                out.push(Addressable::Legacy {
                    part: part_index,
                    entry,
                });
            }
        }
    }
    for (part_index, part) in state.parts.iter().enumerate() {
        if let CommentsPart::Modern { comments, .. } = part {
            for index in 0..comments.len() {
                out.push(Addressable::Modern {
                    part: part_index,
                    index,
                });
            }
        }
    }
    out
}

fn entry_depths(comments: &[ModernEntry]) -> Vec<usize> {
    let mut depths = Vec::with_capacity(comments.len());
    for (index, entry) in comments.iter().enumerate() {
        let depth = entry
            .parent
            .filter(|&parent| parent < index)
            .map_or(0, |parent| depths[parent] + 1);
        depths.push(depth);
    }
    depths
}

fn subtree_end(comments: &[ModernEntry], index: usize) -> usize {
    let depths = entry_depths(comments);
    let Some(&depth) = depths.get(index) else {
        return index;
    };
    let mut end = index + 1;
    while end < comments.len() && depths[end] > depth {
        end += 1;
    }
    end
}

fn insert_reply(comments: &mut Vec<ModernEntry>, parent: usize, entry: ModernEntry) -> bool {
    if parent >= comments.len() {
        return false;
    }
    let at = subtree_end(comments, parent);
    comments.insert(at, entry);
    for later in &mut comments[at + 1..] {
        if let Some(index) = later.parent.as_mut()
            && *index >= at
        {
            *index += 1;
        }
    }
    true
}

fn remove_subtree(comments: &mut Vec<ModernEntry>, index: usize) {
    if index >= comments.len() {
        return;
    }
    let end = subtree_end(comments, index);
    let removed = end - index;
    comments.drain(index..end);
    for entry in &mut comments[index..] {
        if let Some(parent) = entry.parent.as_mut()
            && *parent >= end
        {
            *parent -= removed;
        }
    }
}

fn missing_entry(edit: &Value, field: &str, slide: u64, count: usize) -> Failure {
    let slide = slide.to_string();
    comments::missing_comment(
        "edit_pptx_comment_missing",
        edit,
        field,
        Some(("slide", &slide)),
        count,
    )
}
fn initials_need_author() -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .get("edit_pptx_comment_initials")
            .to_string(),
    )
}
fn check_add_initials(fields: &comments::CommentFields) -> Result<(), Failure> {
    if fields.initials.is_some() && fields.author.is_none() {
        Err(initials_need_author())
    } else {
        Ok(())
    }
}
fn check_edit_initials(
    fields: &comments::CommentFields,
    target: &Addressable,
    state: &SlideState,
) -> Result<(), Failure> {
    if fields.initials.is_none() {
        return Ok(());
    }
    let existing_author = match target {
        Addressable::Legacy { part, entry } => match state.parts.get(*part) {
            Some(CommentsPart::Legacy { entries, .. }) => entries
                .get(*entry)
                .and_then(|entry| entry.author_id.clone()),
            _ => None,
        },
        Addressable::Modern { part, index } => match state.parts.get(*part) {
            Some(CommentsPart::Modern { comments, .. }) => comments
                .get(*index)
                .and_then(|entry| entry.author_id.clone()),
            _ => None,
        },
    };
    let has_author = match fields.author.as_deref() {
        Some(author) => !author.is_empty(),
        None => existing_author.is_some_and(|id| match target {
            Addressable::Legacy { .. } => state
                .legacy_authors
                .entries
                .iter()
                .any(|author| author.id == id),
            Addressable::Modern { .. } => state
                .modern_authors
                .entries
                .iter()
                .any(|author| author.id == id),
        }),
    };
    if has_author {
        Ok(())
    } else {
        Err(initials_need_author())
    }
}

fn ensure_modern_author(
    authors: &mut ModernAuthors,
    name: &str,
    initials: Option<&str>,
) -> (String, bool) {
    if let Some(author) = authors
        .entries
        .iter_mut()
        .find(|author| author.name == name)
    {
        let changed = initials.is_some_and(|initials| {
            let wanted = (!initials.is_empty()).then(|| initials.to_string());
            if author.initials == wanted {
                false
            } else {
                author.initials = wanted;
                true
            }
        });
        return (author.id.clone(), changed);
    }
    let used = UsedIds::new(authors.entries.iter().map(|author| author.id.clone()));
    let id = guid(&format!("pptx-author:{name}"), &used);
    authors.entries.push(ModernAuthor {
        id: id.clone(),
        name: name.to_string(),
        initials: initials
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        extra_attrs: Vec::new(),
        children: String::new(),
    });
    (id, true)
}

fn ensure_legacy_author(
    authors: &mut LegacyAuthors,
    name: &str,
    initials: Option<&str>,
) -> (String, bool) {
    if let Some(author) = authors
        .entries
        .iter_mut()
        .find(|author| author.name == name)
    {
        let changed = initials.is_some_and(|initials| {
            let wanted = (!initials.is_empty()).then(|| initials.to_string());
            if author.initials == wanted {
                false
            } else {
                author.initials = wanted;
                true
            }
        });
        return (author.id.clone(), changed);
    }
    let used: HashSet<u64> = authors
        .entries
        .iter()
        .filter_map(|author| author.id.parse::<u64>().ok())
        .collect();
    let next = if used.is_empty() {
        0
    } else {
        next_free_number(&used, u64::MAX, 1)
    };
    let id = next.to_string();
    authors.entries.push(LegacyAuthor {
        id: id.clone(),
        name: name.to_string(),
        initials: initials
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        extra_attrs: Vec::new(),
        children: String::new(),
    });
    (id, true)
}

fn write_modern_authors(editor: &mut Editor, state: &mut SlideState) -> Result<(), Failure> {
    if let Some(part) = state.modern_authors_part.as_deref()
        && !state.modern_authors_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    let part = if let Some(part) = state.modern_authors_part.clone() {
        part
    } else {
        let part = PPTX_MODERN_AUTHORS_PART.to_string();
        state.modern_authors_part = Some(part.clone());
        part
    };
    let content = modern_authors_xml(&state.modern_authors);
    comments::write_part(
        editor,
        PRESENTATION,
        PPTX_MODERN_AUTHORS_REL_TYPE,
        &part,
        content,
        PPTX_MODERN_AUTHORS_CONTENT_TYPE,
        |kind| kind.contains("2018/10") && kind.ends_with(REL_AUTHORS),
    )?;
    Ok(())
}

fn write_modern_authors_if_needed(
    editor: &mut Editor,
    state: &mut SlideState,
) -> Result<(), Failure> {
    if state.modern_authors_dirty {
        write_modern_authors(editor, state)?;
    }
    Ok(())
}

fn write_legacy_authors(editor: &mut Editor, state: &mut SlideState) -> Result<(), Failure> {
    if let Some(part) = state.legacy_authors_part.as_deref()
        && !state.legacy_authors_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    let part = if let Some(part) = state.legacy_authors_part.clone() {
        part
    } else {
        let part = PPTX_COMMENT_AUTHORS_PART.to_string();
        state.legacy_authors_part = Some(part.clone());
        part
    };
    let dialect = editor.part_dialect(PRESENTATION)?;
    let content = legacy_authors_xml_in(&state.legacy_authors, dialect);
    comments::write_part(
        editor,
        PRESENTATION,
        PPTX_COMMENT_AUTHORS_REL_TYPE,
        &part,
        content,
        PPTX_COMMENT_AUTHORS_CONTENT_TYPE,
        |kind| kind.ends_with(REL_COMMENT_AUTHORS),
    )?;
    Ok(())
}

fn modern_part_index(state: &SlideState) -> Option<usize> {
    state
        .parts
        .iter()
        .position(|part| matches!(part, CommentsPart::Modern { .. }))
}

fn ensure_modern_part(editor: &mut Editor, state: &mut SlideState) -> Result<usize, Failure> {
    if let Some(index) = modern_part_index(state) {
        if !state.parts[index].is_readable() {
            return Err(super::super::package::unreadable_failure(
                state.parts[index].part(),
            ));
        }
        return Ok(index);
    }
    let part = comments::next_numbered_part(editor, PPTX_MODERN_COMMENTS_PREFIX, ".xml");
    let rel_id = opc::add_relationship(
        editor,
        &state.slide_part,
        PPTX_MODERN_COMMENTS_REL_TYPE,
        &part,
    )?
    .id;
    state.parts.push(CommentsPart::Modern {
        rel_id: Some(rel_id),
        part,
        comments: ModernPart::default(),
        readable: true,
    });
    Ok(state.parts.len().saturating_sub(1))
}

fn write_part(editor: &mut Editor, state: &SlideState, index: usize) -> Result<(), Failure> {
    let Some(part) = state.parts.get(index) else {
        return Ok(());
    };
    if !part.is_readable() {
        return Err(super::super::package::unreadable_failure(part.part()));
    }
    let dialect = editor.part_dialect(&state.slide_part)?;
    let (path, content, content_type) = match part {
        CommentsPart::Legacy { part, entries, .. } => (
            part.clone(),
            legacy_part_xml_in(entries, dialect),
            PPTX_LEGACY_COMMENTS_CONTENT_TYPE,
        ),
        CommentsPart::Modern { part, comments, .. } => (
            part.clone(),
            modern_part_xml_in(comments, dialect),
            PPTX_MODERN_COMMENTS_CONTENT_TYPE,
        ),
    };
    editor.write_text(&path, content)?;
    comments::ensure_override(editor, &path, content_type)
}

fn part_shared_elsewhere(
    editor: &mut Editor,
    current_slide: &str,
    part: &str,
) -> Result<bool, Failure> {
    let mut skipped = false;
    for slide in slide_parts(editor).into_iter().flatten() {
        if !skipped && slide == current_slide {
            skipped = true;
            continue;
        }
        let text = editor.read(&rels_part_for(&slide))?.unwrap_or_default();
        let rels = opc::relationships(&text);
        let base = part_directory(&slide);
        if rels.iter().any(|rel| {
            rel.kind.ends_with(REL_COMMENTS)
                && resolve_part(base, &rel.target).eq_ignore_ascii_case(part)
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn remove_part_from_slide(
    editor: &mut Editor,
    state: &SlideState,
    index: usize,
) -> Result<(), Failure> {
    let Some(part) = state.parts.get(index) else {
        return Ok(());
    };
    if !part.is_readable() {
        return Err(super::super::package::unreadable_failure(part.part()));
    }
    let path = part.part().to_string();
    let rel_id = part.rel_id().map(str::to_string);
    if let Some(rel_id) = rel_id {
        remove_relationships(editor, &rels_part_for(&state.slide_part), |rel| {
            rel.id == rel_id
        })?;
    }
    if !part_shared_elsewhere(editor, &state.slide_part, &path)? {
        editor.remove(&path);
        opc::remove_override(editor, &path)?;
    }
    Ok(())
}

fn next_idx(state: &SlideState) -> String {
    let mut used = HashSet::new();
    for part in &state.parts {
        match part {
            CommentsPart::Legacy { entries, .. } => {
                for entry in entries.iter() {
                    if let Some(idx) = entry
                        .idx
                        .as_deref()
                        .and_then(|value| value.trim().parse::<u64>().ok())
                    {
                        used.insert(idx);
                    }
                }
            }
            CommentsPart::Modern { comments, .. } => {
                for comment in comments.iter() {
                    if let Some(idx) = comment
                        .idx
                        .as_deref()
                        .and_then(|value| value.trim().parse::<u64>().ok())
                    {
                        used.insert(idx);
                    }
                }
            }
        }
    }
    next_free_number(&used, u64::MAX, 1).to_string()
}

fn upgrade_to_modern(editor: &mut Editor, state: &mut SlideState) -> Result<(), Failure> {
    if let Some(part) = state.parts.iter().find(|part| !part.is_readable()) {
        return Err(super::super::package::unreadable_failure(part.part()));
    }
    if let Some(part) = state.legacy_authors_part.as_deref()
        && !state.legacy_authors_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    if let Some(part) = state.modern_authors_part.as_deref()
        && !state.modern_authors_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    let mut merged: Vec<ModernEntry> = Vec::new();
    let parts = state.parts.clone();
    for part in &parts {
        let CommentsPart::Legacy { entries, .. } = part else {
            continue;
        };
        for entry in entries.iter() {
            let author_name = entry.author_id.as_ref().and_then(|id| {
                state
                    .legacy_authors
                    .entries
                    .iter()
                    .find(|author| &author.id == id)
                    .map(|author| author.name.clone())
            });
            let author_id = if let Some(name) = author_name.filter(|name| !name.is_empty()) {
                let initials = state
                    .legacy_authors
                    .entries
                    .iter()
                    .find(|author| author.name == name)
                    .and_then(|author| author.initials.clone());
                let (id, changed) =
                    ensure_modern_author(&mut state.modern_authors, &name, initials.as_deref());
                state.modern_authors_dirty |= changed;
                Some(id)
            } else {
                None
            };
            merged.push(ModernEntry {
                author_id,
                idx: entry.idx.clone(),
                date: entry.date.clone(),
                pos: entry.pos.clone(),
                tx_body: modern_txbody(&entry.text),
                tx_body_generated: true,
                text: entry.text.clone(),
                parent: None,
                extra_attrs: Vec::new(),
                extra_children: String::new(),
            });
        }
    }
    for part in &parts {
        let CommentsPart::Modern { comments, .. } = part else {
            continue;
        };
        let offset = merged.len();
        merged.extend(comments.iter().cloned().map(|entry| ModernEntry {
            parent: entry.parent.map(|parent| parent + offset),
            ..entry
        }));
    }
    for (index, _) in parts.iter().enumerate() {
        remove_part_from_slide(editor, state, index)?;
    }
    let part = comments::next_numbered_part(editor, PPTX_MODERN_COMMENTS_PREFIX, ".xml");
    let rel_id = opc::add_relationship(
        editor,
        &state.slide_part,
        PPTX_MODERN_COMMENTS_REL_TYPE,
        &part,
    )?
    .id;
    state.parts = vec![CommentsPart::Modern {
        rel_id: Some(rel_id),
        part,
        comments: ModernPart {
            root: comments::PartRoot::default(),
            entries: merged,
        },
        readable: true,
    }];
    write_modern_authors_if_needed(editor, state)?;
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct CommentKinds {
    legacy: bool,
    modern: bool,
    unreadable: bool,
}

fn slide_comment_kinds(editor: &mut Editor, slide_part: &str) -> Result<CommentKinds, Failure> {
    let rels_text = editor.read(&rels_part_for(slide_part))?.unwrap_or_default();
    let rels = opc::relationships(&rels_text);
    let base = part_directory(slide_part);
    let mut kinds = CommentKinds::default();
    for rel in rels.iter().filter(|rel| rel.kind.ends_with(REL_COMMENTS)) {
        let part = resolve_part(base, &rel.target);
        let Some(text) = editor.read(&part)? else {
            continue;
        };
        if crate::package::comments::pptx_comments_modern(text.as_bytes()) {
            match parse_modern_part_checked(&text) {
                Some(comments) => kinds.modern |= !comments.is_empty(),
                None => kinds.unreadable = true,
            }
        } else {
            match parse_legacy_part_checked(&text) {
                Some(entries) => kinds.legacy |= !entries.is_empty(),
                None => kinds.unreadable = true,
            }
        }
        if kinds.legacy && kinds.modern {
            break;
        }
    }
    Ok(kinds)
}

/// Remove the comment parts a deleted slide leaves behind, when no remaining slide shares them.
///
/// # Errors
///
/// A walk over a relationship list takes the call past its work budget.
pub(super) fn delete_slide_comments(editor: &mut Editor, slide_part: &str) -> Result<(), Failure> {
    let rels_text = editor.read(&rels_part_for(slide_part))?.unwrap_or_default();
    let rels = opc::relationships(&rels_text);
    let base = part_directory(slide_part);
    let parts: Vec<String> = rels
        .iter()
        .filter(|rel| rel.kind.ends_with(REL_COMMENTS))
        .map(|rel| resolve_part(base, &rel.target))
        .collect();
    for part in parts {
        if !part_shared_elsewhere(editor, slide_part, &part)? {
            editor.remove(&part);
            opc::remove_override(editor, &part)?;
        }
    }
    cleanup_deck_authors(editor)?;
    Ok(())
}

/// Remove the legacy and modern author registries whose slides no longer carry their comments.
///
/// # Errors
///
/// A walk over a relationship list takes the call past its work budget.
pub(super) fn cleanup_deck_authors(editor: &mut Editor) -> Result<(), Failure> {
    let mut kinds = CommentKinds::default();
    for slide in slide_parts(editor).into_iter().flatten() {
        let found = slide_comment_kinds(editor, &slide)?;
        kinds.legacy |= found.legacy;
        kinds.modern |= found.modern;
        kinds.unreadable |= found.unreadable;
        if kinds.unreadable || (kinds.legacy && kinds.modern) {
            break;
        }
    }
    if kinds.unreadable {
        return Ok(());
    }
    let presentation_rels_text = editor
        .read(&rels_part_for(PRESENTATION))?
        .unwrap_or_default();
    let rels = opc::relationships(&presentation_rels_text);
    if !kinds.legacy {
        remove_presentation_registry(
            editor,
            &rels,
            |kind| kind.ends_with(REL_COMMENT_AUTHORS),
            PPTX_COMMENT_AUTHORS_PART,
        )?;
    }
    if !kinds.modern {
        remove_presentation_registry(
            editor,
            &rels,
            |kind| kind.contains("2018/10") && kind.ends_with(REL_AUTHORS),
            PPTX_MODERN_AUTHORS_PART,
        )?;
    }
    Ok(())
}

fn remove_presentation_registry(
    editor: &mut Editor,
    rels: &[Relationship],
    matches: impl Fn(&str) -> bool,
    conventional: &str,
) -> Result<(), Failure> {
    let Some(part) = resolve_presentation_part(editor, rels, &matches, conventional) else {
        return Ok(());
    };
    if editor.holds(&part) {
        editor.remove(&part);
        opc::remove_override(editor, &part)?;
    }
    remove_relationships(editor, &rels_part_for(PRESENTATION), |rel| {
        matches(&rel.kind)
    })
}

/// Give a duplicated slide its own copies of the source's comment parts and point the copied
/// relationships at them.
///
/// # Errors
///
/// A part cannot be read or written.
pub(super) fn duplicate_slide_comments(
    editor: &mut Editor,
    new_slide: &str,
    rels_text: &str,
) -> Result<String, Failure> {
    let rels = opc::relationships(rels_text);
    let base = part_directory(new_slide);
    let mut out = rels_text.to_string();
    for rel in rels.iter().filter(|rel| rel.kind.ends_with(REL_COMMENTS)) {
        let source_part = resolve_part(base, &rel.target);
        let Some(content) = editor.read(&source_part)? else {
            continue;
        };
        let modern = crate::package::comments::pptx_comments_modern(content.as_bytes());
        let (copy, content_type) = if modern {
            (
                comments::next_numbered_part(editor, PPTX_MODERN_COMMENTS_PREFIX, ".xml"),
                PPTX_MODERN_COMMENTS_CONTENT_TYPE,
            )
        } else {
            (
                comments::next_numbered_part(editor, PPTX_LEGACY_COMMENTS_PREFIX, ".xml"),
                PPTX_LEGACY_COMMENTS_CONTENT_TYPE,
            )
        };
        editor.add(&copy, content)?;
        comments::ensure_override(editor, &copy, content_type)?;
        let target = opc::relative_target(base, &copy);
        out = opc::with_relationship_target_id(&out, &rel.id, &target);
    }
    Ok(out)
}

fn slide_fraction(edit: &Value, name: &str) -> Result<f64, Failure> {
    let position = slide_position_fraction();
    match edit.get(name) {
        None | Some(Value::Null) => Ok(0.0),
        Some(value) => value
            .as_f64()
            .filter(|number| in_span(*number, position))
            .ok_or_else(|| {
                Failure::usage(vocabulary().marks.format(
                    "edit_pptx_fraction",
                    &[
                        ("name", name),
                        ("bounds", &span_bounds(position)),
                        ("value", &stringified(Some(value))),
                    ],
                ))
            }),
    }
}

/// Add one comment or reply on a slide.
///
/// # Errors
///
/// The fields are invalid, the parent does not exist, or a part cannot be written.
#[expect(
    clippy::too_many_lines,
    reason = "resolving a reply parent and writing the new comment read as one arm"
)]
pub(super) fn add_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let fields = comments::add_fields(edit)?;
    check_add_initials(&fields)?;
    let (at, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let slide_number = u64::try_from(at).unwrap_or(0).saturating_add(1);
    let x_fraction = slide_fraction(edit, "x_fraction")?;
    let y_fraction = slide_fraction(edit, "y_fraction")?;
    let slide = slide_size(editor);
    let x = js_round(x_fraction * slide.0);
    let y = js_round(y_fraction * slide.1);
    let mut state = load_state(editor, &slide_part)?;
    refuse_unreadable(&state)?;
    let list = addressable(&state);
    let mut parent = match edit.get("reply_to") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let Some(number) = positive_integer(Some(value)) else {
                return Err(missing_entry(edit, "reply_to", slide_number, list.len()));
            };
            let Some(target) = list
                .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
                .cloned()
            else {
                return Err(missing_entry(edit, "reply_to", slide_number, list.len()));
            };
            if matches!(target, Addressable::Legacy { .. }) {
                upgrade_to_modern(editor, &mut state)?;
                editor.note(
                    vocabulary().marks.get("edit_comment_upgraded").to_string(),
                    false,
                );
                let updated = addressable(&state);
                Some(
                    updated
                        .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
                        .cloned()
                        .ok_or_else(|| {
                            missing_entry(edit, "reply_to", slide_number, updated.len())
                        })?,
                )
            } else {
                Some(target)
            }
        }
    };
    let parent_part = match &parent {
        Some(Addressable::Modern { part, .. }) => Some(*part),
        _ => None,
    };
    let modern_index = match parent_part {
        Some(part) => part,
        None => ensure_modern_part(editor, &mut state)?,
    };
    let author_id = fields
        .author
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(|name| {
            let (id, changed) =
                ensure_modern_author(&mut state.modern_authors, name, fields.initials.as_deref());
            state.modern_authors_dirty |= changed;
            id
        });
    let tx_body = modern_txbody(fields.text.as_deref().unwrap_or_default());
    match parent.take() {
        Some(Addressable::Modern { index, .. }) => {
            let CommentsPart::Modern { comments, .. } = &mut state.parts[modern_index] else {
                return Err(Failure::engine());
            };
            let entry = ModernEntry {
                author_id,
                idx: None,
                date: fields.date.clone(),
                pos: None,
                tx_body,
                tx_body_generated: true,
                text: fields.text.clone().unwrap_or_default(),
                parent: Some(index),
                extra_attrs: Vec::new(),
                extra_children: String::new(),
            };
            if !insert_reply(comments, index, entry) {
                return Err(missing_entry(edit, "reply_to", slide_number, list.len()));
            }
        }
        Some(_) => {
            return Err(Failure::engine());
        }
        None => {
            let idx = next_idx(&state);
            let CommentsPart::Modern { comments, .. } = &mut state.parts[modern_index] else {
                return Err(Failure::engine());
            };
            comments.push(ModernEntry {
                author_id,
                idx: Some(idx),
                date: fields.date.clone(),
                pos: Some((js_number(x), js_number(y))),
                tx_body,
                tx_body_generated: true,
                text: fields.text.clone().unwrap_or_default(),
                parent: None,
                extra_attrs: Vec::new(),
                extra_children: String::new(),
            });
        }
    }
    write_modern_authors_if_needed(editor, &mut state)?;
    write_part(editor, &state, modern_index)?;
    cleanup_deck_authors(editor)?;
    Ok(())
}

fn write_changed_parts(
    editor: &mut Editor,
    state: &mut SlideState,
    legacy: Option<usize>,
    modern: Option<usize>,
) -> Result<(), Failure> {
    if let Some(part) = legacy {
        if state.legacy_authors_dirty {
            write_legacy_authors(editor, state)?;
        }
        write_part(editor, state, part)?;
    }
    if let Some(part) = modern {
        write_modern_authors_if_needed(editor, state)?;
        write_part(editor, state, part)?;
    }
    Ok(())
}

/// Edit one comment's text, author, initials or date.
///
/// # Errors
///
/// The fields are invalid, the comment does not exist, or a part cannot be written.
#[expect(
    clippy::too_many_lines,
    reason = "editing a legacy or modern comment and writing the changed parts reads as one arm"
)]
pub(super) fn edit_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let fields = comments::edit_fields(edit)?;
    let (at, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let slide_number = u64::try_from(at).unwrap_or(0).saturating_add(1);
    let mut state = load_state(editor, &slide_part)?;
    refuse_unreadable(&state)?;
    let list = addressable(&state);
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing_entry(edit, "comment", slide_number, list.len()));
    };
    let Some(target) = list
        .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
        .cloned()
    else {
        return Err(missing_entry(edit, "comment", slide_number, list.len()));
    };
    check_edit_initials(&fields, &target, &state)?;
    let mut legacy_changed = None;
    let mut modern_changed = None;
    match target {
        Addressable::Legacy { part, entry } => {
            let CommentsPart::Legacy { entries, .. } = &mut state.parts[part] else {
                return Err(Failure::engine());
            };
            let Some(target_entry) = entries.get_mut(entry) else {
                return Err(missing_entry(edit, "comment", slide_number, list.len()));
            };
            if let Some(text) = fields.text.as_deref() {
                target_entry.text = text.to_string();
                target_entry.text_inner = None;
            }
            if let Some(author) = fields.author.as_deref() {
                target_entry.author_id = if author.is_empty() {
                    None
                } else {
                    let (id, changed) = ensure_legacy_author(
                        &mut state.legacy_authors,
                        author,
                        fields.initials.as_deref(),
                    );
                    state.legacy_authors_dirty |= changed;
                    Some(id)
                };
            } else if let Some(initials) = fields.initials.as_deref()
                && let Some(id) = target_entry.author_id.as_deref()
                && let Some(author) = state
                    .legacy_authors
                    .entries
                    .iter_mut()
                    .find(|author| author.id == id)
            {
                let wanted = (!initials.is_empty()).then(|| initials.to_string());
                if author.initials != wanted {
                    author.initials = wanted;
                    state.legacy_authors_dirty = true;
                }
            }
            if fields.date_stated {
                target_entry.date.clone_from(&fields.date);
            }
            legacy_changed = Some(part);
        }
        Addressable::Modern { part, index } => {
            let CommentsPart::Modern { comments, .. } = &mut state.parts[part] else {
                return Err(Failure::engine());
            };
            let Some(target_entry) = comments.get_mut(index) else {
                return Err(missing_entry(edit, "comment", slide_number, list.len()));
            };
            if let Some(text) = fields.text.as_deref() {
                target_entry.text = text.to_string();
                target_entry.tx_body = modern_txbody(text);
                target_entry.tx_body_generated = true;
            }
            if let Some(author) = fields.author.as_deref() {
                target_entry.author_id = if author.is_empty() {
                    None
                } else {
                    let (id, changed) = ensure_modern_author(
                        &mut state.modern_authors,
                        author,
                        fields.initials.as_deref(),
                    );
                    state.modern_authors_dirty |= changed;
                    Some(id)
                };
            } else if let Some(initials) = fields.initials.as_deref()
                && let Some(id) = target_entry.author_id.as_deref()
                && let Some(author) = state
                    .modern_authors
                    .entries
                    .iter_mut()
                    .find(|author| author.id == id)
            {
                let wanted = (!initials.is_empty()).then(|| initials.to_string());
                if author.initials != wanted {
                    author.initials = wanted;
                    state.modern_authors_dirty = true;
                }
            }
            if fields.date_stated {
                target_entry.date.clone_from(&fields.date);
            }
            modern_changed = Some(part);
        }
    }
    write_changed_parts(editor, &mut state, legacy_changed, modern_changed)
}

/// Remove one comment and every reply nested under it.
///
/// # Errors
///
/// The comment does not exist, or a part cannot be written.
pub(super) fn remove_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let (at, slide_part) = addressed_slide(editor, edit.get("slide"))?;
    let slide_number = u64::try_from(at).unwrap_or(0).saturating_add(1);
    let mut state = load_state(editor, &slide_part)?;
    refuse_unreadable(&state)?;
    let list = addressable(&state);
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing_entry(edit, "comment", slide_number, list.len()));
    };
    let Some(target) = list
        .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
        .cloned()
    else {
        return Err(missing_entry(edit, "comment", slide_number, list.len()));
    };
    let changed_part = match target {
        Addressable::Legacy { part, entry } => {
            if let CommentsPart::Legacy { entries, .. } = &mut state.parts[part]
                && entry < entries.len()
            {
                entries.remove(entry);
            }
            part
        }
        Addressable::Modern { part, index } => {
            let CommentsPart::Modern { comments, .. } = &mut state.parts[part] else {
                return Err(Failure::engine());
            };
            remove_subtree(comments, index);
            part
        }
    };
    let mut write_changed = false;
    for index in 0..state.parts.len() {
        if state.parts[index].is_readable() && state.parts[index].is_empty() {
            remove_part_from_slide(editor, &state, index)?;
        } else if index == changed_part {
            write_changed = true;
        }
    }
    if write_changed {
        write_part(editor, &state, changed_part)?;
    }
    cleanup_deck_authors(editor)?;
    Ok(())
}

#[cfg(test)]
fn legacy_part_xml(part: &LegacyPart) -> String {
    legacy_part_xml_in(part, Dialect::Transitional)
}

#[cfg(test)]
fn modern_part_xml(part: &ModernPart) -> String {
    modern_part_xml_in(part, Dialect::Transitional)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::operation::{Destination, Request, execute};
    use crate::test_support::build;
    use crate::testing::{fixture, scratch};
    use serde_json::json;

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the test builds a request that owns its edits value"
    )]
    fn produced(deck: Vec<u8>, edits: Value) -> (crate::operation::Outcome, tempfile::TempDir) {
        let directory = scratch();
        let input = fixture(directory.path(), "deck.pptx", deck);
        let outcome = execute(&Request {
            operation: "pptx_edit".to_string(),
            values: json!({ "input": input.to_string_lossy(), "edits": edits })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            destination: Destination {
                directory: directory.path().to_path_buf(),
                base_name: "edited".to_string(),
            },
        });
        (outcome, directory)
    }

    fn read_text(directory: &tempfile::TempDir) -> String {
        let path = directory.path().join("edited.pptx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "edited.pptx", directory.path())
        else {
            panic!("the produced deck reads as text");
        };
        text
    }

    fn replace_part(
        deck: Vec<u8>,
        name: &str,
        mut change: impl FnMut(String) -> String,
    ) -> Vec<u8> {
        use std::io::{Cursor, Read, Write};
        let mut archive = zip::ZipArchive::new(Cursor::new(deck)).expect("a deck archive");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).expect("an archive entry");
            let entry_name = entry.name().expect("an entry name").into_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("entry bytes");
            if entry_name == name {
                let text = String::from_utf8(bytes).expect("a UTF-8 part");
                bytes = change(text).into_bytes();
            }
            writer.start_file(entry_name, options).expect("a part name");
            writer.write_all(&bytes).expect("part bytes");
        }
        writer
            .finish()
            .expect("a ZIP writer closes its archive")
            .into_inner()
    }

    #[test]
    fn a_modern_comment_and_reply_round_trip() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "add_comment", "slide": 1, "text": "A fresh note", "author": "Anna Petrova", "initials": "AP", "x_fraction": 0.5, "y_fraction": 0.5 },
                { "op": "add_comment", "slide": 1, "text": "A reply", "author": "Ivan Petrov", "reply_to": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::part(&path, "ppt/authors.xml").contains("Anna Petrova"));
        let modern = crate::test_support::part(&path, "ppt/comments/modernComment_1.xml");
        assert!(modern.contains("A reply"), "{modern}");
        assert!(modern.contains("<p188:replyLst>"), "{modern}");
        let text = read_text(&directory);
        assert!(text.contains("A fresh note"), "{text}");
        assert!(text.contains("A reply"), "{text}");
    }

    #[test]
    fn editing_a_legacy_comment_stays_legacy_and_a_reply_upgrades_it() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "edit_comment", "slide": 1, "comment": 1, "text": "Rewritten title note" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let legacy = crate::test_support::part(&path, "ppt/comments/comment1.xml");
        assert!(legacy.contains("Rewritten title note"), "{legacy}");
        assert!(
            !crate::test_support::try_part(&path, "ppt/comments/modernComment_1.xml")
                .unwrap_or_default()
                .contains("Rewritten")
        );

        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "add_comment", "slide": 1, "text": "A reply to legacy", "author": "Ivan Petrov", "reply_to": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            outcome
                .notes
                .iter()
                .any(|note| note == vocabulary().marks.get("edit_comment_upgraded")),
            "{:?}",
            outcome.notes
        );
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/comments/comment1.xml").is_none());
        assert!(
            crate::test_support::part(&path, "ppt/comments/modernComment_1.xml")
                .contains("A reply to legacy")
        );
        let text = read_text(&directory);
        assert!(text.contains("A reply to legacy"), "{text}");
    }

    #[test]
    fn removing_the_last_comment_removes_parts_and_authors() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "remove_comment", "slide": 1, "comment": 1 },
                { "op": "remove_comment", "slide": 1, "comment": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/comments/comment1.xml").is_none());
        assert!(crate::test_support::try_part(&path, "ppt/comments/modernComment_1.xml").is_none());
        assert!(crate::test_support::try_part(&path, "ppt/commentAuthors.xml").is_none());
        assert!(crate::test_support::try_part(&path, "ppt/authors.xml").is_none());
    }

    #[test]
    fn duplicate_slide_gives_the_copy_its_own_comments_part() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([{ "op": "duplicate_slide", "slide": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let original = crate::test_support::part(&path, "ppt/comments/comment1.xml");
        let copy = crate::test_support::part(&path, "ppt/comments/comment2.xml");
        assert_ne!(original, "");
        assert_eq!(original, copy);
    }

    #[test]
    fn editing_a_duplicated_slides_comment_leaves_the_original_alone() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "duplicate_slide", "slide": 1 },
                { "op": "edit_comment", "slide": 2, "comment": 1, "text": "Copy edited" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let original = crate::test_support::part(&path, "ppt/comments/comment1.xml");
        let copy = crate::test_support::part(&path, "ppt/comments/comment2.xml");
        assert!(!original.contains("Copy edited"), "{original}");
        assert!(copy.contains("Copy edited"), "{copy}");
    }

    #[test]
    fn deleting_a_slide_removes_its_comments_part() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "duplicate_slide", "slide": 1 },
                { "op": "delete_slide", "slide": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/comments/comment1.xml").is_none());
        assert!(crate::test_support::try_part(&path, "ppt/comments/comment2.xml").is_some());
        assert!(crate::test_support::try_part(&path, "ppt/commentAuthors.xml").is_some());
    }

    #[test]
    fn a_modern_comment_part_before_a_legacy_one_keeps_legacy_numbering() {
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/slides/_rels/slide1.xml.rels",
            |rels| {
                let legacy = r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/>"#;
                let modern = r#"<Relationship Id="rId6" Type="http://schemas.microsoft.com/office/2018/10/relationships/comments" Target="../comments/modernComment_1.xml"/>"#;
                rels.replace(&format!("{legacy}{modern}"), &format!("{modern}{legacy}"))
            },
        );
        let (outcome, directory) = produced(
            deck,
            json!([
                { "op": "edit_comment", "slide": 1, "comment": 1, "text": "Legacy edited" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let legacy = crate::test_support::part(&path, "ppt/comments/comment1.xml");
        assert!(legacy.contains("Legacy edited"), "{legacy}");
        let modern = crate::test_support::part(&path, "ppt/comments/modernComment_1.xml");
        assert!(!modern.contains("Legacy edited"), "{modern}");
    }

    #[test]
    fn deleting_one_of_two_slides_naming_a_part_keeps_its_comments() {
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/_rels/presentation.xml.rels",
            |rels| {
                rels.replace(
                    "</Relationships>",
                    r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#,
                )
            },
        );
        let deck = replace_part(deck, "ppt/presentation.xml", |xml| {
            xml.replace(
                r#"<p:sldId id="256" r:id="rId3"/>"#,
                r#"<p:sldId id="256" r:id="rId3"/><p:sldId id="257" r:id="rId4"/>"#,
            )
        });
        let (outcome, directory) = produced(deck, json!([{ "op": "delete_slide", "slide": 1 }]));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/slides/slide1.xml").is_some());
        assert!(crate::test_support::try_part(&path, "ppt/comments/comment1.xml").is_some());
        assert!(crate::test_support::try_part(&path, "ppt/comments/modernComment_1.xml").is_some());
        let text = read_text(&directory);
        assert!(text.contains("Needs a shorter title"), "{text}");
    }

    #[test]
    fn a_nested_reply_round_trips() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "add_comment", "slide": 1, "text": "Nested reply", "author": "Ivan Petrov", "reply_to": 3 },
                { "op": "edit_comment", "slide": 1, "comment": 4, "text": "Nested reply edited" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let modern = crate::test_support::part(&path, "ppt/comments/modernComment_1.xml");
        assert!(modern.contains("Nested reply edited"), "{modern}");
        let text = read_text(&directory);
        assert!(text.contains("Nested reply edited"), "{text}");
        assert!(text.contains("Agreed"), "{text}");
        assert!(text.contains("No author reply"), "{text}");
        assert!(text.contains("(reply to comment 3)"), "{text}");
    }

    #[test]
    fn a_comment_part_is_classified_by_its_content_whatever_its_relationship_states() {
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/slides/_rels/slide1.xml.rels",
            |rels| {
                let legacy = r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/>"#;
                let modern = r#"<Relationship Id="rId6" Type="http://schemas.microsoft.com/office/2018/10/relationships/comments" Target="../comments/modernComment_1.xml"/>"#;
                let swapped_legacy = legacy.replace("comment1.xml", "modernComment_1.xml");
                let swapped_modern = modern.replace("modernComment_1.xml", "comment1.xml");
                rels.replace(
                    &format!("{legacy}{modern}"),
                    &format!("{swapped_legacy}{swapped_modern}"),
                )
            },
        );
        let (outcome, directory) = produced(
            deck,
            json!([
                { "op": "edit_comment", "slide": 1, "comment": 1, "text": "Legacy content edited" },
                { "op": "edit_comment", "slide": 1, "comment": 2, "text": "Modern content edited" },
                { "op": "add_comment", "slide": 1, "text": "Nested modern reply", "author": "Ivan Petrov", "reply_to": 3 },
                { "op": "duplicate_slide", "slide": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let legacy = crate::test_support::part(&path, "ppt/comments/comment1.xml");
        assert!(legacy.contains("Legacy content edited"), "{legacy}");
        assert!(!legacy.contains("Modern content edited"), "{legacy}");
        let modern = crate::test_support::part(&path, "ppt/comments/modernComment_1.xml");
        assert!(modern.contains("Modern content edited"), "{modern}");
        assert!(modern.contains("Nested modern reply"), "{modern}");
        assert!(!modern.contains("Legacy content edited"), "{modern}");
        let legacy_copy = crate::test_support::part(&path, "ppt/comments/comment2.xml");
        assert!(
            legacy_copy.contains("Legacy content edited"),
            "{legacy_copy}"
        );
        let modern_copy = crate::test_support::part(&path, "ppt/comments/modernComment_2.xml");
        assert!(
            modern_copy.contains("Modern content edited"),
            "{modern_copy}"
        );
        let types = crate::test_support::part(&path, "[Content_Types].xml");
        assert!(
            types.contains(&format!(
                r#"<Override PartName="/ppt/comments/modernComment_2.xml" ContentType="{PPTX_MODERN_COMMENTS_CONTENT_TYPE}"/>"#
            )),
            "{types}"
        );
        assert!(
            types.contains(&format!(
                r#"<Override PartName="/ppt/comments/comment2.xml" ContentType="{PPTX_LEGACY_COMMENTS_CONTENT_TYPE}"/>"#
            )),
            "{types}"
        );
        let text = read_text(&directory);
        assert!(text.contains("Legacy content edited"), "{text}");
        assert!(text.contains("Modern content edited"), "{text}");
        assert!(text.contains("Nested modern reply"), "{text}");
        assert!(text.contains("(reply to comment 3)"), "{text}");
    }

    #[test]
    fn upgrading_a_legacy_comment_prunes_the_legacy_author_registry() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "add_comment", "slide": 1, "text": "Reply to legacy", "author": "Ivan Petrov", "reply_to": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/commentAuthors.xml").is_none());
        let types = crate::test_support::part(&path, "[Content_Types].xml");
        assert!(!types.contains("commentAuthors.xml"), "{types}");
        let rels = crate::test_support::part(&path, "ppt/_rels/presentation.xml.rels");
        assert!(!rels.contains("commentAuthors"), "{rels}");
        assert!(crate::test_support::try_part(&path, "ppt/authors.xml").is_some());
        assert!(types.contains("ppt/authors.xml"), "{types}");
        assert!(rels.contains(r#"Target="authors.xml""#), "{rels}");
        let text = read_text(&directory);
        assert!(text.contains("Needs a shorter title"), "{text}");
        assert!(text.contains("Reply to legacy"), "{text}");
    }

    #[test]
    fn clearing_initials_with_an_author_clears_them() {
        let (outcome, directory) = produced(
            build::pptx_comment_slide(),
            json!([
                { "op": "edit_comment", "slide": 1, "comment": 1, "author": "Anna Petrova", "initials": "" },
                { "op": "edit_comment", "slide": 1, "comment": 2, "author": "Anna Petrova", "initials": "" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let legacy = crate::test_support::part(&path, "ppt/commentAuthors.xml");
        assert!(!legacy.contains("initials=\"AP\""), "{legacy}");
        let modern = crate::test_support::part(&path, "ppt/authors.xml");
        assert!(
            !modern.contains("name=\"Anna Petrova\" initials="),
            "{modern}"
        );
        assert!(
            modern.contains("name=\"Ivan Petrov\" initials=\"IP\""),
            "{modern}"
        );
    }

    #[test]
    fn initials_without_an_author_are_refused() {
        let reason = vocabulary()
            .marks
            .get("edit_pptx_comment_initials")
            .to_string();
        for edit in [
            json!({ "op": "add_comment", "slide": 1, "text": "A note", "initials": "AP" }),
            json!({ "op": "edit_comment", "slide": 1, "comment": 4, "initials": "AB" }),
            json!({ "op": "edit_comment", "slide": 1, "comment": 4, "initials": "" }),
            json!({ "op": "edit_comment", "slide": 1, "comment": 2, "author": "", "initials": "AB" }),
        ] {
            let rendered = edit.to_string();
            let (outcome, _) = produced(build::pptx_comment_slide(), json!([edit]));
            assert_eq!(
                outcome.failure.map(|failure| failure.reason),
                Some(reason.clone()),
                "{rendered}"
            );
        }
    }

    #[test]
    fn comment_parts_match_local_names_whatever_their_prefix() {
        let legacy = r#"<x:cmLst xmlns:x="urn:legacy"><x:cm authorId="0" idx="1" dt="2026-01-01T00:00:00"><x:pos x="3" y="4"/><x:text>Legacy text</x:text></x:cm></x:cmLst>"#;
        let entries = parse_legacy_part(legacy);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].author_id.as_deref(), Some("0"));
        assert_eq!(entries[0].idx.as_deref(), Some("1"));
        assert_eq!(entries[0].date.as_deref(), Some("2026-01-01T00:00:00"));
        assert_eq!(entries[0].pos, Some(("3".to_string(), "4".to_string())));
        assert_eq!(entries[0].text, "Legacy text");

        let modern = r#"<x:cmLst xmlns:x="urn:modern" xmlns:y="http://schemas.openxmlformats.org/drawingml/2006/main"><x:cm authorId="a" idx="2" dt="2026-01-02T00:00:00"><x:pos x="5" y="6"/><x:txBody><y:p><y:r><y:t>Modern text</y:t></y:r></y:p></x:txBody></x:cm></x:cmLst>"#;
        let comments = parse_modern_part(modern);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].author_id.as_deref(), Some("a"));
        assert_eq!(comments[0].idx.as_deref(), Some("2"));
        assert_eq!(comments[0].date.as_deref(), Some("2026-01-02T00:00:00"));
        assert_eq!(comments[0].pos, Some(("5".to_string(), "6".to_string())));
        assert_eq!(comments[0].text, "Modern text");

        let legacy_authors = parse_legacy_authors(
            r#"<x:cmAuthorLst xmlns:x="urn:legacy"><x:cmAuthor id="0" name="Anna" initials="AP"/></x:cmAuthorLst>"#,
        );
        assert_eq!(legacy_authors.entries.len(), 1);
        assert_eq!(legacy_authors.entries[0].id, "0");
        assert_eq!(legacy_authors.entries[0].name, "Anna");
        assert_eq!(legacy_authors.entries[0].initials.as_deref(), Some("AP"));

        let modern_authors = parse_modern_authors(
            r#"<x:authorLst xmlns:x="urn:modern"><x:author id="a" name="Ivan" initials="IP"/></x:authorLst>"#,
        );
        assert_eq!(modern_authors.entries.len(), 1);
        assert_eq!(modern_authors.entries[0].id, "a");
        assert_eq!(modern_authors.entries[0].name, "Ivan");
        assert_eq!(modern_authors.entries[0].initials.as_deref(), Some("IP"));
    }

    #[test]
    fn malformed_and_cut_comment_parts_read_as_no_entries() {
        let malformed_legacy = r#"<p:cmLst xmlns:p="urn:p"><p:cm authorId="0" idx="1"><p:text>one</p:text></p:cm></p:wrong>"#;
        assert!(parse_legacy_part(malformed_legacy).is_empty());
        assert!(parse_legacy_authors(malformed_legacy).entries.is_empty());
        let malformed_modern =
            r#"<x:cmLst xmlns:x="urn:x"><x:cm authorId="a" idx="1"><x:txBody/></x:cm></x:wrong>"#;
        assert!(parse_modern_part(malformed_modern).is_empty());
        assert!(parse_modern_authors(malformed_modern).entries.is_empty());

        let cut_legacy = r#"<p:cmLst xmlns:p="urn:p"><p:cm authorId="0" idx="1"><p:text>one</p:text></p:cm><p:cm authorId="1""#;
        assert!(parse_legacy_part(cut_legacy).is_empty());
        let cut_modern = r#"<x:cmLst xmlns:x="urn:x"><x:cm authorId="a" idx="1"><x:txBody/></x:cm><x:cm authorId="b""#;
        assert!(parse_modern_part(cut_modern).is_empty());

        let empty_cm = r#"<p:cmLst xmlns:p="urn:p"><p:cm authorId="0" idx="1"/></p:cmLst>"#;
        assert!(parse_legacy_part(empty_cm).is_empty());
        let wrong_root = r#"<x:notCmList xmlns:x="urn:x"><x:cm authorId="0" idx="1"><x:text>one</x:text></x:cm></x:notCmList>"#;
        assert!(parse_legacy_part(wrong_root).is_empty());
    }

    #[test]
    fn an_authorless_comment_creates_no_empty_authors_part() {
        let (outcome, directory) = produced(
            build::pptx_basic(),
            json!([{ "op": "add_comment", "slide": 1, "text": "No author" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        assert!(crate::test_support::try_part(&path, "ppt/authors.xml").is_none());
    }

    #[test]
    fn a_modern_comment_edit_keeps_text_under_another_prefix() {
        let p188 = "http://schemas.microsoft.com/office/powerpoint/2018/8/main";
        let a = "http://schemas.openxmlformats.org/drawingml/2006/main";
        let modern = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><x:cmLst xmlns:x="{p188}" xmlns:y="{a}"><x:cm authorId="{{5C4A1C0A-0000-0000-0000-000000000001}}" idx="2"><x:txBody><y:p><y:r><y:t>Modern comment</y:t></y:r></y:p></x:txBody><x:replyLst><x:reply authorId="{{5C4A1C0A-0000-0000-0000-000000000002}}"><x:txBody><y:p><y:r><y:t>Agreed</y:t></y:r></y:p></x:txBody></x:reply></x:replyLst></x:cm></x:cmLst>"#
        );
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/comments/modernComment_1.xml",
            |_| modern.clone(),
        );
        let (outcome, directory) = produced(
            deck,
            json!([{ "op": "edit_comment", "slide": 1, "comment": 2, "text": "Changed" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.pptx");
        let part = crate::test_support::part(&path, "ppt/comments/modernComment_1.xml");
        assert!(part.contains("Changed"), "{part}");
        assert!(part.contains("Agreed"), "{part}");
        let text = read_text(&directory);
        assert!(text.contains("Changed"), "{text}");
        assert!(text.contains("Agreed"), "{text}");
    }

    #[test]
    fn a_modern_part_with_a_legacy_shaped_entry_keeps_its_text() {
        let xml = concat!(
            r#"<p:cmLst xmlns:p="urn:p" xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<p:cm authorId="a" idx="1"><p188:txBody><a:p><a:r><a:t>Modern</a:t></a:r></a:p></p188:txBody></p:cm>"#,
            r#"<p:cm authorId="b" idx="2"><p:text>Legacy text</p:text></p:cm></p:cmLst>"#,
        );
        let comments = parse_modern_part(xml);
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0].text, "Modern");
        assert_eq!(comments[1].text, "Legacy text");
        let out = modern_part_xml(&comments);
        assert!(out.contains("Legacy text"), "{out}");

        let self_closing = r#"<p:cmLst xmlns:p="urn:p"><p:cm authorId="a" idx="1"><p:txBody/><p:text>Legacy text</p:text></p:cm></p:cmLst>"#;
        let comments = parse_modern_part(self_closing);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "Legacy text");
        assert!(modern_part_xml(&comments).contains("Legacy text"));
    }

    #[test]
    fn legacy_text_folding_uses_the_root_prefixes() {
        let xml = format!(
            r#"<x:cmLst xmlns:x="{P188_NS}" xmlns:y="{}" xmlns:p="{}"><x:cm authorId="a" idx="1"><x:txBody><y:p><y:r><y:t>Modern</y:t></y:r></y:p></x:txBody><p:text>Legacy</p:text></x:cm></x:cmLst>"#,
            a_ns(),
            p_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        let out = modern_part_xml(&comments);
        assert!(
            out.contains("<y:p><y:r><y:t>Legacy</y:t></y:r></y:p></x:txBody>"),
            "{out}"
        );
        assert!(!out.contains("<a:p"), "{out}");
        let empty = format!(
            r#"<x:cmLst xmlns:x="{P188_NS}" xmlns:y="{}" xmlns:p="{}"><x:cm authorId="a" idx="1"><x:txBody/><p:text>Legacy</p:text></x:cm></x:cmLst>"#,
            a_ns(),
            p_ns()
        );
        let comments = parse_modern_part(&empty);
        let out = modern_part_xml(&comments);
        assert!(
            out.contains("<x:txBody><y:p><y:r><y:t>Legacy</y:t></y:r></y:p></x:txBody>"),
            "{out}"
        );
        assert!(!out.contains("<a:p"), "{out}");
    }

    #[test]
    fn legacy_text_folds_into_the_body_the_writer_wrote() {
        let xml = format!(
            r#"<x:cmLst xmlns:x="{P188_NS}" xmlns:y="{}" xmlns:p="{}"><x:cm authorId="a" idx="1"><x:txBody><y:p><y:r><y:t>Modern</y:t></y:r></y:p></x:txBody ><p:text>Legacy</p:text></x:cm></x:cmLst>"#,
            a_ns(),
            p_ns()
        );
        let comments = parse_modern_part(&xml);
        let out = modern_part_xml(&comments);
        assert!(
            out.contains("<y:p><y:r><y:t>Legacy</y:t></y:r></y:p></x:txBody >"),
            "{out}"
        );
        let body = format!(
            r#"<x:cmLst xmlns:x="{P188_NS}" xmlns:a="{}" xmlns:p="{}"><x:cm authorId="a" idx="1"><x:txBody xmlns:y="{}"><y:p sz="1"/></x:txBody><p:text>Legacy</p:text></x:cm></x:cmLst>"#,
            a_ns(),
            p_ns(),
            a_ns()
        );
        let comments = parse_modern_part(&body);
        let out = modern_part_xml(&comments);
        assert!(out.contains("<y:p sz=\"1\"/>"), "{out}");
        assert!(out.contains("<y:t>Legacy</y:t>"), "{out}");
        let shadowed = format!(
            r#"<x:cmLst xmlns:x="{P188_NS}" xmlns:a="{}" xmlns:p="{}"><x:cm authorId="a" idx="1"><x:txBody xmlns:a="urn:other"/><p:text>Legacy</p:text></x:cm></x:cmLst>"#,
            a_ns(),
            p_ns()
        );
        let comments = parse_modern_part(&shadowed);
        let out = modern_part_xml(&comments);
        assert!(
            out.contains(&format!("<a:p xmlns:a=\"{}\">", a_ns())),
            "{out}"
        );
    }

    #[test]
    fn author_and_comment_entries_keep_attributes_and_children_the_model_does_not_own() {
        let authors = parse_modern_authors(
            r#"<p188:authorLst xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main"><p188:author id="a" name="Anna" initials="AP" userId="anna@example.com" providerId="AD"><p188:ext/></p188:author></p188:authorLst>"#,
        );
        let out = modern_authors_xml(&authors);
        assert!(out.contains("userId=\"anna@example.com\""), "{out}");
        assert!(out.contains("providerId=\"AD\""), "{out}");
        assert!(out.contains("<p188:ext/>"), "{out}");

        let xml = concat!(
            r#"<p:cmLst xmlns:p="urn:p" xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<p:cm authorId="a" idx="1" custom="keep"><p188:txBody><a:p><a:r><a:t>Text</a:t></a:r></a:p></p188:txBody><p188:ext/></p:cm></p:cmLst>"#,
        );
        let comments = parse_modern_part(xml);
        let out = modern_part_xml(&comments);
        assert!(out.contains("custom=\"keep\""), "{out}");
        assert!(out.contains("<p188:ext/>"), "{out}");

        let legacy = parse_legacy_part(
            r#"<p:cmLst xmlns:p="urn:p"><p:cm authorId="a" idx="1" custom="z"><p:pos x="1" y="2"/><p:text>Legacy</p:text><p:ext/></p:cm></p:cmLst>"#,
        );
        let out = legacy_part_xml(&legacy);
        assert!(out.contains("custom=\"z\""), "{out}");
        assert!(out.contains("<p:ext/>"), "{out}");
        assert!(out.contains("Legacy"), "{out}");
    }

    #[test]
    fn a_modern_comment_with_a_nested_same_name_extension_keeps_balanced_markup() {
        let xml = concat!(
            r#"<p188:cmLst xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<p188:cm authorId="a" idx="1"><p188:txBody><a:p><a:r><a:t>Text</a:t></a:r></a:p></p188:txBody>"#,
            r#"<p188:ext><p188:ext/></p188:ext></p188:cm></p188:cmLst>"#,
        );
        let comments = parse_modern_part(xml);
        let out = modern_part_xml(&comments);
        assert!(out.contains("<p188:ext><p188:ext/></p188:ext>"), "{out}");
        let mut reader = quick_xml::Reader::from_str(&out);
        loop {
            match reader.read_event() {
                Ok(Event::Eof) => break,
                Ok(_) => {}
                Err(error) => panic!("unbalanced output: {error}: {out}"),
            }
        }
    }

    #[test]
    fn a_legacy_comment_keeps_markup_nested_in_its_text_inside_the_text() {
        let legacy = parse_legacy_part(&format!(
            r#"<p:cmLst xmlns:p="{}"><p:cm authorId="0" idx="1"><p:text><a:t>Rich</a:t></p:text><p:ext/></p:cm></p:cmLst>"#,
            p_ns()
        ));
        let out = legacy_part_xml(&legacy);
        assert!(out.contains("<p:text><a:t>Rich</a:t></p:text>"), "{out}");
        assert!(
            out.find("<p:text>").expect("text") < out.find("<p:ext/>").expect("ext"),
            "{out}"
        );
    }

    #[test]
    fn comment_parts_and_author_lists_keep_the_root_the_document_wrote() {
        let modern = parse_modern_part(&format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:a="{}" xmlns:mc="urn:mc" mc:Ignorable="x" custom="1"><p188:cm authorId="a" idx="1"><p188:txBody/></p188:cm><p188:ext/></p188:cmLst>"#,
            a_ns()
        ));
        let out = modern_part_xml(&modern);
        assert!(out.contains(r#"mc:Ignorable="x""#), "{out}");
        assert!(out.contains(r#"custom="1""#), "{out}");
        assert!(out.contains("<p188:ext/>"), "{out}");
        let legacy = parse_legacy_part(&format!(
            r#"<p:cmLst xmlns:p="{}" xmlns:mc="urn:mc" mc:Ignorable="x" custom="2"><p:cm authorId="0" idx="1"><p:text>One</p:text></p:cm><p:ext/></p:cmLst>"#,
            p_ns()
        ));
        let out = legacy_part_xml(&legacy);
        assert!(out.contains(r#"mc:Ignorable="x""#), "{out}");
        assert!(out.contains(r#"custom="2""#), "{out}");
        assert!(out.contains("<p:ext/>"), "{out}");
        let authors = parse_modern_authors(&format!(
            r#"<p188:authorLst xmlns:p188="{P188_NS}" custom="3"><p188:author id="a" name="Anna"/><p188:ext/></p188:authorLst>"#
        ));
        let out = modern_authors_xml(&authors);
        assert!(out.contains(r#"custom="3""#), "{out}");
        assert!(out.contains("<p188:ext/>"), "{out}");
    }

    #[test]
    fn a_deck_comment_index_at_the_numeric_ceiling_steps_to_a_free_value() {
        let state = SlideState {
            slide_part: "ppt/slides/slide1.xml".to_string(),
            parts: vec![CommentsPart::Legacy {
                rel_id: None,
                part: "ppt/comments/comment1.xml".to_string(),
                entries: LegacyPart {
                    root: comments::PartRoot::default(),
                    entries: vec![
                        LegacyEntry {
                            idx: Some(u64::MAX.to_string()),
                            ..LegacyEntry::default()
                        },
                        LegacyEntry {
                            idx: Some("1".to_string()),
                            ..LegacyEntry::default()
                        },
                    ],
                },
                readable: true,
            }],
            legacy_authors_part: None,
            legacy_authors: LegacyAuthors::default(),
            legacy_authors_readable: true,
            legacy_authors_dirty: false,
            modern_authors_part: None,
            modern_authors: ModernAuthors::default(),
            modern_authors_readable: true,
            modern_authors_dirty: false,
        };
        assert_eq!(next_idx(&state), "2");
    }

    #[test]
    fn a_deck_side_part_nested_past_the_depth_bound_is_not_overwritten() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep_modern = format!(
            "<p188:cmLst xmlns:p188=\"{P188_NS}\">{}{}</p188:cmLst>",
            "<p188:wrap>".repeat(max),
            "</p188:wrap>".repeat(max)
        );
        assert!(parse_modern_part_checked(&deep_modern).is_none());
        let deep_authors = format!(
            "<p188:authorLst xmlns:p188=\"{P188_NS}\">{}{}</p188:authorLst>",
            "<p188:wrap>".repeat(max),
            "</p188:wrap>".repeat(max)
        );
        assert!(parse_modern_authors_checked(&deep_authors).is_none());
    }

    #[test]
    fn a_modern_comment_reads_a_compatibility_p_text_as_its_text() {
        let xml = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:p="{}" xmlns:a="{}"><p188:cm authorId="a" idx="1"><p:text>Compat</p:text><p188:txBody/></p188:cm></p188:cmLst>"#,
            p_ns(),
            a_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "Compat");
        let out = modern_part_xml(&comments);
        assert!(!out.contains("<p:text>"), "{out}");
        assert!(out.contains("Compat"), "{out}");
    }

    #[test]
    fn a_modern_compatibility_text_folds_into_the_txbody_prefix_it_uses() {
        let xml = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:p="{}" xmlns:a="{}"><p188:cm authorId="a" idx="1"><p:text>Compat</p:text><x:txBody xmlns:x="{P188_NS}" xmlns:a="{}"><a:p><a:r><a:t>Kept</a:t></a:r></a:p></x:txBody></p188:cm></p188:cmLst>"#,
            p_ns(),
            a_ns(),
            a_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "KeptCompat");
        let out = modern_part_xml(&comments);
        assert!(out.contains("<a:t>Compat</a:t>"), "{out}");
        assert!(out.contains("</x:txBody>"), "{out}");
        let xml = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:p="{}" xmlns:a="{}"><p188:cm authorId="a" idx="1"><p:text>Compat</p:text><txBody xmlns="{P188_NS}"><a:p><a:r><a:t>Kept</a:t></a:r></a:p></txBody></p188:cm></p188:cmLst>"#,
            p_ns(),
            a_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "KeptCompat");
        let out = modern_part_xml(&comments);
        assert!(out.contains("<a:t>Compat</a:t>"), "{out}");
        assert!(out.contains("</txBody>"), "{out}");
    }

    #[test]
    fn empty_foreign_extension_children_survive_comment_rewrites() {
        let modern = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:x="urn:ext" xmlns:a="{}"><p188:cm authorId="a" idx="1"><p188:txBody/><x:ext/></p188:cm></p188:cmLst>"#,
            a_ns()
        );
        let comments = parse_modern_part(&modern);
        assert_eq!(comments.len(), 1);
        let out = modern_part_xml(&comments);
        assert!(out.contains("<x:ext/>"), "{out}");
        let legacy = format!(
            r#"<p:cmLst xmlns:p="{}" xmlns:x="urn:ext"><p:cm authorId="a" idx="1"><p:pos x="0" y="0"/><p:text>Note</p:text><x:ext/></p:cm></p:cmLst>"#,
            p_ns()
        );
        let comments = parse_legacy_part(&legacy);
        assert_eq!(comments.len(), 1);
        let out = legacy_part_xml(&comments);
        assert!(out.contains("<x:ext/>"), "{out}");
    }

    #[test]
    fn a_p188_text_is_not_a_compatibility_text() {
        let xml = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:a="{}"><p188:cm authorId="a" idx="1"><p188:text>Not compat</p188:text><p188:txBody><a:p><a:r><a:t>Real</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#,
            a_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "Real");
        let out = modern_part_xml(&comments);
        assert!(out.contains("<p188:text>Not compat</p188:text>"), "{out}");
    }

    #[test]
    fn upgrading_a_legacy_comment_refuses_an_unreadable_author_registry() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep_authors = format!(
            "<p:cmAuthorLst xmlns:p=\"{}\">{}{}</p:cmAuthorLst>",
            p_ns(),
            "<p:wrap>".repeat(max),
            "</p:wrap>".repeat(max)
        );
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/commentAuthors.xml",
            |_| deep_authors.clone(),
        );
        let (outcome, _directory) = produced(
            deck,
            json!([{
                "op": "add_comment",
                "slide": 1,
                "text": "Reply to legacy",
                "author": "Ivan Petrov",
                "reply_to": 1,
            }]),
        );
        assert!(outcome.failure.is_some());
    }

    #[test]
    fn a_foreign_extension_child_named_txbody_is_not_the_comment_body() {
        let xml = format!(
            r#"<p188:cmLst xmlns:p188="{P188_NS}" xmlns:x="urn:ext" xmlns:a="{}"><p188:cm authorId="a" idx="1"><x:txBody>Wrong</x:txBody><p188:txBody><a:p><a:r><a:t>Real</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#,
            a_ns()
        );
        let comments = parse_modern_part(&xml);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "Real");
        let out = modern_part_xml(&comments);
        assert!(out.contains("<x:txBody>Wrong</x:txBody>"), "{out}");
    }

    #[test]
    fn editing_or_removing_a_comment_refuses_an_unreadable_part() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<p188:cmLst xmlns:p188=\"{P188_NS}\">{}{}</p188:cmLst>",
            "<p188:wrap>".repeat(max),
            "</p188:wrap>".repeat(max)
        );
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/comments/modernComment_1.xml",
            |_| deep.clone(),
        );
        for edit in [
            json!({ "op": "edit_comment", "slide": 1, "comment": 1, "text": "Changed" }),
            json!({ "op": "remove_comment", "slide": 1, "comment": 1 }),
        ] {
            let (outcome, _directory) = produced(deck.clone(), json!([edit]));
            let failure = outcome
                .failure
                .expect("an unreadable comments part is refused");
            assert!(
                failure.reason.contains("ppt/comments/modernComment_1.xml"),
                "{}",
                failure.reason
            );
        }
    }

    #[test]
    fn a_comment_edit_refuses_a_modern_part_it_cannot_read() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<p188:cmLst xmlns:p188=\"{P188_NS}\"><p188:cm authorId=\"a\" idx=\"1\"><p188:txBody/></p188:cm>{}{}</p188:cmLst>",
            "<p188:wrap>".repeat(max),
            "</p188:wrap>".repeat(max)
        );
        let deck = replace_part(
            build::pptx_comment_slide(),
            "ppt/comments/modernComment_1.xml",
            |_| deep.clone(),
        );
        let (outcome, _directory) = produced(
            deck,
            json!([{ "op": "add_comment", "slide": 1, "text": "New" }]),
        );
        assert!(outcome.failure.is_some());
    }

    #[test]
    fn generated_txbody_uses_the_prefixes_the_root_declares() {
        let xml = concat!(
            r#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
            r#"xmlns:p188="urn:wrong" xmlns:a="urn:wrong2">"#,
            r#"<p:cm authorId="a" idx="1"><p:txBody><p:p><p:r><p:t>Text</p:t></p:r></p:p></p:txBody></p:cm></p:cmLst>"#,
        );
        let mut comments = parse_modern_part(xml);
        comments.entries[0].tx_body = modern_txbody("Text");
        comments.entries[0].tx_body_generated = true;
        let out = modern_part_xml(&comments);
        assert!(out.contains("<p188x1:txBody>"), "{out}");
        assert!(!out.contains("<p188:txBody>"), "{out}");
        assert!(out.contains("<ax1:p>"), "{out}");
        assert!(!out.contains("<a:p>"), "{out}");
    }
}
