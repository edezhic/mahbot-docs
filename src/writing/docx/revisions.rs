//! Word revision resolution.

use std::collections::{HashMap, HashSet};

use quick_xml::events::Event;
use serde_json::Value;

use super::super::{Editor, stringified, xml};
use super::archive::EditorArchive;
use super::text::{TagSpan, tag_spans};
use crate::operation::Failure;
use crate::package::PartSource;
use crate::reading::ooxml::{
    AddressSession, ContainerAddress, ContainerKind, MoveHalf, MoveRangeAddress, NoteKind,
    PartAddresses, RevisionKind as Kind, property_change_props,
};
use crate::support::plural;
use crate::vocabulary::vocabulary;

/// What a revision element sits in, which decides how its resolution rewrites the part.
enum Context {
    Run,
    Paragraph {
        ppr: (usize, usize),
        close: Option<(usize, usize)>,
        next: Option<NextParagraph>,
    },
    Row {
        row: Option<(usize, usize)>,
    },
    Cell {
        cell: Option<(usize, usize)>,
    },
    PropertyChange {
        props: &'static str,
        parent: Option<(usize, usize)>,
    },
    CellMerge {
        tcpr: Option<(usize, usize)>,
    },
}

struct Occurrence {
    name: &'static str,
    kind: Kind,
    start: usize,
    end: usize,
    overlap: (usize, usize),
    body_start: usize,
    close_at: Option<usize>,
    self_closing: bool,
    half: Option<MoveHalf>,
    context: Context,
    identity: usize,
}

struct AnalyzedPart {
    occurrences: Vec<Occurrence>,
    moves: Vec<MoveRangeAddress>,
}

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

enum Selection {
    All,
    Only(HashSet<usize>),
}

/// Resolve the selected revisions as accepted, returning the rewritten body.
///
/// # Errors
///
/// The request names a bad or missing revision, or a story part cannot be read.
#[cfg(test)]
pub(super) fn accept(editor: &mut Editor, body: &str, edit: &Value) -> Result<String, Failure> {
    let mut working = super::target::Working::default();
    let result = accept_in(editor, &mut working, body, edit, None, "the body")?;
    working.commit(editor)?;
    Ok(result)
}

/// The story a revision resolution applies to: a non-body story's part, its scope inside that
/// part, and the fragment the edit addressed.
pub(super) type StoryScope<'a> = (&'a str, Option<(usize, usize)>, &'a str);

pub(super) fn accept_in(
    editor: &mut Editor,
    working: &mut super::target::Working,
    body: &str,
    edit: &Value,
    only: Option<StoryScope<'_>>,
    story: &str,
) -> Result<String, Failure> {
    resolve(editor, working, body, edit, true, only, story)
}

/// Resolve the selected revisions as rejected, returning the rewritten body.
///
/// # Errors
///
/// The request names a bad or missing revision, or a story part cannot be read.
#[cfg(test)]
pub(super) fn reject(editor: &mut Editor, body: &str, edit: &Value) -> Result<String, Failure> {
    let mut working = super::target::Working::default();
    let result = reject_in(editor, &mut working, body, edit, None, "the body")?;
    working.commit(editor)?;
    Ok(result)
}

pub(super) fn reject_in(
    editor: &mut Editor,
    working: &mut super::target::Working,
    body: &str,
    edit: &Value,
    only: Option<StoryScope<'_>>,
    story: &str,
) -> Result<String, Failure> {
    resolve(editor, working, body, edit, false, only, story)
}

/// One part's analyzed revisions, reused for every overlap question asked about it.
pub(super) struct Analysis {
    analyzed: AnalyzedPart,
    tally: RevisionTally,
}

#[derive(Clone, Copy, Default)]
struct RevisionTally {
    insertions: usize,
    deletions: usize,
    moves: usize,
    formatting: usize,
}

impl RevisionTally {
    fn total(self) -> usize {
        self.insertions
            .saturating_add(self.deletions)
            .saturating_add(self.moves)
            .saturating_add(self.formatting)
    }

    fn kinds(self) -> Vec<&'static str> {
        let mut present = Vec::new();
        if self.insertions > 0 {
            present.push(Kind::Insertion);
        }
        if self.deletions > 0 {
            present.push(Kind::Deletion);
        }
        if self.moves > 0 {
            present.push(Kind::Move);
        }
        if self.formatting > 0 {
            present.push(Kind::Formatting);
        }
        kinds_of(present.into_iter())
    }
}

impl Analysis {
    /// Analyze one part's revisions, numbering them as the reading walker does.
    #[cfg(test)]
    #[must_use]
    pub(super) fn new(xml_text: &str) -> Self {
        let mut archive = crate::package::EmptyArchive;
        let mut session = AddressSession::new(&mut archive, &[]);
        let addresses = session
            .walk_body(xml_text.as_bytes())
            .expect("the test part is readable");
        Self::from_addresses(xml_text, &addresses)
    }

    /// Analyze one story part with the package's styles and notes in hand, so the reading walk
    /// decides duplicate copies, definitions and depth exactly as it does for a reading.
    ///
    /// # Errors
    ///
    /// The addressing setup or the part's walk takes the call past its work budget, or the part
    /// cannot be read as the reading reads it.
    pub(super) fn new_with(
        editor: &mut Editor,
        working: &mut super::target::Working,
        part: &str,
        xml_text: &str,
    ) -> Result<Self, Failure> {
        let mut session = working.take_session(editor)?;
        let kind = super::story_kind_of_root(xml::root_local(xml_text).as_deref());
        let result = {
            let mut archive = EditorArchive::with_working(editor, working);
            let addresses = match kind.and_then(PartKind::of_story) {
                Some(part_kind) => Some(walk_part_addresses(
                    &mut session.addresses,
                    &mut archive,
                    part,
                    xml_text,
                    part_kind,
                )),
                None => session.addresses.walk_body(xml_text.as_bytes()),
            };
            let finished = archive.finish();
            match (addresses, finished) {
                (_, Err(failure)) => Err(failure),
                (Some(addresses), Ok(())) => Ok(addresses),
                (None, Ok(())) => Err(body_failure(&session)),
            }
        };
        let notes = session.addresses.take_notes();
        working.put_session(session);
        for note in notes {
            editor.note(note, false);
        }
        let addresses = result?;
        Ok(Self::from_addresses(xml_text, &addresses))
    }

    fn from_addresses(xml_text: &str, addresses: &PartAddresses) -> Self {
        let analyzed = analyze_part(xml_text, addresses);
        let tally = revision_tally(addresses);
        Self { analyzed, tally }
    }

    /// The count and kinds of resolvable unaccepted revisions in the part.
    #[must_use]
    pub(super) fn unaccepted(&self) -> Option<(usize, Vec<&'static str>)> {
        let total = self.tally.total();
        (total > 0).then(|| (total, self.tally.kinds()))
    }

    /// The count and kinds of resolvable unaccepted revisions overlapping any of `spans`
    /// (sorted), counting each revision once.
    #[must_use]
    pub(super) fn unaccepted_in_any(
        &self,
        spans: &[(usize, usize)],
    ) -> Option<(usize, Vec<&'static str>)> {
        if spans.is_empty() {
            return None;
        }
        let overlaps = |start: usize, end: usize| {
            let index = spans.partition_point(|&(_, span_end)| span_end <= start);
            matches!(
                spans.get(index),
                Some(&(span_start, span_end)) if span_start < end && start < span_end
            )
        };
        let mut seen = HashSet::new();
        let mut unique = Vec::new();
        for occ in &self.analyzed.occurrences {
            if overlaps(occ.overlap.0, occ.overlap.1) && seen.insert(occ.identity) {
                unique.push((occ.identity, occ.kind));
            }
        }
        for range in &self.analyzed.moves {
            let range_end = range
                .end_span
                .map_or(range.content_end, |(_, range_end)| range_end);
            if overlaps(range.start_span.0, range_end) && seen.insert(range.identity) {
                unique.push((range.identity, Kind::Move));
            }
        }
        if unique.is_empty() {
            return None;
        }
        let kinds = kinds_of(unique.iter().map(|(_, kind)| *kind));
        Some((unique.len(), kinds))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PartKind {
    Header,
    Footer,
    Notes(NoteKind),
}

impl PartKind {
    /// The story part kind a story selector addresses, or `None` for the body.
    fn of_story(kind: super::target::StoryKind) -> Option<Self> {
        match kind {
            super::target::StoryKind::Body => None,
            super::target::StoryKind::Header => Some(Self::Header),
            super::target::StoryKind::Footer => Some(Self::Footer),
            super::target::StoryKind::Footnote => Some(Self::Notes(NoteKind::Footnote)),
            super::target::StoryKind::Endnote => Some(Self::Notes(NoteKind::Endnote)),
            super::target::StoryKind::Comment => Some(Self::Notes(NoteKind::Comment)),
        }
    }
}

/// The reading's addressing session over one package.
pub(super) struct Session {
    pub(super) addresses: AddressSession,
}

impl Session {
    /// Open an addressing session over the package through the working set and its relationship
    /// cache.
    pub(super) fn open(
        editor: &mut Editor,
        working: &mut super::target::Working,
    ) -> Result<Self, Failure> {
        let relationships = working.relationship_list(editor, super::DOCX_DOCUMENT)?;
        let mut archive = EditorArchive::with_working(editor, working);
        let addresses = AddressSession::new(&mut archive, &relationships);
        archive.finish()?;
        Ok(Self { addresses })
    }
}

pub(super) fn body_failure(session: &Session) -> Failure {
    match session.addresses.fault() {
        Some(reason) => super::super::package::malformed_failure(super::DOCX_DOCUMENT, reason),
        None => super::super::package::unreadable_failure(super::DOCX_DOCUMENT),
    }
}

fn story_parts(session: &Session) -> Vec<(String, PartKind)> {
    let parts = session.addresses.current_story_parts();
    parts
        .headers
        .into_iter()
        .map(|part| (part, PartKind::Header))
        .chain(
            parts
                .footers
                .into_iter()
                .map(|part| (part, PartKind::Footer)),
        )
        .chain([
            (parts.footnotes, PartKind::Notes(NoteKind::Footnote)),
            (parts.endnotes, PartKind::Notes(NoteKind::Endnote)),
            (parts.comments, PartKind::Notes(NoteKind::Comment)),
        ])
        .collect()
}

fn walk_part_addresses<A: PartSource>(
    session: &mut AddressSession,
    archive: &mut A,
    part: &str,
    text: &str,
    kind: PartKind,
) -> PartAddresses {
    match kind {
        PartKind::Header => session.walk_story(archive, part, text.as_bytes(), true),
        PartKind::Footer => session.walk_story(archive, part, text.as_bytes(), false),
        PartKind::Notes(kind) => session.walk_definitions(archive, part, text.as_bytes(), kind),
    }
}

fn resolve(
    editor: &mut Editor,
    working: &mut super::target::Working,
    body: &str,
    edit: &Value,
    accept: bool,
    only: Option<StoryScope<'_>>,
    story: &str,
) -> Result<String, Failure> {
    let selection = selection(edit)?;
    let body_scoped = matches!(only, Some((part, _, _)) if part == super::DOCX_DOCUMENT);
    let mut session = working.take_session(editor)?;
    let Some(body_addresses) = session.addresses.walk_body(body.as_bytes()) else {
        let failure = body_failure(&session);
        working.put_session(session);
        return Err(failure);
    };
    let analyzed_body = analyze_part(body, &body_addresses);
    let mut stored: Vec<(String, String, AnalyzedPart)> = Vec::new();
    let body_total = session.addresses.revision_total();
    let need_stories = !body_scoped;
    if need_stories {
        for (part, kind) in story_parts(&session) {
            let Some(text) = working.scan_text(editor, &part)? else {
                continue;
            };
            let mut archive = EditorArchive::with_working(editor, working);
            let addresses =
                walk_part_addresses(&mut session.addresses, &mut archive, &part, &text, kind);
            archive.finish()?;
            let analyzed = analyze_part(&text, &addresses);
            if let Some((_, _, existing)) = stored.iter_mut().find(|(name, _, _)| name == &part) {
                existing.occurrences.extend(analyzed.occurrences);
                existing.moves.extend(analyzed.moves);
            } else {
                stored.push((part, text, analyzed));
            }
        }
    }
    let total = if body_scoped {
        body_total
    } else {
        session.addresses.revision_total()
    };
    let story = if body_scoped { story } else { "the document" };
    let notes = session.addresses.take_notes();
    working.put_session(session);
    for note in notes {
        editor.note(note, false);
    }
    let selected = match selection {
        Selection::All => None,
        Selection::Only(set) => {
            for &n in &set {
                if n > total {
                    let marks = &vocabulary().marks;
                    return Err(Failure::usage(marks.format(
                        "edit_revision_missing",
                        &[
                            ("n", &n.to_string()),
                            ("story", story),
                            ("count", &total.to_string()),
                            ("s", plural(total)),
                        ],
                    )));
                }
            }
            Some(set)
        }
    };
    if let Some((target_part, scope, original)) = only {
        if target_part == super::DOCX_DOCUMENT {
            return Ok(match scope {
                Some(scope) => {
                    resolve_part_in_scope(body, &analyzed_body, scope, selected.as_ref(), accept)
                }
                None => resolve_part(body, &analyzed_body, selected.as_ref(), accept),
            });
        }
        let Some((_, text, analyzed)) = stored.iter().find(|(part, _, _)| part == target_part)
        else {
            return Ok(original.to_string());
        };
        let new_text = match scope {
            Some(scope) => resolve_part_in_scope(text, analyzed, scope, selected.as_ref(), accept),
            None => resolve_part(text, analyzed, selected.as_ref(), accept),
        };
        return Ok(new_text);
    }
    let new_body = resolve_part(body, &analyzed_body, selected.as_ref(), accept);
    for (part, text, analyzed) in stored {
        let new_text = resolve_part(&text, &analyzed, selected.as_ref(), accept);
        if new_text != text
            && let Some(current) = working.load(editor, &part)?
        {
            *current = new_text;
        }
    }
    Ok(new_body)
}

/// Each comment id's one-based position among the comments in the story selector's ordered block
/// order.
///
/// # Errors
///
/// A story part cannot be read.
#[cfg(test)]
pub(super) fn comment_numbers(
    editor: &mut Editor,
    body: &str,
) -> Result<HashMap<String, usize>, Failure> {
    let mut working = super::target::Working::default();
    comment_numbers_in(editor, &mut working, body)
}

pub(super) fn comment_numbers_in(
    editor: &mut Editor,
    working: &mut super::target::Working,
    body: &str,
) -> Result<HashMap<String, usize>, Failure> {
    let mut session = working.take_session(editor)?;
    if session.addresses.walk_body(body.as_bytes()).is_none() {
        let failure = body_failure(&session);
        working.put_session(session);
        return Err(failure);
    }
    for (part, kind) in story_parts(&session) {
        let Some(text) = working.scan_text(editor, &part)? else {
            continue;
        };
        let mut archive = EditorArchive::with_working(editor, working);
        let _ = walk_part_addresses(&mut session.addresses, &mut archive, &part, &text, kind);
        archive.finish()?;
    }
    let numbers = session.addresses.comment_numbers();
    let notes = session.addresses.take_notes();
    working.put_session(session);
    for note in notes {
        editor.note(note, false);
    }
    Ok(numbers)
}

fn selection(edit: &Value) -> Result<Selection, Failure> {
    let marks = &vocabulary().marks;
    let Some(value) = edit.get("revisions").filter(|value| !value.is_null()) else {
        return Ok(Selection::All);
    };
    let bad = || {
        Failure::usage(marks.format("edit_revision_bad", &[("value", &stringified(Some(value)))]))
    };
    let Some(items) = value.as_array() else {
        return Err(bad());
    };
    if items.is_empty() {
        return Err(Failure::usage(marks.get("edit_revision_empty").to_string()));
    }
    let mut set = HashSet::new();
    for item in items {
        let Some(n) = item.as_u64().filter(|n| *n > 0) else {
            return Err(bad());
        };
        let n = usize::try_from(n).map_err(|_| bad())?;
        set.insert(n);
    }
    Ok(Selection::Only(set))
}

struct SpanIndex {
    spans: Vec<TagSpan>,
    parent: Vec<Option<usize>>,
    xml_parent: Vec<Option<usize>>,
    by_depth: HashMap<usize, Vec<usize>>,
}

impl SpanIndex {
    fn from_addresses(mut addresses: Vec<(TagSpan, Option<usize>)>) -> Self {
        addresses.sort_by_key(|(span, _)| (span.start, std::cmp::Reverse(span.end)));
        let mut spans: Vec<TagSpan> = addresses.iter().map(|(span, _)| *span).collect();
        let xml_parent: Vec<Option<usize>> = addresses.iter().map(|(_, parent)| *parent).collect();
        let mut parent = vec![None; spans.len()];
        let mut by_depth: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut stack: Vec<usize> = Vec::new();
        for index in 0..spans.len() {
            let end = spans[index].end;
            while let Some(&top) = stack.last() {
                if spans[top].end >= end {
                    break;
                }
                stack.pop();
            }
            spans[index].depth = stack.len().saturating_add(1);
            parent[index] = stack.last().copied();
            stack.push(index);
            by_depth.entry(spans[index].depth).or_default().push(index);
        }
        Self {
            spans,
            parent,
            xml_parent,
            by_depth,
        }
    }

    fn innermost(&self, start: usize, end: usize) -> Option<TagSpan> {
        let at = self.spans.partition_point(|span| span.start <= start);
        let mut current = at.checked_sub(1);
        while let Some(index) = current {
            let span = self.spans[index];
            if span.start == start && span.end == end {
                current = self.parent[index];
                continue;
            }
            if span.end >= end {
                return Some(span);
            }
            current = self.parent[index];
        }
        None
    }

    fn next_with_depth(&self, current: &TagSpan) -> Option<TagSpan> {
        let list = self.by_depth.get(&current.depth)?;
        let at = list.partition_point(|&index| self.spans[index].start < current.end);
        list.get(at).map(|&index| self.spans[index])
    }

    fn first_within(&self, start: usize, end: usize, parent: Option<usize>) -> Option<TagSpan> {
        let at = self.spans.partition_point(|span| span.start < start);
        self.spans
            .iter()
            .enumerate()
            .skip(at)
            .take_while(|(_, span)| span.start < end)
            .find(|(index, span)| span.end <= end && self.xml_parent[*index] == parent)
            .map(|(_, span)| *span)
    }

    fn same_parent(&self, left: &TagSpan, right: &TagSpan) -> bool {
        let index = |span: &TagSpan| {
            self.spans
                .binary_search_by(|candidate| {
                    (candidate.start, std::cmp::Reverse(candidate.end))
                        .cmp(&(span.start, std::cmp::Reverse(span.end)))
                })
                .ok()
        };
        match (index(left), index(right)) {
            (Some(left), Some(right)) => self.xml_parent[left] == self.xml_parent[right],
            _ => false,
        }
    }
}

struct Containers {
    p: SpanIndex,
    r: SpanIndex,
    tr: SpanIndex,
    tc: SpanIndex,
    ppr: SpanIndex,
    rpr: SpanIndex,
    trpr: SpanIndex,
    tcpr: SpanIndex,
    tblpr: SpanIndex,
    tblprex: SpanIndex,
    tblgrid: SpanIndex,
    sectpr: SpanIndex,
}

impl Containers {
    fn new(addresses: &[ContainerAddress]) -> Self {
        let mut paragraphs = Vec::new();
        let mut runs = Vec::new();
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        let mut para_props = Vec::new();
        let mut run_props = Vec::new();
        let mut row_props = Vec::new();
        let mut cell_props = Vec::new();
        let mut tbl_props = Vec::new();
        let mut tbl_ex_props = Vec::new();
        let mut tbl_grid = Vec::new();
        let mut sect_props = Vec::new();
        for address in addresses {
            let entry = (
                TagSpan {
                    start: address.start,
                    end: address.end,
                    depth: 0,
                    self_closing: address.self_closing,
                    close_at: address.close_at,
                },
                address.xml_parent,
            );
            match address.kind {
                ContainerKind::Paragraph => paragraphs.push(entry),
                ContainerKind::Run => runs.push(entry),
                ContainerKind::Row => rows.push(entry),
                ContainerKind::Cell => cells.push(entry),
                ContainerKind::ParagraphProperties => para_props.push(entry),
                ContainerKind::RunProperties => run_props.push(entry),
                ContainerKind::RowProperties => row_props.push(entry),
                ContainerKind::CellProperties => cell_props.push(entry),
                ContainerKind::TableProperties => tbl_props.push(entry),
                ContainerKind::TablePropertiesException => tbl_ex_props.push(entry),
                ContainerKind::TableGrid => tbl_grid.push(entry),
                ContainerKind::SectionProperties => sect_props.push(entry),
            }
        }
        Self {
            p: SpanIndex::from_addresses(paragraphs),
            r: SpanIndex::from_addresses(runs),
            tr: SpanIndex::from_addresses(rows),
            tc: SpanIndex::from_addresses(cells),
            ppr: SpanIndex::from_addresses(para_props),
            rpr: SpanIndex::from_addresses(run_props),
            trpr: SpanIndex::from_addresses(row_props),
            tcpr: SpanIndex::from_addresses(cell_props),
            tblpr: SpanIndex::from_addresses(tbl_props),
            tblprex: SpanIndex::from_addresses(tbl_ex_props),
            tblgrid: SpanIndex::from_addresses(tbl_grid),
            sectpr: SpanIndex::from_addresses(sect_props),
        }
    }

    fn props(&self, name: &str) -> Option<&SpanIndex> {
        match name {
            "w:rPr" => Some(&self.rpr),
            "w:pPr" => Some(&self.ppr),
            "w:tblPr" => Some(&self.tblpr),
            "w:tblPrEx" => Some(&self.tblprex),
            "w:tblGrid" => Some(&self.tblgrid),
            "w:trPr" => Some(&self.trpr),
            "w:tcPr" => Some(&self.tcpr),
            "w:sectPr" => Some(&self.sectpr),
            _ => None,
        }
    }
}

struct NextParagraph {
    span: (usize, usize),
    open_end: usize,
    self_closing: bool,
    ppr: Option<(usize, usize)>,
    sectpr: Option<(usize, usize)>,
}

fn next_paragraph(
    xml_text: &str,
    paragraphs: &SpanIndex,
    pprs: &SpanIndex,
    sectprs: &SpanIndex,
    current: &TagSpan,
) -> Option<NextParagraph> {
    let candidate = paragraphs.next_with_depth(current)?;
    if !paragraphs.same_parent(current, &candidate) {
        return None;
    }
    let open_end = if candidate.self_closing {
        candidate.end
    } else {
        candidate.start + xml::open_tag_end(&xml_text[candidate.start..candidate.end])?
    };
    let ppr = if candidate.self_closing {
        None
    } else {
        pprs.first_within(open_end, candidate.end, Some(candidate.start))
            .map(|span| (span.start, span.end))
    };
    let sectpr = ppr.and_then(|(start, end)| {
        sectprs
            .first_within(start, end, Some(start))
            .map(|span| (span.start, span.end))
    });
    Some(NextParagraph {
        span: (candidate.start, candidate.end),
        open_end,
        self_closing: candidate.self_closing,
        ppr,
        sectpr,
    })
}

fn context_for(
    name: &'static str,
    start: usize,
    end: usize,
    xml_text: &str,
    containers: &Containers,
) -> Context {
    if name == "w:cellIns" || name == "w:cellDel" {
        let cell = containers
            .tc
            .innermost(start, end)
            .map(|span| (span.start, span.end));
        return Context::Cell { cell };
    }
    if name == "w:cellMerge" {
        let tcpr = containers
            .tcpr
            .innermost(start, end)
            .map(|span| (span.start, span.end));
        return Context::CellMerge { tcpr };
    }
    if let Some(props) = property_change_props(name) {
        let parent = containers
            .props(props)
            .and_then(|index| index.innermost(start, end))
            .map(|span| (span.start, span.end));
        return Context::PropertyChange { props, parent };
    }
    if containers.trpr.innermost(start, end).is_some() {
        let row = containers
            .tr
            .innermost(start, end)
            .map(|span| (span.start, span.end));
        return Context::Row { row };
    }
    let ppr = containers.ppr.innermost(start, end);
    let rpr = containers.rpr.innermost(start, end);
    if let (Some(ppr), Some(rpr)) = (ppr, rpr)
        && ppr.start <= rpr.start
        && rpr.end <= ppr.end
    {
        let paragraph = containers.p.innermost(start, end);
        let close = paragraph.and_then(|span| span.close_at.map(|close| (close, span.end)));
        let next = paragraph.and_then(|span| {
            next_paragraph(
                xml_text,
                &containers.p,
                &containers.ppr,
                &containers.sectpr,
                &span,
            )
        });
        return Context::Paragraph {
            ppr: (ppr.start, ppr.end),
            close,
            next,
        };
    }
    Context::Run
}

fn analyze_part(xml_text: &str, addresses: &PartAddresses) -> AnalyzedPart {
    let containers = Containers::new(&addresses.containers);
    let mut occurrences = Vec::new();
    for address in &addresses.revisions {
        if matches!(
            address.name,
            "w:moveFromRangeStart"
                | "w:moveToRangeStart"
                | "w:moveFromRangeEnd"
                | "w:moveToRangeEnd"
        ) {
            continue;
        }
        let context = context_for(
            address.name,
            address.start,
            address.end,
            xml_text,
            &containers,
        );
        let overlap = if address.name == "w:rPrChange" {
            containers
                .r
                .innermost(address.start, address.end)
                .map_or((address.start, address.end), |span| (span.start, span.end))
        } else {
            (address.start, address.end)
        };
        let half = match address.name {
            "w:moveFrom" => Some(MoveHalf::From),
            "w:moveTo" => Some(MoveHalf::To),
            _ => None,
        };
        occurrences.push(Occurrence {
            name: address.name,
            kind: address.kind,
            start: address.start,
            end: address.end,
            overlap,
            body_start: address.open_end,
            close_at: address.close_at,
            self_closing: address.self_closing,
            half,
            context,
            identity: address.identity,
        });
    }
    AnalyzedPart {
        occurrences,
        moves: addresses.moves.clone(),
    }
}

fn revision_tally(addresses: &PartAddresses) -> RevisionTally {
    let counts = addresses.tally;
    RevisionTally {
        insertions: counts.insertions,
        deletions: counts.deletions,
        moves: counts.moves,
        formatting: counts.formatting,
    }
}

fn selected(selection: Option<&HashSet<usize>>, identity: usize) -> bool {
    selection.is_none_or(|set| set.contains(&identity))
}

fn collect_edits(
    xml_text: &str,
    analyzed: &AnalyzedPart,
    selection: Option<&HashSet<usize>>,
    accept: bool,
    scope: Option<(usize, usize)>,
) -> Vec<Edit> {
    let within = |start: usize, end: usize| {
        scope.is_none_or(|(scope_start, scope_end)| start >= scope_start && end <= scope_end)
    };
    let mut edits = Vec::new();
    for occ in &analyzed.occurrences {
        if !selected(selection, occ.identity)
            || !within(occ.start, occ.end)
            || !within(occ.overlap.0, occ.overlap.1)
        {
            continue;
        }
        match occ.kind {
            Kind::Insertion => resolve_insertion(&mut edits, xml_text, occ, accept),
            Kind::Deletion => resolve_deletion(&mut edits, xml_text, occ, accept),
            Kind::Move => resolve_move_wrapper(&mut edits, xml_text, occ, accept),
            Kind::Formatting => resolve_formatting(&mut edits, xml_text, occ, accept),
        }
    }
    for range in &analyzed.moves {
        let range_end = range
            .end_span
            .map_or(range.content_end, |(_, range_end)| range_end);
        if !selected(selection, range.identity)
            || !within(range.start_span.0, range_end)
            || !within(range.content_start, range.content_end)
        {
            continue;
        }
        push_delete(&mut edits, range.start_span.0, range.start_span.1);
        if let Some((start, end)) = range.end_span {
            push_delete(&mut edits, start, end);
        }
        if range.counted {
            let remove = if accept {
                range.half == MoveHalf::From
            } else {
                range.half == MoveHalf::To
            };
            if remove {
                if range.end_span.is_some() {
                    push_delete(&mut edits, range.content_start, range.content_end);
                } else if let Some(edit) =
                    dangling_range_edit(xml_text, range.start_span.0, range.content_start)
                {
                    edits.push(edit);
                }
            }
        }
    }
    edits
}

fn resolve_part(
    xml_text: &str,
    analyzed: &AnalyzedPart,
    selection: Option<&HashSet<usize>>,
    accept: bool,
) -> String {
    let edits = collect_edits(xml_text, analyzed, selection, accept, None);
    apply_edits(xml_text, edits)
}

fn resolve_part_in_scope(
    xml_text: &str,
    analyzed: &AnalyzedPart,
    scope: (usize, usize),
    selection: Option<&HashSet<usize>>,
    accept: bool,
) -> String {
    if scope.0 > scope.1 || scope.1 > xml_text.len() {
        return xml_text.to_string();
    }
    let edits: Vec<Edit> = collect_edits(xml_text, analyzed, selection, accept, Some(scope))
        .into_iter()
        .filter(|edit| edit.start >= scope.0 && edit.end <= scope.1)
        .map(|edit| Edit {
            start: edit.start.saturating_sub(scope.0),
            end: edit.end.saturating_sub(scope.0),
            text: edit.text,
        })
        .collect();
    apply_edits(&xml_text[scope.0..scope.1], edits)
}

/// Replace everything after a never-closed move range's start to the root's close, closing the
/// ancestors that were open at the range start so the part stays well-formed.
fn dangling_range_edit(xml_text: &str, start_before: usize, content_start: usize) -> Option<Edit> {
    let prefix = xml_text.get(..start_before)?;
    let mut reader = quick_xml::Reader::from_str(prefix);
    let mut stack: Vec<String> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => {
                stack.push(start.name().as_ref().to_string());
            }
            Ok(Event::End(_)) => {
                stack.pop()?;
            }
            Ok(Event::Eof) => break,
            Err(_) => return None,
            Ok(_) => {}
        }
    }
    let root = stack.first()?;
    let root_close = xml_text.rfind(&format!("</{root}"))?;
    let mut closing = String::new();
    for name in stack[1..].iter().rev() {
        closing.push_str("</");
        closing.push_str(name);
        closing.push('>');
    }
    (content_start < root_close).then_some(Edit {
        start: content_start,
        end: root_close,
        text: closing,
    })
}

fn resolve_insertion(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence, accept: bool) {
    if occ.name == "w:cellIns" {
        if accept {
            push_delete(edits, occ.start, occ.end);
        } else if let Context::Cell {
            cell: Some((start, end)),
        } = occ.context
        {
            push_delete(edits, start, end);
        } else {
            push_delete(edits, occ.start, occ.end);
        }
        return;
    }
    match &occ.context {
        Context::Paragraph { ppr, close, next } => {
            if accept {
                push_delete(edits, occ.start, occ.end);
            } else {
                merge_paragraph(edits, xml_text, occ, *ppr, *close, next.as_ref());
            }
        }
        Context::Row { row } => {
            if accept {
                push_delete(edits, occ.start, occ.end);
            } else if let Some((start, end)) = row {
                push_delete(edits, *start, *end);
            } else {
                push_delete(edits, occ.start, occ.end);
            }
        }
        _ => {
            if accept {
                unwrap(edits, xml_text, occ, false);
            } else {
                push_delete(edits, occ.start, occ.end);
            }
        }
    }
}

fn resolve_deletion(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence, accept: bool) {
    if occ.name == "w:cellDel" {
        if accept {
            if let Context::Cell {
                cell: Some((start, end)),
            } = occ.context
            {
                push_delete(edits, start, end);
            } else {
                push_delete(edits, occ.start, occ.end);
            }
        } else {
            push_delete(edits, occ.start, occ.end);
        }
        return;
    }
    match &occ.context {
        Context::Paragraph { ppr, close, next } => {
            if accept {
                merge_paragraph(edits, xml_text, occ, *ppr, *close, next.as_ref());
            } else {
                push_delete(edits, occ.start, occ.end);
            }
        }
        Context::Row { row } => {
            if accept {
                if let Some((start, end)) = row {
                    push_delete(edits, *start, *end);
                } else {
                    push_delete(edits, occ.start, occ.end);
                }
            } else {
                push_delete(edits, occ.start, occ.end);
            }
        }
        _ => {
            if accept {
                push_delete(edits, occ.start, occ.end);
            } else {
                unwrap(edits, xml_text, occ, true);
            }
        }
    }
}

fn resolve_move_wrapper(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence, accept: bool) {
    let keep = matches!(
        (accept, occ.half),
        (true, Some(MoveHalf::To)) | (false, Some(MoveHalf::From))
    );
    if keep {
        match &occ.context {
            Context::Paragraph { .. } | Context::Row { .. } => {
                push_delete(edits, occ.start, occ.end);
            }
            _ => unwrap(edits, xml_text, occ, true),
        }
    } else {
        match &occ.context {
            Context::Paragraph { ppr, close, next } => {
                merge_paragraph(edits, xml_text, occ, *ppr, *close, next.as_ref());
            }
            Context::Row { row } => {
                if let Some((start, end)) = row {
                    push_delete(edits, *start, *end);
                } else {
                    push_delete(edits, occ.start, occ.end);
                }
            }
            _ => push_delete(edits, occ.start, occ.end),
        }
    }
}

fn resolve_formatting(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence, accept: bool) {
    if occ.name == "w:cellMerge" {
        push_delete(edits, occ.start, occ.end);
        if !accept
            && let Context::CellMerge {
                tcpr: Some((start, end)),
            } = occ.context
        {
            for span in tag_spans(&xml_text[start..end], &xml::local_tag_pattern("vMerge")) {
                push_delete(edits, start + span.start, start + span.end);
            }
        }
        return;
    }
    if accept {
        push_delete(edits, occ.start, occ.end);
    } else {
        restore_properties(edits, xml_text, occ);
    }
}

fn restore_properties(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence) {
    let Context::PropertyChange {
        props,
        parent: Some((parent_start, parent_end)),
    } = occ.context
    else {
        push_delete(edits, occ.start, occ.end);
        return;
    };
    let local = props.split_once(':').map_or(props, |(_, local)| local);
    let old = tag_spans(
        &xml_text[occ.start..occ.end],
        &xml::local_tag_pattern(local),
    )
    .into_iter()
    .min_by_key(|span| span.start)
    .map(|span| (occ.start + span.start, occ.start + span.end));
    let Some((old_start, old_end)) = old else {
        push_delete(edits, occ.start, occ.end);
        return;
    };
    let old_el = &xml_text[old_start..old_end];
    let old_close = xml::local_close_pattern(local)
        .find_iter(old_el)
        .last()
        .map_or(old_el.len(), |found| found.start());
    let old_inner = xml::element_edges_local(old_el, local).map_or("", |edges| {
        if edges.self_closing {
            ""
        } else {
            &old_el[edges.body_start..old_close]
        }
    });
    let parent_el = &xml_text[parent_start..parent_end];
    let Some(edges) = xml::element_edges_local(parent_el, local) else {
        push_delete(edits, occ.start, occ.end);
        return;
    };
    if edges.self_closing {
        push_delete(edits, occ.start, occ.end);
        return;
    }
    let close = xml::local_close_pattern(local)
        .find_iter(parent_el)
        .last()
        .map_or(parent_el.len(), |found| found.start());
    let open = &parent_el[..edges.body_start];
    let close_tag = &parent_el[close..];
    edits.push(Edit {
        start: parent_start,
        end: parent_end,
        text: format!("{open}{old_inner}{close_tag}"),
    });
}

fn merge_paragraph(
    edits: &mut Vec<Edit>,
    xml_text: &str,
    occ: &Occurrence,
    current_ppr: (usize, usize),
    close: Option<(usize, usize)>,
    next: Option<&NextParagraph>,
) {
    push_delete(edits, occ.start, occ.end);
    let Some((close_start, close_end)) = close else {
        return;
    };
    let Some(next) = next else {
        return;
    };
    if next.self_closing {
        push_delete(edits, next.span.0, next.span.1);
        return;
    }
    push_delete(edits, close_start, close_end);
    push_delete(edits, next.span.0, next.open_end);
    if let Some((start, end)) = next.ppr {
        if let Some((sect_start, sect_end)) = next.sectpr {
            let sectpr = &xml_text[sect_start..sect_end];
            let (ppr_start, ppr_end) = current_ppr;
            let ppr = &xml_text[ppr_start..ppr_end];
            if ppr.ends_with("/>") {
                let prefix = xml::tag_prefix(ppr);
                let open = xml::open_to_paired(ppr);
                edits.push(Edit {
                    start: ppr_start,
                    end: ppr_end,
                    text: format!("{open}{sectpr}</{prefix}pPr>"),
                });
            } else if let Some(close) = xml::local_close_pattern("pPr").find_iter(ppr).last() {
                edits.push(Edit {
                    start: ppr_start + close.start(),
                    end: ppr_start + close.end(),
                    text: format!("{sectpr}{}", close.as_str()),
                });
            }
        }
        push_delete(edits, start, end);
    }
}

fn unwrap(edits: &mut Vec<Edit>, xml_text: &str, occ: &Occurrence, convert_del_text: bool) {
    let Some(close_at) = occ.close_at.filter(|_| !occ.self_closing) else {
        push_delete(edits, occ.start, occ.end);
        return;
    };
    push_delete(edits, occ.start, occ.body_start);
    push_delete(edits, close_at, occ.end);
    if convert_del_text {
        let inner = &xml_text[occ.body_start..close_at];
        for found in xml::local_tag_pattern("delText").find_iter(inner) {
            let start = occ.body_start + found.start();
            let end = occ.body_start + found.end();
            let tag = found.as_str();
            let prefix = xml::tag_prefix(tag);
            let local_at = usize::from(tag.starts_with("</"))
                .saturating_add(1)
                .saturating_add(prefix.len());
            let mut text = String::with_capacity(tag.len());
            text.push_str(&tag[..local_at]);
            if tag[local_at..].starts_with("delText") {
                text.push('t');
                text.push_str(&tag[local_at.saturating_add("delText".len())..]);
            } else {
                text.push_str(&tag[local_at..]);
            }
            edits.push(Edit { start, end, text });
        }
    }
}

fn push_delete(edits: &mut Vec<Edit>, start: usize, end: usize) {
    if start < end {
        edits.push(Edit {
            start,
            end,
            text: String::new(),
        });
    }
}

fn apply_edits(xml_text: &str, mut edits: Vec<Edit>) -> String {
    if edits.is_empty() {
        return xml_text.to_string();
    }
    edits.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
    let mut accepted: Vec<Edit> = Vec::new();
    let mut covered = 0usize;
    for edit in edits {
        if edit.start < covered || edit.start >= edit.end {
            continue;
        }
        covered = edit.end;
        accepted.push(edit);
    }
    let mut out = String::with_capacity(xml_text.len());
    let mut cursor = 0usize;
    for edit in accepted {
        if edit.start > cursor {
            out.push_str(&xml_text[cursor..edit.start]);
        }
        out.push_str(&edit.text);
        cursor = edit.end;
    }
    if cursor < xml_text.len() {
        out.push_str(&xml_text[cursor..]);
    }
    out
}

fn kinds_of(kinds: impl Iterator<Item = Kind>) -> Vec<&'static str> {
    let mut present = [false; 4];
    for kind in kinds {
        match kind {
            Kind::Insertion => present[0] = true,
            Kind::Deletion => present[1] = true,
            Kind::Move => present[2] = true,
            Kind::Formatting => present[3] = true,
        }
    }
    let marks = &vocabulary().marks;
    let mut out = Vec::new();
    if present[0] {
        out.push(marks.get("docx_tally_insertion"));
    }
    if present[1] {
        out.push(marks.get("docx_tally_deletion"));
    }
    if present[2] {
        out.push(marks.get("docx_tally_move"));
    }
    if present[3] {
        out.push(marks.get("docx_tally_formatting"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;
    use crate::vocabulary::Family;
    use serde_json::json;

    const DOC_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const CONTENT_TYPES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
        r#"</Types>"#,
    );

    fn package(
        body: &str,
        extra: &[(&str, &str)],
        rels: &str,
    ) -> (String, Editor, tempfile::TempDir) {
        let directory = scratch();
        let path = directory.path().join("revisions.docx");
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{DOC_NS}" xmlns:r="{REL_NS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}</w:body></w:document>"#
        );
        let mut parts: Vec<(String, Vec<u8>)> = vec![
            (
                "[Content_Types].xml".to_string(),
                CONTENT_TYPES.as_bytes().to_vec(),
            ),
            ("word/document.xml".to_string(), document.clone().into_bytes()),
            (
                "word/_rels/document.xml.rels".to_string(),
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
                )
                .into_bytes(),
            ),
        ];
        for (name, xml_text) in extra {
            parts.push(((*name).to_string(), xml_text.as_bytes().to_vec()));
        }
        let bytes = crate::writing::package::write_package(&parts).expect("a package");
        std::fs::write(&path, bytes).expect("a written package");
        let editor = Editor::open(&path, Family::Docx).expect("an opened document");
        (document, editor, directory)
    }

    fn rels(entries: &[(&str, &str, &str)]) -> String {
        let mut out = String::new();
        for (id, kind, target) in entries {
            let _ = std::fmt::Write::write_fmt(
                &mut out,
                format_args!(
                    r#"<Relationship Id="{id}" Type="{REL_NS}/{kind}" Target="{target}"/>"#
                ),
            );
        }
        out
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a test helper is called with a fresh request value"
    )]
    fn accept_doc(body: &str, edit: Value) -> String {
        let (document, mut editor, _directory) = package(body, &[], "");
        accept(&mut editor, &document, &edit).expect("accepted")
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a test helper is called with a fresh request value"
    )]
    fn reject_doc(body: &str, edit: Value) -> String {
        let (document, mut editor, _directory) = package(body, &[], "");
        reject(&mut editor, &document, &edit).expect("rejected")
    }

    #[test]
    fn an_insertion_is_accepted_by_keeping_its_content_and_rejected_by_removing_it() {
        let body = r#"<w:p><w:r><w:t>A</w:t></w:r><w:ins w:id="1" w:author="A"><w:r><w:t>B</w:t></w:r></w:ins></w:p>"#;
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("<w:t>A</w:t>"));
        assert!(accepted.contains("<w:t>B</w:t>"));
        assert!(!accepted.contains("<w:ins"));
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("<w:t>A</w:t>"));
        assert!(!rejected.contains("<w:t>B</w:t>"));
        assert!(!rejected.contains("<w:ins"));
    }

    #[test]
    fn a_deletion_is_accepted_by_removing_it_and_rejected_by_restoring_its_text() {
        let body = r#"<w:p><w:r><w:t>A</w:t></w:r><w:del w:id="1" w:author="A"><w:r><w:delText>B</w:delText></w:r></w:del></w:p>"#;
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("<w:t>A</w:t>"));
        assert!(!accepted.contains('B'));
        assert!(!accepted.contains("<w:del"));
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("<w:t>B</w:t>"));
        assert!(!rejected.contains("delText"));
        assert!(!rejected.contains("<w:del"));
    }

    #[test]
    fn a_move_pair_shares_one_identity_and_moves_its_content_between_halves() {
        let body = concat!(
            r#"<w:p><w:r><w:t>Keep</w:t></w:r>"#,
            r#"<w:moveFrom w:id="1" w:author="A"><w:r><w:t>From</w:t></w:r></w:moveFrom>"#,
            r#"<w:moveTo w:id="2" w:author="A"><w:r><w:t>To</w:t></w:r></w:moveTo></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("Keep"));
        assert!(!accepted.contains("From"));
        assert!(accepted.contains("To"));
        assert!(!accepted.contains("moveFrom"));
        assert!(!accepted.contains("moveTo"));
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("Keep"));
        assert!(rejected.contains("From"));
        assert!(!rejected.contains(">To<"));
        assert!(!rejected.contains("moveFrom"));
        assert!(!rejected.contains("moveTo"));
    }

    #[test]
    fn a_formatting_change_restores_the_previous_properties_on_reject() {
        let body = concat!(
            r#"<w:p><w:r><w:rPr><w:b/>"#,
            r#"<w:rPrChange w:id="1" w:author="A"><w:rPr><w:i/></w:rPr></w:rPrChange>"#,
            r#"</w:rPr><w:t>X</w:t></w:r></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("<w:b/>"));
        assert!(!accepted.contains("rPrChange"));
        let rejected = reject_doc(body, json!({}));
        assert!(!rejected.contains("<w:b/>"));
        assert!(rejected.contains("<w:i/>"));
        assert!(!rejected.contains("rPrChange"));
        assert_eq!(rejected.matches("<w:rPr>").count(), 1);
    }

    #[test]
    fn a_range_only_move_applies_to_the_content_between_its_markers() {
        let body = concat!(
            r#"<w:p>"#,
            r#"<w:moveFromRangeStart w:id="1" w:name="m1"/>"#,
            r#"<w:r><w:t>Old</w:t></w:r>"#,
            r#"<w:moveFromRangeEnd w:id="1"/>"#,
            r#"<w:moveToRangeStart w:id="2" w:name="m1"/>"#,
            r#"<w:r><w:t>New</w:t></w:r>"#,
            r#"<w:moveToRangeEnd w:id="2"/>"#,
            r#"</w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(!accepted.contains("Old"));
        assert!(accepted.contains("New"));
        assert!(!accepted.contains("RangeStart"));
        assert!(!accepted.contains("RangeEnd"));
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("Old"));
        assert!(!rejected.contains(">New<"));
        assert!(!rejected.contains("RangeStart"));
        assert!(!rejected.contains("RangeEnd"));
    }

    #[test]
    fn a_selected_revision_is_resolved_while_the_others_remain() {
        let body = concat!(
            r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>One</w:t></w:r></w:ins>"#,
            r#"<w:ins w:id="2" w:author="A"><w:r><w:t>Two</w:t></w:r></w:ins></w:p>"#,
        );
        let accepted = accept_doc(body, json!({"revisions": [2]}));
        assert!(accepted.contains("One"));
        assert!(accepted.contains("Two"));
        assert!(accepted.contains(r#"<w:ins w:id="1""#));
        assert!(!accepted.contains(r#"<w:ins w:id="2""#));
        assert_eq!(accepted.matches("<w:ins").count(), 1);
        let rejected = reject_doc(body, json!({"revisions": [1]}));
        assert!(!rejected.contains("One"));
        assert!(rejected.contains("Two"));
        assert!(rejected.contains(r#"<w:ins w:id="2""#));
        assert_eq!(rejected.matches("<w:ins").count(), 1);
    }

    #[test]
    fn omitting_revisions_resolves_every_revision() {
        let body = concat!(
            r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Ins</w:t></w:r></w:ins>"#,
            r#"<w:del w:id="2" w:author="A"><w:r><w:delText>Del</w:delText></w:r></w:del></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("Ins"));
        assert!(!accepted.contains("Del"));
        assert!(!accepted.contains("<w:ins"));
        assert!(!accepted.contains("<w:del"));
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one package checks every story part's numbering and rewriting"
    )]
    fn every_story_part_is_numbered_and_rewritten_in_reading_order() {
        let body = concat!(
            r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Body</w:t></w:r></w:ins></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
            r#"<w:footerReference w:type="default" r:id="rId2"/></w:sectPr>"#,
        );
        let header = format!(
            r#"<w:hdr xmlns:w="{DOC_NS}"><w:p><w:ins w:id="2" w:author="A"><w:r><w:t>Header</w:t></w:r></w:ins></w:p></w:hdr>"#
        );
        let footer = format!(
            r#"<w:ftr xmlns:w="{DOC_NS}"><w:p><w:del w:id="3" w:author="A"><w:r><w:delText>Footer</w:delText></w:r></w:del></w:p></w:ftr>"#
        );
        let footnotes = format!(
            r#"<w:footnotes xmlns:w="{DOC_NS}"><w:footnote w:id="1"><w:p><w:ins w:id="4" w:author="A"><w:r><w:t>Foot</w:t></w:r></w:ins></w:p></w:footnote></w:footnotes>"#
        );
        let endnotes = format!(
            r#"<w:endnotes xmlns:w="{DOC_NS}"><w:endnote w:id="1"><w:p><w:ins w:id="5" w:author="A"><w:r><w:t>End</w:t></w:r></w:ins></w:p></w:endnote></w:endnotes>"#
        );
        let comments = format!(
            r#"<w:comments xmlns:w="{DOC_NS}"><w:comment w:id="1" w:author="A"><w:p><w:ins w:id="6" w:author="A"><w:r><w:t>Comment</w:t></w:r></w:ins></w:p></w:comment></w:comments>"#
        );
        let relationships = rels(&[
            ("rId1", "header", "header1.xml"),
            ("rId2", "footer", "footer1.xml"),
            ("rId3", "footnotes", "footnotes.xml"),
            ("rId4", "endnotes", "endnotes.xml"),
            ("rId5", "comments", "comments.xml"),
        ]);
        let (document, mut editor, _directory) = package(
            body,
            &[
                ("word/header1.xml", &header),
                ("word/footer1.xml", &footer),
                ("word/footnotes.xml", &footnotes),
                ("word/endnotes.xml", &endnotes),
                ("word/comments.xml", &comments),
            ],
            &relationships,
        );
        let selected =
            accept(&mut editor, &document, &json!({"revisions": [2]})).expect("accepted");
        assert!(selected.contains("Body"));
        assert!(
            editor
                .peek("word/header1.xml")
                .expect("header")
                .contains("Header")
        );
        assert!(
            !editor
                .peek("word/header1.xml")
                .expect("header")
                .contains("<w:ins")
        );
        assert!(
            editor
                .peek("word/footer1.xml")
                .expect("footer")
                .contains("Footer")
        );
        assert!(
            editor
                .peek("word/footnotes.xml")
                .expect("footnotes")
                .contains("Foot")
        );
        assert!(
            editor
                .peek("word/endnotes.xml")
                .expect("endnotes")
                .contains("End")
        );
        assert!(
            editor
                .peek("word/comments.xml")
                .expect("comments")
                .contains("Comment")
        );

        let (document, mut editor, _directory) = package(
            body,
            &[
                ("word/header1.xml", &header),
                ("word/footer1.xml", &footer),
                ("word/footnotes.xml", &footnotes),
                ("word/endnotes.xml", &endnotes),
                ("word/comments.xml", &comments),
            ],
            &relationships,
        );
        let accepted = accept(&mut editor, &document, &json!({})).expect("accepted");
        assert!(!accepted.contains("<w:ins"));
        assert!(
            !editor
                .peek("word/header1.xml")
                .expect("header")
                .contains("<w:ins")
        );
        assert!(
            !editor
                .peek("word/footer1.xml")
                .expect("footer")
                .contains("Footer")
        );
        assert!(
            !editor
                .peek("word/footnotes.xml")
                .expect("footnotes")
                .contains("<w:ins")
        );
        assert!(
            !editor
                .peek("word/endnotes.xml")
                .expect("endnotes")
                .contains("<w:ins")
        );
        assert!(
            !editor
                .peek("word/comments.xml")
                .expect("comments")
                .contains("<w:ins")
        );
    }

    #[test]
    fn a_part_used_as_both_header_and_footer_is_walked_as_the_reading_walks_it() {
        let body = concat!(
            r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
            r#"<w:footerReference w:type="default" r:id="rId2"/></w:sectPr>"#,
        );
        let shared = format!(
            r#"<w:hdr xmlns:w="{DOC_NS}"><w:p><w:ins w:id="2" w:author="A"><w:r><w:t>Shared</w:t></w:r></w:ins></w:p></w:hdr>"#
        );
        let relationships = rels(&[
            ("rId1", "header", "shared.xml"),
            ("rId2", "footer", "shared.xml"),
        ]);
        let (document, mut editor, _directory) =
            package(body, &[("word/shared.xml", &shared)], &relationships);
        let missing =
            accept(&mut editor, &document, &json!({"revisions": [3]})).expect_err("missing");
        assert_eq!(
            missing.reason,
            "no revision 3: the document has 2 unaccepted tracked changes"
        );
        let accepted =
            accept(&mut editor, &document, &json!({"revisions": [2]})).expect("accepted");
        assert!(!accepted.contains("<w:ins"));
        assert!(
            !editor
                .peek("word/shared.xml")
                .expect("shared story")
                .contains("<w:ins")
        );
    }

    #[test]
    fn excluded_revision_markers_are_neither_counted_nor_resolved() {
        let body = concat!(
            r#"<w:p><w:pPr><w:numPr><w:numberingChange w:id="9" w:author="A"/></w:numPr></w:pPr>"#,
            r#"<w:customXmlInsRangeStart w:id="1"/><w:r><w:t>Text</w:t></w:r>"#,
            r#"<w:customXmlInsRangeEnd w:id="1"/></w:p>"#,
        );
        let xml_text =
            format!(r#"<w:document xmlns:w="{DOC_NS}"><w:body>{body}</w:body></w:document>"#);
        assert_eq!(Analysis::new(&xml_text).unaccepted(), None);
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("numberingChange"));
        assert!(accepted.contains("customXmlInsRangeStart"));
        let (document, mut editor, _directory) = package(body, &[], "");
        let failure =
            accept(&mut editor, &document, &json!({"revisions": [1]})).expect_err("no revision 1");
        assert_eq!(
            failure.reason,
            "no revision 1: the document has 0 unaccepted tracked changes"
        );
    }

    #[test]
    fn a_bad_or_missing_revision_selection_is_refused() {
        let body = r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>A</w:t></w:r></w:ins></w:p>"#;
        let (document, mut editor, _directory) = package(body, &[], "");
        let bad = accept(&mut editor, &document, &json!({"revisions": "one"})).expect_err("bad");
        assert_eq!(
            bad.reason,
            r#"revisions must be a list of positive whole numbers, got: "one""#
        );
        let bad = reject(&mut editor, &document, &json!({"revisions": [0]})).expect_err("bad");
        assert_eq!(
            bad.reason,
            "revisions must be a list of positive whole numbers, got: [0]"
        );
        let empty = accept(&mut editor, &document, &json!({"revisions": []})).expect_err("empty");
        assert_eq!(
            empty.reason,
            "revisions must name at least one revision; omit it to resolve every revision"
        );
        let missing =
            accept(&mut editor, &document, &json!({"revisions": [2]})).expect_err("missing");
        assert_eq!(
            missing.reason,
            "no revision 2: the document has 1 unaccepted tracked change"
        );
    }

    #[test]
    fn an_edit_inside_a_revision_is_reported_by_the_overlap_helper() {
        let xml_text = format!(
            r#"<w:document xmlns:w="{DOC_NS}"><w:body><w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Inside</w:t></w:r></w:ins></w:p></w:body></w:document>"#
        );
        let inside = xml_text.find("Inside").expect("text");
        let analysis = Analysis::new(&xml_text);
        let (count, kinds) = analysis
            .unaccepted_in_any(&[(inside, inside + "Inside".len())])
            .expect("hit");
        assert_eq!(count, 1);
        assert_eq!(kinds, vec!["insertion"]);
        assert_eq!(
            analysis.unaccepted_in_any(&[(0, xml_text.find("<w:ins").expect("start"))]),
            None
        );
        assert_eq!(
            analysis.unaccepted_in_any(&[
                (0, xml_text.find("<w:ins").expect("start")),
                (inside, inside + "Inside".len()),
            ]),
            Some((1, vec!["insertion"]))
        );
    }

    #[test]
    fn an_edit_inside_two_revisions_reports_both() {
        let xml_text = format!(
            r#"<w:document xmlns:w="{DOC_NS}"><w:body><w:p><w:ins w:id="1" w:author="A"><w:r><w:t>First</w:t></w:r></w:ins><w:del w:id="2" w:author="A"><w:r><w:delText>Second</w:delText></w:r></w:del></w:p></w:body></w:document>"#
        );
        let first = xml_text.find("First").expect("text");
        let second = xml_text.find("Second").expect("text");
        let analysis = Analysis::new(&xml_text);
        assert_eq!(
            analysis.unaccepted_in_any(&[
                (first, first + "First".len()),
                (second, second + "Second".len()),
            ]),
            Some((2, vec!["insertion", "deletion"]))
        );
    }

    #[test]
    fn only_the_alternate_copy_that_renders_counts_its_revisions() {
        type Expected = Option<(usize, Vec<&'static str>)>;
        let document = |body: &str| {
            format!(
                r#"<w:document xmlns:w="{DOC_NS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}</w:body></w:document>"#
            )
        };
        let repeated = concat!(
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
        );
        let discarded_marker = concat!(
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:r><w:t>box</w:t></w:r></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:r><w:t>box</w:t></w:r></w:p><w:tblGridChange w:author="QA"/>"#,
            r#"</w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
        );
        let empty_choice = concat!(
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:ins w:author="Anna"/></mc:Choice>"#,
            r#"<mc:Choice Requires="wpg"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
        );
        let fallback_body = concat!(
            r#"<w:p><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing/></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent><w:p>"#,
            r#"<w:ins w:author="Anna"><w:r><w:t>vml</w:t></w:r></w:ins>"#,
            r#"</w:p></w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:p>"#,
        );
        let later_choice = concat!(
            r#"<w:p><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing/></mc:Choice>"#,
            r#"<mc:Choice Requires="wpg"><w:drawing><wps:txbx><w:txbxContent><w:p>"#,
            r#"<w:ins w:author="Anna"><w:r><w:t>second</w:t></w:r></w:ins>"#,
            r#"</w:p></w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent><w:p>"#,
            r#"<w:ins w:author="Anna"><w:r><w:t>vml</w:t></w:r></w:ins>"#,
            r#"</w:p></w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:p>"#,
        );
        let cases: [(&str, &str, Expected); 5] = [
            (
                "revisions of the copy word writes twice",
                repeated,
                Some((1, vec!["insertion"])),
            ),
            ("a discarded copy raises no marker", discarded_marker, None),
            (
                "a copy that rendered nothing is not tallied",
                empty_choice,
                Some((1, vec!["insertion"])),
            ),
            (
                "a choice that renders nothing leaves the fallback",
                fallback_body,
                Some((1, vec!["insertion"])),
            ),
            (
                "a later choice that has content",
                later_choice,
                Some((1, vec!["insertion"])),
            ),
        ];
        for (label, body, expected) in cases {
            assert_eq!(
                Analysis::new(&document(body)).unaccepted(),
                expected,
                "{label}"
            );
        }
    }

    #[test]
    fn a_selective_resolution_uses_the_identities_the_reading_assigns() {
        let body = concat!(
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
            r#"<w:p><w:del w:author="Anna"><w:r><w:delText>gone</w:delText></w:r></w:del></w:p>"#,
        );
        let accepted = accept_doc(body, json!({"revisions": [1]}));
        assert_eq!(accepted.matches("<w:ins").count(), 1);
        assert!(accepted.contains("<w:del"));
        let rejected = reject_doc(body, json!({"revisions": [1]}));
        assert_eq!(rejected.matches("<w:ins").count(), 1);
        assert_eq!(rejected.matches("once").count(), 1);
        assert!(rejected.contains("<w:del"));
        let second = accept_doc(body, json!({"revisions": [2]}));
        assert_eq!(second.matches("<w:ins").count(), 2);
        assert!(second.contains("once"));
        assert!(!second.contains("gone"));
    }

    #[test]
    fn revisions_inside_metadata_are_counted_while_discarded_regions_are_not() {
        let body = concat!(
            r#"<w:p><w:sdt><w:sdtPr><w:ins w:author="A"><w:r><w:t>meta</w:t></w:r></w:ins></w:sdtPr>"#,
            r#"<w:sdtContent><w:r><w:t>text</w:t></w:r></w:sdtContent>"#,
            r#"<w:sdtEndPr><w:del w:author="A"><w:r><w:delText>tail</w:delText></w:r></w:del></w:sdtEndPr></w:sdt></w:p>"#,
            r#"<w:p><w:r><w:object><v:shape><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="A"><w:r><w:t>preview</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></v:textbox></v:shape></w:object></w:r></w:p>"#,
            r#"<w:tbl><w:tr><w:trPr><w:rPr><w:ins w:author="A"><w:r><w:t>stray</w:t></w:r></w:ins></w:rPr></w:trPr>"#,
            r#"<w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let xml_text =
            format!(r#"<w:document xmlns:w="{DOC_NS}"><w:body>{body}</w:body></w:document>"#);
        assert_eq!(
            Analysis::new(&xml_text).unaccepted(),
            Some((2, vec!["insertion", "deletion"]))
        );
    }

    #[test]
    fn an_empty_story_or_unreferenced_definition_rolls_back_its_revisions() {
        let body = concat!(
            r#"<w:p><w:r><w:t>Body</w:t></w:r>"#,
            r#"<w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#,
        );
        let header = format!(
            r#"<w:hdr xmlns:w="{DOC_NS}"><w:p><w:r><w:tbl><w:tblPr><w:tblPrChange w:author="A"/></w:tblPr></w:tbl></w:r></w:p></w:hdr>"#
        );
        let footnotes = format!(
            r#"<w:footnotes xmlns:w="{DOC_NS}"><w:footnote w:id="1"><w:p><w:tbl><w:tblPr><w:tblPrChange w:author="A"/></w:tblPr></w:tbl></w:p></w:footnote><w:footnote w:id="2"><w:p><w:tbl><w:tblPr><w:tblPrChange w:author="A"/></w:tblPr></w:tbl></w:p></w:footnote></w:footnotes>"#
        );
        let relationships = rels(&[
            ("rId1", "header", "header1.xml"),
            ("rId2", "footnotes", "footnotes.xml"),
        ]);
        let (document, mut editor, _directory) = package(
            body,
            &[
                ("word/header1.xml", &header),
                ("word/footnotes.xml", &footnotes),
            ],
            &relationships,
        );
        let accepted =
            accept(&mut editor, &document, &json!({"revisions": [1]})).expect("accepted");
        assert!(!accepted.contains("<w:tblPrChange"));
        assert!(
            editor
                .peek("word/header1.xml")
                .expect("header")
                .contains("<w:tblPrChange")
        );
        assert_eq!(
            editor
                .peek("word/footnotes.xml")
                .expect("footnotes")
                .matches("<w:tblPrChange")
                .count(),
            1
        );
    }

    #[test]
    fn move_identities_pair_ranges_by_name_then_pending_and_wrappers_with_open_ranges() {
        let body = concat!(
            r#"<w:p>"#,
            r#"<w:moveFromRangeStart w:id="1" w:name="m"/><w:r><w:t>a</w:t></w:r><w:moveFromRangeEnd w:id="1"/>"#,
            r#"<w:moveToRangeStart w:id="2" w:name="m"/><w:r><w:t>b</w:t></w:r><w:moveToRangeEnd w:id="2"/>"#,
            r#"<w:moveFromRangeStart w:id="3"/><w:r><w:t>c</w:t></w:r><w:moveFromRangeEnd w:id="3"/>"#,
            r#"<w:moveToRangeStart w:id="4"/><w:r><w:t>d</w:t></w:r><w:moveToRangeEnd w:id="4"/>"#,
            r#"<w:moveFromRangeStart w:id="5"/><w:moveFrom w:id="6"><w:r><w:t>e</w:t></w:r></w:moveFrom><w:moveFromRangeEnd w:id="5"/>"#,
            r#"</w:p>"#,
        );
        let xml_text =
            format!(r#"<w:document xmlns:w="{DOC_NS}"><w:body>{body}</w:body></w:document>"#);
        assert_eq!(
            Analysis::new(&xml_text).unaccepted(),
            Some((3, vec!["move"]))
        );
    }

    #[derive(Default, Debug, PartialEq, Eq)]
    struct Tallies {
        insertions: usize,
        deletions: usize,
        moves: usize,
        formatting: usize,
    }

    #[derive(Default)]
    struct WriterCounts {
        insertions: usize,
        deletions: usize,
        formatting: usize,
        moved_here: usize,
        moved_away: usize,
        move_ranges: usize,
    }

    impl WriterCounts {
        fn tallies(&self) -> Tallies {
            Tallies {
                insertions: self.insertions,
                deletions: self.deletions,
                moves: crate::support::moves_tally(
                    self.moved_here,
                    self.moved_away,
                    self.move_ranges,
                    0,
                    0,
                ),
                formatting: self.formatting,
            }
        }
    }

    fn kind_name(kind: Kind) -> &'static str {
        match kind {
            Kind::Insertion => "insertion",
            Kind::Deletion => "deletion",
            Kind::Move => "move",
            Kind::Formatting => "formatting",
        }
    }

    fn collect_writer(
        analyzed: &AnalyzedPart,
        identities: &mut HashMap<usize, &'static str>,
        counts: &mut WriterCounts,
    ) {
        for occ in &analyzed.occurrences {
            let kind = kind_name(occ.kind);
            let previous = identities.insert(occ.identity, kind);
            assert!(
                previous.is_none_or(|previous| previous == kind),
                "writer identity {} has two kinds",
                occ.identity
            );
            match occ.kind {
                Kind::Insertion => counts.insertions += 1,
                Kind::Deletion => counts.deletions += 1,
                Kind::Formatting => counts.formatting += 1,
                Kind::Move => match occ.name {
                    "w:moveTo" => counts.moved_here += 1,
                    "w:moveFrom" => counts.moved_away += 1,
                    "w:moveFromRangeStart" => counts.move_ranges += 1,
                    _ => {}
                },
            }
        }
    }

    fn marker_kind(label: &str) -> &'static str {
        match label {
            "ins" | "inserted" => "insertion",
            "del" | "deleted" => "deletion",
            "moved-here" | "moved-away" => "move",
            "fmt" | "merge revised" | "formatting revised" => "formatting",
            _ => panic!("unknown revision marker {label:?}"),
        }
    }

    fn insert_reading(
        identities: &mut HashMap<usize, &'static str>,
        id: usize,
        kind: &'static str,
    ) {
        let previous = identities.insert(id, kind);
        assert!(
            previous.is_none_or(|previous| previous == kind),
            "reading identity {id} has two kinds"
        );
    }

    fn reading_identities(text: &str) -> HashMap<usize, &'static str> {
        let mut identities = HashMap::new();
        let wrapped = regex::Regex::new(r"\[(?:/)?(ins|del|moved-here|moved-away) (\d+)\]")
            .expect("a pattern");
        for found in wrapped.captures_iter(text) {
            let id: usize = found[2].parse().expect("a number");
            insert_reading(&mut identities, id, marker_kind(&found[1]));
        }
        let para =
            regex::Regex::new(r"\[(ins|del|moved-here|moved-away) ¶ (\d+)\]").expect("a pattern");
        for found in para.captures_iter(text) {
            let id: usize = found[2].parse().expect("a number");
            insert_reading(&mut identities, id, marker_kind(&found[1]));
        }
        let fmt = regex::Regex::new(r"\[fmt (\d+)\]").expect("a pattern");
        for found in fmt.captures_iter(text) {
            let id: usize = found[1].parse().expect("a number");
            insert_reading(&mut identities, id, "formatting");
        }
        let fmt_para = regex::Regex::new(r"\[fmt ¶ (\d+)\]").expect("a pattern");
        for found in fmt_para.captures_iter(text) {
            let id: usize = found[1].parse().expect("a number");
            insert_reading(&mut identities, id, "formatting");
        }
        let fmt_section = regex::Regex::new(r"\[fmt section (\d+)\]").expect("a pattern");
        for found in fmt_section.captures_iter(text) {
            let id: usize = found[1].parse().expect("a number");
            insert_reading(&mut identities, id, "formatting");
        }
        let table =
            regex::Regex::new(r"\b(inserted|deleted|merge revised|formatting revised) (\d+)\b")
                .expect("a pattern");
        for found in table.captures_iter(text) {
            let id: usize = found[2].parse().expect("a number");
            insert_reading(&mut identities, id, marker_kind(&found[1]));
        }
        identities
    }

    fn reading_tallies(text: &str) -> Tallies {
        let Some(line) = text
            .lines()
            .find(|line| line.starts_with("Unaccepted tracked changes: "))
        else {
            return Tallies::default();
        };
        let rest = line
            .trim_start_matches("Unaccepted tracked changes: ")
            .trim_end_matches('.');
        let rest = rest
            .split_once(" (authors: ")
            .map_or(rest, |(tallies, _)| tallies);
        let mut tallies = Tallies::default();
        for part in rest.split(", ") {
            let (count, noun) = part
                .split_once(' ')
                .expect("a tally has a count and a noun");
            let count: usize = count.parse().expect("a tally count is a number");
            match noun {
                "insertion" | "insertions" => tallies.insertions = count,
                "deletion" | "deletions" => tallies.deletions = count,
                "move" | "moves" => tallies.moves = count,
                "formatting change" | "formatting changes" => tallies.formatting = count,
                _ => panic!("unknown tally noun {noun:?}"),
            }
        }
        tallies
    }

    fn cross_check_revisions(label: &str, bytes: &[u8]) {
        let directory = scratch();
        let path = directory.path().join("cross.docx");
        std::fs::write(&path, bytes).expect("a written package");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "cross.docx", directory.path())
        else {
            panic!("{label}: reads as text");
        };
        let mut editor = Editor::open(&path, Family::Docx).expect("an opened document");
        let body = editor
            .read(crate::package::family::DOCX_BODY_PART)
            .expect("the body reads")
            .expect("the body exists");
        let mut working = super::super::target::Working::default();
        let mut session = working
            .take_session(&mut editor)
            .expect("the session opens");
        let body_addresses = session
            .addresses
            .walk_body(body.as_bytes())
            .expect("the body walks");
        let mut writer = HashMap::new();
        let mut counts = WriterCounts::default();
        let analyzed_body = analyze_part(&body, &body_addresses);
        collect_writer(&analyzed_body, &mut writer, &mut counts);
        for (part, kind) in story_parts(&session) {
            if let Some(xml_text) = working
                .load_clone(&mut editor, &part)
                .expect("the part reads")
            {
                let mut archive = EditorArchive::with_working(&mut editor, &mut working);
                let addresses = walk_part_addresses(
                    &mut session.addresses,
                    &mut archive,
                    &part,
                    &xml_text,
                    kind,
                );
                archive.finish().expect("within budget");
                let analyzed = analyze_part(&xml_text, &addresses);
                collect_writer(&analyzed, &mut writer, &mut counts);
            }
        }
        working.put_session(session);
        assert_eq!(writer, reading_identities(&text), "{label}");
        assert_eq!(counts.tallies(), reading_tallies(&text), "{label}");
    }

    #[test]
    fn reading_and_writing_number_every_tracked_change_the_same_way() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            (
                "tracked and commented",
                crate::test_support::build::docx_tracked_and_commented(),
            ),
            (
                "tracked render",
                crate::test_support::build::docx_tracked_render(),
            ),
            (
                "anonymous revision",
                crate::test_support::build::docx_anonymous_revision(),
            ),
            (
                "rich table",
                crate::test_support::build::docx_with_rich_table(),
            ),
            (
                "text box and links",
                crate::test_support::build::docx_text_box_and_links(),
            ),
        ];
        for (label, bytes) in cases {
            cross_check_revisions(label, &bytes);
        }
    }

    #[test]
    fn reading_and_writing_number_revisions_in_text_boxes_and_alternate_content_the_same_way() {
        let body = concat!(
            r#"<w:p><w:r><mc:AlternateContent>"#,
            r#"<mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></wps:txbx></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:ins w:author="Anna"><w:r><w:t>once</w:t></w:r></w:ins></w:p>"#,
            r#"</w:txbxContent></v:textbox></w:pict></mc:Fallback>"#,
            r#"</mc:AlternateContent></w:r></w:p>"#,
            r#"<w:p><w:r><w:pict><v:shape><v:textbox><w:txbxContent>"#,
            r#"<w:p><w:del w:author="Ivan"><w:r><w:delText>boxed</w:delText></w:r></w:del></w:p>"#,
            r#"</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"#,
        );
        let (_, _, directory) = package(body, &[], "");
        let bytes =
            std::fs::read(directory.path().join("revisions.docx")).expect("the written package");
        cross_check_revisions("text boxes and alternate content", &bytes);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one package builds every story part's comment references and checks their numbering"
    )]
    fn reading_and_writing_number_comments_the_same_way() {
        let body = concat!(
            r#"<w:p><w:commentRangeStart w:id="2"/><w:r><w:t>Body</w:t></w:r>"#,
            r#"<w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdH"/>"#,
            r#"<w:footerReference w:type="default" r:id="rIdF"/></w:sectPr>"#,
        );
        let markers = |tag: &str, id: &str| {
            format!(
                r#"<w:commentRangeStart w:id="{id}"/><w:r><w:t>{tag}</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#
            )
        };
        let header = format!(
            r#"<w:hdr xmlns:w="{DOC_NS}"><w:p>{}</w:p></w:hdr>"#,
            markers("Header", "3")
        );
        let footer = format!(
            r#"<w:ftr xmlns:w="{DOC_NS}"><w:p>{}</w:p></w:ftr>"#,
            markers("Footer", "4")
        );
        let footnotes = format!(
            r#"<w:footnotes xmlns:w="{DOC_NS}"><w:footnote w:id="1"><w:p>{}</w:p></w:footnote></w:footnotes>"#,
            markers("Footnote", "5")
        );
        let endnotes = format!(
            r#"<w:endnotes xmlns:w="{DOC_NS}"><w:endnote w:id="1"><w:p>{}</w:p></w:endnote></w:endnotes>"#,
            markers("Endnote", "6")
        );
        let comments = format!(
            r#"<w:comments xmlns:w="{DOC_NS}">\
<w:comment w:id="1" w:author="A"><w:p/></w:comment>\
<w:comment w:id="2" w:author="A"><w:p><w:r><w:t>Body note</w:t></w:r></w:p></w:comment>\
<w:comment w:id="3" w:author="A"><w:p><w:r><w:t>Header note</w:t></w:r></w:p></w:comment>\
<w:comment w:id="4" w:author="A"><w:p><w:r><w:t>Footer note</w:t></w:r></w:p></w:comment>\
<w:comment w:id="5" w:author="A"><w:p><w:r><w:t>Footnote note</w:t></w:r></w:p></w:comment>\
<w:comment w:id="6" w:author="A"><w:p><w:r><w:t>Endnote note</w:t></w:r></w:p></w:comment>\
<w:comment w:id="7" w:author="A"><w:p><w:r><w:t>Unreferenced note</w:t></w:r></w:p></w:comment>\
</w:comments>"#
        );
        let relationships = rels(&[
            ("rIdH", "header", "header1.xml"),
            ("rIdF", "footer", "footer1.xml"),
            ("rIdN", "footnotes", "footnotes.xml"),
            ("rIdE", "endnotes", "endnotes.xml"),
            ("rIdC", "comments", "comments.xml"),
        ]);
        let (document, mut editor, directory) = package(
            body,
            &[
                ("word/header1.xml", &header),
                ("word/footer1.xml", &footer),
                ("word/footnotes.xml", &footnotes),
                ("word/endnotes.xml", &endnotes),
                ("word/comments.xml", &comments),
            ],
            &relationships,
        );
        let numbers = comment_numbers(&mut editor, &document).expect("numbers");
        let expected = [("2", 1), ("3", 2), ("4", 3), ("5", 4), ("6", 5), ("7", 6)];
        for (id, number) in expected {
            assert_eq!(numbers.get(id), Some(&number), "comment {id}");
        }
        assert_eq!(numbers.len(), expected.len());
        let path = directory.path().join("revisions.docx");
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "revisions.docx", directory.path())
        else {
            panic!("the comments document reads as text");
        };
        let texts = [
            ("Body note", 1),
            ("Header note", 2),
            ("Footer note", 3),
            ("Footnote note", 4),
            ("Endnote note", 5),
            ("Unreferenced note", 6),
        ];
        let lines: Vec<&str> = text.lines().collect();
        let mut blocks = HashMap::new();
        for (index, line) in lines.iter().enumerate() {
            let Some(rest) = line.strip_prefix("Comment ") else {
                continue;
            };
            let Some((number, _)) = rest.split_once(' ') else {
                continue;
            };
            let Ok(number) = number.parse::<usize>() else {
                continue;
            };
            let body = lines.get(index + 1).map_or("", |line| line.trim());
            blocks.insert(number, body);
        }
        assert_eq!(blocks.len(), texts.len());
        for (body, number) in texts {
            assert_eq!(blocks.get(&number), Some(&body), "comment block {number}");
            if number <= 5 {
                assert!(
                    text.contains(&format!("[comment {number} starts]")),
                    "comment marker {number}"
                );
            }
        }
        assert!(!text.contains("Comment 7"));
    }

    #[test]
    fn a_paragraph_mark_before_a_table_does_not_merge_into_a_cell_paragraph() {
        let table =
            r"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
        for (marker, accept) in [("ins", false), ("del", true)] {
            let body = format!(
                r#"<w:p><w:pPr><w:rPr><w:{marker} w:id="1" w:author="A"/></w:rPr></w:pPr><w:r><w:t>Before</w:t></w:r></w:p>{table}"#
            );
            let out = if accept {
                accept_doc(&body, json!({}))
            } else {
                reject_doc(&body, json!({}))
            };
            assert!(out.contains("<w:tbl>"), "{marker}: {out}");
            assert_eq!(
                out.matches("<w:p>").count(),
                out.matches("</w:p>").count(),
                "{marker}: {out}"
            );
            assert!(
                !out.contains("<w:ins") && !out.contains("<w:del"),
                "{marker}: {out}"
            );
        }
    }

    #[test]
    fn a_paragraph_mark_before_a_content_control_does_not_merge_into_its_paragraph() {
        let body = concat!(
            r#"<w:p><w:pPr><w:rPr><w:del w:id="1" w:author="A"/></w:rPr></w:pPr><w:r><w:t>Before</w:t></w:r></w:p>"#,
            r#"<w:sdt><w:sdtContent><w:p><w:r><w:t>Inside</w:t></w:r></w:p></w:sdtContent></w:sdt>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("Before"), "{accepted}");
        assert!(accepted.contains("Inside"), "{accepted}");
        assert_eq!(
            accepted.matches("<w:p>").count(),
            accepted.matches("</w:p>").count(),
            "{accepted}"
        );
        assert!(!accepted.contains("<w:del"), "{accepted}");
    }

    #[test]
    fn a_paragraph_mark_does_not_merge_across_two_text_boxes() {
        let body = concat!(
            r#"<w:p><w:r><w:t>Outer</w:t></w:r>"#,
            r#"<w:r><w:txbxContent><w:p><w:pPr><w:rPr><w:del w:id="1" w:author="A"/></w:rPr></w:pPr><w:r><w:t>Box1</w:t></w:r></w:p></w:txbxContent></w:r>"#,
            r#"<w:r><w:txbxContent><w:p><w:r><w:t>Box2</w:t></w:r></w:p></w:txbxContent></w:r></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("Box1"), "{accepted}");
        assert!(accepted.contains("Box2"), "{accepted}");
        assert_eq!(
            accepted.matches("<w:p>").count(),
            accepted.matches("</w:p>").count(),
            "{accepted}"
        );
        assert!(!accepted.contains("<w:del"), "{accepted}");
    }

    #[test]
    fn a_dangling_move_range_resolves_to_the_part_end() {
        let body = concat!(
            r#"<w:p><w:moveFromRangeStart w:id="1" w:name="m"/><w:r><w:t>Kept</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(!accepted.contains("Kept"), "{accepted}");
        assert!(!accepted.contains("After"), "{accepted}");
        assert!(accepted.contains("</w:body>"), "{accepted}");
        assert!(!accepted.contains("moveFromRangeStart"), "{accepted}");
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("Kept"), "{rejected}");
        assert!(rejected.contains("After"), "{rejected}");
        assert!(rejected.contains("</w:body>"), "{rejected}");
        assert!(!rejected.contains("moveFromRangeStart"), "{rejected}");
    }

    #[test]
    fn a_paired_table_grid_change_is_resolved_as_a_whole() {
        let body = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="100"/>"#,
            r#"<w:tblGridChange w:id="1" w:author="A"><w:tblGrid><w:gridCol w:w="200"/></w:tblGrid></w:tblGridChange>"#,
            r#"</w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert!(accepted.contains("Cell"), "{accepted}");
        assert!(!accepted.contains("tblGridChange"), "{accepted}");
        let rejected = reject_doc(body, json!({}));
        assert!(rejected.contains("Cell"), "{rejected}");
        assert!(rejected.contains(r#"<w:gridCol w:w="200"/>"#), "{rejected}");
        assert!(!rejected.contains("tblGridChange"), "{rejected}");
    }

    #[test]
    fn merging_a_paragraph_keeps_a_following_section_break() {
        let body = concat!(
            r#"<w:p><w:pPr><w:rPr><w:del w:id="1" w:author="A"/></w:rPr></w:pPr><w:r><w:t>First</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:pPr><w:r><w:t>Second</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Third</w:t></w:r></w:p>"#,
        );
        let accepted = accept_doc(body, json!({}));
        assert_eq!(accepted.matches("<w:sectPr").count(), 1, "{accepted}");
        assert!(accepted.contains("First"), "{accepted}");
        assert!(accepted.contains("Second"), "{accepted}");
        assert!(accepted.contains("Third"), "{accepted}");
    }

    #[test]
    fn rejecting_tracked_render_leaves_a_readable_document() {
        use crate::operation::{Destination, Request, execute};
        let directory = scratch();
        let input = crate::testing::fixture(
            directory.path(),
            "tracked.docx",
            crate::test_support::build::docx_tracked_render(),
        );
        for (index, revisions) in [None, Some(json!([8]))].into_iter().enumerate() {
            let edit = match &revisions {
                Some(revisions) => json!([{ "op": "reject_revisions", "revisions": revisions }]),
                None => json!([{ "op": "reject_revisions" }]),
            };
            let outcome = execute(&Request {
                operation: "docx_edit".to_string(),
                values: json!({ "input": input.to_string_lossy(), "edits": edit })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                destination: Destination {
                    directory: directory.path().to_path_buf(),
                    base_name: format!("rejected{index}"),
                },
            });
            assert!(
                outcome.failure.is_none(),
                "{revisions:?}: {:?}",
                outcome.failure
            );
            let path = directory.path().join(format!("rejected{index}.docx"));
            let reading = crate::reading::read(&path, "rejected.docx", directory.path());
            assert!(
                matches!(reading, crate::reading::Reading::Text { .. }),
                "{revisions:?}: {reading:?}"
            );
        }
    }

    #[test]
    fn revisions_nested_past_the_reading_bound_are_not_counted() {
        let pairs = vocabulary().limits.xml_element_depth_max;
        let deep_open = "<w:sdt><w:sdtContent>".repeat(pairs);
        let deep_close = "</w:sdtContent></w:sdt>".repeat(pairs);
        let body = format!(
            r#"<w:document xmlns:w="{DOC_NS}"><w:body><w:p>{deep_open}<w:ins w:id="1" w:author="A"><w:r><w:t>Deep</w:t></w:r></w:ins>{deep_close}</w:p><w:p><w:ins w:id="2" w:author="A"><w:r><w:t>Shallow</w:t></w:r></w:ins></w:p></w:body></w:document>"#
        );
        assert_eq!(
            Analysis::new(&body).unaccepted(),
            Some((1, vec!["insertion"]))
        );
    }

    #[test]
    fn a_paired_never_closed_move_range_marker_leaves_no_stray_close() {
        let body = concat!(
            r#"<w:p><w:moveFromRangeStart w:id="1" w:name="m"></w:moveFromRangeStart><w:r><w:t>Kept</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
        );
        for out in [accept_doc(body, json!({})), reject_doc(body, json!({}))] {
            assert!(out.contains("</w:body>"), "{out}");
            assert!(!out.contains("</w:moveFromRangeStart>"), "{out}");
        }
    }

    #[test]
    fn resolving_revisions_in_a_story_part_keeps_the_addressing_session() {
        let body = concat!(
            r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/></w:sectPr>"#,
        );
        let header = format!(
            r#"<w:hdr xmlns:w="{DOC_NS}"><w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Head</w:t></w:r></w:ins></w:p></w:hdr>"#
        );
        let relationships = rels(&[("rId1", "header", "header1.xml")]);
        let (document, mut editor, _directory) =
            package(body, &[("word/header1.xml", &header)], &relationships);
        let mut working = super::super::target::Working::default();
        working.ensure_session(&mut editor).expect("a session");
        accept_in(
            &mut editor,
            &mut working,
            &document,
            &json!({}),
            None,
            "the body",
        )
        .expect("accepted");
        working.commit(&mut editor).expect("the commit");
        assert!(
            working.session_is_open(),
            "a story rewrite keeps the session"
        );
    }
}
