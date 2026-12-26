//! Word comment edits: the comments part, its modern companions and the body anchors.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use quick_xml::events::{BytesStart, Event};
use serde_json::Value;

use super::super::comments::{
    self, CommentFields, HEADER, UsedIds, hex_id, positive_integer, remove_relationships,
};
use super::super::opc;
use super::super::xml;
use super::super::{Editor, edit_text, interpolated};
use super::{Dialect, find, text};
use crate::operation::Failure;
use crate::package::family::{
    DOCX_BODY_PART, DOCX_COMMENTS_CONTENT_TYPE, DOCX_COMMENTS_EXTENDED_CONTENT_TYPE,
    DOCX_COMMENTS_EXTENDED_PART, DOCX_COMMENTS_EXTENDED_REL_TYPE, DOCX_COMMENTS_IDS_CONTENT_TYPE,
    DOCX_COMMENTS_IDS_PART, DOCX_COMMENTS_IDS_REL_TYPE, DOCX_COMMENTS_PART,
    DOCX_PEOPLE_CONTENT_TYPE, DOCX_PEOPLE_PART, DOCX_PEOPLE_REL_TYPE, DOCX_RELS_PART, REL_COMMENTS,
    REL_COMMENTS_EXTENDED, REL_COMMENTS_IDS, REL_ENDNOTES, REL_FOOTER, REL_FOOTNOTES, REL_HEADER,
    REL_PEOPLE,
};
use crate::package::rels::Relationship;
use crate::reading::ooxml::{ContainerKind, PartAddresses};
use crate::support::{Step, part_directory, reader_position, resolve_part, step, tag_start};
use crate::vocabulary::vocabulary;

const W16CID_NS: &str = "http://schemas.microsoft.com/office/word/2016/wordml/cid";

fn w14_ns() -> &'static str {
    vocabulary().namespaces.uri("w14", 0)
}

fn w15_ns() -> &'static str {
    vocabulary().namespaces.uri("w15", 0)
}

fn element_in(scopes: &crate::names::Scopes, start: &BytesStart<'_>, uri: &str) -> bool {
    scopes.namespace_uri(start.name().as_ref()) == Some(uri)
}

#[derive(Clone, Copy)]
struct ElementBounds {
    start: usize,
    open_end: usize,
    end: usize,
    self_closing: bool,
}

/// One direct child paragraph of a comment, with the properties element it holds.
#[derive(Clone, Copy)]
struct ParagraphBounds {
    bounds: ElementBounds,
    ppr: Option<ElementBounds>,
}

/// One parsed `w:comment` definition.
struct ParsedComment {
    id: String,
    author: Option<String>,
    para_id: Option<String>,
    start: usize,
    end: usize,
    open: String,
    inner: String,
    self_closing: bool,
    paragraphs: Vec<ParagraphBounds>,
}

fn relative_bounds(
    start: usize,
    open_end: usize,
    end: usize,
    self_closing: bool,
    base: usize,
) -> Option<ElementBounds> {
    Some(ElementBounds {
        start: start.checked_sub(base)?,
        open_end: open_end.checked_sub(base)?,
        end: end.checked_sub(base)?,
        self_closing,
    })
}

fn parse_comment_addresses(xml_text: &str, addresses: &PartAddresses) -> Vec<ParsedComment> {
    let mut paragraphs_by_parent: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut ppr_by_parent: HashMap<usize, usize> = HashMap::new();
    for (index, container) in addresses.containers.iter().enumerate() {
        match container.kind {
            ContainerKind::Paragraph => {
                if let Some(parent) = container.xml_parent {
                    paragraphs_by_parent.entry(parent).or_default().push(index);
                }
            }
            ContainerKind::ParagraphProperties => {
                if let Some(parent) = container.parent {
                    ppr_by_parent.entry(parent).or_insert(index);
                }
            }
            _ => {}
        }
    }
    addresses
        .comments
        .iter()
        .filter_map(|span| {
            let open = xml_text.get(span.start..span.open_end)?.to_string();
            let inner_end = span.close_at.unwrap_or(span.end);
            let inner = if span.self_closing {
                String::new()
            } else {
                xml_text.get(span.open_end..inner_end)?.to_string()
            };
            let mut paragraphs = Vec::new();
            for &index in paragraphs_by_parent.get(&span.start).into_iter().flatten() {
                let container = &addresses.containers[index];
                if container.start < span.open_end || container.end > inner_end {
                    continue;
                }
                let Some(bounds) = relative_bounds(
                    container.start,
                    container.open_end,
                    container.end,
                    container.self_closing,
                    span.open_end,
                ) else {
                    continue;
                };
                let ppr = ppr_by_parent.get(&index).and_then(|&other| {
                    let container = &addresses.containers[other];
                    relative_bounds(
                        container.start,
                        container.open_end,
                        container.end,
                        container.self_closing,
                        span.open_end,
                    )
                });
                paragraphs.push(ParagraphBounds { bounds, ppr });
            }
            paragraphs.sort_by_key(|paragraph| paragraph.bounds.start);
            Some(ParsedComment {
                id: span.id.clone(),
                author: span.author.clone(),
                para_id: span.para_id.clone(),
                start: span.start,
                end: span.end,
                open,
                inner,
                self_closing: span.self_closing,
                paragraphs,
            })
        })
        .collect()
}

fn scan_entries<T>(
    xml_text: &str,
    root_local: &str,
    root_ns: &str,
    local: &str,
    mut collect: impl FnMut(&crate::names::Scopes, &BytesStart<'_>) -> Option<T>,
) -> Option<(Vec<T>, Vec<T>)> {
    let mut direct = Vec::new();
    let mut nested = Vec::new();
    let mut depth = 0usize;
    let mut root_seen = false;
    let (ending, _) = crate::support::events(xml_text.as_bytes(), |scopes, event| {
        match &event {
            Event::Start(start) => {
                let parent_depth = depth;
                depth = depth.saturating_add(1);
                if parent_depth == 0 {
                    root_seen = start.local_name().as_ref() == root_local
                        && element_in(scopes, start, root_ns);
                } else if root_seen
                    && start.local_name().as_ref() == local
                    && element_in(scopes, start, root_ns)
                    && let Some(value) = collect(scopes, start)
                {
                    if parent_depth == 1 {
                        direct.push(value);
                    } else {
                        nested.push(value);
                    }
                }
            }
            Event::Empty(start) => {
                if depth == 0 {
                    root_seen = start.local_name().as_ref() == root_local
                        && element_in(scopes, start, root_ns);
                } else if root_seen
                    && start.local_name().as_ref() == local
                    && element_in(scopes, start, root_ns)
                    && let Some(value) = collect(scopes, start)
                {
                    if depth == 1 {
                        direct.push(value);
                    } else {
                        nested.push(value);
                    }
                }
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        true
    });
    if !root_seen || ending.fault.is_some() || ending.cut || ending.lost_chunk {
        None
    } else {
        Some((direct, nested))
    }
}

#[cfg(test)]
fn parse_comments(xml_text: &str) -> Vec<ParsedComment> {
    let addresses = crate::reading::ooxml::AddressSession::comment_definitions(xml_text.as_bytes());
    parse_comment_addresses(xml_text, &addresses)
}

fn parse_comments_in(
    editor: &mut Editor,
    session: &mut super::revisions::SessionSlot,
    xml_text: &str,
    part: &str,
) -> Result<Vec<ParsedComment>, Failure> {
    let session = super::revisions::begin_session(editor, session)?;
    let addresses = session
        .comment_definitions(xml_text.as_bytes())
        .ok_or_else(|| super::super::package::unreadable_failure(part))?;
    Ok(parse_comment_addresses(xml_text, &addresses))
}

#[derive(Clone)]
struct ExtendedEntry {
    para_id: String,
    parent: Option<String>,
    done: String,
    extra_attrs: Vec<comments::ExtraAttribute>,
}

#[derive(Clone)]
struct IdEntry {
    para_id: String,
    durable_id: String,
    extra_attrs: Vec<comments::ExtraAttribute>,
}

trait CompanionEntry {
    fn para_id(&self) -> &str;
}

impl CompanionEntry for ExtendedEntry {
    fn para_id(&self) -> &str {
        &self.para_id
    }
}

impl CompanionEntry for IdEntry {
    fn para_id(&self) -> &str {
        &self.para_id
    }
}

struct CompanionPart<T> {
    root: comments::PartRoot,
    entries: Vec<T>,
    nested: Vec<T>,
}

fn attr_in_namespace(
    scopes: &crate::names::Scopes,
    event: &BytesStart<'_>,
    local: &str,
    namespace: &str,
) -> Option<String> {
    event
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| {
            attribute.key.local_name().as_ref() == local
                && comments::attribute_namespace(scopes, attribute.key.as_ref()) == Some(namespace)
        })
        .and_then(|attribute| crate::support::value(&attribute))
}

fn parse_extended_checked(xml_text: &str) -> Option<CompanionPart<ExtendedEntry>> {
    let (entries, nested) = scan_entries(
        xml_text,
        "commentsEx",
        w15_ns(),
        "commentEx",
        |scopes, event| {
            let para_id = crate::support::attr(scopes, event, "w15:paraId")?;
            let parent = crate::support::attr(scopes, event, "w15:paraIdParent");
            let done =
                crate::support::attr(scopes, event, "w15:done").unwrap_or_else(|| "0".to_string());
            Some(ExtendedEntry {
                para_id,
                parent,
                done,
                extra_attrs: comments::extra_attributes(
                    scopes,
                    event,
                    &["paraId", "paraIdParent", "done"],
                    Some(w15_ns()),
                ),
            })
        },
    )?;
    let root = comments::PartRoot::capture(xml_text, "commentsEx", w15_ns(), &["commentEx"])?;
    Some(CompanionPart {
        root,
        entries,
        nested,
    })
}

#[cfg(test)]
fn parse_extended(xml_text: &str) -> Vec<ExtendedEntry> {
    parse_extended_checked(xml_text).map_or_else(Vec::new, |part| part.entries)
}

fn fresh_extended_root() -> comments::PartRoot {
    comments::PartRoot::fresh(
        &format!("<w15:commentsEx xmlns:w15=\"{}\">", w15_ns()),
        "w15:commentsEx",
    )
}

fn extended_xml(root: &mut comments::PartRoot, entries: &[ExtendedEntry]) -> String {
    let prefix = root.prefix(w15_ns(), "w15");
    let mut out = String::new();
    for entry in entries {
        let _ = write!(
            out,
            "<{prefix}commentEx {prefix}paraId=\"{}\"{} {prefix}done=\"{}\"{}/>",
            xml::xml_escape(&entry.para_id),
            entry
                .parent
                .as_ref()
                .map_or_else(String::new, |parent| format!(
                    " {prefix}paraIdParent=\"{}\"",
                    xml::xml_escape(parent)
                )),
            xml::xml_escape(&entry.done),
            comments::extra_attributes_xml(&entry.extra_attrs)
        );
    }
    root.render(&out)
}

fn parse_ids_checked(xml_text: &str) -> Option<CompanionPart<IdEntry>> {
    let (entries, nested) = scan_entries(
        xml_text,
        "commentsIds",
        W16CID_NS,
        "commentId",
        |scopes, event| {
            let para_id = attr_in_namespace(scopes, event, "paraId", W16CID_NS)?;
            let durable_id = attr_in_namespace(scopes, event, "durableId", W16CID_NS)?;
            Some(IdEntry {
                para_id,
                durable_id,
                extra_attrs: comments::extra_attributes(
                    scopes,
                    event,
                    &["paraId", "durableId"],
                    Some(W16CID_NS),
                ),
            })
        },
    )?;
    let root = comments::PartRoot::capture(xml_text, "commentsIds", W16CID_NS, &["commentId"])?;
    Some(CompanionPart {
        root,
        entries,
        nested,
    })
}

#[cfg(test)]
fn parse_ids(xml_text: &str) -> Vec<IdEntry> {
    parse_ids_checked(xml_text).map_or_else(Vec::new, |part| part.entries)
}

fn fresh_ids_root() -> comments::PartRoot {
    comments::PartRoot::fresh(
        &format!("<w16cid:commentsIds xmlns:w16cid=\"{W16CID_NS}\">"),
        "w16cid:commentsIds",
    )
}

fn ids_xml(root: &mut comments::PartRoot, entries: &[IdEntry]) -> String {
    let prefix = root.prefix(W16CID_NS, "w16cid");
    let mut out = String::new();
    for entry in entries {
        let _ = write!(
            out,
            "<{prefix}commentId {prefix}paraId=\"{}\" {prefix}durableId=\"{}\"{}/>",
            xml::xml_escape(&entry.para_id),
            xml::xml_escape(&entry.durable_id),
            comments::extra_attributes_xml(&entry.extra_attrs)
        );
    }
    root.render(&out)
}

fn parse_people_checked(xml_text: &str) -> Option<Vec<String>> {
    let (mut authors, nested) =
        scan_entries(xml_text, "people", w15_ns(), "person", |scopes, event| {
            crate::support::attr(scopes, event, "w15:author")
        })?;
    authors.extend(nested);
    comments::PartRoot::capture(xml_text, "people", w15_ns(), &[])?;
    Some(authors)
}

#[cfg(test)]
fn parse_people(xml_text: &str) -> Vec<String> {
    parse_people_checked(xml_text).unwrap_or_default()
}

fn person_element(author: &str, prefix: &str) -> String {
    let escaped = xml::xml_escape(author);
    format!(
        "<{prefix}person {prefix}author=\"{escaped}\"><{prefix}presenceInfo {prefix}providerId=\"None\" {prefix}userId=\"{escaped}\"/></{prefix}person>"
    )
}

fn people_xml(authors: &[String]) -> String {
    let mut root = comments::PartRoot::fresh(
        &format!("<w15:people xmlns:w15=\"{}\">", w15_ns()),
        "w15:people",
    );
    let prefix = root.prefix(w15_ns(), "w15");
    let mut out = String::new();
    for author in authors {
        out.push_str(&person_element(author, &prefix));
    }
    root.render(&out)
}

fn append_people(existing: &str, missing: &[String]) -> Option<String> {
    let (with_prefix, prefix) = ensure_prefix_for(existing, "people", "w15", w15_ns());
    let (open_start, open_end, qname, self_closing) = root_bounds(&with_prefix, "people")?;
    let mut elements = String::new();
    for author in missing {
        elements.push_str(&person_element(author, &prefix));
    }
    if self_closing {
        let mut out = String::with_capacity(with_prefix.len().saturating_add(elements.len()));
        out.push_str(&with_prefix[..open_start]);
        out.push_str(&xml::open_to_paired(&with_prefix[open_start..open_end]));
        out.push_str(&elements);
        out.push_str("</");
        out.push_str(&qname);
        out.push('>');
        out.push_str(&with_prefix[open_end..]);
        return Some(out);
    }
    let close = root_close_start(&with_prefix, "people")?;
    let mut out = String::with_capacity(with_prefix.len().saturating_add(elements.len()));
    out.push_str(&with_prefix[..close]);
    out.push_str(&elements);
    out.push_str(&with_prefix[close..]);
    Some(out)
}

fn docx_rels(editor: &mut Editor) -> Result<Vec<Relationship>, Failure> {
    let text = editor.read(DOCX_RELS_PART)?.unwrap_or_default();
    Ok(opc::relationships(&text))
}

fn related(rels: &[Relationship], suffix: &str, conventional: &str) -> String {
    crate::package::rels::related_part(
        rels,
        part_directory(DOCX_BODY_PART),
        |kind| kind.ends_with(suffix),
        conventional,
    )
}

fn id_for_number(number: u64, numbers: &HashMap<String, usize>) -> Option<String> {
    numbers
        .iter()
        .find(|(_, value)| u64::try_from(**value).ok() == Some(number))
        .map(|(id, _)| id.clone())
}

fn missing_comment(edit: &Value, count: usize) -> Failure {
    comments::missing_comment("edit_docx_comment_missing", edit, "comment", None, count)
}

fn rebuild_comment(open: &str, inner: &str, self_closing: bool) -> String {
    if inner.is_empty() && self_closing {
        return open.to_string();
    }
    let prefix = xml::tag_prefix(open);
    format!("{}{}</{prefix}comment>", xml::open_to_paired(open), inner)
}

fn comment_element(
    id: &str,
    fields: &CommentFields,
    para_id: &str,
    text: &str,
    prefixes: Prefixes<'_>,
) -> String {
    let prefix = prefixes.word;
    let mut open = format!("<{prefix}comment {prefix}id=\"{}\"", xml::xml_escape(id));
    if let Some(author) = fields.author.as_deref().filter(|value| !value.is_empty()) {
        let _ = write!(open, " {prefix}author=\"{}\"", xml::xml_escape(author));
    }
    if let Some(initials) = fields.initials.as_deref().filter(|value| !value.is_empty()) {
        let _ = write!(open, " {prefix}initials=\"{}\"", xml::xml_escape(initials));
    }
    if let Some(date) = fields.date.as_deref().filter(|value| !value.is_empty()) {
        let _ = write!(open, " {prefix}date=\"{}\"", xml::xml_escape(date));
    }
    open.push('>');
    format!(
        "{open}<{prefix}p {}paraId=\"{}\"><{prefix}r><{prefix}t xml:space=\"preserve\">{}</{prefix}t></{prefix}r></{prefix}p></{prefix}comment>",
        prefixes.w14,
        xml::xml_escape(para_id),
        xml::xml_escape(text)
    )
}

fn anchor_comment(
    body: &str,
    find_text: &str,
    id: &str,
    prefix: &str,
) -> Result<Option<String>, Failure> {
    let mut anchored = false;
    let out = text::map_paragraphs(body, &mut |_, element, excluded| {
        if anchored {
            return Ok(None);
        }
        let runs = text::docx_runs(element, excluded);
        let offsets = text::occurrences(&text::joined(&runs.slots), find_text);
        let Some((start, end)) = offsets.first().copied() else {
            return Ok(None);
        };
        let (first_slot, _) = text::locate_slot(&runs.slots, start, false);
        let (last_slot, _) = text::locate_slot(&runs.slots, end, true);
        let first_run = runs
            .slots
            .get(first_slot)
            .and_then(|slot| runs.runs.get(slot.run));
        let last_run = runs
            .slots
            .get(last_slot)
            .and_then(|slot| runs.runs.get(slot.run));
        let (Some(first_run), Some(last_run)) = (first_run, last_run) else {
            return Ok(None);
        };
        let mut out = element.to_string();
        let after = format!(
            "<{prefix}commentRangeEnd {prefix}id=\"{id}\"/><{prefix}r><{prefix}commentReference {prefix}id=\"{id}\"/></{prefix}r>"
        );
        out.insert_str(last_run.end, &after);
        out.insert_str(
            first_run.start,
            &format!("<{prefix}commentRangeStart {prefix}id=\"{id}\"/>"),
        );
        anchored = true;
        Ok(Some(out))
    })?;
    Ok(anchored.then_some(out))
}

struct MarkerFrame {
    start: usize,
    w: bool,
    matched: bool,
    run: Option<usize>,
    own_run: Option<usize>,
}

struct RunRecord {
    start: usize,
    open_end: usize,
    close_start: usize,
    end: usize,
    refs: Vec<(usize, usize)>,
}

fn marker_removed(
    scopes: &crate::names::Scopes,
    start: &BytesStart<'_>,
    ids: &HashSet<String>,
) -> bool {
    let Some(raw) = crate::support::attr(scopes, start, "w:id") else {
        return false;
    };
    let id = crate::numbering::note_id(&raw);
    crate::numbering::keeps_comment_id(&id) && ids.contains(&id)
}

#[expect(
    clippy::too_many_lines,
    reason = "one walk resolves and deletes comment markers and empty runs"
)]
fn remove_markers(xml_text: &str, ids: &HashSet<String>) -> Option<String> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut scopes = crate::names::Scopes::new();
    let mut previous = 0usize;
    let mut open: Vec<MarkerFrame> = Vec::new();
    let mut runs: Vec<RunRecord> = Vec::new();
    let mut markers: Vec<(usize, usize)> = Vec::new();
    loop {
        let crate::support::Step::Event(event) = crate::support::step(&mut reader, &mut buffer)
        else {
            return None;
        };
        let end_pos = crate::support::reader_position(&reader);
        let start_pos = crate::support::tag_start(xml_text, previous, end_pos);
        if scopes.advance(&event).is_err() {
            return None;
        }
        match &event {
            Event::Start(start) => {
                let local = start.local_name();
                let w = scopes.namespace(start.name().as_ref()) == Some("w");
                let parent_run = open.last().and_then(|frame| frame.run);
                let own_run = if w && local.as_ref() == "r" {
                    let index = runs.len();
                    runs.push(RunRecord {
                        start: start_pos,
                        open_end: end_pos,
                        close_start: end_pos,
                        end: end_pos,
                        refs: Vec::new(),
                    });
                    Some(index)
                } else {
                    None
                };
                let marker = w
                    && matches!(
                        local.as_ref(),
                        "commentRangeStart" | "commentRangeEnd" | "commentReference"
                    );
                let matched = marker && marker_removed(&scopes, start, ids);
                open.push(MarkerFrame {
                    start: start_pos,
                    w,
                    matched,
                    run: own_run.or(parent_run),
                    own_run,
                });
            }
            Event::Empty(start) => {
                let local = start.local_name();
                let w = scopes.namespace(start.name().as_ref()) == Some("w");
                if w && matches!(
                    local.as_ref(),
                    "commentRangeStart" | "commentRangeEnd" | "commentReference"
                ) && marker_removed(&scopes, start, ids)
                {
                    let span = (start_pos, end_pos);
                    markers.push(span);
                    if let Some(run) = open.last().and_then(|frame| frame.run)
                        && let Some(record) = runs.get_mut(run)
                    {
                        record.refs.push(span);
                    }
                }
            }
            Event::End(_) => {
                let frame = open.pop()?;
                if frame.w && frame.matched {
                    let span = (frame.start, end_pos);
                    markers.push(span);
                    if let Some(run) = frame.run
                        && let Some(record) = runs.get_mut(run)
                    {
                        record.refs.push(span);
                    }
                }
                if let Some(index) = frame.own_run
                    && let Some(record) = runs.get_mut(index)
                {
                    record.close_start = start_pos;
                    record.end = end_pos;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
    let mut deletes: Vec<(usize, usize)> = Vec::new();
    let mut deleted_runs: Vec<(usize, usize)> = Vec::new();
    for run in &runs {
        if run.refs.is_empty() {
            continue;
        }
        let mut refs = run.refs.clone();
        refs.sort_unstable();
        let mut remaining = String::new();
        let mut cursor = run.open_end;
        for (start, end) in &refs {
            if *start > cursor {
                remaining.push_str(xml_text.get(cursor..*start).unwrap_or_default());
            }
            cursor = cursor.max(*end);
        }
        if run.close_start > cursor {
            remaining.push_str(xml_text.get(cursor..run.close_start).unwrap_or_default());
        }
        if remaining.trim().is_empty() {
            deleted_runs.push((run.start, run.end));
        } else {
            deletes.extend(refs);
        }
    }
    for span in markers {
        if !deleted_runs
            .iter()
            .any(|(start, end)| span.0 >= *start && span.1 <= *end)
        {
            deletes.push(span);
        }
    }
    deletes.extend(deleted_runs);
    deletes.sort_unstable();
    let mut out = String::with_capacity(xml_text.len());
    let mut cursor = 0usize;
    for (start, end) in deletes {
        let start = start.max(cursor);
        if start > cursor {
            out.push_str(xml_text.get(cursor..start).unwrap_or_default());
        }
        cursor = cursor.max(end);
    }
    out.push_str(xml_text.get(cursor..).unwrap_or_default());
    Some(out)
}

fn first_free_id(comments: &[ParsedComment]) -> String {
    let used: HashSet<u64> = comments
        .iter()
        .filter_map(|comment| comment.id.parse::<u64>().ok())
        .collect();
    let ceiling = u64::try_from(i64::MAX).unwrap_or(u64::MAX);
    crate::support::next_free_number(&used, ceiling, 1).to_string()
}

fn all_para_ids(comments: &[ParsedComment]) -> Vec<String> {
    comments
        .iter()
        .filter_map(|comment| comment.para_id.clone())
        .collect()
}

fn root_bounds(xml_text: &str, local: &str) -> Option<(usize, usize, String, bool)> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut previous = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) | Step::Cut => return None,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(xml_text, previous, end_pos);
        match &event {
            Event::Start(start) => {
                return (start.local_name().as_ref() == local)
                    .then(|| (start_pos, end_pos, start.name().as_ref().to_string(), false));
            }
            Event::Empty(start) => {
                return (start.local_name().as_ref() == local)
                    .then(|| (start_pos, end_pos, start.name().as_ref().to_string(), true));
            }
            Event::Eof => return None,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
}

fn root_close_start(xml_text: &str, local: &str) -> Option<usize> {
    let mut reader = quick_xml::Reader::from_reader(xml_text.as_bytes());
    let mut buffer = Vec::new();
    let mut previous = 0usize;
    let mut depth = 0usize;
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk | Step::Malformed(_) | Step::Cut => return None,
        };
        let end_pos = reader_position(&reader);
        let start_pos = tag_start(xml_text, previous, end_pos);
        match &event {
            Event::Start(start) => {
                if depth == 0 && start.local_name().as_ref() != local {
                    return None;
                }
                depth = depth.saturating_add(1);
            }
            Event::End(end) => {
                if depth == 0 {
                    return None;
                }
                depth = depth.saturating_sub(1);
                if depth == 0 && end.local_name().as_ref() == local {
                    return Some(start_pos);
                }
            }
            Event::Eof => return None,
            _ => {}
        }
        buffer.clear();
        previous = end_pos;
    }
}

fn comments_root(xml_text: &str) -> Option<(usize, usize, String, bool)> {
    root_bounds(xml_text, "comments")
}

fn declared_prefix(xml_text: &str, uri: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml_text);
    loop {
        match reader.read_event() {
            Ok(Event::Start(start) | Event::Empty(start)) => {
                for attribute in start.attributes().with_checks(false).flatten() {
                    let key = attribute.key.as_ref();
                    let Some(prefix) = key.strip_prefix("xmlns:") else {
                        continue;
                    };
                    if !prefix.is_empty()
                        && crate::support::value(&attribute).as_deref() == Some(uri)
                    {
                        return Some(format!("{prefix}:"));
                    }
                }
                return None;
            }
            Ok(Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// Ensure `xml_text` declares a non-empty prefix for `uri`, adding one to its root when it binds
/// only the default namespace or binds none.
fn ensure_prefix_for(
    xml_text: &str,
    root_local: &str,
    preferred: &str,
    uri: &str,
) -> (String, String) {
    if let Some(prefix) = declared_prefix(xml_text, uri) {
        return (xml_text.to_string(), prefix);
    }
    let Some((open_start, open_end, _, _)) = root_bounds(xml_text, root_local) else {
        return (xml_text.to_string(), format!("{preferred}:"));
    };
    let open = &xml_text[open_start..open_end];
    let mut prefix = preferred.to_string();
    let mut suffix = 0u32;
    while xml::attribute_value_any_quote(open, &format!("xmlns:{prefix}")).is_some() {
        suffix = suffix.saturating_add(1);
        prefix = format!("{preferred}x{suffix}");
    }
    let written = xml::set_xml_attribute(open, &format!("xmlns:{prefix}"), Some(uri));
    let out = format!(
        "{}{written}{}",
        &xml_text[..open_start],
        &xml_text[open_end..]
    );
    (out, format!("{prefix}:"))
}

fn ensure_prefix(xml_text: &str, preferred: &str, uri: &str) -> (String, String) {
    ensure_prefix_for(xml_text, "comments", preferred, uri)
}

fn ensure_comment_prefixes(xml_text: &str, word_ns: &str) -> String {
    let (xml_text, _) = ensure_prefix(xml_text, "w", word_ns);
    let (xml_text, _) = ensure_prefix(&xml_text, "w14", w14_ns());
    xml_text
}

fn comment_prefixes(comments_xml: Option<&str>, word_ns: &str) -> (String, String) {
    let word = comments_xml
        .and_then(|text| declared_prefix(text, word_ns))
        .unwrap_or_else(|| "w:".to_string());
    let w14 = comments_xml
        .and_then(|text| declared_prefix(text, w14_ns()))
        .unwrap_or_else(|| "w14:".to_string());
    (word, w14)
}

fn update_comments_xml(
    xml_text: Option<&str>,
    new_element: Option<&str>,
    word_ns: &str,
) -> Option<String> {
    let Some(existing) = xml_text.filter(|text| !text.trim().is_empty()) else {
        let mut out = format!(
            "{}<w:comments xmlns:w=\"{}\" xmlns:w14=\"{}\">",
            HEADER,
            word_ns,
            w14_ns()
        );
        if let Some(element) = new_element {
            out.push_str(element);
        }
        out.push_str("</w:comments>");
        return Some(out);
    };
    let (out, _) = ensure_prefix(existing, "w14", w14_ns());
    let (open_start, open_end, qname, self_closing) = comments_root(&out)?;
    if self_closing {
        let paired = xml::open_to_paired(&out[open_start..open_end]);
        let mut result = String::with_capacity(out.len().saturating_add(128));
        result.push_str(&out[..open_start]);
        result.push_str(&paired);
        if let Some(element) = new_element {
            result.push_str(element);
        }
        result.push_str("</");
        result.push_str(&qname);
        result.push('>');
        result.push_str(&out[open_end..]);
        return Some(result);
    }
    let close = root_close_start(&out, "comments")?;
    let mut result = String::with_capacity(out.len().saturating_add(128));
    result.push_str(&out[..close]);
    if let Some(element) = new_element {
        result.push_str(element);
    }
    result.push_str(&out[close..]);
    Some(result)
}

fn replace_comment(xml_text: &str, comment: &ParsedComment, element: &str) -> String {
    let mut out = String::with_capacity(xml_text.len());
    out.push_str(&xml_text[..comment.start]);
    out.push_str(element);
    out.push_str(&xml_text[comment.end..]);
    out
}

fn remove_comments_xml(
    xml_text: &str,
    comments: &[ParsedComment],
    ids: &HashSet<String>,
) -> String {
    let mut removed: Vec<(usize, usize)> = comments
        .iter()
        .filter(|comment| ids.contains(&comment.id))
        .map(|comment| (comment.start, comment.end))
        .collect();
    removed.sort_unstable();
    let mut out = String::with_capacity(xml_text.len());
    let mut cursor = 0usize;
    for (start, end) in removed {
        let start = start.max(cursor);
        if start > cursor {
            out.push_str(&xml_text[cursor..start]);
        }
        cursor = cursor.max(end);
    }
    out.push_str(&xml_text[cursor..]);
    out
}

fn update_companion<T: CompanionEntry>(
    existing: Option<&str>,
    parse: impl Fn(&str) -> Option<CompanionPart<T>>,
    fresh_root: impl FnOnce() -> comments::PartRoot,
    render: impl Fn(&mut comments::PartRoot, &[T]) -> String,
    mut fill: impl FnMut(&mut Vec<T>, &mut HashSet<String>, &[T]),
) -> Option<String> {
    let (mut root, mut entries, nested, mut known) = match existing {
        Some(text) => {
            let part = parse(text)?;
            let known = part
                .entries
                .iter()
                .chain(part.nested.iter())
                .map(|entry| entry.para_id().to_string())
                .collect();
            (part.root, part.entries, part.nested, known)
        }
        None => (fresh_root(), Vec::new(), Vec::new(), HashSet::new()),
    };
    fill(&mut entries, &mut known, &nested);
    Some(render(&mut root, &entries))
}

fn update_extended(
    existing: Option<&str>,
    comments: &[ParsedComment],
    parent_of: &HashMap<String, String>,
) -> Option<String> {
    update_companion(
        existing,
        parse_extended_checked,
        fresh_extended_root,
        extended_xml,
        |entries, known, _nested| {
            for comment in comments {
                let Some(para_id) = comment.para_id.as_deref() else {
                    continue;
                };
                if known.insert(para_id.to_string()) {
                    entries.push(ExtendedEntry {
                        para_id: para_id.to_string(),
                        parent: parent_of.get(para_id).cloned(),
                        done: "0".to_string(),
                        extra_attrs: Vec::new(),
                    });
                }
            }
            for entry in entries.iter_mut() {
                if let Some(parent) = parent_of.get(&entry.para_id) {
                    entry.parent = Some(parent.clone());
                }
            }
        },
    )
}

fn update_ids(existing: Option<&str>, comments: &[ParsedComment]) -> Option<String> {
    update_companion(
        existing,
        parse_ids_checked,
        fresh_ids_root,
        ids_xml,
        |entries, known, nested| {
            let mut used = UsedIds::new(
                entries
                    .iter()
                    .chain(nested.iter())
                    .map(|entry| entry.durable_id.clone()),
            );
            for comment in comments {
                let Some(para_id) = comment.para_id.as_deref() else {
                    continue;
                };
                if known.insert(para_id.to_string()) {
                    let seed = format!("docx-durable:{para_id}");
                    let durable = hex_id(&seed, &used);
                    used.insert(&durable);
                    entries.push(IdEntry {
                        para_id: para_id.to_string(),
                        durable_id: durable,
                        extra_attrs: Vec::new(),
                    });
                }
            }
        },
    )
}

fn update_people(existing: Option<&str>, comments: &[ParsedComment]) -> Option<String> {
    let requested: Vec<&str> = comments
        .iter()
        .filter_map(|comment| comment.author.as_deref().filter(|value| !value.is_empty()))
        .collect();
    if requested.is_empty() {
        return Some(existing.map_or_else(|| people_xml(&[]), str::to_string));
    }
    let authors = match existing {
        Some(text) => parse_people_checked(text)?,
        None => Vec::new(),
    };
    let mut seen: HashSet<String> = authors.iter().cloned().collect();
    let mut missing = Vec::new();
    for author in requested {
        if seen.insert(author.to_string()) {
            missing.push(author.to_string());
        }
    }
    if missing.is_empty() {
        return Some(existing.map_or_else(|| people_xml(&authors), str::to_string));
    }
    if let Some(existing) = existing {
        return append_people(existing, &missing);
    }
    let mut all = authors;
    all.extend(missing);
    Some(people_xml(&all))
}

/// The comments part's modern companions and the parts they live in.
struct CommentParts {
    comments: String,
    extended: String,
    ids: String,
    people: String,
}

impl CommentParts {
    fn of(rels: &[Relationship]) -> Self {
        Self {
            comments: related(rels, REL_COMMENTS, DOCX_COMMENTS_PART),
            extended: related(rels, REL_COMMENTS_EXTENDED, DOCX_COMMENTS_EXTENDED_PART),
            ids: related(rels, REL_COMMENTS_IDS, DOCX_COMMENTS_IDS_PART),
            people: related(rels, REL_PEOPLE, DOCX_PEOPLE_PART),
        }
    }

    fn write(
        &self,
        editor: &mut Editor,
        contents: [String; 4],
        dialect: Dialect,
    ) -> Result<(), Failure> {
        let [comments, extended, ids, people] = contents;
        let comments_rel_type = format!("{}/comments", dialect.relationship_ns());
        for (part, content, rel_type, suffix, content_type) in [
            (
                &self.comments,
                comments,
                comments_rel_type.as_str(),
                REL_COMMENTS,
                DOCX_COMMENTS_CONTENT_TYPE,
            ),
            (
                &self.extended,
                extended,
                DOCX_COMMENTS_EXTENDED_REL_TYPE,
                REL_COMMENTS_EXTENDED,
                DOCX_COMMENTS_EXTENDED_CONTENT_TYPE,
            ),
            (
                &self.ids,
                ids,
                DOCX_COMMENTS_IDS_REL_TYPE,
                REL_COMMENTS_IDS,
                DOCX_COMMENTS_IDS_CONTENT_TYPE,
            ),
            (
                &self.people,
                people,
                DOCX_PEOPLE_REL_TYPE,
                REL_PEOPLE,
                DOCX_PEOPLE_CONTENT_TYPE,
            ),
        ] {
            comments::write_part(
                editor,
                DOCX_BODY_PART,
                rel_type,
                part,
                content,
                content_type,
                |kind| kind.ends_with(suffix),
            )?;
        }
        Ok(())
    }
}

fn add_find_text(edit: &Value, reply: bool) -> Result<Option<String>, Failure> {
    if edit.get("find").is_none_or(Value::is_null) && reply {
        return Ok(None);
    }
    let text = edit_text(edit.get("find"), "find")?;
    if text.is_empty() {
        if reply {
            Ok(None)
        } else {
            Err(Failure::usage(
                vocabulary().marks.get("edit_docx_find_empty").to_string(),
            ))
        }
    } else {
        Ok(Some(text))
    }
}

fn reply_parent_id(
    edit: &Value,
    numbers: &HashMap<String, usize>,
    count: usize,
) -> Result<Option<String>, Failure> {
    match edit.get("reply_to") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let Some(number) = positive_integer(Some(value)) else {
                return Err(comments::missing(
                    "edit_docx_comment_missing",
                    &interpolated(Some(value)),
                    None,
                    count,
                ));
            };
            let Some(id) = id_for_number(number, numbers) else {
                return Err(comments::missing(
                    "edit_docx_comment_missing",
                    &number.to_string(),
                    None,
                    count,
                ));
            };
            Ok(Some(id))
        }
    }
}

#[derive(Clone, Copy)]
struct Prefixes<'a> {
    word: &'a str,
    w14: &'a str,
}

fn ensure_parent_para(
    comments_xml: &mut Option<String>,
    parsed: &[ParsedComment],
    parent_id: &str,
    edit: &Value,
    used_para: &mut UsedIds,
    count: usize,
    prefixes: Prefixes<'_>,
) -> Result<String, Failure> {
    let Some(parent) = parsed.iter().find(|comment| comment.id == parent_id) else {
        return Err(comments::missing_comment(
            "edit_docx_comment_missing",
            edit,
            "reply_to",
            None,
            count,
        ));
    };
    if let Some(para) = parent.para_id.clone() {
        return Ok(para);
    }
    let generated = hex_id(
        &format!(
            "docx-comment-para:{parent_id}:{}:{}",
            parent.author.as_deref().unwrap_or(""),
            parent.inner
        ),
        used_para,
    );
    used_para.insert(&generated);
    let updated_inner = if let Some(found) = parent.paragraphs.last() {
        let bounds = found.bounds;
        let open_tag = &parent.inner[bounds.start..bounds.open_end];
        let para_prefix =
            attribute_prefix(open_tag, "paraId").unwrap_or_else(|| prefixes.w14.to_string());
        let open = xml::set_xml_attribute(
            open_tag,
            &format!("{para_prefix}paraId"),
            Some(&xml::xml_escape(&generated)),
        );
        let mut inner = String::with_capacity(parent.inner.len().saturating_add(open.len()));
        inner.push_str(&parent.inner[..bounds.start]);
        inner.push_str(&open);
        inner.push_str(&parent.inner[bounds.open_end..]);
        inner
    } else {
        format!(
            "<{}p {}paraId=\"{}\"/>{}",
            xml::tag_prefix(&parent.open),
            prefixes.w14,
            xml::xml_escape(&generated),
            parent.inner
        )
    };
    let rebuilt = rebuild_comment(&parent.open, &updated_inner, parent.self_closing);
    *comments_xml = Some(replace_comment(
        comments_xml.as_deref().unwrap_or_default(),
        parent,
        &rebuilt,
    ));
    Ok(generated)
}

/// Add one comment, anchoring it in `body`.
///
/// # Errors
///
/// The fields are invalid, the text is not in the body, or a part cannot be written.
#[expect(
    clippy::too_many_lines,
    reason = "adding a comment resolves its parent, anchors it and writes its companions in one arm"
)]
pub(super) fn add_comment(
    editor: &mut Editor,
    session: &mut super::revisions::SessionSlot,
    body: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let dialect = Dialect::of(body);
    let fields = comments::add_fields(edit)?;
    let reply = edit.get("reply_to").is_some_and(|value| !value.is_null());
    let find_text = add_find_text(edit, reply)?;
    let rels = docx_rels(editor)?;
    let parts = CommentParts::of(&rels);
    let comments_xml = editor
        .read(&parts.comments)?
        .map(|text| ensure_comment_prefixes(&text, dialect.word_ns()));
    let (prefix, w14) = comment_prefixes(comments_xml.as_deref(), dialect.word_ns());
    let prefixes = Prefixes {
        word: &prefix,
        w14: &w14,
    };
    let parsed = match comments_xml.as_deref() {
        Some(text) => parse_comments_in(editor, session, text, &parts.comments)?,
        None => Vec::new(),
    };
    let numbers = super::revisions::comment_numbers_in(editor, session, body)?;
    let count = numbers.len();
    let parent_id = reply_parent_id(edit, &numbers, count)?;
    let id = first_free_id(&parsed);
    let mut used_para = UsedIds::new(all_para_ids(&parsed));
    let text_value = fields.text.clone().unwrap_or_default();
    let seed = format!(
        "docx-comment:{id}:{text_value}:{}:{}",
        fields.author.as_deref().unwrap_or(""),
        fields.date.as_deref().unwrap_or("")
    );
    let para_id = hex_id(&seed, &used_para);
    used_para.insert(&para_id);
    let mut comments_xml = comments_xml;
    let parent_upgraded = parent_id.as_deref().is_some_and(|parent_id| {
        parsed
            .iter()
            .find(|comment| comment.id == parent_id)
            .is_some_and(|comment| comment.para_id.is_none())
    });
    let parent_para = match parent_id.as_deref() {
        Some(parent_id) => Some(ensure_parent_para(
            &mut comments_xml,
            &parsed,
            parent_id,
            edit,
            &mut used_para,
            count,
            prefixes,
        )?),
        None => None,
    };
    let (body, body_prefix) = if find_text.is_some() {
        let local = xml::root_local(body).unwrap_or_default();
        if local.is_empty() {
            (body.to_string(), "w:".to_string())
        } else {
            ensure_prefix_for(body, &local, "w", dialect.word_ns())
        }
    } else {
        (body.to_string(), String::new())
    };
    let anchored = match find_text.as_deref() {
        None => body.clone(),
        Some(find_text) => {
            let Some(anchored) = anchor_comment(&body, find_text, &id, &body_prefix)? else {
                return Err(Failure::usage(find::docx_find_refusal(
                    editor, &body, find_text, false,
                )?));
            };
            anchored
        }
    };
    let element = comment_element(&id, &fields, &para_id, &text_value, prefixes);
    let comments_out =
        update_comments_xml(comments_xml.as_deref(), Some(&element), dialect.word_ns())
            .ok_or_else(|| super::super::package::unreadable_failure(&parts.comments))?;
    let parsed_after = parse_comments_in(editor, session, &comments_out, &parts.comments)?;
    let extended_xml_out = {
        let existing = editor.read(&parts.extended)?;
        let mut parent_of = HashMap::new();
        if let Some(parent_para) = parent_para {
            parent_of.insert(para_id.clone(), parent_para);
        }
        update_extended(existing.as_deref(), &parsed_after, &parent_of)
            .ok_or_else(|| super::super::package::unreadable_failure(&parts.extended))?
    };
    let ids_out = {
        let existing = editor.read(&parts.ids)?;
        update_ids(existing.as_deref(), &parsed_after)
            .ok_or_else(|| super::super::package::unreadable_failure(&parts.ids))?
    };
    let people_out = {
        let existing = editor.read(&parts.people)?;
        update_people(existing.as_deref(), &parsed_after)
            .ok_or_else(|| super::super::package::unreadable_failure(&parts.people))?
    };
    parts.write(
        editor,
        [comments_out, extended_xml_out, ids_out, people_out],
        dialect,
    )?;
    if parent_upgraded {
        editor.note(
            vocabulary().marks.get("edit_comment_upgraded").to_string(),
            false,
        );
    }
    Ok(anchored)
}

fn attribute_prefix(open: &str, local: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(open);
    let Ok(Event::Start(start) | Event::Empty(start)) = reader.read_event() else {
        return None;
    };
    start
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == local)
        .and_then(|attribute| {
            attribute
                .key
                .as_ref()
                .split_once(':')
                .map(|(prefix, _)| format!("{prefix}:"))
        })
}

fn element_attribute_prefix(open: &str, local: &str, fallback: &str) -> String {
    attribute_prefix(open, local)
        .or_else(|| {
            let prefix = xml::tag_prefix(open);
            (!prefix.is_empty()).then_some(prefix)
        })
        .unwrap_or_else(|| fallback.to_string())
}

fn edited_open(comment: &ParsedComment, fields: &CommentFields, fallback: &str) -> String {
    let mut open = comment.open.clone();
    if let Some(author) = fields.author.as_deref() {
        let prefix = element_attribute_prefix(&open, "author", fallback);
        open = xml::set_xml_attribute(
            &open,
            &format!("{prefix}author"),
            (!author.is_empty())
                .then(|| xml::xml_escape(author))
                .as_deref(),
        );
    }
    if let Some(initials) = fields.initials.as_deref() {
        let prefix = element_attribute_prefix(&open, "initials", fallback);
        open = xml::set_xml_attribute(
            &open,
            &format!("{prefix}initials"),
            (!initials.is_empty())
                .then(|| xml::xml_escape(initials))
                .as_deref(),
        );
    }
    if fields.date_stated {
        let prefix = element_attribute_prefix(&open, "date", fallback);
        open = xml::set_xml_attribute(
            &open,
            &format!("{prefix}date"),
            fields.date.as_deref().map(xml::xml_escape).as_deref(),
        );
    }
    open
}
fn edited_inner(comment: &ParsedComment, fields: &CommentFields, w14: &str) -> String {
    let Some(text_value) = fields.text.as_deref() else {
        return comment.inner.clone();
    };
    let paragraph = comment.paragraphs.first();
    let comment_prefix = xml::tag_prefix(&comment.open);
    let mut open = paragraph.map_or_else(
        || format!("<{comment_prefix}p>"),
        |paragraph| {
            let bounds = paragraph.bounds;
            let mut open = comment.inner[bounds.start..bounds.open_end].to_string();
            if bounds.self_closing {
                open = xml::open_to_paired(&open);
            }
            open
        },
    );
    if let Some(para_id) = comment.para_id.as_deref() {
        let prefix = attribute_prefix(&open, "paraId").unwrap_or_else(|| w14.to_string());
        open = xml::set_xml_attribute(
            &open,
            &format!("{prefix}paraId"),
            Some(&xml::xml_escape(para_id)),
        );
    }
    let prefix = xml::tag_prefix(&open);
    let properties = paragraph
        .and_then(|paragraph| paragraph.ppr)
        .and_then(|ppr| comment.inner.get(ppr.start..ppr.end))
        .unwrap_or_default();
    format!(
        "{open}{properties}<{prefix}r><{prefix}t xml:space=\"preserve\">{}</{prefix}t></{prefix}r></{prefix}p>",
        xml::xml_escape(text_value)
    )
}

fn write_edited_companions(
    editor: &mut Editor,
    parts: &CommentParts,
    parsed_after: &[ParsedComment],
) -> Result<(), Failure> {
    let extended = editor.read(&parts.extended)?;
    let ids = editor.read(&parts.ids)?;
    let people = editor.read(&parts.people)?;
    let mut companions = Vec::new();
    if let Some(existing) = extended {
        let parent_of = extended_parents(&existing);
        companions.push((
            parts.extended.as_str(),
            DOCX_COMMENTS_EXTENDED_REL_TYPE,
            REL_COMMENTS_EXTENDED,
            DOCX_COMMENTS_EXTENDED_CONTENT_TYPE,
            update_extended(Some(&existing), parsed_after, &parent_of)
                .ok_or_else(|| super::super::package::unreadable_failure(&parts.extended))?,
        ));
    }
    if let Some(existing) = ids {
        companions.push((
            parts.ids.as_str(),
            DOCX_COMMENTS_IDS_REL_TYPE,
            REL_COMMENTS_IDS,
            DOCX_COMMENTS_IDS_CONTENT_TYPE,
            update_ids(Some(&existing), parsed_after)
                .ok_or_else(|| super::super::package::unreadable_failure(&parts.ids))?,
        ));
    }
    if let Some(existing) = people {
        companions.push((
            parts.people.as_str(),
            DOCX_PEOPLE_REL_TYPE,
            REL_PEOPLE,
            DOCX_PEOPLE_CONTENT_TYPE,
            update_people(Some(&existing), parsed_after)
                .ok_or_else(|| super::super::package::unreadable_failure(&parts.people))?,
        ));
    }
    for (part, rel_type, suffix, content_type, out) in companions {
        comments::write_part(
            editor,
            DOCX_BODY_PART,
            rel_type,
            part,
            out,
            content_type,
            |kind| kind.ends_with(suffix),
        )?;
    }
    Ok(())
}

/// Edit one comment's text, author, initials or date.
///
/// # Errors
///
/// The fields are invalid, the comment does not exist, or a part cannot be written.
pub(super) fn edit_comment(
    editor: &mut Editor,
    session: &mut super::revisions::SessionSlot,
    body: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let dialect = Dialect::of(body);
    let fields = comments::edit_fields(edit)?;
    let rels = docx_rels(editor)?;
    let parts = CommentParts::of(&rels);
    let Some(comments_xml) = editor.read(&parts.comments)? else {
        return Err(missing_comment(edit, 0));
    };
    let needs_word_attrs =
        fields.author.is_some() || fields.initials.is_some() || fields.date_stated;
    let (comments_xml, word_prefix) = if needs_word_attrs {
        ensure_prefix(&comments_xml, "w", dialect.word_ns())
    } else {
        let prefix =
            declared_prefix(&comments_xml, dialect.word_ns()).unwrap_or_else(|| "w:".to_string());
        (comments_xml, prefix)
    };
    let parsed = parse_comments_in(editor, session, &comments_xml, &parts.comments)?;
    let numbers = super::revisions::comment_numbers_in(editor, session, body)?;
    let count = numbers.len();
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing_comment(edit, count));
    };
    let Some(id) = id_for_number(number, &numbers) else {
        return Err(missing_comment(edit, count));
    };
    let needs_w14 = {
        let Some(found) = parsed.iter().find(|comment| comment.id == id) else {
            return Err(missing_comment(edit, count));
        };
        fields.text.is_some() && found.para_id.is_some()
    };
    let (comments_xml, w14) = if needs_w14 {
        ensure_prefix(&comments_xml, "w14", w14_ns())
    } else {
        let w14 = declared_prefix(&comments_xml, w14_ns()).unwrap_or_else(|| "w14:".to_string());
        (comments_xml, w14)
    };
    let parsed = if needs_w14 {
        parse_comments_in(editor, session, &comments_xml, &parts.comments)?
    } else {
        parsed
    };
    let Some(comment) = parsed.iter().find(|comment| comment.id == id) else {
        return Err(missing_comment(edit, count));
    };
    let open = edited_open(comment, &fields, &word_prefix);
    let inner = edited_inner(comment, &fields, &w14);
    let rebuilt = rebuild_comment(&open, &inner, comment.self_closing);
    let comments_out = replace_comment(&comments_xml, comment, &rebuilt);
    let parsed_after = parse_comments_in(editor, session, &comments_out, &parts.comments)?;
    write_edited_companions(editor, &parts, &parsed_after)?;
    let comments_rel_type = format!("{}/comments", dialect.relationship_ns());
    comments::write_part(
        editor,
        DOCX_BODY_PART,
        &comments_rel_type,
        &parts.comments,
        comments_out,
        DOCX_COMMENTS_CONTENT_TYPE,
        |kind| kind.ends_with(REL_COMMENTS),
    )?;
    Ok(body.to_string())
}

fn extended_parents(xml_text: &str) -> HashMap<String, String> {
    parse_extended_checked(xml_text)
        .map(|part| {
            part.entries
                .into_iter()
                .chain(part.nested)
                .filter_map(|entry| entry.parent.map(|parent| (entry.para_id, parent)))
                .collect()
        })
        .unwrap_or_default()
}

fn remove_markers_from_peripheral(
    editor: &mut Editor,
    rels: &[Relationship],
    removed_ids: &HashSet<String>,
) -> Result<(), Failure> {
    for suffix in [REL_HEADER, REL_FOOTER, REL_FOOTNOTES, REL_ENDNOTES] {
        let parts: Vec<String> = rels
            .iter()
            .filter(|rel| rel.kind.ends_with(suffix))
            .map(|rel| resolve_part(part_directory(DOCX_BODY_PART), &rel.target))
            .collect();
        for part in parts {
            if editor.holds(&part) {
                editor.part_edit(&part, |xml_text| {
                    remove_markers(xml_text, removed_ids)
                        .ok_or_else(|| super::super::package::unreadable_failure(&part))
                })?;
            }
        }
    }
    Ok(())
}

fn remove_comment_parts(editor: &mut Editor, parts: &CommentParts) -> Result<(), Failure> {
    for part in [&parts.comments, &parts.extended, &parts.ids, &parts.people] {
        editor.remove(part);
        opc::remove_override(editor, part)?;
    }
    remove_relationships(editor, DOCX_RELS_PART, |rel| {
        rel.kind.ends_with(REL_COMMENTS)
            || rel.kind.ends_with(REL_COMMENTS_EXTENDED)
            || rel.kind.ends_with(REL_COMMENTS_IDS)
            || rel.kind.ends_with(REL_PEOPLE)
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "one companion removal names its root, entries, parser, renderer and filter"
)]
fn retain_companion_after_removal<T: CompanionEntry>(
    existing: &str,
    root_local: &str,
    canonical_ns: &str,
    owned: &[&str],
    para_id: impl Fn(&crate::names::Scopes, &BytesStart<'_>) -> Option<String>,
    parse: impl Fn(&str) -> Option<CompanionPart<T>>,
    render: impl Fn(&mut comments::PartRoot, &[T]) -> String,
    remove: impl Fn(&T) -> bool,
) -> Option<String> {
    let mut part = parse(existing)?;
    let stripped: HashSet<String> = part
        .nested
        .iter()
        .filter(|entry| remove(entry))
        .map(|entry| entry.para_id().to_string())
        .collect();
    let mut root = if stripped.is_empty() {
        part.root
    } else {
        comments::PartRoot::capture_where(
            existing,
            root_local,
            canonical_ns,
            owned,
            |scopes, start| {
                para_id(scopes, start).is_some_and(|para_id| stripped.contains(&para_id))
            },
        )?
    };
    part.entries.retain(|entry| !remove(entry));
    Some(render(&mut root, &part.entries))
}

fn retain_extended_after_removal(
    existing: &str,
    removed_paras: &HashSet<String>,
) -> Option<String> {
    retain_companion_after_removal(
        existing,
        "commentsEx",
        w15_ns(),
        &["commentEx"],
        |scopes, start| crate::support::attr(scopes, start, "w15:paraId"),
        parse_extended_checked,
        extended_xml,
        |entry| {
            removed_paras.contains(&entry.para_id)
                || entry
                    .parent
                    .as_ref()
                    .is_some_and(|parent| removed_paras.contains(parent))
        },
    )
}

fn retain_ids_after_removal(existing: &str, removed_paras: &HashSet<String>) -> Option<String> {
    retain_companion_after_removal(
        existing,
        "commentsIds",
        W16CID_NS,
        &["commentId"],
        |scopes, start| attr_in_namespace(scopes, start, "paraId", W16CID_NS),
        parse_ids_checked,
        ids_xml,
        |entry| removed_paras.contains(&entry.para_id),
    )
}

/// Remove one comment and every reply that answers it.
///
/// # Errors
///
/// The comment does not exist, or a part cannot be written.
pub(super) fn remove_comment(
    editor: &mut Editor,
    session: &mut super::revisions::SessionSlot,
    body: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let rels = docx_rels(editor)?;
    let parts = CommentParts::of(&rels);
    let Some(comments_xml) = editor.read(&parts.comments)? else {
        return Err(missing_comment(edit, 0));
    };
    let parsed = parse_comments_in(editor, session, &comments_xml, &parts.comments)?;
    let numbers = super::revisions::comment_numbers_in(editor, session, body)?;
    let count = numbers.len();
    let Some(number) = positive_integer(edit.get("comment")) else {
        return Err(missing_comment(edit, count));
    };
    let Some(target_id) = id_for_number(number, &numbers) else {
        return Err(missing_comment(edit, count));
    };
    let Some(target) = parsed.iter().find(|comment| comment.id == target_id) else {
        return Err(missing_comment(edit, count));
    };
    let all_ids: HashSet<String> = parsed.iter().map(|comment| comment.id.clone()).collect();
    let other_shown = parsed
        .iter()
        .any(|comment| comment.id != target.id && numbers.contains_key(&comment.id));
    let extended_existing = if other_shown {
        editor.read(&parts.extended)?
    } else {
        None
    };
    let parents = extended_existing
        .as_deref()
        .map_or_else(HashMap::new, extended_parents);
    let mut para_to_id: HashMap<String, String> = HashMap::new();
    for comment in &parsed {
        if let Some(para) = &comment.para_id {
            para_to_id.insert(para.clone(), comment.id.clone());
        }
    }
    let mut removed_ids: HashSet<String> = HashSet::from([target.id.clone()]);
    let mut removed_paras: HashSet<String> = HashSet::new();
    if let Some(para) = &target.para_id {
        removed_paras.insert(para.clone());
    }
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for (child_para, parent) in &parents {
        children
            .entry(parent.as_str())
            .or_default()
            .push(child_para.as_str());
    }
    let mut frontier: Vec<&str> = target.para_id.iter().map(String::as_str).collect();
    while let Some(parent_para) = frontier.pop() {
        for child_para in children.get(parent_para).into_iter().flatten().copied() {
            if removed_paras.insert(child_para.to_string()) {
                if let Some(id) = para_to_id.get(child_para) {
                    removed_ids.insert(id.clone());
                }
                frontier.push(child_para);
            }
        }
    }
    let any_shown = parsed
        .iter()
        .any(|comment| !removed_ids.contains(&comment.id) && numbers.contains_key(&comment.id));
    if !any_shown {
        let body_out = remove_markers(body, &all_ids)
            .ok_or_else(|| super::super::package::unreadable_failure(DOCX_BODY_PART))?;
        remove_markers_from_peripheral(editor, &rels, &all_ids)?;
        remove_comment_parts(editor, &parts)?;
        return Ok(body_out);
    }
    let comments_out = remove_comments_xml(&comments_xml, &parsed, &removed_ids);
    let extended_out = match extended_existing.as_deref() {
        Some(existing) => Some(
            retain_extended_after_removal(existing, &removed_paras)
                .ok_or_else(|| super::super::package::unreadable_failure(&parts.extended))?,
        ),
        None => None,
    };
    let ids_existing = editor.read(&parts.ids)?;
    let ids_out = match ids_existing.as_deref() {
        Some(existing) => Some(
            retain_ids_after_removal(existing, &removed_paras)
                .ok_or_else(|| super::super::package::unreadable_failure(&parts.ids))?,
        ),
        None => None,
    };
    let body_out = remove_markers(body, &removed_ids)
        .ok_or_else(|| super::super::package::unreadable_failure(DOCX_BODY_PART))?;
    remove_markers_from_peripheral(editor, &rels, &removed_ids)?;
    editor.rewrite(&parts.comments, &comments_xml, &comments_out);
    if let (Some(existing), Some(out)) = (extended_existing.as_deref(), extended_out) {
        editor.rewrite(&parts.extended, existing, &out);
    }
    if let (Some(existing), Some(out)) = (ids_existing.as_deref(), ids_out) {
        editor.rewrite(&parts.ids, existing, &out);
    }
    Ok(body_out)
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
    fn produced(document: Vec<u8>, edits: Value) -> (crate::operation::Outcome, tempfile::TempDir) {
        let directory = scratch();
        let input = fixture(directory.path(), "doc.docx", document);
        let outcome = execute(&Request {
            operation: "docx_edit".to_string(),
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
        let path = directory.path().join("edited.docx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "edited.docx", directory.path())
        else {
            panic!("the produced document reads as text");
        };
        text
    }

    fn well_formed(xml_text: &str) -> bool {
        let mut reader = quick_xml::Reader::from_str(xml_text);
        loop {
            match reader.read_event() {
                Ok(Event::Eof) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    }

    fn document_package(document: &str, comments: &str) -> Vec<u8> {
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdC" Type="{r}/comments" Target="comments.xml"/></Relationships>"#
        );
        let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/></Types>"#;
        let parts: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()),
            ("word/document.xml".to_owned(), document.as_bytes().to_vec()),
            ("word/_rels/document.xml.rels".to_owned(), rels.into_bytes()),
            ("word/comments.xml".to_owned(), comments.as_bytes().to_vec()),
        ];
        crate::writing::package::write_package(&parts).expect("a package")
    }

    fn comment_package(body: &str, comments: &str) -> Vec<u8> {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:r="{r}"><w:body>{body}</w:body></w:document>"#
        );
        document_package(&document, comments)
    }

    #[test]
    fn a_comment_is_added_anchored_and_read_back() {
        let (outcome, directory) = produced(
            build::docx_comment_thread(),
            json!([{
                "op": "add_comment",
                "find": "Ordinary body text",
                "text": "A fresh note",
                "author": "Anna Petrova",
                "initials": "AP",
                "date": "2026-01-01T00:00:00Z",
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.docx");
        let parts = [
            "word/comments.xml",
            "word/commentsExtended.xml",
            "word/commentsIds.xml",
            "word/people.xml",
        ];
        for part in parts {
            assert!(!crate::test_support::part(&path, part).is_empty(), "{part}");
        }
        let comments = crate::test_support::part(&path, "word/comments.xml");
        assert!(comments.contains("A fresh note"), "{comments}");
        let body = crate::test_support::part(&path, "word/document.xml");
        assert!(body.contains("commentRangeStart"), "{body}");
        assert!(read_text(&directory).contains("A fresh note"));
    }

    #[test]
    fn a_comment_added_to_a_default_namespace_part_declares_its_prefix() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><comments xmlns="{w}" xmlns:w14="{w14}"><comment><p w14:paraId="AAAA"><r><t>Existing</t></r></p></comment></comments>"#
        );
        let bytes = comment_package(r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>", &comments);
        let (outcome, directory) = produced(
            bytes,
            json!([{
                "op": "add_comment",
                "find": "Body",
                "text": "A fresh note",
                "author": "Anna",
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(well_formed(&comments), "{comments}");
        assert!(comments.contains("xmlns:w="), "{comments}");
        assert!(comments.contains("<w:comment w:id="), "{comments}");
    }

    #[test]
    fn a_reply_and_removal_round_trip() {
        let (outcome, directory) = produced(
            build::docx_comment_thread(),
            json!([
                { "op": "add_comment", "find": "Ordinary body text", "text": "A reply", "author": "Ivan Petrov", "reply_to": 1 },
                { "op": "remove_comment", "comment": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(!comments.contains("Needs a citation"), "{comments}");
        assert!(!comments.contains("A reply"), "{comments}");
    }

    #[test]
    fn editing_a_comment_updates_its_text_and_author() {
        let (outcome, directory) = produced(
            build::docx_comment_thread(),
            json!([{
                "op": "edit_comment",
                "comment": 1,
                "text": "Rewritten note",
                "author": "Ivan Petrov",
                "initials": "IP",
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(comments.contains("Rewritten note"), "{comments}");
        assert!(comments.contains("Ivan Petrov"), "{comments}");
        assert!(!comments.contains("Needs a citation"), "{comments}");
        assert!(read_text(&directory).contains("Rewritten note"));
    }

    #[test]
    fn editing_a_multi_paragraph_comment_replaces_its_whole_text_and_keeps_properties() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let body = r#"<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#;
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="A"><w:p w14:paraId="11111111"><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>First</w:t></w:r></w:p><w:p w14:paraId="22222222"><w:r><w:t>Second</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let (outcome, directory) = produced(
            comment_package(body, &comments),
            json!([{ "op": "edit_comment", "comment": 1, "text": "Rewritten" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let out =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(out.contains("Rewritten"), "{out}");
        assert!(!out.contains("First"), "{out}");
        assert!(!out.contains("Second"), "{out}");
        assert!(out.contains("<w:jc"), "{out}");
        assert!(out.contains(r#"w14:paraId="22222222""#), "{out}");
        assert!(!out.contains(r#"w14:paraId="11111111""#), "{out}");
        assert_eq!(parse_comments(&out).len(), 1);
    }

    #[test]
    fn editing_a_self_closing_comment_paragraph_with_an_angle_in_an_attribute_is_well_formed() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let body = r#"<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#;
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="A"><w:p w:rsidR="a>b"/></w:comment></w:comments>"#
        );
        let (outcome, directory) = produced(
            comment_package(body, &comments),
            json!([{ "op": "edit_comment", "comment": 1, "text": "Rewritten" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let out =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        let parsed = parse_comments(&out);
        assert_eq!(parsed.len(), 1, "{out}");
        assert!(parsed[0].inner.contains("Rewritten"), "{out}");
        assert!(read_text(&directory).contains("Rewritten"));
    }

    #[test]
    fn removing_the_last_comment_removes_the_parts_and_relationships() {
        let (outcome, directory) = produced(
            build::docx_comment_thread(),
            json!([
                { "op": "remove_comment", "comment": 1 },
                { "op": "remove_comment", "comment": 1 },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.docx");
        for part in [
            "word/comments.xml",
            "word/commentsExtended.xml",
            "word/commentsIds.xml",
            "word/people.xml",
        ] {
            assert!(
                crate::test_support::try_part(&path, part).is_none(),
                "{part} left behind"
            );
        }
        let rels = crate::test_support::part(&path, "word/_rels/document.xml.rels");
        assert!(!rels.contains("/comments"), "{rels}");
    }

    #[test]
    fn removing_the_last_comment_ignores_an_unreadable_extended_part() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let max = vocabulary().limits.xml_element_depth_max;
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:r="{r}"><w:body><w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p></w:body></w:document>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let deep = format!(
            "<w15:commentsEx xmlns:w15=\"{w15}\">{}{}</w15:commentsEx>",
            "<w15:wrap>".repeat(max),
            "</w15:wrap>".repeat(max)
        );
        let malformed = format!("<w15:commentsEx xmlns:w15=\"{w15}\"><w15:commentEx");
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdC" Type="{r}/comments" Target="comments.xml"/><Relationship Id="rIdE" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/></Relationships>"#
        );
        let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/><Override PartName="/word/commentsExtended.xml" ContentType="application/vnd.ms-word.commentsExtended+xml"/></Types>"#;
        for extended in [deep, malformed] {
            let parts: Vec<(String, Vec<u8>)> = vec![
                ("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()),
                ("word/document.xml".to_owned(), document.as_bytes().to_vec()),
                (
                    "word/_rels/document.xml.rels".to_owned(),
                    rels.as_bytes().to_vec(),
                ),
                ("word/comments.xml".to_owned(), comments.as_bytes().to_vec()),
                (
                    "word/commentsExtended.xml".to_owned(),
                    extended.as_bytes().to_vec(),
                ),
            ];
            let bytes = crate::writing::package::write_package(&parts).expect("a package");
            let (outcome, directory) =
                produced(bytes, json!([{ "op": "remove_comment", "comment": 1 }]));
            assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
            assert!(
                crate::test_support::try_part(
                    &directory.path().join("edited.docx"),
                    "word/comments.xml"
                )
                .is_none()
            );
        }
    }

    #[test]
    fn a_reply_is_delivered_as_a_reply_to_its_parent() {
        let (outcome, directory) = produced(
            build::docx_comment_thread(),
            json!([{
                "op": "add_comment",
                "find": "Ordinary body text",
                "text": "A reply",
                "author": "Ivan Petrov",
                "reply_to": 1,
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let text = read_text(&directory);
        assert!(text.contains("A reply"), "{text}");
        assert!(text.contains("reply to Comment 1"), "{text}");
    }

    #[test]
    fn a_reply_attaches_a_paragraph_id_to_a_self_closing_parent() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:r="{r}"><w:body><w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Anchor text</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p></w:body></w:document>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"/></w:comments>"#
        );
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdC" Type="{r}/comments" Target="comments.xml"/></Relationships>"#
        );
        let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/></Types>"#;
        let parts: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()),
            ("word/document.xml".to_owned(), document.as_bytes().to_vec()),
            (
                "word/_rels/document.xml.rels".to_owned(),
                rels.as_bytes().to_vec(),
            ),
            ("word/comments.xml".to_owned(), comments.as_bytes().to_vec()),
        ];
        let bytes = crate::writing::package::write_package(&parts).expect("a package");
        let (outcome, directory) = produced(
            bytes,
            json!([{
                "op": "add_comment",
                "find": "Anchor text",
                "text": "A reply",
                "author": "Ivan Petrov",
                "reply_to": 1,
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(comments.contains("w14:paraId="), "{comments}");
        assert!(
            !comments.contains(r#"<w:comment w:id="1" w:author="Anna"/>"#),
            "{comments}"
        );
        let text = read_text(&directory);
        assert!(text.contains("reply to Comment 1"), "{text}");
        assert!(text.contains("A reply"), "{text}");
    }

    #[test]
    fn a_comment_id_at_the_integer_bound_does_not_loop_forever() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let parsed = parse_comments(&format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="9223372036854775807" w:author="A"/><w:comment w:id="0" w:author="A"/></w:comments>"#
        ));
        assert_eq!(first_free_id(&parsed), "1");
        let parsed = parse_comments(&format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="9223372036854775807" w:author="A"/></w:comments>"#
        ));
        assert_eq!(first_free_id(&parsed), "1");
    }

    #[test]
    fn comments_are_numbered_in_reference_order_across_peripheral_stories() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let deep_open = "<w:sdt><w:sdtContent>".repeat(70);
        let deep_close = "</w:sdtContent></w:sdt>".repeat(70);
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:r="{r}"><w:body><w:p><w:commentRangeStart w:id="3"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p><w:p><w:r><w:txbxContent><w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rIdTB"/></w:sectPr></w:pPr><w:r><w:t>Box</w:t></w:r></w:p></w:txbxContent></w:r></w:p><w:p>{deep_open}<w:commentRangeStart w:id="8"/>{deep_close}<w:r><w:t>Deep</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rIdH"/><w:footerReference w:type="default" r:id="rIdF"/></w:sectPr></w:body></w:document>"#
        );
        let markers = |tag: &str, id: &str| {
            format!(
                r#"<w:commentRangeStart w:id="{id}"/><w:r><w:t>{tag}</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#
            )
        };
        let header = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:hdr xmlns:w="{w}"><w:p>{}</w:p></w:hdr>"#,
            markers("Header", "2")
        );
        let text_box_header = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:hdr xmlns:w="{w}"><w:p>{}</w:p></w:hdr>"#,
            markers("Text box header", "6")
        );
        let footer = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:ftr xmlns:w="{w}"><w:p>{}</w:p></w:ftr>"#,
            markers("Footer", "4")
        );
        let footnotes = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:footnotes xmlns:w="{w}"><w:footnote w:id="1"><w:p>{}</w:p></w:footnote></w:footnotes>"#,
            markers("Footnote", "5")
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="A"><w:p><w:r><w:t>Unreferenced</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="A"><w:p><w:r><w:t>Header note</w:t></w:r></w:p></w:comment><w:comment w:id="3" w:author="A"><w:p><w:r><w:t>Body note</w:t></w:r></w:p></w:comment><w:comment w:id="4" w:author="A"><w:p><w:r><w:t>Footer note</w:t></w:r></w:p></w:comment><w:comment w:id="5" w:author="A"><w:p><w:r><w:t>Footnote note</w:t></w:r></w:p></w:comment><w:comment w:id="6" w:author="A"><w:p><w:r><w:t>Text box header note</w:t></w:r></w:p></w:comment><w:comment w:id="7" w:author="A"><w:p/></w:comment><w:comment w:id="8" w:author="A"><w:p><w:r><w:t>Deep note</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Type="{r}/header" Target="header1.xml"/><Relationship Id="rIdTB" Type="{r}/header" Target="header2.xml"/><Relationship Id="rIdF" Type="{r}/footer" Target="footer1.xml"/><Relationship Id="rIdN" Type="{r}/footnotes" Target="footnotes.xml"/><Relationship Id="rIdC" Type="{r}/comments" Target="comments.xml"/></Relationships>"#
        );
        let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/header2.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/></Types>"#;
        let parts: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()),
            ("word/document.xml".to_owned(), document.as_bytes().to_vec()),
            (
                "word/_rels/document.xml.rels".to_owned(),
                rels.as_bytes().to_vec(),
            ),
            ("word/header1.xml".to_owned(), header.as_bytes().to_vec()),
            (
                "word/header2.xml".to_owned(),
                text_box_header.as_bytes().to_vec(),
            ),
            ("word/footer1.xml".to_owned(), footer.as_bytes().to_vec()),
            (
                "word/footnotes.xml".to_owned(),
                footnotes.as_bytes().to_vec(),
            ),
            ("word/comments.xml".to_owned(), comments.as_bytes().to_vec()),
        ];
        let directory = scratch();
        let path = directory.path().join("peripheral.docx");
        std::fs::write(
            &path,
            crate::writing::package::write_package(&parts).expect("a package"),
        )
        .expect("a written package");
        let mut editor =
            Editor::open(&path, crate::vocabulary::Family::Docx).expect("an opened document");
        let numbers =
            super::super::revisions::comment_numbers(&mut editor, &document).expect("numbers");
        assert_eq!(numbers.get("3"), Some(&1));
        assert_eq!(numbers.get("2"), Some(&2));
        assert_eq!(numbers.get("4"), Some(&3));
        assert_eq!(numbers.get("5"), Some(&4));
        assert_eq!(numbers.get("1"), Some(&5));
        assert_eq!(numbers.get("6"), Some(&6));
        assert_eq!(numbers.get("8"), Some(&7));
        assert_eq!(numbers.get("7"), None);
    }

    #[test]
    fn a_multi_paragraph_comment_is_keyed_by_its_last_paragraph() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="11111111"><w:r><w:t>First</w:t></w:r></w:p><w:p w14:paraId="22222222"><w:r><w:t>Second</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed[0].para_id.as_deref(), Some("22222222"));
        let body = r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>";
        let bytes = comment_package(body, &comments);
        let (outcome, directory) = produced(
            bytes,
            json!([{
                "op": "edit_comment",
                "comment": 1,
                "text": "Rewritten",
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(!comments.contains(r#"w14:paraId="11111111""#), "{comments}");
        assert!(comments.contains(r#"w14:paraId="22222222""#), "{comments}");
        assert!(read_text(&directory).contains("Rewritten"));
        let bytes = comment_package(body, &comments);
        let (outcome, directory) = produced(
            bytes,
            json!([{
                "op": "add_comment",
                "text": "A reply",
                "author": "Ivan",
                "reply_to": 1,
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let extended = crate::test_support::part(
            &directory.path().join("edited.docx"),
            "word/commentsExtended.xml",
        );
        assert!(
            extended.contains(r#"w15:paraIdParent="22222222""#),
            "{extended}"
        );
    }

    #[test]
    fn a_reply_attaches_a_generated_paragraph_id_to_the_last_paragraph() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>First</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let bytes = comment_package(r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>", &comments);
        let (outcome, directory) = produced(
            bytes,
            json!([{
                "op": "add_comment",
                "text": "A reply",
                "author": "Ivan",
                "reply_to": 1,
            }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        let parsed = parse_comments(&comments);
        let parent = parsed
            .iter()
            .find(|comment| comment.id == "1")
            .expect("the parent comment");
        assert!(parent.para_id.is_some(), "{comments}");
        let opens: Vec<&str> = parent
            .paragraphs
            .iter()
            .map(|paragraph| &parent.inner[paragraph.bounds.start..paragraph.bounds.open_end])
            .collect();
        assert!(!opens[0].contains("w14:paraId"), "{comments}");
        assert!(opens[1].contains("w14:paraId"), "{comments}");
    }

    #[test]
    fn a_missing_comment_count_is_the_number_the_reading_displays() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="A"><w:p><w:r><w:t>Shown</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="A"><w:p/></w:comment></w:comments>"#
        );
        let bytes = comment_package(r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>", &comments);
        for edit in [
            json!({ "op": "edit_comment", "comment": 99, "text": "X" }),
            json!({ "op": "remove_comment", "comment": 99 }),
            json!({ "op": "add_comment", "text": "X", "reply_to": 99 }),
        ] {
            let (outcome, _directory) = produced(bytes.clone(), json!([edit]));
            let failure = outcome.failure.expect("a refusal");
            assert_eq!(
                failure.reason, "no comment 99: the document has 1 comment",
                "{failure:?}"
            );
        }
    }

    #[test]
    fn removing_a_comment_strips_paired_markers_and_their_empty_run() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let body = concat!(
            r#"<w:p><w:commentRangeStart w:id="1"></w:commentRangeStart>"#,
            r#"<w:r><w:t>Anchored</w:t></w:r>"#,
            r#"<w:commentRangeEnd w:id="1"></w:commentRangeEnd>"#,
            r#"<w:r><w:commentReference w:id="1"></w:commentReference></w:r></w:p>"#,
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="11111111"><w:r><w:t>Note</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let bytes = comment_package(body, &comments);
        let (outcome, directory) =
            produced(bytes, json!([{ "op": "remove_comment", "comment": 1 }]));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let body =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/document.xml");
        assert!(!body.contains("commentRangeStart"), "{body}");
        assert!(!body.contains("commentRangeEnd"), "{body}");
        assert!(!body.contains("commentReference"), "{body}");
        assert_eq!(body.matches("<w:r>").count(), 1, "{body}");
        assert!(body.contains("Anchored"), "{body}");
    }

    #[test]
    fn comment_parts_read_under_any_namespace_prefix() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let comments = format!(
            r#"<x:comments xmlns:x="{w}" xmlns:q="{w14}"><x:comment x:id="1" x:author="Anna"><x:p q:paraId="AAAA"><x:r><x:t>One</x:t></x:r></x:p></x:comment></x:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "1");
        assert_eq!(parsed[0].author.as_deref(), Some("Anna"));
        assert_eq!(parsed[0].para_id.as_deref(), Some("AAAA"));
        let extended = format!(
            r#"<e:commentsEx xmlns:e="{w15}"><e:commentEx e:paraId="AAAA" e:paraIdParent="BBBB" e:done="1"/></e:commentsEx>"#
        );
        let entries = parse_extended(&extended);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].para_id, "AAAA");
        assert_eq!(entries[0].parent.as_deref(), Some("BBBB"));
        assert_eq!(entries[0].done, "1");
        let ids = format!(
            r#"<c:commentsIds xmlns:c="{W16CID_NS}"><c:commentId c:paraId="AAAA" c:durableId="DDDD"/></c:commentsIds>"#
        );
        let entries = parse_ids(&ids);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].para_id, "AAAA");
        assert_eq!(entries[0].durable_id, "DDDD");
        let people = format!(r#"<q:people xmlns:q="{w15}"><q:person q:author="Anna"/></q:people>"#);
        assert_eq!(parse_people(&people), vec!["Anna".to_string()]);
    }

    #[test]
    fn a_malformed_comment_part_yields_no_entries() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let malformed = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1"><w:p></w:comment></w:comments>"#
        );
        assert!(parse_comments(&malformed).is_empty());
        let malformed = r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:commentEx w15:paraId="A"></w15:commentsEx>"#;
        assert!(parse_extended(malformed).is_empty());
        let cut = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1"><w:p><w:r><w:t>one</w:t></w:r></w:p></w:comment><w:comment w:id="2"><w:p>"#
        );
        assert_eq!(parse_comments(&cut).len(), 1);
    }

    #[test]
    fn a_comment_edit_works_in_parts_spelled_with_another_prefix() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><x:document xmlns:x="{w}" xmlns:r="{r}"><x:body><x:p><x:r><x:t>Ordinary body text</x:t></x:r></x:p></x:body></x:document>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><x:comments xmlns:x="{w}" xmlns:q="{w14}"><x:comment x:id="1" x:author="Anna"><x:p q:paraId="11111111"><x:r><x:t>Existing</x:t></x:r></x:p></x:comment></x:comments>"#
        );
        let (outcome, directory) = produced(
            document_package(&document, &comments),
            json!([{ "op": "add_comment", "find": "Ordinary body text", "text": "Fresh" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.docx");
        let body = crate::test_support::part(&path, "word/document.xml");
        assert!(well_formed(&body), "{body}");
        assert!(body.contains("<w:commentRangeStart w:id=\"2\"/>"), "{body}");
        let comments = crate::test_support::part(&path, "word/comments.xml");
        assert!(well_formed(&comments), "{comments}");
        assert!(comments.contains("<w:comment w:id=\"2\""), "{comments}");
        assert_eq!(comments.matches("</w:comments>").count(), 1, "{comments}");
        assert!(read_text(&directory).contains("Fresh"));
    }

    #[test]
    fn a_self_closing_comments_root_accepts_a_new_comment() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"/>"#
        );
        let bytes = comment_package(r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>", &comments);
        let (outcome, directory) = produced(
            bytes,
            json!([{ "op": "add_comment", "find": "Body", "text": "Fresh" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let comments =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(well_formed(&comments), "{comments}");
        assert!(comments.contains("Fresh"), "{comments}");
        assert_eq!(comments.matches("</w:comments>").count(), 1, "{comments}");
    }

    #[test]
    fn removing_a_comment_strips_a_reference_outside_a_run() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let body = r#"<w:p><w:commentReference w:id="1"/><w:r><w:t>Body</w:t></w:r></w:p>"#;
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let bytes = comment_package(body, &comments);
        let (outcome, directory) =
            produced(bytes, json!([{ "op": "remove_comment", "comment": 1 }]));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let body =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/document.xml");
        assert!(well_formed(&body), "{body}");
        assert!(!body.contains("commentReference"), "{body}");
    }

    #[test]
    fn foreign_namespace_comment_elements_are_ignored() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let comments = format!(
            r#"<x:comments xmlns:x="urn:other" xmlns:w="{w}"><x:comment w:id="1"><x:p w14:paraId="AAAA" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><x:r><x:t>Foreign</x:t></x:r></x:p></x:comment></x:comments>"#
        );
        assert!(parse_comments(&comments).is_empty(), "{comments}");
        let comments = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1"><x:p w14:paraId="AAAA" xmlns:x="urn:other" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:r><w:t>Own</w:t></w:r></x:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].para_id, None);
    }

    #[test]
    fn comment_definitions_at_the_depth_bound_are_parsed_and_their_children_skipped() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let max = vocabulary().limits.xml_element_depth_max;
        let at_bound = "<w:sdt>".repeat(max - 2);
        let at_bound_close = "</w:sdt>".repeat(max - 2);
        let comments = format!(
            r#"<w:comments xmlns:w="{w}">{at_bound}<w:comment w:id="1"><w:p><w:r><w:t>Deep</w:t></w:r></w:p></w:comment>{at_bound_close}</w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1, "{comments}");
        assert_eq!(parsed[0].id, "1");
        assert_eq!(parsed[0].para_id, None);
        let below = "<w:sdt>".repeat(max - 3);
        let below_close = "</w:sdt>".repeat(max - 3);
        let comments = format!(
            r#"<w:comments xmlns:w="{w}">{below}<w:comment w:id="1"><w:p w14:paraId="AAAA" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:r><w:t>Deep</w:t></w:r></w:p></w:comment>{below_close}</w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1, "{comments}");
        assert_eq!(parsed[0].para_id, None);
    }

    #[test]
    fn a_comment_definition_nested_past_the_depth_bound_is_not_numbered() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let depth = vocabulary().limits.xml_element_depth_max + 2;
        let deep_open = "<w:sdt><w:sdtContent>".repeat(depth / 2);
        let deep_close = "</w:sdtContent></w:sdt>".repeat(depth / 2);
        let comments = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1"><w:p><w:r><w:t>Shown</w:t></w:r></w:p></w:comment>{deep_open}<w:comment w:id="2"><w:p><w:r><w:t>Deep</w:t></w:r></w:p></w:comment>{deep_close}</w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1, "{comments}");
        assert_eq!(parsed[0].id, "1");
    }

    #[test]
    fn a_comment_part_nested_past_the_depth_bound_is_refused() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let max = vocabulary().limits.xml_element_depth_max;
        let comments = format!(
            r#"<w:comments xmlns:w="{w}">{}{}</w:comments>"#,
            "<w:wrap>".repeat(max),
            "</w:wrap>".repeat(max)
        );
        let body = r"<w:p><w:r><w:t>Body</w:t></w:r></w:p>";
        let (outcome, _directory) = produced(
            comment_package(body, &comments),
            json!([{ "op": "add_comment", "find": "Body", "text": "New" }]),
        );
        let failure = outcome
            .failure
            .expect("an unreadable comments part is refused");
        assert!(
            failure.reason.contains("word/comments.xml"),
            "{}",
            failure.reason
        );
    }

    #[test]
    fn editing_a_referenced_empty_comment_keeps_its_paragraph_and_id() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let body = r#"<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#;
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="AAAA"/></w:comment></w:comments>"#
        );
        let (outcome, directory) = produced(
            comment_package(body, &comments),
            json!([{ "op": "edit_comment", "comment": 1, "text": "Rewritten" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let out =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/comments.xml");
        assert!(out.contains("Rewritten"), "{out}");
        assert_eq!(out.matches("<w:p ").count(), 1, "{out}");
        assert_eq!(out.matches("w14:paraId=\"AAAA\"").count(), 1, "{out}");
    }

    #[test]
    fn a_comment_marker_in_a_default_namespace_part_removes_with_a_prefixed_id() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><document xmlns="{w}" xmlns:w="{w}" xmlns:r="{r}"><body><p><commentRangeStart w:id="1"/><r><t>Body</t></r><commentRangeEnd w:id="1"/><r><commentReference w:id="1"/></r></p></body></document>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><comments xmlns="{w}" xmlns:w="{w}"><comment w:id="1" w:author="Anna"><p><r><t>Note</t></r></p></comment></comments>"#
        );
        let (outcome, directory) = produced(
            document_package(&document, &comments),
            json!([{ "op": "remove_comment", "comment": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let body =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/document.xml");
        assert!(!body.contains("commentRangeStart"), "{body}");
        assert!(!body.contains("commentReference"), "{body}");
    }

    #[test]
    fn removing_the_last_shown_comment_removes_parts_with_an_empty_definition_left() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let body = r#"<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#;
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>Shown</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="Ivan"/></w:comments>"#
        );
        let (outcome, directory) = produced(
            comment_package(body, &comments),
            json!([{ "op": "remove_comment", "comment": 1 }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            crate::test_support::try_part(
                &directory.path().join("edited.docx"),
                "word/comments.xml"
            )
            .is_none()
        );
    }

    #[test]
    fn adding_a_person_keeps_the_existing_people_entries_data() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let existing = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w15:people xmlns:w15="{w15}"><w15:person w15:author="Anna" custom="keep"><w15:presenceInfo w15:providerId="AD" w15:userId="anna@example.com" w15:extra="1"/></w15:person></w15:people>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>A</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="Ivan"><w:p><w:r><w:t>B</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        let out = update_people(Some(&existing), &parsed).expect("a readable people part");
        assert!(out.contains("custom=\"keep\""), "{out}");
        assert!(out.contains("w15:providerId=\"AD\""), "{out}");
        assert!(out.contains("w15:userId=\"anna@example.com\""), "{out}");
        assert!(out.contains("w15:extra=\"1\""), "{out}");
        assert!(out.contains("w15:author=\"Ivan\""), "{out}");
    }

    #[test]
    fn companion_parts_keep_the_root_the_document_wrote() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let comments = format!(
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="AAAA"><w:r><w:t>One</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        let extended = format!(
            r#"<?xml version="1.0"?><w15:commentsEx xmlns:w15="{w15}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w15" custom="1"><w15:commentEx w15:paraId="AAAA" w15:done="1"/><w15:extLst><w15:ext uri="x"/></w15:extLst></w15:commentsEx>"#
        );
        let out = update_extended(Some(&extended), &parsed, &HashMap::new())
            .expect("a readable extended part");
        assert!(out.contains(r#"mc:Ignorable="w15""#), "{out}");
        assert!(out.contains(r#"custom="1""#), "{out}");
        assert!(
            out.contains("<w15:extLst><w15:ext uri=\"x\"/></w15:extLst>"),
            "{out}"
        );
        assert!(out.contains(r#"w15:paraId="AAAA""#), "{out}");
        let ids = format!(
            r#"<w16cid:commentsIds xmlns:w16cid="{W16CID_NS}" custom="2"><w16cid:commentId w16cid:paraId="AAAA" w16cid:durableId="DDDD"/><w16cid:extLst/></w16cid:commentsIds>"#
        );
        let out = update_ids(Some(&ids), &parsed).expect("a readable ids part");
        assert!(out.contains(r#"custom="2""#), "{out}");
        assert!(out.contains("<w16cid:extLst/>"), "{out}");
        assert!(out.contains(r#"w16cid:durableId="DDDD""#), "{out}");
        let people = format!(
            r#"<w15:people xmlns:w15="{w15}" custom="3"><w15:person w15:author="Anna"><w15:presenceInfo w15:providerId="AD" w15:userId="a@b"/></w15:person><w15:extLst/></w15:people>"#
        );
        let out = update_people(Some(&people), &parsed).expect("a readable people part");
        assert!(out.contains(r#"custom="3""#), "{out}");
        assert!(out.contains("<w15:extLst/>"), "{out}");
    }

    #[test]
    fn a_companion_part_nested_past_the_depth_bound_is_not_overwritten() {
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = format!(
            "<w15:commentsEx xmlns:w15=\"{w15}\">{}{}</w15:commentsEx>",
            "<w15:wrap>".repeat(max),
            "</w15:wrap>".repeat(max)
        );
        assert!(parse_extended_checked(&deep).is_none());
        assert!(update_extended(Some(&deep), &[], &HashMap::new()).is_none());
        let deep_ids = format!(
            "<w16cid:commentsIds xmlns:w16cid=\"{W16CID_NS}\">{}{}</w16cid:commentsIds>",
            "<w16cid:wrap>".repeat(max),
            "</w16cid:wrap>".repeat(max)
        );
        assert!(update_ids(Some(&deep_ids), &[]).is_none());
        let deep_people = format!(
            "<w15:people xmlns:w15=\"{w15}\">{}{}</w15:people>",
            "<w15:wrap>".repeat(max),
            "</w15:wrap>".repeat(max)
        );
        assert_eq!(
            update_people(Some(&deep_people), &[]).as_deref(),
            Some(deep_people.as_str())
        );
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let comments = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert!(update_people(Some(&deep_people), &parsed).is_none());
    }

    #[test]
    fn comment_markers_are_resolved_by_the_wordprocessingml_namespace() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let ids = HashSet::from(["1".to_string()]);
        let body = format!(
            r#"<document xmlns="{w}" xmlns:w="{w}" xmlns:x="urn:other"><body><x:commentRangeStart x:id="1"/><commentRangeStart id="1"/><commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:r><w:commentReference w:id="1"/></w:r></body></document>"#
        );
        let out = remove_markers(&body, &ids).expect("a readable body");
        assert!(out.contains(r#"<x:commentRangeStart x:id="1"/>"#), "{out}");
        assert!(out.contains(r#"<commentRangeStart id="1"/>"#), "{out}");
        assert!(!out.contains(r#"<commentRangeStart w:id="1"/>"#), "{out}");
        assert!(!out.contains("commentReference"), "{out}");
        let default_part = format!(
            r#"<document xmlns="{w}" xmlns:w="{w}"><body><commentRangeStart w:id="1"/></body></document>"#
        );
        let out = remove_markers(&default_part, &ids).expect("a readable body");
        assert!(!out.contains("commentRangeStart"), "{out}");
    }

    #[test]
    fn editing_a_comment_keeps_the_elements_own_attribute_prefix() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<comments xmlns="{w}" xmlns:w="{w}" xmlns:ns0="{w}" xmlns:w14="{w14}"><ns0:comment ns0:id="1" ns0:author="Anna"><ns0:p w14:paraId="AAAA"><ns0:r><ns0:t>Old</ns0:t></ns0:r></ns0:p></ns0:comment></comments>"#
        );
        let parsed = parse_comments(&comments);
        assert_eq!(parsed.len(), 1);
        let fields =
            comments::add_fields(&json!({ "text": "New", "author": "Ivan" })).expect("fields");
        let open = edited_open(&parsed[0], &fields, "w:");
        assert!(open.contains(r#"ns0:author="Ivan""#), "{open}");
        assert!(!open.contains("w:author"), "{open}");
    }

    #[test]
    fn adding_a_comment_to_a_default_namespace_body_declares_its_prefix() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><document xmlns="{w}" xmlns:r="{r}"><body><p><r><t>Body</t></r></p></body></document>"#
        );
        let comments = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><comments xmlns="{w}" xmlns:w="{w}"><comment w:id="1" w:author="Anna"><p><r><t>Old</t></r></p></comment></comments>"#
        );
        let (outcome, directory) = produced(
            document_package(&document, &comments),
            json!([{ "op": "add_comment", "find": "Body", "text": "New" }]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let body =
            crate::test_support::part(&directory.path().join("edited.docx"), "word/document.xml");
        assert!(well_formed(&body), "{body}");
        assert!(body.contains("xmlns:w="), "{body}");
        assert!(body.contains("commentRangeStart"), "{body}");
    }

    #[test]
    fn a_people_part_with_a_foreign_root_is_not_rebuilt() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let foreign = r#"<x:other xmlns:x="urn:other"/>"#;
        let comments = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1" w:author="Ivan"><w:p><w:r><w:t>One</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        assert!(update_people(Some(foreign), &parsed).is_none());
        let authorless = format!(
            r#"<w:comments xmlns:w="{w}"><w:comment w:id="1"><w:p><w:r><w:t>One</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&authorless);
        assert_eq!(
            update_people(Some(foreign), &parsed).as_deref(),
            Some(foreign)
        );
    }

    #[test]
    fn replacing_a_comments_text_takes_properties_from_the_first_paragraph() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let comments = format!(
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="AAAA"><w:r><w:t>One</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>Two</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        let fields = comments::add_fields(&json!({ "text": "New" })).expect("fields");
        let inner = edited_inner(&parsed[0], &fields, "w14:");
        assert!(!inner.contains("w:jc"), "{inner}");
        assert!(inner.contains("New"), "{inner}");
    }

    #[test]
    fn strict_wordprocessingml_comment_markers_are_removed() {
        let strict = "http://purl.oclc.org/ooxml/wordprocessingml/main";
        let ids = HashSet::from(["1".to_string()]);
        let body = format!(
            r#"<w:document xmlns:w="{strict}"><w:body><w:commentRangeStart w:id="1"/><w:r><w:t>Body</w:t></w:r><w:commentReference w:id="1"/></w:body></w:document>"#
        );
        let out = remove_markers(&body, &ids).expect("a readable body");
        assert!(!out.contains("commentRangeStart"), "{out}");
        assert!(!out.contains("commentReference"), "{out}");
    }

    #[test]
    fn comment_parts_and_anchors_follow_the_strict_dialect() {
        let w = "http://purl.oclc.org/ooxml/wordprocessingml/main";
        let r = "http://purl.oclc.org/ooxml/officeDocument/relationships";
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:r="{r}"><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:body></w:document>"#
        );
        let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#;
        let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
        let parts: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_owned(), types.as_bytes().to_vec()),
            ("word/document.xml".to_owned(), document.as_bytes().to_vec()),
            (
                "word/_rels/document.xml.rels".to_owned(),
                rels.as_bytes().to_vec(),
            ),
        ];
        let bytes = crate::writing::package::write_package(&parts).expect("a package");
        let (outcome, directory) = produced(
            bytes,
            json!([
                { "op": "add_comment", "find": "Body", "text": "Strict note", "author": "Anna" },
                { "op": "edit_comment", "comment": 1, "author": "Ivan" },
            ]),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let path = directory.path().join("edited.docx");
        let body = crate::test_support::part(&path, "word/document.xml");
        assert!(body.contains("<w:commentRangeStart"), "{body}");
        assert!(!body.contains("wx1:"), "{body}");
        let comments = crate::test_support::part(&path, "word/comments.xml");
        assert!(comments.contains(&format!("xmlns:w=\"{w}\"")), "{comments}");
        assert!(comments.contains("<w:comment"), "{comments}");
        assert!(!comments.contains("wx1:"), "{comments}");
        let rels = crate::test_support::part(&path, "word/_rels/document.xml.rels");
        assert!(rels.contains(&format!("Type=\"{r}/comments\"")), "{rels}");
    }

    #[test]
    fn a_tag_like_comment_before_the_root_does_not_hide_it() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let xml = format!("<!-- <comments> --><comments xmlns=\"{w}\"><comment/></comments>");
        let (out, prefix) = ensure_prefix_for(&xml, "comments", "w14", w14_ns());
        assert_eq!(prefix, "w14:");
        assert!(
            out.contains(&format!(
                "<!-- <comments> --><comments xmlns=\"{w}\" xmlns:w14=\"{w14}\">"
            )),
            "{out}"
        );
    }

    #[test]
    fn companion_rewrites_keep_foreign_namespace_children_and_nested_entries() {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let w14 = "http://schemas.microsoft.com/office/word/2010/wordml";
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let comments = format!(
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}"><w:comment w:id="1" w:author="Anna"><w:p w14:paraId="AAAA"><w:r><w:t>One</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let parsed = parse_comments(&comments);
        let foreign = format!(
            r#"<w15:commentsEx xmlns:w15="{w15}" xmlns:x="urn:other"><x:commentEx x:paraId="FOREIGN"/><w15:commentEx w15:paraId="AAAA"/></w15:commentsEx>"#
        );
        assert_eq!(parse_extended(&foreign).len(), 1);
        let out = update_extended(Some(&foreign), &parsed, &HashMap::new())
            .expect("a readable extended part");
        assert!(
            out.contains(r#"<x:commentEx x:paraId="FOREIGN"/>"#),
            "{out}"
        );
        let nested = format!(
            r#"<w15:commentsEx xmlns:w15="{w15}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:AlternateContent><w15:commentEx w15:paraId="BBBB"/></mc:AlternateContent></w15:commentsEx>"#
        );
        assert!(parse_extended(&nested).is_empty());
        let out = update_extended(Some(&nested), &parsed, &HashMap::new())
            .expect("a readable extended part");
        assert_eq!(out.matches("BBBB").count(), 1, "{out}");
        assert!(
            out.contains(
                r#"<mc:AlternateContent><w15:commentEx w15:paraId="BBBB"/></mc:AlternateContent>"#
            ),
            "{out}"
        );
        assert!(out.contains(r#"w15:paraId="AAAA""#), "{out}");
        let matching = format!(
            r#"<w15:commentsEx xmlns:w15="{w15}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:AlternateContent><w15:commentEx w15:paraId="AAAA" w15:done="1"/></mc:AlternateContent></w15:commentsEx>"#
        );
        let out = update_extended(Some(&matching), &parsed, &HashMap::new())
            .expect("a readable extended part");
        assert_eq!(out.matches("AAAA").count(), 1, "{out}");
        assert!(out.contains(r#"w15:done="1""#), "{out}");
        assert!(
            out.contains(
                r#"<mc:AlternateContent><w15:commentEx w15:paraId="AAAA" w15:done="1"/></mc:AlternateContent>"#
            ),
            "{out}"
        );
        let out = retain_extended_after_removal(&matching, &HashSet::from(["AAAA".to_string()]))
            .expect("a readable extended part");
        assert!(!out.contains("AAAA"), "{out}");
        assert!(!out.contains("mc:AlternateContent"), "{out}");
        let ids = format!(
            r#"<w16cid:commentsIds xmlns:w16cid="{W16CID_NS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:AlternateContent><w16cid:commentId w16cid:paraId="AAAA" w16cid:durableId="DDDD"/></mc:AlternateContent></w16cid:commentsIds>"#
        );
        assert!(parse_ids(&ids).is_empty());
        let out = update_ids(Some(&ids), &parsed).expect("a readable ids part");
        assert_eq!(out.matches("AAAA").count(), 1, "{out}");
        assert!(out.contains("DDDD"), "{out}");
        let out = retain_ids_after_removal(&ids, &HashSet::from(["AAAA".to_string()]))
            .expect("a readable ids part");
        assert!(!out.contains("AAAA"), "{out}");
        assert!(!out.contains("mc:AlternateContent"), "{out}");
    }

    #[test]
    fn companion_rewrites_keep_foreign_attributes_and_their_entry_prefixes() {
        let w15 = "http://schemas.microsoft.com/office/word/2012/wordml";
        let comments = r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:comment w:id="1" w:author="Anna"><w:p><w:r><w:t>One</w:t></w:r></w:p></w:comment></w:comments>"#;
        let parsed = parse_comments(comments);
        let extended = format!(
            r#"<w15:commentsEx xmlns:w15="{w15}"><w15:commentEx xmlns:z="urn:z" w15:paraId="AAAA" w15:done="1" z:paraId="FOREIGN"/></w15:commentsEx>"#
        );
        let out = update_extended(Some(&extended), &parsed, &HashMap::new())
            .expect("a readable extended part");
        assert!(out.contains(r#"xmlns:z="urn:z""#), "{out}");
        assert_eq!(out.matches("z:paraId").count(), 1, "{out}");
        assert!(out.contains(r#"z:paraId="FOREIGN""#), "{out}");
        let ids = format!(
            r#"<w16cid:commentsIds xmlns:w16cid="{W16CID_NS}"><w16cid:commentId xmlns:z="urn:z" w16cid:paraId="AAAA" w16cid:durableId="DDDD" z:paraId="FOREIGN"/></w16cid:commentsIds>"#
        );
        let out = update_ids(Some(&ids), &parsed).expect("a readable ids part");
        assert!(out.contains(r#"xmlns:z="urn:z""#), "{out}");
        assert_eq!(out.matches("z:paraId").count(), 1, "{out}");
        assert!(out.contains(r#"z:paraId="FOREIGN""#), "{out}");
    }
}
