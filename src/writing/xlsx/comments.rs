//! Workbook comment edits: the threaded encoding, its legacy stub, the persons registry and the
//! sheet's VML drawing.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use regex::Regex;
use serde_json::Value;

use super::super::Editor;
use super::super::comments::{self, HEADER, UsedIds, guid, remove_relationships};
use super::super::opc;
use super::super::positive_integer;
use super::super::xml;
use super::{SheetList, WorkbookSheet, cell_address, sheet_part, workbook_sheet_list};
use crate::names::Scopes;
use crate::operation::Failure;
use crate::package::address::{Accept, parse_cell};
use crate::package::family::{
    REL_COMMENTS, REL_THREADED_COMMENT, REL_VML_DRAWING, VML_DRAWING_CONTENT_TYPE,
    VML_DRAWING_REL_TYPE, WORKBOOK_PART, WORKBOOK_RELS_PART, XLSX_BASE, XLSX_COMMENTS_CONTENT_TYPE,
    XLSX_COMMENTS_PREFIX, XLSX_COMMENTS_REL_TYPE, XLSX_PERSON_CONTENT_TYPE, XLSX_PERSON_REL_TYPE,
    XLSX_PERSONS_PART, XLSX_THREADED_COMMENT_REL_TYPE, XLSX_THREADED_COMMENTS_CONTENT_TYPE,
    XLSX_THREADED_COMMENTS_PREFIX, XLSX_VML_DRAWINGS_PREFIX,
};
use crate::package::rels::Relationship;
use crate::support::{
    Step, append_entity, attr, column_letters, depth_first_by_parent, escaped_x_string,
    escaped_x_string_attribute, flatten, local_attribute, part_directory, reader_position,
    rels_part_for, resolve_part, step, tag_start, unescaped_x_string,
};
use crate::vocabulary::vocabulary;

const THREADED_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";
const VML_X_NS: &str = "urn:schemas-microsoft-com:office:excel";

fn main_ns() -> &'static str {
    vocabulary().namespaces.uri("spreadsheetml", 0)
}

static LEGACY_DRAWING_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<(?:tableParts|extLst)\b|</worksheet\s*>")
        .expect("the worksheet's tail must be a pattern")
});

#[derive(Clone, Default)]
struct LegacyComment {
    reference: String,
    author_id: Option<usize>,
    text: String,
    text_inner: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    extra_before: String,
    extra_after: String,
}

#[derive(Clone, Default)]
struct LegacyPart {
    root: comments::PartRoot,
    authors: Vec<String>,
    comments: Vec<LegacyComment>,
}

#[derive(Clone, Default)]
struct ThreadedEntry {
    reference: String,
    person_id: Option<String>,
    id: String,
    parent_id: Option<String>,
    date: Option<String>,
    text: String,
    text_inner: Option<String>,
    extra_attrs: Vec<comments::ExtraAttribute>,
    extra_before: String,
    extra_after: String,
}

type ThreadedPart = comments::Rooted<ThreadedEntry>;

#[derive(Clone, Default)]
struct Person {
    id: String,
    display_name: String,
    extra_attrs: Vec<comments::ExtraAttribute>,
    children: String,
}

type Persons = comments::Rooted<Person>;

struct SheetState {
    sheet_part: String,
    sheets: Vec<WorkbookSheet>,
    legacy_part: Option<String>,
    legacy: LegacyPart,
    legacy_readable: bool,
    threaded_part: Option<String>,
    threaded: ThreadedPart,
    threaded_readable: bool,
    persons_part: Option<String>,
    persons: Persons,
    persons_readable: bool,
    vml_part: Option<String>,
}

type LegacyCurrent = (String, Option<usize>, Vec<comments::ExtraAttribute>);

#[expect(
    clippy::too_many_lines,
    reason = "one pass over a legacy comments part captures its entries and unknown children"
)]
fn parse_legacy_checked(xml_text: &str) -> Option<LegacyPart> {
    let mut part = LegacyPart::default();
    let mut reader = Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut kind = false;
    let mut author_list_depth: Option<usize> = None;
    let mut list_depth: Option<usize> = None;
    let mut comment_depth: Option<usize> = None;
    let mut in_author = false;
    let mut author_depth = 0usize;
    let mut author_text = String::new();
    let mut current: Option<LegacyCurrent> = None;
    let mut in_text = false;
    let mut text_depth = 0usize;
    let mut text_done = false;
    let mut text_start = 0usize;
    let mut text_inner: Option<String> = None;
    let mut text = String::new();
    let mut extra_before = String::new();
    let mut extra_after = String::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut unknown_start = 0usize;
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
        match event {
            Event::Start(event) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), main_ns());
                if parent_depth == 0 {
                    if local == "comments" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                        kind = true;
                    }
                } else if parent_depth == 1 && kind && ns_ok {
                    match local {
                        "authors" => author_list_depth = Some(depth),
                        "commentList" => list_depth = Some(depth),
                        _ => {}
                    }
                } else if Some(parent_depth) == author_list_depth && ns_ok && local == "author" {
                    in_author = true;
                    author_depth = depth;
                    author_text.clear();
                } else if Some(parent_depth) == list_depth && ns_ok && local == "comment" {
                    let reference = attr(&scopes, &event, "ref").unwrap_or_default();
                    let author_id = attr(&scopes, &event, "authorId")
                        .and_then(|value| value.trim().parse::<usize>().ok());
                    let extra_attrs =
                        comments::extra_attributes(&scopes, &event, &["ref", "authorId"], None);
                    current = Some((reference, author_id, extra_attrs));
                    comment_depth = Some(depth);
                    text.clear();
                    text_inner = None;
                    extra_before.clear();
                    extra_after.clear();
                    unknown.clear();
                    in_text = false;
                    text_done = false;
                } else if let Some(cd) = comment_depth {
                    if Some(parent_depth) == Some(cd) && ns_ok && local == "text" && !in_text {
                        text_start = end_pos;
                        text_depth = depth;
                        in_text = true;
                    } else if !in_text {
                        if unknown.is_empty() {
                            unknown_start = start_pos;
                        }
                        unknown.push(local.to_string());
                    }
                }
            }
            Event::Empty(event) => {
                let parent_depth = depth;
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), main_ns());
                if parent_depth == 0 {
                    if local == "comments" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                        kind = true;
                    }
                } else if Some(parent_depth) == author_list_depth && ns_ok && local == "author" {
                    part.authors.push(String::new());
                } else if let Some(cd) = comment_depth {
                    if Some(parent_depth) == Some(cd) && ns_ok && local == "text" {
                        text_done = true;
                    } else if !in_text && unknown.is_empty() {
                        let target = if text_done {
                            &mut extra_after
                        } else {
                            &mut extra_before
                        };
                        target.push_str(&xml_text[start_pos..end_pos]);
                    }
                }
            }
            Event::Text(event) => {
                if in_author {
                    author_text.push_str(&event.xml10_content());
                } else if in_text {
                    text.push_str(&event.xml10_content());
                }
            }
            Event::GeneralRef(event) => {
                if in_author {
                    append_entity(&mut author_text, &event);
                } else if in_text {
                    append_entity(&mut text, &event);
                }
            }
            Event::End(event) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                let local = event.local_name();
                let local = local.as_ref();
                if in_author && closing_depth == author_depth && local == "author" {
                    in_author = false;
                    part.authors
                        .push(unescaped_x_string(&author_text).into_owned());
                } else if let Some(cd) = comment_depth {
                    if in_text && closing_depth == text_depth && local == "text" {
                        let close = tag_start(xml_text, previous, end_pos);
                        if let Some(raw) = xml_text.get(text_start..close)
                            && raw.contains('<')
                        {
                            text_inner = Some(raw.to_string());
                        }
                        in_text = false;
                        text_done = true;
                    } else if !in_text
                        && !unknown.is_empty()
                        && unknown.last().is_some_and(|held| held == local)
                    {
                        unknown.pop();
                        if unknown.is_empty() {
                            let target = if text_done {
                                &mut extra_after
                            } else {
                                &mut extra_before
                            };
                            target.push_str(&xml_text[unknown_start..end_pos]);
                        }
                    } else if closing_depth == cd && local == "comment" {
                        if let Some((reference, author_id, extra_attrs)) = current.take() {
                            let text = unescaped_x_string(&text).into_owned();
                            if !flatten(&text).is_empty() {
                                part.comments.push(LegacyComment {
                                    reference,
                                    author_id,
                                    text,
                                    text_inner: text_inner.take(),
                                    extra_attrs,
                                    extra_before: std::mem::take(&mut extra_before),
                                    extra_after: std::mem::take(&mut extra_after),
                                });
                            }
                        }
                        comment_depth = None;
                    }
                } else if Some(closing_depth) == author_list_depth && local == "authors" {
                    author_list_depth = None;
                } else if Some(closing_depth) == list_depth && local == "commentList" {
                    list_depth = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    if !kind {
        return None;
    }
    part.root =
        comments::PartRoot::capture(xml_text, "comments", main_ns(), &["authors", "commentList"])?;
    Some(part)
}

#[cfg(test)]
fn parse_legacy(xml_text: &str) -> LegacyPart {
    parse_legacy_checked(xml_text).unwrap_or_default()
}

#[expect(
    clippy::format_push_string,
    reason = "the legacy comment markup reads plainly as it stands"
)]
fn legacy_xml(part: &LegacyPart) -> String {
    let mut root = part
        .root
        .clone()
        .or_fresh(&format!("<comments xmlns=\"{}\">", main_ns()), "comments");
    let prefix = root.prefix(main_ns(), "");
    let mut out = String::new();
    out.push_str(&format!("<{prefix}authors>"));
    for author in &part.authors {
        out.push_str(&format!(
            "<{prefix}author>{}</{prefix}author>",
            escaped_x_string(author)
        ));
    }
    out.push_str(&format!("</{prefix}authors><{prefix}commentList>"));
    for comment in &part.comments {
        let mut attrs = comment
            .author_id
            .map_or_else(String::new, |id| format!(" authorId=\"{id}\""));
        attrs.push_str(&comments::extra_attributes_xml(&comment.extra_attrs));
        let inner = comment
            .text_inner
            .clone()
            .unwrap_or_else(|| escaped_x_string(&comment.text));
        out.push_str(&format!(
            "<{prefix}comment ref=\"{}\"{attrs}>{}<{prefix}text>{inner}</{prefix}text>{}</{prefix}comment>",
            escaped_x_string_attribute(&comment.reference),
            comment.extra_before,
            comment.extra_after
        ));
    }
    out.push_str(&format!("</{prefix}commentList>"));
    root.render(&out)
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over a threaded comments part captures its entries and unknown children"
)]
fn parse_threaded_checked(xml_text: &str) -> Option<ThreadedPart> {
    let mut part = ThreadedPart::default();
    let mut reader = Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut kind = false;
    let mut entry_depth: Option<usize> = None;
    let mut current: Option<ThreadedEntry> = None;
    let mut in_text = false;
    let mut text_depth = 0usize;
    let mut text_done = false;
    let mut text_start = 0usize;
    let mut text_inner: Option<String> = None;
    let mut text = String::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut unknown_start = 0usize;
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
        match event {
            Event::Start(event) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), THREADED_NS);
                if parent_depth == 0 {
                    if local == "ThreadedComments" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                        kind = true;
                    }
                } else if parent_depth == 1 && kind && ns_ok && local == "threadedComment" {
                    current = Some(ThreadedEntry {
                        reference: attr(&scopes, &event, "ref").unwrap_or_default(),
                        person_id: attr(&scopes, &event, "personId")
                            .filter(|value| !value.is_empty()),
                        id: attr(&scopes, &event, "id")
                            .map(|value| value.trim().to_owned())
                            .unwrap_or_default(),
                        parent_id: attr(&scopes, &event, "parentId")
                            .map(|value| value.trim().to_owned())
                            .filter(|value| !value.is_empty()),
                        date: attr(&scopes, &event, "dt").filter(|value| !value.is_empty()),
                        text: String::new(),
                        text_inner: None,
                        extra_attrs: comments::extra_attributes(
                            &scopes,
                            &event,
                            &["ref", "personId", "id", "parentId", "dt"],
                            None,
                        ),
                        extra_before: String::new(),
                        extra_after: String::new(),
                    });
                    entry_depth = Some(depth);
                    text.clear();
                    text_inner = None;
                    unknown.clear();
                    in_text = false;
                    text_done = false;
                } else if let Some(ed) = entry_depth {
                    if Some(parent_depth) == Some(ed) && ns_ok && local == "text" && !in_text {
                        text_start = end_pos;
                        text_depth = depth;
                        in_text = true;
                    } else if !in_text {
                        if unknown.is_empty() {
                            unknown_start = start_pos;
                        }
                        unknown.push(local.to_string());
                    }
                }
            }
            Event::Empty(event) => {
                let parent_depth = depth;
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), THREADED_NS);
                if parent_depth == 0 {
                    if local == "ThreadedComments" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                        kind = true;
                    }
                } else if let Some(ed) = entry_depth
                    && current.is_some()
                {
                    if Some(parent_depth) == Some(ed) && ns_ok && local == "text" {
                        text_done = true;
                    } else if !in_text
                        && unknown.is_empty()
                        && let Some(entry) = current.as_mut()
                    {
                        let target = if text_done {
                            &mut entry.extra_after
                        } else {
                            &mut entry.extra_before
                        };
                        target.push_str(&xml_text[start_pos..end_pos]);
                    }
                }
            }
            Event::Text(event) if in_text => text.push_str(&event.xml10_content()),
            Event::GeneralRef(event) if in_text => append_entity(&mut text, &event),
            Event::End(event) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                let local = event.local_name();
                let local = local.as_ref();
                if let Some(ed) = entry_depth {
                    if in_text && closing_depth == text_depth && local == "text" {
                        let close = tag_start(xml_text, previous, end_pos);
                        if let Some(raw) = xml_text.get(text_start..close)
                            && raw.contains('<')
                        {
                            text_inner = Some(raw.to_string());
                        }
                        in_text = false;
                        text_done = true;
                    } else if !in_text
                        && !unknown.is_empty()
                        && unknown.last().is_some_and(|held| held == local)
                    {
                        unknown.pop();
                        if unknown.is_empty()
                            && let Some(entry) = current.as_mut()
                        {
                            let target = if text_done {
                                &mut entry.extra_after
                            } else {
                                &mut entry.extra_before
                            };
                            target.push_str(&xml_text[unknown_start..end_pos]);
                        }
                    } else if closing_depth == ed && local == "threadedComment" {
                        if let Some(mut entry) = current.take() {
                            entry.text = unescaped_x_string(&text).into_owned();
                            entry.text_inner = text_inner.take();
                            if !flatten(&entry.text).is_empty() {
                                part.entries.push(entry);
                            }
                        }
                        entry_depth = None;
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    if !kind {
        return None;
    }
    ensure_threaded_ids(&mut part.entries);
    part.root = comments::PartRoot::capture(
        xml_text,
        "ThreadedComments",
        THREADED_NS,
        &["threadedComment"],
    )?;
    Some(part)
}

#[cfg(test)]
fn parse_threaded(xml_text: &str) -> ThreadedPart {
    parse_threaded_checked(xml_text).unwrap_or_default()
}

fn ensure_threaded_ids(entries: &mut [ThreadedEntry]) {
    let mut used = UsedIds::new(
        entries
            .iter()
            .map(|entry| entry.id.clone())
            .filter(|id| !id.is_empty()),
    );
    for (index, entry) in entries.iter_mut().enumerate() {
        if entry.id.is_empty() {
            let seed = format!(
                "xlsx-thread:{}:{}:{}:{index}",
                entry.reference,
                entry.person_id.as_deref().unwrap_or(""),
                entry.text
            );
            let id = guid(&seed, &used);
            used.insert(&id);
            entry.id = id;
        }
    }
}

#[expect(
    clippy::format_push_string,
    reason = "the threaded comment markup reads plainly as it stands"
)]
fn threaded_xml(part: &ThreadedPart) -> String {
    let mut root = part.root.clone().or_fresh(
        &format!("<ThreadedComments xmlns=\"{THREADED_NS}\">"),
        "ThreadedComments",
    );
    let prefix = root.prefix(THREADED_NS, "");
    let mut out = String::new();
    for entry in &part.entries {
        let mut attrs = format!(" ref=\"{}\"", escaped_x_string_attribute(&entry.reference));
        if let Some(person) = entry.person_id.as_deref() {
            attrs.push_str(&format!(
                " personId=\"{}\"",
                escaped_x_string_attribute(person)
            ));
        }
        attrs.push_str(&format!(
            " id=\"{}\"",
            escaped_x_string_attribute(&entry.id)
        ));
        if let Some(parent) = entry.parent_id.as_deref() {
            attrs.push_str(&format!(
                " parentId=\"{}\"",
                escaped_x_string_attribute(parent)
            ));
        }
        if let Some(date) = entry.date.as_deref() {
            attrs.push_str(&format!(" dt=\"{}\"", escaped_x_string_attribute(date)));
        }
        attrs.push_str(&comments::extra_attributes_xml(&entry.extra_attrs));
        let inner = entry
            .text_inner
            .clone()
            .unwrap_or_else(|| escaped_x_string(&entry.text));
        out.push_str(&format!(
            "<{prefix}threadedComment{attrs}>{}<{prefix}text>{inner}</{prefix}text>{}</{prefix}threadedComment>",
            entry.extra_before,
            entry.extra_after
        ));
    }
    root.render(&out)
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the persons part captures its entries and unknown children"
)]
fn parse_persons_checked(xml_text: &str) -> Option<Persons> {
    let mut persons = Persons::default();
    let mut reader = Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut root_ns: Option<String> = None;
    let mut depth = 0usize;
    let mut pending: Vec<(usize, Person, usize)> = Vec::new();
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
            Event::Start(event) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), THREADED_NS);
                if parent_depth == 0 {
                    if local == "personList" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                    }
                } else if parent_depth == 1 && ns_ok && local == "person" {
                    let (Some(id), Some(display_name)) = (
                        attr(&scopes, event, "id"),
                        attr(&scopes, event, "displayName"),
                    ) else {
                        buffer.clear();
                        previous = end_pos;
                        continue;
                    };
                    pending.push((
                        end_pos,
                        Person {
                            id,
                            display_name: unescaped_x_string(&display_name).into_owned(),
                            extra_attrs: comments::extra_attributes(
                                &scopes,
                                event,
                                &["id", "displayName"],
                                None,
                            ),
                            children: String::new(),
                        },
                        depth,
                    ));
                }
            }
            Event::Empty(event) => {
                let parent_depth = depth;
                let local = event.local_name();
                let local = local.as_ref();
                let name = event.name();
                let ns_ok =
                    comments::in_namespace(&scopes, name.as_ref(), root_ns.as_deref(), THREADED_NS);
                if parent_depth == 0 {
                    if local == "personList" {
                        root_ns = scopes.namespace_uri(name.as_ref()).map(str::to_string);
                    }
                } else if parent_depth == 1 && ns_ok && local == "person" {
                    let (Some(id), Some(display_name)) = (
                        attr(&scopes, event, "id"),
                        attr(&scopes, event, "displayName"),
                    ) else {
                        buffer.clear();
                        previous = end_pos;
                        continue;
                    };
                    persons.entries.push(Person {
                        id,
                        display_name: unescaped_x_string(&display_name).into_owned(),
                        extra_attrs: comments::extra_attributes(
                            &scopes,
                            event,
                            &["id", "displayName"],
                            None,
                        ),
                        children: String::new(),
                    });
                }
            }
            Event::End(event) => {
                let closing_depth = depth;
                depth = depth.saturating_sub(1);
                if event.local_name().as_ref() == "person"
                    && pending
                        .last()
                        .is_some_and(|(_, _, person_depth)| *person_depth == closing_depth)
                    && let Some((open_end, mut person, _)) = pending.pop()
                {
                    let close = tag_start(xml_text, previous, end_pos);
                    person.children = xml_text.get(open_end..close).unwrap_or("").to_string();
                    persons.entries.push(person);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    persons.root = comments::PartRoot::capture(xml_text, "personList", THREADED_NS, &["person"])?;
    Some(persons)
}

#[cfg(test)]
fn parse_persons(xml_text: &str) -> Persons {
    parse_persons_checked(xml_text).unwrap_or_default()
}

fn person_xml(prefix: &str, person: &Person) -> String {
    let mut attrs = format!(
        " id=\"{}\" displayName=\"{}\"",
        escaped_x_string_attribute(&person.id),
        escaped_x_string_attribute(&person.display_name)
    );
    attrs.push_str(&comments::extra_attributes_xml(&person.extra_attrs));
    if person.children.is_empty() {
        format!("<{prefix}person{attrs}/>")
    } else {
        format!(
            "<{prefix}person{attrs}>{}</{prefix}person>",
            person.children
        )
    }
}

fn persons_xml(persons: &Persons) -> String {
    let mut root = persons.root.clone().or_fresh(
        &format!("<personList xmlns=\"{THREADED_NS}\">"),
        "personList",
    );
    let prefix = root.prefix(THREADED_NS, "");
    let mut out = String::new();
    for person in &persons.entries {
        out.push_str(&person_xml(&prefix, person));
    }
    root.render(&out)
}

fn order_thread_indices(entries: &[ThreadedEntry], cell_indices: &[usize]) -> Vec<usize> {
    let index_by_id: HashMap<&str, usize> = cell_indices
        .iter()
        .enumerate()
        .map(|(local, &index)| (entries[index].id.as_str(), local))
        .collect();
    let parents: Vec<Option<usize>> = cell_indices
        .iter()
        .enumerate()
        .map(|(local, &index)| {
            entries[index]
                .parent_id
                .as_deref()
                .and_then(|parent| index_by_id.get(parent).copied())
                .filter(|parent| *parent != local)
        })
        .collect();
    depth_first_by_parent(&parents)
        .into_iter()
        .map(|(local, _)| cell_indices[local])
        .collect()
}

fn thread_indices_for_cell(entries: &[ThreadedEntry], cell: &str) -> Vec<usize> {
    let cell_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.reference == cell)
        .map(|(index, _)| index)
        .collect();
    order_thread_indices(entries, &cell_indices)
}

fn normalize_threaded(entries: &mut Vec<ThreadedEntry>) {
    let mut cells: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let key = entry.reference.clone();
        if let Some(group) = groups.get_mut(&key) {
            group.push(index);
        } else {
            cells.push(key.clone());
            groups.insert(key, vec![index]);
        }
    }
    let old = std::mem::take(entries);
    for cell in cells {
        let Some(indices) = groups.remove(&cell) else {
            continue;
        };
        for index in order_thread_indices(&old, &indices) {
            entries.push(old[index].clone());
        }
    }
}

#[expect(
    clippy::format_push_string,
    reason = "the stub text reads plainly as it stands"
)]
fn stub_text(entries: &[&ThreadedEntry]) -> String {
    let mut out = String::from("[Threaded comment]");
    for entry in entries {
        let lead = if entry.parent_id.is_some() {
            "Reply"
        } else {
            "Comment"
        };
        out.push_str(&format!("\n{lead}: {}", flatten(&entry.text)));
    }
    out
}

fn person_display_name(persons: &Persons, person_id: Option<&str>) -> Option<String> {
    let id = person_id?;
    persons
        .entries
        .iter()
        .find(|person| person.id == id)
        .map(|person| person.display_name.clone())
}

fn author_id_for(authors: &mut Vec<String>, author: &str) -> usize {
    if let Some(index) = authors.iter().position(|held| held == author) {
        return index;
    }
    authors.push(author.to_string());
    authors.len().saturating_sub(1)
}

fn person_for(persons: &mut Persons, author: &str) -> String {
    if let Some(person) = persons
        .entries
        .iter()
        .find(|person| person.display_name == author)
    {
        return person.id.clone();
    }
    let used = UsedIds::new(persons.entries.iter().map(|person| person.id.clone()));
    let id = guid(&format!("xlsx-person:{author}"), &used);
    persons.entries.push(Person {
        id: id.clone(),
        display_name: author.to_string(),
        extra_attrs: Vec::new(),
        children: String::new(),
    });
    id
}

fn cell_label(row: u64, column: usize) -> String {
    format!("{}{row}", column_letters(column))
}

fn parse_label(reference: &str) -> Option<(u64, usize)> {
    let parsed = parse_cell(reference, Accept::EDIT)?;
    let column = parsed.column.as_ref()?.text;
    let row = parsed.row.as_ref()?.text.parse::<u64>().ok()?;
    let column = crate::package::address::column_value(column)?;
    Some((row, column))
}

fn target_sheet(editor: &mut Editor, edit: &Value) -> Result<super::SheetRef, Failure> {
    if let Some(name) = edit.get("sheet").and_then(Value::as_str) {
        return sheet_part(editor, Some(name));
    }
    let SheetList { workbook, sheets } = workbook_sheet_list(editor)?;
    let Some(entry) = sheets.first().cloned() else {
        return Err(Failure::usage(
            vocabulary().marks.get("edit_sheet_none").to_string(),
        ));
    };
    if !editor.holds(&entry.part) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_sheet_no_part",
            &[("name", &super::quoted(&entry.name)), ("part", &entry.part)],
        )));
    }
    Ok(super::SheetRef {
        part: entry.part,
        name: entry.name,
        index: 0,
        sheets,
        workbook: workbook.unwrap_or_default(),
    })
}

fn resolve_related(rels: &[Relationship], base: &str, suffix: &str) -> Option<String> {
    rels.iter()
        .find(|rel| !rel.external && rel.kind.ends_with(suffix))
        .map(|rel| resolve_part(base, &rel.target))
}

fn sheet_comment_parts(rels: &[Relationship], base: &str) -> Vec<String> {
    rels.iter()
        .filter(|rel| {
            !rel.external
                && [REL_COMMENTS, REL_THREADED_COMMENT, REL_VML_DRAWING]
                    .into_iter()
                    .any(|suffix| rel.kind.ends_with(suffix))
        })
        .map(|rel| resolve_part(base, &rel.target))
        .collect()
}

fn references_part(rels: &[Relationship], base: &str, parts: &[String]) -> Option<String> {
    rels.iter().filter(|rel| !rel.external).find_map(|rel| {
        let target = resolve_part(base, &rel.target);
        parts
            .iter()
            .find(|part| part.eq_ignore_ascii_case(&target))
            .cloned()
    })
}

fn load_state(
    editor: &mut Editor,
    sheet_part: &str,
    sheets: Vec<WorkbookSheet>,
) -> Result<SheetState, Failure> {
    let sheet_rels_text = editor.read(&rels_part_for(sheet_part))?.unwrap_or_default();
    let sheet_rels = opc::relationships(&sheet_rels_text);
    load_state_with_rels(editor, sheet_part, sheets, &sheet_rels)
}

fn load_state_with_rels(
    editor: &mut Editor,
    sheet_part: &str,
    sheets: Vec<WorkbookSheet>,
    sheet_rels: &[Relationship],
) -> Result<SheetState, Failure> {
    let base = part_directory(sheet_part);
    let legacy_part = resolve_related(sheet_rels, base, REL_COMMENTS);
    let (legacy, legacy_readable) = match legacy_part.as_deref() {
        Some(part) => match editor.read(part)? {
            Some(text) => match parse_legacy_checked(&text) {
                Some(parsed) => (parsed, true),
                None => (LegacyPart::default(), false),
            },
            None => (LegacyPart::default(), true),
        },
        None => (LegacyPart::default(), true),
    };
    let threaded_part = resolve_related(sheet_rels, base, REL_THREADED_COMMENT);
    let (threaded, threaded_readable) = match threaded_part.as_deref() {
        Some(part) => match editor.read(part)? {
            Some(text) => match parse_threaded_checked(&text) {
                Some(parsed) => (parsed, true),
                None => (ThreadedPart::default(), false),
            },
            None => (ThreadedPart::default(), true),
        },
        None => (ThreadedPart::default(), true),
    };
    let workbook_rels_text = editor.read(WORKBOOK_RELS_PART)?.unwrap_or_default();
    let workbook_rels = opc::relationships(&workbook_rels_text);
    let persons_part = resolve_related(
        &workbook_rels,
        XLSX_BASE,
        crate::package::family::REL_PERSON,
    );
    let (persons, persons_readable) = match persons_part.as_deref() {
        Some(part) => match editor.read(part)? {
            Some(text) => match parse_persons_checked(&text) {
                Some(parsed) => (parsed, true),
                None => (Persons::default(), false),
            },
            None => (Persons::default(), true),
        },
        None => (Persons::default(), true),
    };
    let vml_part = resolve_related(sheet_rels, base, REL_VML_DRAWING);
    Ok(SheetState {
        sheet_part: sheet_part.to_string(),
        sheets,
        legacy_part,
        legacy,
        legacy_readable,
        threaded_part,
        threaded,
        threaded_readable,
        persons_part,
        persons,
        persons_readable,
        vml_part,
    })
}

fn refuse_unreadable(state: &SheetState) -> Result<(), Failure> {
    if let Some(part) = state.legacy_part.as_deref()
        && !state.legacy_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    if let Some(part) = state.threaded_part.as_deref()
        && !state.threaded_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    Ok(())
}

fn shared_shift_part(
    editor: &mut Editor,
    sheet_part: &str,
    sheet_rels: &[Relationship],
    sheets: &[WorkbookSheet],
) -> Result<Option<String>, Failure> {
    let targets = sheet_comment_parts(sheet_rels, part_directory(sheet_part));
    if targets.is_empty() {
        return Ok(None);
    }
    for other in sheets {
        if other.part.eq_ignore_ascii_case(sheet_part) {
            continue;
        }
        let other_rels_text = editor
            .read(&rels_part_for(&other.part))?
            .unwrap_or_default();
        let other_base = part_directory(&other.part);
        if let Some(part) =
            references_part(&opc::relationships(&other_rels_text), other_base, &targets)
        {
            return Ok(Some(part));
        }
    }
    Ok(None)
}

/// Refuse a shift that would move a comments, threaded-comments or VML part another sheet also
/// references, because its comments cannot be attributed to one sheet.
pub(super) fn check_shift_parts(
    editor: &mut Editor,
    sheet: &WorkbookSheet,
    sheets: &[WorkbookSheet],
) -> Result<(), Failure> {
    let rels_text = editor
        .read(&rels_part_for(&sheet.part))?
        .unwrap_or_default();
    let rels = opc::relationships(&rels_text);
    if let Some(part) = shared_shift_part(editor, &sheet.part, &rels, sheets)? {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_shift_shared_part", &[("name", &part)]),
        ));
    }
    let state = load_state_with_rels(editor, &sheet.part, sheets.to_vec(), &rels)?;
    refuse_unreadable(&state)?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Addressable {
    Legacy(usize),
    Threaded(usize),
}

fn cell_comments(state: &SheetState, cell: &str) -> Vec<Addressable> {
    let thread_indices = thread_indices_for_cell(&state.threaded, cell);
    let thread_texts: Vec<String> = thread_indices
        .iter()
        .map(|index| state.threaded[*index].text.clone())
        .collect();
    let mut out = Vec::new();
    for (index, comment) in state.legacy.comments.iter().enumerate() {
        if comment.reference != cell {
            continue;
        }
        if crate::package::threaded::is_stub_of(&comment.text, &thread_texts) {
            continue;
        }
        out.push(Addressable::Legacy(index));
    }
    for index in thread_indices {
        out.push(Addressable::Threaded(index));
    }
    out
}

fn missing(edit: &Value, field: &str, cell: &str, count: usize) -> Failure {
    comments::missing_comment(
        "edit_xlsx_comment_missing",
        edit,
        field,
        Some(("cell", cell)),
        count,
    )
}

fn refuse_initials(edit: &Value) -> Result<(), Failure> {
    if edit.get("initials").is_some_and(|value| !value.is_null()) {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .get("edit_xlsx_comment_initials")
                .to_string(),
        ));
    }
    Ok(())
}

fn remove_part(editor: &mut Editor, part: &str) -> Result<(), Failure> {
    editor.remove(part);
    opc::remove_override(editor, part)
}

fn remove_sheet_rel(
    editor: &mut Editor,
    sheet_part: &str,
    suffix: &'static str,
) -> Result<(), Failure> {
    let rels_part = rels_part_for(sheet_part);
    remove_relationships(editor, &rels_part, |rel| {
        !rel.external && rel.kind.ends_with(suffix)
    })
}

fn remove_workbook_rel(editor: &mut Editor, suffix: &'static str) -> Result<(), Failure> {
    remove_relationships(editor, WORKBOOK_RELS_PART, |rel| {
        !rel.external && rel.kind.ends_with(suffix)
    })
}

fn set_legacy_drawing(editor: &mut Editor, sheet_part: &str, rel_id: &str) -> Result<(), Failure> {
    editor.part_edit(sheet_part, |xml_text| {
        let namespaced = opc::with_relationship_namespace(xml_text, "worksheet");
        let element = format!("<legacyDrawing r:id=\"{rel_id}\"/>");
        if let Some(found) = xml::element_pattern("legacyDrawing").find(&namespaced) {
            return Ok(format!(
                "{}{}{}",
                &namespaced[..found.start()],
                element,
                &namespaced[found.end()..]
            ));
        }
        let Some(at) = LEGACY_DRAWING_BEFORE.find(&namespaced) else {
            return Ok(namespaced);
        };
        Ok(format!(
            "{}{}{}",
            &namespaced[..at.start()],
            element,
            &namespaced[at.start()..]
        ))
    })
}

fn remove_legacy_drawing(editor: &mut Editor, sheet_part: &str) -> Result<(), Failure> {
    editor.part_edit(sheet_part, |xml_text| {
        let spans: Vec<(usize, usize)> = xml::element_pattern("legacyDrawing")
            .find_iter(xml_text)
            .map(|found| (found.start(), found.end()))
            .collect();
        let mut out = xml_text.to_string();
        for (start, end) in spans.into_iter().rev() {
            out.replace_range(start..end, "");
        }
        Ok(out)
    })
}

fn commented_cells(state: &SheetState) -> Vec<String> {
    let mut seen: HashSet<(u64, usize)> = HashSet::new();
    let mut positions: Vec<(u64, usize)> = Vec::new();
    let mut add = |reference: &str| {
        let Some((row, column)) = parse_label(reference) else {
            return;
        };
        if seen.insert((row, column)) {
            positions.push((row, column));
        }
    };
    for comment in &state.legacy.comments {
        add(&comment.reference);
    }
    for entry in state.threaded.iter() {
        add(&entry.reference);
    }
    positions.sort_unstable();
    positions
        .into_iter()
        .map(|(row, column)| cell_label(row, column))
        .collect()
}

struct VmlChild {
    start: usize,
    end: usize,
    local: String,
    is_note: bool,
    shape_id: Option<u64>,
    row: Option<u64>,
    column: Option<u64>,
    note_shapetype: bool,
}

struct VmlDocument {
    prefix: String,
    suffix: String,
    open: String,
    open_end: usize,
    close_start: usize,
    close: String,
    self_closing: bool,
    children: Vec<VmlChild>,
}

fn shape_id_of(event: &BytesStart<'_>) -> Option<u64> {
    local_attribute(event, "id")?
        .strip_prefix("_x0000_s")?
        .parse()
        .ok()
}

fn is_note_shapetype(event: &BytesStart<'_>) -> bool {
    event.local_name().as_ref() == "shapetype"
        && (local_attribute(event, "id").is_some_and(|id| id == "_x0000_t202")
            || local_attribute(event, "spt").is_some_and(|value| value.trim() == "202"))
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over a VML drawing records its root, children and note identity"
)]
fn parse_vml(xml_text: &str) -> Option<VmlDocument> {
    let mut reader = Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut previous = 0usize;
    let mut depth = 0usize;
    let mut root_start = None;
    let mut open_end = None;
    let mut open = None;
    let mut close_start = None;
    let mut close_end = None;
    let mut close = None;
    let mut self_closing = false;
    let mut root_closed = false;
    let mut children: Vec<VmlChild> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut capture: Option<(usize, bool)> = None;
    let mut captured = String::new();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Cut | Step::Malformed(_) => return None,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(xml_text, previous, end_pos);
        match &event {
            Event::Start(start) => {
                if depth == 0 {
                    root_start = Some(start_pos);
                    open_end = Some(end_pos);
                    open = Some(xml_text.get(start_pos..end_pos)?.to_string());
                } else if depth == 1 {
                    let index = children.len();
                    children.push(VmlChild {
                        start: start_pos,
                        end: end_pos,
                        local: start.local_name().as_ref().to_string(),
                        is_note: false,
                        shape_id: shape_id_of(start),
                        row: None,
                        column: None,
                        note_shapetype: is_note_shapetype(start),
                    });
                    stack.push(index);
                } else if let Some(&index) = stack.last() {
                    match start.local_name().as_ref() {
                        "ClientData" => {
                            if local_attribute(start, "ObjectType")
                                .is_some_and(|kind| kind.eq_ignore_ascii_case("Note"))
                            {
                                children[index].is_note = true;
                            }
                        }
                        "Row" => {
                            capture = Some((index, false));
                            captured.clear();
                        }
                        "Column" => {
                            capture = Some((index, true));
                            captured.clear();
                        }
                        _ => {}
                    }
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(start) => {
                if depth == 0 {
                    let qname = start.name().as_ref().to_string();
                    root_start = Some(start_pos);
                    open_end = Some(end_pos);
                    open = Some(xml_text.get(start_pos..end_pos)?.to_string());
                    close_start = Some(end_pos);
                    close_end = Some(end_pos);
                    close = Some(format!("</{qname}>"));
                    self_closing = true;
                    root_closed = true;
                    break;
                }
                if depth == 1 {
                    children.push(VmlChild {
                        start: start_pos,
                        end: end_pos,
                        local: start.local_name().as_ref().to_string(),
                        is_note: false,
                        shape_id: shape_id_of(start),
                        row: None,
                        column: None,
                        note_shapetype: is_note_shapetype(start),
                    });
                } else if let Some(&index) = stack.last()
                    && start.local_name().as_ref() == "ClientData"
                    && local_attribute(start, "ObjectType")
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("Note"))
                {
                    children[index].is_note = true;
                }
            }
            Event::Text(text) => {
                if capture.is_some() {
                    captured.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                if capture.is_some() {
                    append_entity(&mut captured, reference);
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    return None;
                }
                if depth == 1 {
                    close_start = Some(start_pos);
                    close_end = Some(end_pos);
                    close = Some(xml_text.get(start_pos..end_pos)?.to_string());
                    root_closed = true;
                    break;
                }
                if let Some((index, is_column)) = capture.take() {
                    if let Ok(value) = captured.trim().parse::<u64>() {
                        if is_column {
                            children[index].column = Some(value);
                        } else {
                            children[index].row = Some(value);
                        }
                    }
                    captured.clear();
                }
                if depth == 2 {
                    let index = stack.pop()?;
                    children[index].end = end_pos;
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    if !root_closed {
        return None;
    }
    let root_start = root_start?;
    let open_end = open_end?;
    let close_start = close_start?;
    let close_end = close_end?;
    let open = open?;
    let close = close?;
    Some(VmlDocument {
        prefix: xml_text[..root_start].to_string(),
        suffix: xml_text[close_end..].to_string(),
        open,
        open_end,
        close_start,
        close,
        self_closing,
        children,
    })
}

fn vml_open_with_namespaces(mut open: String) -> String {
    for (prefix, uri) in [
        ("v", vocabulary().namespaces.uri("v", 0)),
        ("o", vocabulary().namespaces.uri("o", 0)),
        ("x", VML_X_NS),
    ] {
        let name = format!("xmlns:{prefix}");
        if xml::attribute_value(&open, &name).is_none() {
            open = xml::set_xml_attribute(&open, &name, Some(uri));
        }
    }
    open
}

fn vml_note_shape(cell: &str, shape_id: u64) -> Option<String> {
    let (row, column) = parse_label(cell)?;
    let row0 = row.saturating_sub(1);
    Some(format!(
        "<v:shape id=\"_x0000_s{shape_id}\" type=\"#_x0000_t202\" style=\"visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{column}, 15, {row0}, 10, {}, 15, {}, 10</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row0}</x:Row><x:Column>{column}</x:Column></x:ClientData></v:shape>",
        column.saturating_add(2),
        row0.saturating_add(3)
    ))
}

fn vml_shapelayout() -> &'static str {
    "<o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout>"
}

fn vml_note_shapetype() -> &'static str {
    "<v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>"
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass classifies the existing children and rebuilds the VML drawing"
)]
fn vml_xml(
    cells: &[String],
    existing: Option<&str>,
    shared: bool,
    other_cells: &HashSet<(u64, usize)>,
) -> Option<(String, bool)> {
    let current: HashSet<(u64, usize)> =
        cells.iter().filter_map(|cell| parse_label(cell)).collect();
    let Some(xml_text) = existing else {
        let mut out = format!(
            "{}<xml xmlns:v=\"{}\" xmlns:o=\"{}\" xmlns:x=\"{VML_X_NS}\">",
            HEADER,
            vocabulary().namespaces.uri("v", 0),
            vocabulary().namespaces.uri("o", 0)
        );
        if cells.is_empty() && !shared {
            return Some((String::new(), false));
        }
        if !cells.is_empty() {
            out.push_str(vml_shapelayout());
            out.push_str(vml_note_shapetype());
            for (index, cell) in cells.iter().enumerate() {
                let shape_id = 1025u64.saturating_add(u64::try_from(index).unwrap_or(0));
                if let Some(shape) = vml_note_shape(cell, shape_id) {
                    out.push_str(&shape);
                }
            }
        }
        out.push_str("</xml>");
        return Some((out, true));
    };
    let document = parse_vml(xml_text)?;
    let mut keep = vec![false; document.children.len()];
    let mut covered: HashSet<(u64, usize)> = HashSet::new();
    let mut preserved_notes = false;
    let mut has_shapelayout = false;
    let mut has_shapes = false;
    for (index, child) in document.children.iter().enumerate() {
        if child.is_note {
            let position = child.row.zip(child.column).and_then(|(row0, column)| {
                usize::try_from(column)
                    .ok()
                    .map(|col| (row0.saturating_add(1), col))
            });
            let keep_note = match position {
                Some(position) => {
                    if current.contains(&position) {
                        covered.insert(position);
                        preserved_notes = true;
                        true
                    } else if shared
                        && (other_cells.contains(&position)
                            || child.row.is_none()
                            || child.column.is_none())
                    {
                        preserved_notes = true;
                        true
                    } else {
                        false
                    }
                }
                None => {
                    if shared {
                        preserved_notes = true;
                        true
                    } else {
                        false
                    }
                }
            };
            keep[index] = keep_note;
        } else {
            keep[index] = true;
            if child.local == "shapelayout" {
                has_shapelayout = true;
            } else if child.local != "shapetype" {
                has_shapes = true;
            }
        }
    }
    let has_notes = !cells.is_empty() || preserved_notes;
    let mut has_note_shapetype = false;
    for (index, child) in document.children.iter().enumerate() {
        if child.note_shapetype {
            keep[index] = has_notes;
            if has_notes {
                has_note_shapetype = true;
            }
        }
    }
    let mut used_ids = HashSet::new();
    for (index, child) in document.children.iter().enumerate() {
        if keep[index]
            && let Some(id) = child.shape_id
        {
            used_ids.insert(id);
        }
    }
    let mut content = String::new();
    let mut pending_shapetype = has_notes && !has_note_shapetype;
    if has_notes && !has_shapelayout {
        content.push_str(vml_shapelayout());
        if pending_shapetype {
            content.push_str(vml_note_shapetype());
            pending_shapetype = false;
        }
    }
    let mut cursor = document.open_end;
    for (index, child) in document.children.iter().enumerate() {
        content.push_str(xml_text.get(cursor..child.start)?);
        if keep[index] {
            content.push_str(xml_text.get(child.start..child.end)?);
            if child.local == "shapelayout" && pending_shapetype {
                content.push_str(vml_note_shapetype());
                pending_shapetype = false;
            }
        }
        cursor = child.end;
    }
    content.push_str(xml_text.get(cursor..document.close_start)?);
    if pending_shapetype {
        content.push_str(vml_note_shapetype());
    }
    let mut shape_id = 1025u64;
    for cell in cells {
        let Some(position) = parse_label(cell) else {
            continue;
        };
        if covered.contains(&position) {
            continue;
        }
        while used_ids.contains(&shape_id) {
            shape_id = shape_id.checked_add(1)?;
        }
        used_ids.insert(shape_id);
        covered.insert(position);
        if let Some(shape) = vml_note_shape(cell, shape_id) {
            content.push_str(&shape);
        }
        shape_id = shape_id.checked_add(1)?;
    }
    let open = if document.self_closing {
        xml::open_to_paired(&document.open)
    } else {
        document.open.clone()
    };
    let open = vml_open_with_namespaces(open);
    let out = format!(
        "{}{}{}{}{}",
        document.prefix, open, content, document.close, document.suffix
    );
    let has_content = has_shapes || !cells.is_empty() || preserved_notes || shared;
    Some((out, has_content))
}

fn other_sheets_vml_cells(
    editor: &mut Editor,
    sheet_part: &str,
    vml_part: &str,
    sheets: &[WorkbookSheet],
) -> Result<(bool, HashSet<(u64, usize)>), Failure> {
    let mut shared = false;
    let mut cells = HashSet::new();
    for sheet in sheets {
        if sheet.part.eq_ignore_ascii_case(sheet_part) {
            continue;
        }
        let rels_text = editor
            .read(&rels_part_for(&sheet.part))?
            .unwrap_or_default();
        let rels = opc::relationships(&rels_text);
        let base = part_directory(&sheet.part);
        if !rels
            .iter()
            .filter(|rel| !rel.external)
            .any(|rel| resolve_part(base, &rel.target).eq_ignore_ascii_case(vml_part))
        {
            continue;
        }
        shared = true;
        if let Some(part) = resolve_related(&rels, base, REL_COMMENTS)
            && let Some(text) = editor.read(&part)?
        {
            let parsed = parse_legacy_checked(&text)
                .ok_or_else(|| super::super::package::unreadable_failure(&part))?;
            for comment in parsed.comments {
                if let Some(position) = parse_label(&comment.reference) {
                    cells.insert(position);
                }
            }
        }
        if let Some(part) = resolve_related(&rels, base, REL_THREADED_COMMENT)
            && let Some(text) = editor.read(&part)?
        {
            let parsed = parse_threaded_checked(&text)
                .ok_or_else(|| super::super::package::unreadable_failure(&part))?;
            for entry in parsed.iter() {
                if let Some(position) = parse_label(&entry.reference) {
                    cells.insert(position);
                }
            }
        }
    }
    Ok((shared, cells))
}

fn drop_vml(editor: &mut Editor, state: &mut SheetState) -> Result<(), Failure> {
    if let Some(part) = state.vml_part.take() {
        remove_part(editor, &part)?;
        remove_sheet_rel(editor, &state.sheet_part, REL_VML_DRAWING)?;
        remove_legacy_drawing(editor, &state.sheet_part)?;
    }
    Ok(())
}

fn sync_vml(editor: &mut Editor, state: &mut SheetState) -> Result<(), Failure> {
    let cells = commented_cells(state);
    let existing_part = state.vml_part.clone();
    let (shared, other_cells) = match existing_part.as_deref() {
        Some(part) => other_sheets_vml_cells(editor, &state.sheet_part, part, &state.sheets)?,
        None => (false, HashSet::new()),
    };
    let existing = match existing_part.as_deref() {
        Some(part) if editor.holds(part) => editor.read(part)?,
        _ => None,
    };
    let Some((xml, has_content)) = vml_xml(&cells, existing.as_deref(), shared, &other_cells)
    else {
        if cells.is_empty() && !shared {
            drop_vml(editor, state)?;
            return Ok(());
        }
        let part = existing_part.as_deref().unwrap_or_default();
        return Err(super::super::package::unreadable_failure(part));
    };
    if !has_content {
        drop_vml(editor, state)?;
        return Ok(());
    }
    let part = if let Some(part) = state.vml_part.clone() {
        part
    } else {
        let part = comments::next_numbered_part(editor, XLSX_VML_DRAWINGS_PREFIX, ".vml");
        state.vml_part = Some(part.clone());
        part
    };
    comments::write_part(
        editor,
        &state.sheet_part,
        VML_DRAWING_REL_TYPE,
        &part,
        xml,
        VML_DRAWING_CONTENT_TYPE,
        |kind| kind.ends_with(REL_VML_DRAWING),
    )?;
    let rels_text = editor
        .read(&rels_part_for(&state.sheet_part))?
        .unwrap_or_default();
    let rel_id = opc::relationships(&rels_text)
        .into_iter()
        .find(|rel| !rel.external && rel.kind.ends_with(REL_VML_DRAWING))
        .map(|rel| rel.id);
    if let Some(rel_id) = rel_id {
        set_legacy_drawing(editor, &state.sheet_part, &rel_id)?;
    }
    Ok(())
}

fn thread_root<'a>(entries: &'a [&'a ThreadedEntry]) -> Option<&'a ThreadedEntry> {
    entries
        .iter()
        .copied()
        .find(|entry| entry.parent_id.is_none())
}

fn refresh_stub(
    legacy: &mut LegacyPart,
    persons: &Persons,
    persons_readable: bool,
    cell: &str,
    old_thread_texts: &[String],
    thread_entries: &[&ThreadedEntry],
    author_cleared: bool,
) {
    let thread_texts: Vec<&str> = thread_entries
        .iter()
        .map(|entry| entry.text.as_str())
        .collect();
    let stub_indices: Vec<usize> = legacy
        .comments
        .iter()
        .enumerate()
        .filter(|(_, comment)| {
            comment.reference == cell
                && (crate::package::threaded::is_stub_of(&comment.text, old_thread_texts)
                    || crate::package::threaded::is_stub_of(&comment.text, &thread_texts))
        })
        .map(|(index, _)| index)
        .collect();
    if thread_entries.is_empty() {
        for index in stub_indices.into_iter().rev() {
            legacy.comments.remove(index);
        }
        return;
    }
    let text = stub_text(thread_entries);
    let author_id = match thread_root(thread_entries) {
        Some(root) if persons_readable => person_display_name(persons, root.person_id.as_deref())
            .filter(|author| !author.is_empty())
            .map(|author| author_id_for(&mut legacy.authors, &author)),
        _ if author_cleared => None,
        _ => stub_indices
            .first()
            .and_then(|&index| legacy.comments[index].author_id),
    };
    if let Some(&first) = stub_indices.first() {
        legacy.comments[first].text = text;
        legacy.comments[first].text_inner = None;
        legacy.comments[first].author_id = author_id;
        for &index in stub_indices.iter().skip(1).rev() {
            legacy.comments.remove(index);
        }
    } else {
        legacy.comments.push(LegacyComment {
            reference: cell.to_string(),
            author_id,
            text,
            text_inner: None,
            extra_attrs: Vec::new(),
            extra_before: String::new(),
            extra_after: String::new(),
        });
    }
}

fn old_thread_texts(state: &SheetState, cell: &str) -> Vec<String> {
    thread_indices_for_cell(&state.threaded, cell)
        .into_iter()
        .map(|index| state.threaded[index].text.clone())
        .collect()
}

fn thread_entries_for_cell<'a>(entries: &'a [ThreadedEntry], cell: &str) -> Vec<&'a ThreadedEntry> {
    thread_indices_for_cell(entries, cell)
        .into_iter()
        .map(|index| &entries[index])
        .collect()
}

fn write_comments_parts(
    editor: &mut Editor,
    state: &mut SheetState,
    has_legacy: bool,
    has_threaded: bool,
) -> Result<(), Failure> {
    if has_legacy {
        let part = if let Some(part) = state.legacy_part.clone() {
            part
        } else {
            let part = comments::next_numbered_part(editor, XLSX_COMMENTS_PREFIX, ".xml");
            state.legacy_part = Some(part.clone());
            part
        };
        comments::write_part(
            editor,
            &state.sheet_part,
            XLSX_COMMENTS_REL_TYPE,
            &part,
            legacy_xml(&state.legacy),
            XLSX_COMMENTS_CONTENT_TYPE,
            |kind| kind.ends_with(REL_COMMENTS),
        )?;
    } else if let Some(part) = state.legacy_part.take() {
        remove_part(editor, &part)?;
        remove_sheet_rel(editor, &state.sheet_part, REL_COMMENTS)?;
    }
    if has_threaded {
        let part = if let Some(part) = state.threaded_part.clone() {
            part
        } else {
            let part = comments::next_numbered_part(editor, XLSX_THREADED_COMMENTS_PREFIX, ".xml");
            state.threaded_part = Some(part.clone());
            part
        };
        comments::write_part(
            editor,
            &state.sheet_part,
            XLSX_THREADED_COMMENT_REL_TYPE,
            &part,
            threaded_xml(&state.threaded),
            XLSX_THREADED_COMMENTS_CONTENT_TYPE,
            |kind| kind.ends_with(REL_THREADED_COMMENT),
        )?;
    } else if let Some(part) = state.threaded_part.take() {
        remove_part(editor, &part)?;
        remove_sheet_rel(editor, &state.sheet_part, REL_THREADED_COMMENT)?;
    }
    Ok(())
}

fn write_persons(editor: &mut Editor, state: &mut SheetState) -> Result<(), Failure> {
    if let Some(part) = state.persons_part.as_deref()
        && !state.persons_readable
    {
        return Err(super::super::package::unreadable_failure(part));
    }
    let part = if let Some(part) = state.persons_part.clone() {
        part
    } else {
        let part = XLSX_PERSONS_PART.to_string();
        state.persons_part = Some(part.clone());
        part
    };
    comments::write_part(
        editor,
        WORKBOOK_PART,
        XLSX_PERSON_REL_TYPE,
        &part,
        persons_xml(&state.persons),
        XLSX_PERSON_CONTENT_TYPE,
        |kind| kind.ends_with(crate::package::family::REL_PERSON),
    )?;
    Ok(())
}

fn package_has_comments(editor: &mut Editor, sheets: &[WorkbookSheet]) -> Result<bool, Failure> {
    for sheet in sheets {
        let rels_text = editor
            .read(&rels_part_for(&sheet.part))?
            .unwrap_or_default();
        let rels = opc::relationships(&rels_text);
        let base = part_directory(&sheet.part);
        for suffix in [REL_COMMENTS, REL_THREADED_COMMENT] {
            let Some(part) = resolve_related(&rels, base, suffix) else {
                continue;
            };
            let Some(text) = editor.read(&part)? else {
                continue;
            };
            let non_empty = if suffix == REL_COMMENTS {
                match parse_legacy_checked(&text) {
                    Some(part) => !part.comments.is_empty(),
                    None => return Ok(true),
                }
            } else {
                match parse_threaded_checked(&text) {
                    Some(part) => !part.is_empty(),
                    None => return Ok(true),
                }
            };
            if non_empty {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn drop_persons_if_empty(editor: &mut Editor, state: &mut SheetState) -> Result<(), Failure> {
    if package_has_comments(editor, &state.sheets)? {
        return Ok(());
    }
    if let Some(part) = state.persons_part.take() {
        remove_part(editor, &part)?;
        remove_workbook_rel(editor, crate::package::family::REL_PERSON)?;
    }
    Ok(())
}

/// Remove the comment and VML drawing parts a deleted sheet leaves behind, when no remaining sheet
/// shares them, and the workbook's person part when no comment remains anywhere.
///
/// # Errors
///
/// A walk over a relationship list takes the call past its work budget.
pub(super) fn delete_sheet_parts(
    editor: &mut Editor,
    deleted_part: &str,
    remaining: &[&WorkbookSheet],
) -> Result<(), Failure> {
    let rels_text = editor
        .read(&rels_part_for(deleted_part))?
        .unwrap_or_default();
    let rels = opc::relationships(&rels_text);
    let base = part_directory(deleted_part);
    let mut parts = Vec::new();
    for suffix in [REL_COMMENTS, REL_THREADED_COMMENT, REL_VML_DRAWING] {
        for rel in rels
            .iter()
            .filter(|rel| !rel.external && rel.kind.ends_with(suffix))
        {
            parts.push(resolve_part(base, &rel.target));
        }
    }
    let mut shared: HashSet<String> = HashSet::new();
    for sheet in remaining {
        let text = editor
            .read(&rels_part_for(&sheet.part))?
            .unwrap_or_default();
        let sheet_rels = opc::relationships(&text);
        let sheet_base = part_directory(&sheet.part);
        for rel in sheet_rels.iter().filter(|rel| !rel.external) {
            shared.insert(resolve_part(sheet_base, &rel.target).to_ascii_lowercase());
        }
    }
    for part in parts {
        if shared.contains(&part.to_ascii_lowercase()) {
            continue;
        }
        remove_part(editor, &part)?;
    }
    let remaining_sheets: Vec<WorkbookSheet> =
        remaining.iter().map(|sheet| (*sheet).clone()).collect();
    if !package_has_comments(editor, &remaining_sheets)? {
        let workbook_rels_text = editor.read(WORKBOOK_RELS_PART)?.unwrap_or_default();
        let workbook_rels = opc::relationships(&workbook_rels_text);
        if let Some(part) = resolve_related(
            &workbook_rels,
            XLSX_BASE,
            crate::package::family::REL_PERSON,
        ) {
            remove_part(editor, &part)?;
            remove_workbook_rel(editor, crate::package::family::REL_PERSON)?;
        }
    }
    Ok(())
}

/// Add one comment on a cell.
///
/// # Errors
///
/// The fields are invalid, the reply parent does not exist, or a part cannot be written.
pub(super) fn add_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let fields = comments::add_fields(edit)?;
    let sheet = target_sheet(editor, edit)?;
    let address = cell_address(edit.get("cell"), "cell")?;
    let cell = cell_label(address.row, address.column);
    refuse_initials(edit)?;
    let mut state = load_state(editor, &sheet.part, sheet.sheets)?;
    refuse_unreadable(&state)?;
    let persons_before = state.persons.entries.len();
    let existing = cell_comments(&state, &cell);
    let old_texts = old_thread_texts(&state, &cell);
    let mut upgraded = false;
    let parent_id = match edit.get("reply_to") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let Some(number) = positive_integer(Some(value)) else {
                return Err(missing(edit, "reply_to", &cell, existing.len()));
            };
            let Some(target) = existing
                .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
                .copied()
            else {
                return Err(missing(edit, "reply_to", &cell, existing.len()));
            };
            match target {
                Addressable::Threaded(index) => {
                    state.threaded.get(index).map(|entry| entry.id.clone())
                }
                Addressable::Legacy(index) => {
                    if index >= state.legacy.comments.len() {
                        return Err(missing(edit, "reply_to", &cell, existing.len()));
                    }
                    upgraded = true;
                    Some(promote_legacy(&mut state, &cell, index, None, None, None))
                }
            }
        }
    };
    let used_ids = UsedIds::new(state.threaded.iter().map(|entry| entry.id.clone()));
    let text = fields.text.clone().unwrap_or_default();
    let id = guid(
        &format!(
            "xlsx-thread:{cell}:{text}:{}:{}:{}",
            fields.author.as_deref().unwrap_or(""),
            fields.date.as_deref().unwrap_or(""),
            parent_id.as_deref().unwrap_or("")
        ),
        &used_ids,
    );
    let person_id = fields
        .author
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(|name| person_for(&mut state.persons, name));
    state.threaded.push(ThreadedEntry {
        reference: cell.clone(),
        person_id,
        id,
        parent_id,
        date: fields.date.clone(),
        text,
        text_inner: None,
        extra_attrs: Vec::new(),
        extra_before: String::new(),
        extra_after: String::new(),
    });
    normalize_threaded(&mut state.threaded);
    let thread_entries = thread_entries_for_cell(&state.threaded, &cell);
    refresh_stub(
        &mut state.legacy,
        &state.persons,
        state.persons_readable,
        &cell,
        &old_texts,
        &thread_entries,
        false,
    );
    if upgraded {
        editor.note(
            vocabulary().marks.get("edit_comment_upgraded").to_string(),
            false,
        );
    }
    if state.persons.entries.len() != persons_before {
        write_persons(editor, &mut state)?;
    }
    write_comments_parts(editor, &mut state, true, true)?;
    sync_vml(editor, &mut state)?;
    Ok(())
}

fn promote_legacy(
    state: &mut SheetState,
    cell: &str,
    index: usize,
    text: Option<String>,
    author: Option<String>,
    date: Option<String>,
) -> String {
    let legacy = state.legacy.comments.remove(index);
    let author = author
        .or_else(|| {
            legacy
                .author_id
                .and_then(|id| state.legacy.authors.get(id).cloned())
        })
        .filter(|name| !name.is_empty());
    let person_id = author
        .as_deref()
        .map(|name| person_for(&mut state.persons, name));
    let used = UsedIds::new(state.threaded.iter().map(|entry| entry.id.clone()));
    let text = text.unwrap_or(legacy.text);
    let id = guid(
        &format!(
            "xlsx-thread:{cell}:{text}:{}:{}",
            author.as_deref().unwrap_or(""),
            date.as_deref().unwrap_or("")
        ),
        &used,
    );
    state.threaded.push(ThreadedEntry {
        reference: cell.to_string(),
        person_id,
        id: id.clone(),
        parent_id: None,
        date,
        text,
        text_inner: None,
        extra_attrs: Vec::new(),
        extra_before: String::new(),
        extra_after: String::new(),
    });
    id
}

/// Edit one comment's text, author or date.
///
/// # Errors
///
/// The fields are invalid, the comment does not exist, or a part cannot be written.
#[expect(
    clippy::too_many_lines,
    reason = "one edit validates the comment, applies its fields and rewrites its parts"
)]
pub(super) fn edit_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let fields = comments::edit_fields(edit)?;
    let sheet = target_sheet(editor, edit)?;
    let address = cell_address(edit.get("cell"), "cell")?;
    let cell = cell_label(address.row, address.column);
    let mut state = load_state(editor, &sheet.part, sheet.sheets)?;
    refuse_unreadable(&state)?;
    let persons_before = state.persons.entries.len();
    let existing = cell_comments(&state, &cell);
    let old_texts = old_thread_texts(&state, &cell);
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing(edit, "comment", &cell, existing.len()));
    };
    let Some(target) = existing
        .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
        .copied()
    else {
        return Err(missing(edit, "comment", &cell, existing.len()));
    };
    refuse_initials(edit)?;
    let mut upgraded = false;
    let mut edited_thread_id: Option<String> = None;
    let cleared_author = fields.author.as_deref() == Some("");
    match target {
        Addressable::Legacy(index) => {
            if fields.date_stated {
                edited_thread_id = Some(promote_legacy(
                    &mut state,
                    &cell,
                    index,
                    fields.text.clone(),
                    fields.author.clone(),
                    fields.date.clone(),
                ));
                upgraded = true;
            } else {
                let legacy = state
                    .legacy
                    .comments
                    .get_mut(index)
                    .ok_or_else(|| missing(edit, "comment", &cell, existing.len()))?;
                if let Some(text) = fields.text.as_deref() {
                    legacy.text = text.to_string();
                    legacy.text_inner = None;
                }
                if let Some(author) = fields.author.as_deref() {
                    legacy.author_id = if author.is_empty() {
                        None
                    } else {
                        Some(author_id_for(&mut state.legacy.authors, author))
                    };
                }
            }
        }
        Addressable::Threaded(index) => {
            let entry = state
                .threaded
                .get_mut(index)
                .ok_or_else(|| missing(edit, "comment", &cell, existing.len()))?;
            edited_thread_id = Some(entry.id.clone());
            if let Some(text) = fields.text.as_deref() {
                entry.text = text.to_string();
                entry.text_inner = None;
            }
            if let Some(author) = fields.author.as_deref() {
                entry.person_id = if author.is_empty() {
                    None
                } else {
                    Some(person_for(&mut state.persons, author))
                };
            }
            if fields.date_stated {
                entry.date.clone_from(&fields.date);
            }
        }
    }
    normalize_threaded(&mut state.threaded);
    let thread_entries = thread_entries_for_cell(&state.threaded, &cell);
    let cleared_root_author = cleared_author
        && edited_thread_id
            .as_deref()
            .zip(thread_root(&thread_entries).map(|entry| entry.id.as_str()))
            .is_some_and(|(edited, root)| edited == root);
    refresh_stub(
        &mut state.legacy,
        &state.persons,
        state.persons_readable,
        &cell,
        &old_texts,
        &thread_entries,
        cleared_root_author,
    );
    if upgraded {
        editor.note(
            vocabulary().marks.get("edit_comment_upgraded").to_string(),
            false,
        );
    }
    let has_threaded = !state.threaded.is_empty();
    let has_legacy = !state.legacy.comments.is_empty();
    if state.persons.entries.len() != persons_before {
        write_persons(editor, &mut state)?;
    }
    write_comments_parts(editor, &mut state, has_legacy, has_threaded)?;
    sync_vml(editor, &mut state)?;
    Ok(())
}

/// Remove one comment and every reply below it.
///
/// # Errors
///
/// The comment does not exist, or a part cannot be written.
pub(super) fn remove_comment(editor: &mut Editor, edit: &Value) -> Result<(), Failure> {
    let sheet = target_sheet(editor, edit)?;
    let address = cell_address(edit.get("cell"), "cell")?;
    let cell = cell_label(address.row, address.column);
    let mut state = load_state(editor, &sheet.part, sheet.sheets)?;
    refuse_unreadable(&state)?;
    let existing = cell_comments(&state, &cell);
    let old_texts = old_thread_texts(&state, &cell);
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing(edit, "comment", &cell, existing.len()));
    };
    let Some(target) = existing
        .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
        .copied()
    else {
        return Err(missing(edit, "comment", &cell, existing.len()));
    };
    match target {
        Addressable::Legacy(index) => {
            if index < state.legacy.comments.len() {
                state.legacy.comments.remove(index);
            }
        }
        Addressable::Threaded(index) => {
            let Some(target_id) = state.threaded.get(index).map(|entry| entry.id.clone()) else {
                return Err(missing(edit, "comment", &cell, existing.len()));
            };
            let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
            for entry in state.threaded.iter() {
                if let Some(parent) = entry.parent_id.as_deref() {
                    children.entry(parent).or_default().push(entry.id.as_str());
                }
            }
            let mut removed: HashSet<String> = HashSet::from([target_id.clone()]);
            let mut frontier = vec![target_id];
            while let Some(parent) = frontier.pop() {
                if let Some(children) = children.get(parent.as_str()) {
                    for &child in children {
                        if removed.insert(child.to_string()) {
                            frontier.push(child.to_string());
                        }
                    }
                }
            }
            state.threaded.retain(|entry| !removed.contains(&entry.id));
        }
    }
    normalize_threaded(&mut state.threaded);
    let thread_entries = thread_entries_for_cell(&state.threaded, &cell);
    refresh_stub(
        &mut state.legacy,
        &state.persons,
        state.persons_readable,
        &cell,
        &old_texts,
        &thread_entries,
        false,
    );
    let has_threaded = !state.threaded.is_empty();
    let has_legacy = !state.legacy.comments.is_empty();
    write_comments_parts(editor, &mut state, has_legacy, has_threaded)?;
    drop_persons_if_empty(editor, &mut state)?;
    sync_vml(editor, &mut state)?;
    Ok(())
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
        reason = "a test helper is called with a fresh request value"
    )]
    fn produced(workbook: Vec<u8>, edits: Value) -> (crate::operation::Outcome, tempfile::TempDir) {
        let directory = scratch();
        let input = fixture(directory.path(), "book.xlsx", workbook);
        let outcome = execute(&Request {
            operation: "xlsx_edit".to_string(),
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
        let path = directory.path().join("edited.xlsx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "edited.xlsx", directory.path())
        else {
            panic!("the produced workbook reads as text");
        };
        text
    }

    fn with_blank_comments() -> Vec<u8> {
        let mut parts =
            crate::writing::read_package(&build::xlsx_with_comments()).expect("a package");
        for (name, content) in &mut parts {
            match name.as_str() {
                "xl/comments1.xml" => {
                    *content = concat!(
                        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                        r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
                        r#"<authors><author>Old Author</author></authors><commentList>"#,
                        r#"<comment ref="A1" authorId="0"><text>   </text></comment>"#,
                        r#"<comment ref="A1" authorId="0"><text>Legacy real</text></comment>"#,
                        r#"</commentList></comments>"#,
                    )
                    .as_bytes()
                    .to_vec();
                }
                "xl/threadedComments/threadedComment1.xml" => {
                    *content = concat!(
                        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                        r#"<ThreadedComments xmlns="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
                        r#"<threadedComment ref="A1" personId="{P1}" id="{T0}"><text>  </text></threadedComment>"#,
                        r#"<threadedComment ref="A1" personId="{P1}" id="{T1}"><text>Threaded root</text></threadedComment>"#,
                        r#"<threadedComment ref="A1" personId="{P2}" id="{T2}" parentId="{T1}"><text>Threaded reply</text></threadedComment>"#,
                        r#"</ThreadedComments>"#,
                    )
                    .as_bytes()
                    .to_vec();
                }
                _ => {}
            }
        }
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    fn replace_part(workbook: &[u8], name: &str, content: &str) -> Vec<u8> {
        let mut parts = crate::writing::read_package(workbook).expect("a package");
        for (part, bytes) in &mut parts {
            if part == name {
                *bytes = content.as_bytes().to_vec();
            }
        }
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    fn with_shared_vml(workbook: &[u8]) -> Vec<u8> {
        let mut parts = crate::writing::read_package(workbook).expect("a package");
        for (name, bytes) in &mut parts {
            if name == "xl/worksheets/sheet2.xml" {
                let text = String::from_utf8_lossy(bytes).into_owned();
                let text = text
                    .replace(
                        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
                        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                    )
                    .replace(
                        "</worksheet>",
                        r#"<legacyDrawing r:id="rId1"/></worksheet>"#,
                    );
                *bytes = text.into_bytes();
            }
        }
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>"#.as_bytes().to_vec(),
        ));
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    fn with_shared_comment_parts(workbook: &[u8]) -> Vec<u8> {
        let mut parts = crate::writing::read_package(workbook).expect("a package");
        let sheet1_rels = parts
            .iter()
            .find(|(name, _)| name == "xl/worksheets/_rels/sheet1.xml.rels")
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
            .expect("the first sheet's relationships");
        let vml_id = opc::relationships(&sheet1_rels)
            .into_iter()
            .find(|rel| rel.kind.ends_with(REL_VML_DRAWING))
            .map(|rel| rel.id)
            .expect("a VML relationship");
        for (name, bytes) in &mut parts {
            if name == "xl/worksheets/sheet2.xml" {
                let text = String::from_utf8_lossy(bytes).into_owned();
                let text = text
                    .replace(
                        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
                        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                    )
                    .replace(
                        "</worksheet>",
                        &format!(r#"<legacyDrawing r:id="{vml_id}"/></worksheet>"#),
                    );
                *bytes = text.into_bytes();
            }
        }
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
            sheet1_rels.into_bytes(),
        ));
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    fn with_sheet2_rels(workbook: &[u8], kind: &str, target: &str, mode: &str) -> Vec<u8> {
        let mut parts = crate::writing::read_package(workbook).expect("a package");
        parts.retain(|(name, _)| name != "xl/worksheets/_rels/sheet2.xml.rels");
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{kind}" Target="{target}"{mode}/></Relationships>"#
            )
            .into_bytes(),
        ));
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    fn with_legacy_threaded_prefix_comment() -> Vec<u8> {
        let mut parts =
            crate::writing::read_package(&build::xlsx_with_comments()).expect("a package");
        for (name, content) in &mut parts {
            if name == "xl/comments1.xml" {
                *content = concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
                    r#"<authors><author>Old Author</author></authors><commentList>"#,
                    r#"<comment ref="A2" authorId="0"><text>[Threaded comment]
my own note</text></comment>"#,
                    r#"</commentList></comments>"#,
                )
                .as_bytes()
                .to_vec();
            }
        }
        crate::writing::package::write_package(&parts).expect("a workbook")
    }

    #[test]
    fn blank_comment_entries_do_not_shift_the_numbering_the_reader_prints() {
        let (outcome, directory) = produced(
            with_blank_comments(),
            json!([
                { "op": "edit_comment", "cell": "A1", "comment": 1, "text": "Legacy edited" },
                { "op": "edit_comment", "cell": "A1", "comment": 2, "text": "Root edited" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let text = read_text(&directory);
        assert!(
            text.contains("A1 comment (Old Author): Legacy edited"),
            "{text}"
        );
        assert!(
            text.contains("A1 comment (Ivan Petrov): Root edited"),
            "{text}"
        );
        assert!(
            text.contains("A1 reply to comment 2 (Maria): Threaded reply"),
            "{text}"
        );

        let (outcome, directory) = produced(
            with_blank_comments(),
            json!([{ "op": "remove_comment", "cell": "A1", "comment": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let text = read_text(&directory);
        assert!(!text.contains("Legacy real"), "{text}");
        assert!(
            text.contains("A1 comment (Ivan Petrov): Threaded root"),
            "{text}"
        );
        assert!(
            text.contains("A1 reply to comment 1 (Maria): Threaded reply"),
            "{text}"
        );
    }

    #[test]
    fn a_legitimate_legacy_comment_starting_with_the_threaded_preamble_is_kept() {
        let (outcome, directory) = produced(
            with_legacy_threaded_prefix_comment(),
            json!([{ "op": "edit_comment", "cell": "A2", "comment": 1, "author": "New Author" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let legacy =
            crate::test_support::part(&directory.path().join("edited.xlsx"), "xl/comments1.xml");
        assert!(legacy.contains("my own note"), "{legacy}");
        let text = read_text(&directory);
        assert!(
            text.contains("A2 comment (New Author): [Threaded comment] my own note"),
            "{text}"
        );

        let (outcome, directory) = produced(
            with_legacy_threaded_prefix_comment(),
            json!([{ "op": "add_comment", "cell": "A2", "text": "Fresh", "author": "Anna Petrova" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let text = read_text(&directory);
        assert!(
            text.contains("A2 comment (Old Author): [Threaded comment] my own note"),
            "{text}"
        );
        assert!(text.contains("A2 comment (Anna Petrova): Fresh"), "{text}");
    }

    #[test]
    fn a_comment_without_an_author_creates_no_person_part() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "An anonymous note" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        assert!(crate::test_support::try_part(&path, "xl/persons/person.xml").is_none());
        let rels = crate::test_support::part(&path, "xl/_rels/workbook.xml.rels");
        assert!(!rels.contains("/person"), "{rels}");
    }

    #[test]
    fn a_threaded_comment_and_reply_round_trip() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
                { "op": "add_comment", "cell": "C1", "text": "A reply", "author": "Ivan Petrov", "reply_to": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        assert!(
            crate::test_support::part(&path, "xl/threadedComments/threadedComment1.xml")
                .contains("A reply")
        );
        assert!(
            crate::test_support::part(&path, "xl/comments1.xml").contains("[Threaded comment]")
        );
        assert!(
            crate::test_support::part(&path, "xl/drawings/vmlDrawing1.vml")
                .contains("<x:Row>0</x:Row>")
        );
        let text = read_text(&directory);
        assert!(text.contains("A fresh note"), "{text}");
        assert!(text.contains("A reply"), "{text}");
    }

    #[test]
    fn a_legacy_comment_is_edited_in_place_and_upgraded_for_a_date() {
        let (outcome, directory) = produced(
            build::xlsx_comment_cell(),
            json!([
                { "op": "edit_comment", "cell": "B2", "comment": 1, "text": "Rewritten" },
                { "op": "edit_comment", "cell": "B2", "comment": 1, "date": "2026-01-01T00:00:00Z" },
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
        let text = read_text(&directory);
        assert!(text.contains("Rewritten"), "{text}");
    }

    #[test]
    fn clearing_a_legacy_comment_date_upgrades_it() {
        let (outcome, _directory) = produced(
            build::xlsx_comment_cell(),
            json!([{ "op": "edit_comment", "cell": "B2", "comment": 1, "date": "" }]),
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
    }

    #[test]
    fn a_comment_that_states_initials_is_refused() {
        let mark = vocabulary().marks.get("edit_xlsx_comment_initials");
        for edits in [
            json!([
                { "op": "edit_comment", "cell": "B2", "comment": 1, "text": "Rewritten", "initials": "AB" },
            ]),
            json!([
                { "op": "edit_comment", "cell": "B2", "comment": 1, "text": "Rewritten", "initials": "" },
            ]),
            json!([
                { "op": "edit_comment", "cell": "B2", "comment": 1, "initials": "" },
            ]),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "Fresh", "initials": "AB" },
            ]),
        ] {
            let (outcome, directory) = produced(build::xlsx_comment_cell(), edits);
            let failure = outcome.failure.expect("initials are refused");
            assert!(failure.is_usage(), "{failure:?}");
            assert_eq!(failure.reason, mark);
            assert!(!directory.path().join("edited.xlsx").exists());
        }
    }

    #[test]
    fn removing_a_thread_removes_its_stub_and_parts() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "Only note", "author": "Anna Petrova" },
                { "op": "remove_comment", "cell": "C1", "comment": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        assert!(
            crate::test_support::try_part(&path, "xl/threadedComments/threadedComment1.xml")
                .is_none()
        );
        assert!(crate::test_support::try_part(&path, "xl/comments1.xml").is_none());
        assert!(crate::test_support::try_part(&path, "xl/drawings/vmlDrawing1.vml").is_none());
        assert!(crate::test_support::try_part(&path, "xl/persons/person.xml").is_none());
    }

    #[test]
    fn a_shift_moves_comments_and_their_vml_anchors() {
        for (edit, comments_ref, threaded_ref) in [
            (
                json!({ "op": "insert_row", "sheet": "Notes", "row": 1 }),
                "B3",
                "B4",
            ),
            (
                json!({ "op": "insert_column", "sheet": "Notes", "column": "B" }),
                "C2",
                "C3",
            ),
        ] {
            let (outcome, directory) = produced(build::xlsx_comment_cell(), json!([edit]));
            assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
            assert!(
                !outcome.notes.iter().any(|note| note.contains("comments")),
                "{:?}",
                outcome.notes
            );
            let path = directory.path().join("edited.xlsx");
            let comments = crate::test_support::part(&path, "xl/comments1.xml");
            assert!(
                comments.contains(&format!("ref=\"{comments_ref}\"")),
                "{comments}"
            );
            let threaded =
                crate::test_support::part(&path, "xl/threadedComments/threadedComment1.xml");
            assert!(
                threaded.contains(&format!("ref=\"{threaded_ref}\"")),
                "{threaded}"
            );
        }
    }

    #[test]
    fn a_comment_created_before_a_shift_is_moved_not_left_behind() {
        for (edit, threaded_ref, row, column, anchor) in [
            (
                json!({ "op": "insert_row", "sheet": "First", "row": 1 }),
                "C2",
                "1",
                "2",
                "2, 15, 1, 10, 4, 15, 4, 10",
            ),
            (
                json!({ "op": "insert_column", "sheet": "First", "column": "B" }),
                "D1",
                "0",
                "3",
                "3, 15, 0, 10, 5, 15, 3, 10",
            ),
        ] {
            let (outcome, directory) = produced(
                build::xlsx_basic(),
                json!([
                    { "op": "add_comment", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
                    edit,
                ]),
            );
            assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
            assert!(
                !outcome.notes.iter().any(|note| note.contains("comments")),
                "{:?}",
                outcome.notes
            );
            let path = directory.path().join("edited.xlsx");
            let threaded =
                crate::test_support::part(&path, "xl/threadedComments/threadedComment1.xml");
            assert!(
                threaded.contains(&format!("ref=\"{threaded_ref}\"")),
                "{threaded}"
            );
            let vml = crate::test_support::part(&path, "xl/drawings/vmlDrawing1.vml");
            assert!(vml.contains(&format!("<x:Row>{row}</x:Row>")), "{vml}");
            assert!(
                vml.contains(&format!("<x:Column>{column}</x:Column>")),
                "{vml}"
            );
            assert!(
                vml.contains(&format!("<x:Anchor>{anchor}</x:Anchor>")),
                "{vml}"
            );
        }
    }

    #[test]
    fn a_shift_moves_only_the_comments_of_the_sheet_it_names() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "First note", "author": "Anna Petrova" },
                { "op": "add_comment", "sheet": "Second", "cell": "E1", "text": "Second note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let moved_comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(moved_comments.contains(r#"ref="C2""#), "{moved_comments}");
        let other_comments = crate::test_support::part(&path, "xl/comments2.xml");
        assert!(other_comments.contains(r#"ref="E1""#), "{other_comments}");
        let moved_threaded =
            crate::test_support::part(&path, "xl/threadedComments/threadedComment1.xml");
        assert!(moved_threaded.contains(r#"ref="C2""#), "{moved_threaded}");
        let other_threaded =
            crate::test_support::part(&path, "xl/threadedComments/threadedComment2.xml");
        assert!(other_threaded.contains(r#"ref="E1""#), "{other_threaded}");
        let moved_vml = crate::test_support::part(&path, "xl/drawings/vmlDrawing1.vml");
        assert!(moved_vml.contains("<x:Row>1</x:Row>"), "{moved_vml}");
        let other_vml = crate::test_support::part(&path, "xl/drawings/vmlDrawing2.vml");
        assert!(other_vml.contains("<x:Row>0</x:Row>"), "{other_vml}");
    }

    #[test]
    fn editing_or_removing_a_comment_refuses_an_unreadable_part() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<?xml version=\"1.0\"?><comments xmlns=\"{}\">{}{}</comments>",
            main_ns(),
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let workbook = replace_part(&build::xlsx_comment_cell(), "xl/comments1.xml", &deep);
        for edit in [
            json!({ "op": "edit_comment", "cell": "B2", "comment": 1, "text": "Changed" }),
            json!({ "op": "remove_comment", "cell": "B2", "comment": 1 }),
        ] {
            let (outcome, _directory) = produced(workbook.clone(), json!([edit]));
            let failure = outcome
                .failure
                .expect("an unreadable comments part is refused");
            assert!(
                failure.reason.contains("xl/comments1.xml"),
                "{}",
                failure.reason
            );
        }
    }

    #[test]
    fn deleting_a_sheet_removes_its_comment_parts_and_persons() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
                { "op": "delete_sheet", "sheet": "First" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        assert!(
            crate::test_support::try_part(&path, "xl/threadedComments/threadedComment1.xml")
                .is_none()
        );
        assert!(crate::test_support::try_part(&path, "xl/comments1.xml").is_none());
        assert!(crate::test_support::try_part(&path, "xl/drawings/vmlDrawing1.vml").is_none());
        assert!(crate::test_support::try_part(&path, "xl/persons/person.xml").is_none());
        let rels = crate::test_support::part(&path, "xl/_rels/workbook.xml.rels");
        assert!(!rels.contains("/person"), "{rels}");
    }

    #[test]
    fn deleting_a_sheet_keeps_a_part_another_sheet_references_case_insensitively() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let parts = crate::writing::read_package(&bytes).expect("a package");
        let sheet1_rels = parts
            .iter()
            .find(|(name, _)| name == "xl/worksheets/_rels/sheet1.xml.rels")
            .map(|(_, content)| String::from_utf8_lossy(content).into_owned())
            .expect("the first sheet's relationships");
        let target = opc::relationships(&sheet1_rels)
            .into_iter()
            .find(|rel| rel.kind.ends_with(REL_COMMENTS))
            .map(|rel| rel.target)
            .expect("a comments relationship");
        let shared = with_sheet2_rels(
            &bytes,
            "http://example.com/relationships/notes",
            &target.to_ascii_uppercase(),
            "",
        );
        let (outcome, directory) =
            produced(shared, json!([{ "op": "delete_sheet", "sheet": "First" }]));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            crate::test_support::try_part(
                &directory.path().join("edited.xlsx"),
                "xl/comments1.xml"
            )
            .is_some()
        );
        let external = with_sheet2_rels(
            &bytes,
            "http://example.com/relationships/notes",
            &target,
            r#" TargetMode="External""#,
        );
        let (outcome, directory) = produced(
            external,
            json!([{ "op": "delete_sheet", "sheet": "First" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            crate::test_support::try_part(
                &directory.path().join("edited.xlsx"),
                "xl/comments1.xml"
            )
            .is_none()
        );
    }

    #[test]
    fn comment_parts_are_read_by_local_name_whatever_prefix_they_spell() {
        let legacy = parse_legacy(concat!(
            r#"<x:comments xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<x:authors><x:author>Anna Petrova</x:author></x:authors>"#,
            r#"<x:commentList><x:comment ref="B2" authorId="0"><x:text>Prefixed legacy</x:text></x:comment></x:commentList></x:comments>"#,
        ));
        assert_eq!(legacy.authors, ["Anna Petrova"]);
        assert_eq!(legacy.comments.len(), 1);
        assert_eq!(legacy.comments[0].reference, "B2");
        assert_eq!(legacy.comments[0].author_id, Some(0));
        assert_eq!(legacy.comments[0].text, "Prefixed legacy");

        let threaded = parse_threaded(concat!(
            r#"<x:ThreadedComments xmlns:x="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
            r#"<x:threadedComment ref="C3" personId="{P1}" id="{T1}" parentId="{T0}" dt="2026-01-01T00:00:00Z"><x:text>Prefixed thread</x:text></x:threadedComment>"#,
            r#"</x:ThreadedComments>"#,
        ));
        assert_eq!(threaded.len(), 1);
        assert_eq!(threaded[0].reference, "C3");
        assert_eq!(threaded[0].person_id.as_deref(), Some("{P1}"));
        assert_eq!(threaded[0].id, "{T1}");
        assert_eq!(threaded[0].parent_id.as_deref(), Some("{T0}"));
        assert_eq!(threaded[0].date.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(threaded[0].text, "Prefixed thread");

        let persons = parse_persons(concat!(
            r#"<x:personList xmlns:x="http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments">"#,
            r#"<x:person id="{P1}" displayName="Ivan Petrov"/></x:personList>"#,
        ));
        assert_eq!(persons.entries.len(), 1);
        assert_eq!(persons.entries[0].id, "{P1}");
        assert_eq!(persons.entries[0].display_name, "Ivan Petrov");
    }

    #[test]
    fn malformed_or_foreign_comment_parts_yield_no_entries() {
        let malformed = "<comments><comment ref=\"A1\"><text>broken</comment></comments>";
        assert!(parse_legacy(malformed).authors.is_empty(), "authors");
        assert!(parse_legacy(malformed).comments.is_empty(), "comments");
        assert!(parse_threaded(malformed).is_empty(), "threaded");
        assert!(parse_persons(malformed).entries.is_empty(), "persons");

        let foreign_legacy = concat!(
            "<html><commentList><comment ref=\"A1\"><text>x</text></comment>",
            "</commentList></html>",
        );
        assert!(parse_legacy(foreign_legacy).comments.is_empty());

        let foreign_threaded = concat!(
            "<html><threadedComment ref=\"A1\"><text>y</text></threadedComment>",
            "</html>",
        );
        assert!(parse_threaded(foreign_threaded).is_empty());
    }

    #[test]
    fn removing_the_last_comment_keeps_non_comment_vml_shapes() {
        let (outcome, directory) = produced(
            build::xlsx_comment_cell(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "First" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let vml = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" "#,
            r#"xmlns:x="urn:schemas-microsoft-com:office:excel">"#,
            r#"<o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout>"#,
            r##"<v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202"/>"##,
            r##"<v:shape id="_x0000_s1025" type="#_x0000_t202"><x:ClientData ObjectType="Note">"##,
            r#"<x:Row>0</x:Row><x:Column>1</x:Column></x:ClientData></v:shape>"#,
            r##"<v:shape id="_x0000_s1030" type="#_x0000_t201"><x:ClientData ObjectType="Button">"##,
            r#"<x:Row>3</x:Row><x:Column>3</x:Column></x:ClientData></v:shape></xml>"#,
        );
        let bytes = replace_part(&bytes, "xl/drawings/vmlDrawing1.vml", vml);
        let (outcome, directory) = produced(
            bytes,
            json!([
                { "op": "remove_comment", "cell": "C1", "comment": 1 },
                { "op": "remove_comment", "cell": "B2", "comment": 1 },
                { "op": "remove_comment", "cell": "B3", "comment": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let vml = crate::test_support::part(&path, "xl/drawings/vmlDrawing1.vml");
        assert!(vml.contains("ObjectType=\"Button\""), "{vml}");
        assert!(!vml.contains("ObjectType=\"Note\""), "{vml}");
    }

    #[test]
    fn an_unclosed_vml_root_is_malformed() {
        let existing =
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml"><v:shape id="_x0000_s1025">"#;
        assert!(parse_vml(existing).is_none());
    }

    #[test]
    fn a_self_closing_prefixed_vml_root_keeps_its_close_name_and_quoted_slash() {
        let existing = concat!(
            r#"<x:xml xmlns:x="urn:schemas-microsoft-com:office:excel" "#,
            r#"xmlns:v = "urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" a="x/>"/>"#,
        );
        let (out, _) = vml_xml(&["C1".to_string()], Some(existing), false, &HashSet::new())
            .expect("a merged drawing");
        assert!(out.contains(r#"a="x/>""#), "{out}");
        assert!(out.contains("</x:xml>"), "{out}");
        assert_eq!(out.matches("xmlns:v").count(), 1, "{out}");
    }

    #[test]
    fn vml_merge_keeps_non_comment_shapes_comments_and_element_order() {
        let existing = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" "#,
            r#"xmlns:x="urn:schemas-microsoft-com:office:excel">"#,
            r#"<!-- keep -->"#,
            r##"<v:shape id="_x0000_s1030" type="#_x0000_t201"><x:ClientData ObjectType="Button">"##,
            r#"<x:Row>3</x:Row><x:Column>3</x:Column></x:ClientData></v:shape></xml>"#,
        );
        let (out, has_content) =
            vml_xml(&["C1".to_string()], Some(existing), false, &HashSet::new())
                .expect("a merged drawing");
        assert!(has_content, "{out}");
        assert!(out.contains("<!-- keep -->"), "{out}");
        assert!(out.contains(r#"ObjectType="Button""#), "{out}");
        assert!(out.contains(r#"ObjectType="Note""#), "{out}");
        let layout = out.find("<o:shapelayout").expect("a shape layout");
        let shapetype = out.find("_x0000_t202").expect("a note shape type");
        let button = out.find(r#"ObjectType="Button""#).expect("a button");
        let note = out.find(r#"ObjectType="Note""#).expect("a note");
        assert!(
            layout < shapetype && shapetype < button && button < note,
            "{out}"
        );
    }

    #[test]
    fn shared_vml_keeps_other_sheet_notes_and_drops_stale_notes() {
        let existing = concat!(
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" "#,
            r#"xmlns:x="urn:schemas-microsoft-com:office:excel">"#,
            r##"<v:shape id="_x0000_s1030" type="#_x0000_t202"><x:ClientData ObjectType="Note">"##,
            r#"<x:Row>0</x:Row><x:Column>0</x:Column></x:ClientData></v:shape>"#,
            r##"<v:shape id="_x0000_s1031" type="#_x0000_t202"><x:ClientData ObjectType="Note">"##,
            r#"<x:Row>1</x:Row><x:Column>1</x:Column></x:ClientData></v:shape>"#,
            r##"<v:shape id="_x0000_s1032" type="#_x0000_t202"><x:ClientData ObjectType="Note">"##,
            r#"</x:ClientData></v:shape></xml>"#,
        );
        let (out, has_content) =
            vml_xml(&[], Some(existing), true, &HashSet::from([(2u64, 1usize)]))
                .expect("a merged drawing");
        assert!(has_content, "{out}");
        assert!(!out.contains("_x0000_s1030"), "{out}");
        assert!(out.contains("_x0000_s1031"), "{out}");
        assert!(out.contains("_x0000_s1032"), "{out}");
    }

    #[test]
    fn vml_row_and_column_character_references_are_read() {
        let existing = concat!(
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" "#,
            r#"xmlns:x="urn:schemas-microsoft-com:office:excel">"#,
            r##"<v:shape id="_x0000_s1030" type="#_x0000_t202"><x:ClientData ObjectType="Note">"##,
            r#"<x:Row>&#48;</x:Row><x:Column>&#49;</x:Column></x:ClientData></v:shape></xml>"#,
        );
        let (out, _) = vml_xml(&["B1".to_string()], Some(existing), false, &HashSet::new())
            .expect("a merged drawing");
        assert!(out.contains("_x0000_s1030"), "{out}");
        assert!(!out.contains("_x0000_s1025"), "{out}");
    }

    #[test]
    fn removing_the_last_comment_deletes_a_malformed_unshared_vml_part() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "Only note" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let malformed =
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml"><v:shape id="_x0000_s1025">"#;
        let bytes = replace_part(&bytes, "xl/drawings/vmlDrawing1.vml", malformed);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "remove_comment", "cell": "C1", "comment": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            crate::test_support::try_part(
                &directory.path().join("edited.xlsx"),
                "xl/drawings/vmlDrawing1.vml"
            )
            .is_none()
        );
    }

    #[test]
    fn comment_person_and_thread_entries_keep_data_the_model_does_not_own() {
        let persons = parse_persons(
            r#"<personList><person id="p" displayName="Anna" custom="1"><ext/></person></personList>"#,
        );
        let out = persons_xml(&persons);
        assert!(out.contains("custom=\"1\""), "{out}");
        assert!(out.contains("<ext/>"), "{out}");

        let legacy = parse_legacy(
            r#"<comments><authors/><commentList><comment ref="A1" custom="x"><ext/><text>Note</text></comment></commentList></comments>"#,
        );
        let out = legacy_xml(&legacy);
        assert!(out.contains("custom=\"x\""), "{out}");
        assert!(out.contains("<ext/>"), "{out}");

        let threaded = parse_threaded(
            r#"<ThreadedComments><threadedComment ref="A1" id="1" custom="y"><ext/><text>One</text></threadedComment><threadedComment ref="a1" id="2"><text>Other</text></threadedComment></ThreadedComments>"#,
        );
        assert_eq!(thread_indices_for_cell(&threaded, "A1").len(), 1);
        assert_eq!(thread_indices_for_cell(&threaded, "a1").len(), 1);
        let out = threaded_xml(&threaded);
        assert!(out.contains("custom=\"y\""), "{out}");
        assert!(out.contains("<ext/>"), "{out}");
    }

    #[test]
    fn nested_text_and_unknown_children_round_trip_in_order_and_as_attributes() {
        let legacy = parse_legacy(
            r#"<comments><authors><author>A</author></authors><commentList><comment ref="A1" authorId="0" custom="x"><text><r><t>Rich</t></r></text><ext/></comment></commentList></comments>"#,
        );
        let out = legacy_xml(&legacy);
        assert!(
            out.contains(r#"<comment ref="A1" authorId="0" custom="x">"#),
            "{out}"
        );
        assert!(out.contains("<text><r><t>Rich</t></r></text>"), "{out}");
        assert!(
            out.find("<text>").expect("text") < out.find("<ext/>").expect("ext"),
            "{out}"
        );
        let threaded = parse_threaded(
            r#"<ThreadedComments><threadedComment ref="A1" id="1" custom="y"><text><r>Rich</r></text><ext/></threadedComment></ThreadedComments>"#,
        );
        let out = threaded_xml(&threaded);
        assert!(
            out.contains(r#"<threadedComment ref="A1" id="1" custom="y">"#),
            "{out}"
        );
        assert!(out.contains("<text><r>Rich</r></text>"), "{out}");
        assert!(
            out.find("<text>").expect("text") < out.find("<ext/>").expect("ext"),
            "{out}"
        );
    }

    #[test]
    fn side_parts_keep_the_root_the_document_wrote() {
        let main = main_ns();
        let legacy = parse_legacy(&format!(
            r#"<comments xmlns="{main}" xmlns:mc="urn:mc" mc:Ignorable="x" custom="1"><authors/><commentList/><extLst/></comments>"#
        ));
        let out = legacy_xml(&legacy);
        assert!(out.contains(r#"mc:Ignorable="x""#), "{out}");
        assert!(out.contains(r#"custom="1""#), "{out}");
        assert!(out.contains("<extLst/>"), "{out}");
        let threaded = parse_threaded(&format!(
            r#"<ThreadedComments xmlns="{THREADED_NS}" xmlns:mc="urn:mc" mc:Ignorable="x" custom="2"><threadedComment ref="A1" id="1"><text>One</text></threadedComment><extLst/></ThreadedComments>"#
        ));
        let out = threaded_xml(&threaded);
        assert!(out.contains(r#"mc:Ignorable="x""#), "{out}");
        assert!(out.contains(r#"custom="2""#), "{out}");
        assert!(out.contains("<extLst/>"), "{out}");
        let persons = parse_persons(&format!(
            r#"<personList xmlns="{THREADED_NS}" xmlns:mc="urn:mc" mc:Ignorable="x" custom="3"><person id="p" displayName="Anna"/><extLst/></personList>"#
        ));
        let out = persons_xml(&persons);
        assert!(out.contains(r#"mc:Ignorable="x""#), "{out}");
        assert!(out.contains(r#"custom="3""#), "{out}");
        assert!(out.contains("<extLst/>"), "{out}");
    }

    #[test]
    fn a_side_part_nested_past_the_depth_bound_is_not_overwritten() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep_legacy = format!(
            "<comments xmlns=\"{}\">{}{}</comments>",
            main_ns(),
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        assert!(parse_legacy_checked(&deep_legacy).is_none());
        let deep_threaded = format!(
            "<ThreadedComments xmlns=\"{THREADED_NS}\">{}{}</ThreadedComments>",
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        assert!(parse_threaded_checked(&deep_threaded).is_none());
        let deep_persons = format!(
            "<personList xmlns=\"{THREADED_NS}\">{}{}</personList>",
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        assert!(parse_persons_checked(&deep_persons).is_none());
    }

    #[test]
    fn a_comment_edit_does_not_overwrite_a_side_part_nested_past_the_depth_bound() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><personList xmlns="{THREADED_NS}">{}{}</personList>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let workbook = replace_part(&with_blank_comments(), "xl/persons/person.xml", &deep);
        let (outcome, directory) = produced(
            workbook,
            json!([{ "op": "edit_comment", "cell": "A1", "comment": 2, "text": "Changed" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let part = crate::test_support::part(&path, "xl/persons/person.xml");
        assert_eq!(part, deep);
        let comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(comments.contains("authorId=\"0\""), "{comments}");
    }

    #[test]
    fn clearing_a_threaded_author_with_unreadable_persons_clears_the_stub_author() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "Threaded note", "author": "Anna Petrova" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><personList xmlns="{THREADED_NS}">{}{}</personList>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let bytes = replace_part(&bytes, "xl/persons/person.xml", &deep);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "edit_comment", "cell": "C1", "comment": 1, "author": "" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(!comments.contains("authorId="), "{comments}");
        assert_eq!(
            crate::test_support::part(&path, "xl/persons/person.xml"),
            deep
        );
    }

    #[test]
    fn clearing_a_reordered_threaded_root_author_clears_the_stub_author() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "Root note", "author": "Anna Petrova" },
                { "op": "add_comment", "cell": "C1", "reply_to": 1, "text": "Reply note", "author": "Boris Ivanov" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let bytes = std::fs::read(&path).expect("a workbook");
        let threaded_text = crate::writing::read_package(&bytes)
            .expect("a package")
            .into_iter()
            .find(|(name, _)| name == "xl/threadedComments/threadedComment1.xml")
            .map(|(_, content)| String::from_utf8_lossy(&content).into_owned())
            .expect("a threaded comments part");
        let mut threaded = parse_threaded(&threaded_text);
        threaded.entries.reverse();
        let bytes = replace_part(
            &bytes,
            "xl/threadedComments/threadedComment1.xml",
            &threaded_xml(&threaded),
        );
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><personList xmlns="{THREADED_NS}">{}{}</personList>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let bytes = replace_part(&bytes, "xl/persons/person.xml", &deep);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "edit_comment", "cell": "C1", "comment": 1, "author": "" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(!comments.contains("authorId="), "{comments}");
        let threaded = crate::test_support::part(&path, "xl/threadedComments/threadedComment1.xml");
        assert!(threaded.contains("Reply note"), "{threaded}");
        assert_eq!(
            crate::test_support::part(&path, "xl/persons/person.xml"),
            deep
        );
    }

    #[test]
    fn a_cell_of_only_replies_does_not_guess_a_thread_root() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "cell": "C1", "text": "Root note", "author": "Anna Petrova" },
                { "op": "add_comment", "cell": "C1", "reply_to": 1, "text": "Reply note", "author": "Boris Ivanov" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let threaded_text = crate::writing::read_package(&bytes)
            .expect("a package")
            .into_iter()
            .find(|(name, _)| name == "xl/threadedComments/threadedComment1.xml")
            .map(|(_, content)| String::from_utf8_lossy(&content).into_owned())
            .expect("a threaded comments part");
        let mut threaded = parse_threaded(&threaded_text);
        threaded.entries.retain(|entry| entry.parent_id.is_some());
        let bytes = replace_part(
            &bytes,
            "xl/threadedComments/threadedComment1.xml",
            &threaded_xml(&threaded),
        );
        let legacy_text = crate::writing::read_package(&bytes)
            .expect("a package")
            .into_iter()
            .find(|(name, _)| name == "xl/comments1.xml")
            .map(|(_, content)| String::from_utf8_lossy(&content).into_owned())
            .expect("a legacy comments part");
        let mut legacy = parse_legacy(&legacy_text);
        for comment in &mut legacy.comments {
            comment.text = "[Threaded comment]\nReply: Reply note".to_string();
            comment.text_inner = None;
            comment.author_id = Some(0);
        }
        let bytes = replace_part(&bytes, "xl/comments1.xml", &legacy_xml(&legacy));
        let (outcome, directory) = produced(
            bytes.clone(),
            json!([{ "op": "edit_comment", "cell": "C1", "comment": 1, "text": "Reply edited" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(comments.contains("authorId=\"0\""), "{comments}");
        assert!(!comments.contains("authorId=\"1\""), "{comments}");
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><personList xmlns="{THREADED_NS}">{}{}</personList>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let bytes = replace_part(&bytes, "xl/persons/person.xml", &deep);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "edit_comment", "cell": "C1", "comment": 1, "author": "" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        let comments = crate::test_support::part(&path, "xl/comments1.xml");
        assert!(comments.contains("authorId=\"0\""), "{comments}");
    }

    #[test]
    fn a_foreign_extension_child_named_text_is_not_the_comment_text() {
        let threaded = parse_threaded(&format!(
            r#"<ThreadedComments xmlns="{THREADED_NS}" xmlns:x="urn:ext"><threadedComment ref="A1" id="1"><x:text>Wrong</x:text><text>Real</text></threadedComment></ThreadedComments>"#
        ));
        assert_eq!(threaded.len(), 1);
        assert_eq!(threaded[0].text, "Real");
        let out = threaded_xml(&threaded);
        assert!(out.contains("<x:text>Wrong</x:text>"), "{out}");
        let legacy = parse_legacy(&format!(
            r#"<comments xmlns="{}" xmlns:x="urn:ext"><commentList><comment ref="A1"><x:text>Wrong</x:text><text>Real</text></comment></commentList></comments>"#,
            main_ns()
        ));
        assert_eq!(legacy.comments.len(), 1);
        assert_eq!(legacy.comments[0].text, "Real");
        let out = legacy_xml(&legacy);
        assert!(out.contains("<x:text>Wrong</x:text>"), "{out}");
    }

    #[test]
    fn adding_a_comment_refuses_a_side_part_it_cannot_read() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><ThreadedComments xmlns="{THREADED_NS}">{}{}</ThreadedComments>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let workbook = replace_part(
            &with_blank_comments(),
            "xl/threadedComments/threadedComment1.xml",
            &deep,
        );
        let (outcome, _directory) = produced(
            workbook,
            json!([{ "op": "add_comment", "cell": "A1", "text": "New" }]),
        );
        assert!(outcome.failure.is_some());
    }

    #[test]
    fn removing_the_last_comment_drops_an_unreadable_persons_part() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "Only note", "author": "Anna" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            r#"<?xml version="1.0"?><personList xmlns="{THREADED_NS}">{}{}</personList>"#,
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let bytes = replace_part(&bytes, "xl/persons/person.xml", &deep);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "remove_comment", "cell": "C1", "comment": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.xlsx");
        assert!(crate::test_support::try_part(&path, "xl/persons/person.xml").is_none());
        let rels = crate::test_support::part(&path, "xl/_rels/workbook.xml.rels");
        assert!(!rels.contains("/person"), "{rels}");
        let types = crate::test_support::part(&path, "[Content_Types].xml");
        assert!(!types.contains("/xl/persons/person.xml"), "{types}");
    }

    #[test]
    fn removing_the_last_comment_refuses_a_malformed_shared_vml() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "Only note" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let bytes = with_shared_vml(&bytes);
        let malformed =
            r#"<xml xmlns:v="urn:schemas-microsoft-com:vml"><v:shape id="_x0000_s1025">"#;
        let bytes = replace_part(&bytes, "xl/drawings/vmlDrawing1.vml", malformed);
        let (outcome, _directory) = produced(
            bytes,
            json!([{ "op": "remove_comment", "cell": "C1", "comment": 1 }]),
        );
        assert!(outcome.failure.is_some());
    }

    #[test]
    fn a_shift_refuses_shared_comment_parts() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let produced_path = directory.path().join("edited.xlsx");
        let shared = with_shared_comment_parts(&std::fs::read(&produced_path).expect("a workbook"));
        let (outcome, directory) = produced(
            shared,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome.failure.expect("a shared comments part is refused");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(
            failure.reason.contains("xl/comments1.xml"),
            "{}",
            failure.reason
        );
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn a_shift_refuses_a_part_another_sheet_references_under_any_relationship_kind() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "A note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let mut parts = crate::writing::read_package(&bytes).expect("a package");
        let sheet1_rels = parts
            .iter()
            .find(|(name, _)| name == "xl/worksheets/_rels/sheet1.xml.rels")
            .map(|(_, content)| String::from_utf8_lossy(content).into_owned())
            .expect("the first sheet's relationships");
        let target = opc::relationships(&sheet1_rels)
            .into_iter()
            .find(|rel| rel.kind.ends_with(REL_COMMENTS))
            .map(|rel| rel.target)
            .expect("a comments relationship");
        parts.retain(|(name, _)| name != "xl/worksheets/_rels/sheet2.xml.rels");
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://example.com/relationships/notes" Target="{target}"/></Relationships>"#
            )
            .into_bytes(),
        ));
        let shared = crate::writing::package::write_package(&parts).expect("a workbook");
        let (outcome, directory) = produced(
            shared,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome.failure.expect("a shared comments part is refused");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(
            failure.reason.contains("xl/comments1.xml"),
            "{}",
            failure.reason
        );
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn a_shift_ignores_external_targets_and_matches_part_names_case_insensitively() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "A note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let parts = crate::writing::read_package(&bytes).expect("a package");
        let sheet1_rels = parts
            .iter()
            .find(|(name, _)| name == "xl/worksheets/_rels/sheet1.xml.rels")
            .map(|(_, content)| String::from_utf8_lossy(content).into_owned())
            .expect("the first sheet's relationships");
        let target = opc::relationships(&sheet1_rels)
            .into_iter()
            .find(|rel| rel.kind.ends_with(REL_COMMENTS))
            .map(|rel| rel.target)
            .expect("a comments relationship");
        let external = with_sheet2_rels(
            &bytes,
            "http://example.com/relationships/notes",
            &target,
            r#" TargetMode="External""#,
        );
        let (outcome, directory) = produced(
            external,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(directory.path().join("edited.xlsx").exists());
        let folded = with_sheet2_rels(
            &bytes,
            "http://example.com/relationships/notes",
            &target.to_ascii_uppercase(),
            "",
        );
        let (outcome, directory) = produced(
            folded,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome.failure.expect("a shared comments part is refused");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(
            failure.reason.contains("xl/comments1.xml"),
            "{}",
            failure.reason
        );
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn a_shift_refuses_shared_threaded_comment_parts() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "A fresh note", "author": "Anna Petrova" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let mut parts = crate::writing::read_package(&bytes).expect("a package");
        parts.retain(|(name, _)| name != "xl/worksheets/_rels/sheet2.xml.rels");
        parts.push((
            "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/threadedComment" Target="../threadedComments/threadedComment1.xml"/></Relationships>"#.as_bytes().to_vec(),
        ));
        let shared = crate::writing::package::write_package(&parts).expect("a workbook");
        let (outcome, directory) = produced(
            shared,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome
            .failure
            .expect("a shared threaded comments part is refused");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(
            failure
                .reason
                .contains("xl/threadedComments/threadedComment1.xml"),
            "{}",
            failure.reason
        );
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn a_shift_refuses_a_shared_vml_drawing() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([
                { "op": "add_comment", "sheet": "First", "cell": "C1", "text": "First note" },
                { "op": "add_comment", "sheet": "Second", "cell": "E1", "text": "Second note" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let mut parts = crate::writing::read_package(&bytes).expect("a package");
        for (name, content) in &mut parts {
            if name == "xl/worksheets/_rels/sheet2.xml.rels" {
                let text = String::from_utf8_lossy(content).into_owned();
                *content = text
                    .replace("vmlDrawing2.vml", "vmlDrawing1.vml")
                    .into_bytes();
            }
        }
        parts.retain(|(name, _)| name != "xl/drawings/vmlDrawing2.vml");
        let shared = crate::writing::package::write_package(&parts).expect("a workbook");
        let (outcome, directory) = produced(
            shared,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        let failure = outcome.failure.expect("a shared VML drawing is refused");
        assert!(failure.is_usage(), "{failure:?}");
        assert!(
            failure.reason.contains("xl/drawings/vmlDrawing1.vml"),
            "{}",
            failure.reason
        );
        assert!(!directory.path().join("edited.xlsx").exists());
    }

    #[test]
    fn a_shift_moves_non_comment_vml_shapes() {
        let (outcome, directory) = produced(
            build::xlsx_basic(),
            json!([{ "op": "add_comment", "cell": "C1", "text": "A note" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let bytes = std::fs::read(directory.path().join("edited.xlsx")).expect("a workbook");
        let bytes = {
            let mut parts = crate::writing::read_package(&bytes).expect("a package");
            for (name, content) in &mut parts {
                if name == "xl/drawings/vmlDrawing1.vml" {
                    let text = String::from_utf8_lossy(content).into_owned();
                    let shape = r##"<v:shape id="_x0000_s1030" type="#_x0000_t201"><x:ClientData ObjectType="Button"><x:Row>5</x:Row><x:Column>3</x:Column></x:ClientData></v:shape>"##;
                    *content = text
                        .replace("</xml>", &format!("{shape}</xml>"))
                        .into_bytes();
                }
            }
            crate::writing::package::write_package(&parts).expect("a workbook")
        };
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "insert_row", "sheet": "First", "row": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let vml = crate::test_support::part(
            &directory.path().join("edited.xlsx"),
            "xl/drawings/vmlDrawing1.vml",
        );
        assert!(vml.contains(r#"ObjectType="Button""#), "{vml}");
        assert!(vml.contains("<x:Row>6</x:Row>"), "{vml}");
        assert!(vml.contains(r#"ObjectType="Note""#), "{vml}");
        assert!(vml.contains("<x:Row>1</x:Row>"), "{vml}");
    }

    #[test]
    fn a_shift_refuses_an_unreadable_comments_part() {
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<?xml version=\"1.0\"?><comments xmlns=\"{}\">{}{}</comments>",
            main_ns(),
            "<wrap>".repeat(max),
            "</wrap>".repeat(max)
        );
        let workbook = replace_part(&build::xlsx_comment_cell(), "xl/comments1.xml", &deep);
        let (outcome, _directory) = produced(
            workbook,
            json!([{ "op": "insert_row", "sheet": "Notes", "row": 1 }]),
        );
        let failure = outcome
            .failure
            .expect("an unreadable comments part is refused");
        assert!(
            failure.reason.contains("xl/comments1.xml"),
            "{}",
            failure.reason
        );
    }
}
