//! What a Word edit applies to: the story it names, the table cell it names and the occurrence it
//! names, and the parts those selectors resolve to.
//!
//! A story is the body, a header, a footer, a footnote, an endnote or a comment. A numbered story is
//! the one at that position among the stories of its kind in the reading's own order; a story named
//! by its kind alone is the first of its kind, and is created when the package has none unless the
//! edit is revision resolution, which names an existing story only. A cell is named by the
//! reading's package-wide table number and its one-based row and column; a merge resolves to the
//! cell that starts it. An occurrence is one-based, or `all`, counted across the whole story.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use super::super::Editor;
use super::super::opc;
use super::super::positive_integer;
use super::super::xml;
use super::DOCX_DOCUMENT;
use super::Dialect;
use super::archive::EditorArchive;
use super::text;
use crate::operation::Failure;
use crate::package::family::CONTENT_TYPES;
use crate::package::family::{
    DOCX_COMMENTS_CONTENT_TYPE, DOCX_ENDNOTES_CONTENT_TYPE, DOCX_FOOTER_CONTENT_TYPE,
    DOCX_FOOTER_PART, DOCX_FOOTNOTES_CONTENT_TYPE, DOCX_HEADER_CONTENT_TYPE, DOCX_HEADER_PART,
    REL_COMMENTS, REL_ENDNOTES, REL_FOOTER, REL_FOOTNOTES, REL_HEADER,
};
use crate::package::rels::Relationship;
use crate::reading::ooxml::{AddressPart, AlternateBranches, NoteKind, StoryIndex, StoryParts};
use crate::vocabulary::vocabulary;

pub(super) use crate::vocabulary::StoryKind;

/// One relationship entry: its id, its kind and its resolved target.
type RelationshipEntry = (String, String, String);

impl StoryKind {
    /// The vocabulary row for this story kind.
    fn rule(self) -> &'static crate::vocabulary::StoryKindRule {
        crate::vocabulary::story_kinds()
            .iter()
            .find(|rule| rule.word == self)
            .expect("the vocabulary states every story kind")
    }

    /// The story's label with its article, for a refusal sentence.
    pub(super) fn with_article(self) -> String {
        let rule = self.rule();
        format!("{} {}", rule.article, self.as_str())
    }

    /// The story's label at `number` among stories of its kind; the body is simply the body.
    pub(super) fn label(self, number: u64) -> String {
        if self == Self::Body {
            self.with_article()
        } else {
            format!("{} {number}", self.as_str())
        }
    }

    fn parse(word: &str) -> Option<Self> {
        let rule = crate::vocabulary::story_kinds()
            .iter()
            .find(|rule| rule.word.as_str() == word)?;
        Some(rule.word)
    }

    /// The relationship type's tail a story part is named by.
    fn rel_suffix(self) -> &'static str {
        match self {
            Self::Header => REL_HEADER,
            Self::Footer => REL_FOOTER,
            Self::Footnote => REL_FOOTNOTES,
            Self::Endnote => REL_ENDNOTES,
            Self::Comment => REL_COMMENTS,
            Self::Body => "",
        }
    }

    fn content_type(self) -> Option<&'static str> {
        match self {
            Self::Header => Some(DOCX_HEADER_CONTENT_TYPE),
            Self::Footer => Some(DOCX_FOOTER_CONTENT_TYPE),
            Self::Footnote => Some(DOCX_FOOTNOTES_CONTENT_TYPE),
            Self::Endnote => Some(DOCX_ENDNOTES_CONTENT_TYPE),
            Self::Comment => Some(DOCX_COMMENTS_CONTENT_TYPE),
            Self::Body => None,
        }
    }

    pub(super) fn definition_tag(self) -> Option<&'static str> {
        self.note_kind().map(NoteKind::element)
    }

    pub(super) fn reference_tags(self) -> &'static [&'static str] {
        match self {
            Self::Footnote => &["footnoteReference"],
            Self::Endnote => &["endnoteReference"],
            Self::Comment => &["commentReference", "commentRangeStart"],
            _ => &[],
        }
    }

    fn reference_mark(self) -> Option<&'static str> {
        match self {
            Self::Footnote => Some("footnoteRef"),
            Self::Endnote => Some("endnoteRef"),
            _ => None,
        }
    }

    pub(super) fn note_kind(self) -> Option<NoteKind> {
        match self {
            Self::Footnote => Some(NoteKind::Footnote),
            Self::Endnote => Some(NoteKind::Endnote),
            Self::Comment => Some(NoteKind::Comment),
            _ => None,
        }
    }

    fn root_tag(self) -> Option<&'static str> {
        match self {
            Self::Body => None,
            _ => Some(self.rule().part.as_str()),
        }
    }
}

/// A story selector: its kind and, when numbered, its one-based position among its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StorySelector {
    pub(super) kind: StoryKind,
    pub(super) number: Option<u64>,
}

/// A cell selector: the reading's table number and a one-based row and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CellSelector {
    pub(super) table: u64,
    pub(super) row: u64,
    pub(super) column: u64,
}

/// How many matches an edit changes: every one, or one at a one-based position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Occurrence {
    All,
    One(u64),
}

/// The selectors one edit names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) story: StorySelector,
    pub(super) cell: Option<CellSelector>,
    pub(super) occurrence: Occurrence,
    pub(super) named_story: bool,
    pub(super) named_cell: bool,
    pub(super) named_occurrence: bool,
}

impl Target {
    /// The selectors an edit names, each validated against the shape its key accepts.
    pub(super) fn parse(edit: &Value) -> Result<Self, Failure> {
        let mut target = Self {
            story: StorySelector {
                kind: StoryKind::Body,
                number: None,
            },
            cell: None,
            occurrence: Occurrence::All,
            named_story: false,
            named_cell: false,
            named_occurrence: false,
        };
        if let Some(value) = edit.get("story").filter(|value| !value.is_null()) {
            target.named_story = true;
            target.story = parse_story(value)?;
        }
        if let Some(value) = edit.get("cell").filter(|value| !value.is_null()) {
            target.named_cell = true;
            target.cell = Some(parse_cell(value)?);
        }
        if let Some(value) = edit.get("occurrence").filter(|value| !value.is_null()) {
            target.named_occurrence = true;
            target.occurrence = parse_occurrence(value)?;
        }
        Ok(target)
    }
}

fn parse_story(value: &Value) -> Result<StorySelector, Failure> {
    let marks = &vocabulary().marks;
    let kinds = || {
        crate::vocabulary::story_kinds()
            .iter()
            .map(|rule| rule.word.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match value {
        Value::Object(object) => {
            super::super::refuse_unknown_properties(
                object,
                &["kind", "number"],
                "the story selector",
            )?;
            let Some(kind) = object.get("kind").filter(|value| !value.is_null()) else {
                return Err(Failure::usage(
                    marks.get("edit_docx_story_shape").to_string(),
                ));
            };
            let Some(word) = kind.as_str() else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_story_kind",
                    &[
                        ("kinds", &kinds()),
                        ("value", &super::super::stringified(Some(kind))),
                    ],
                )));
            };
            let Some(kind) = StoryKind::parse(word) else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_story_kind",
                    &[("kinds", &kinds()), ("value", &super::super::quoted(word))],
                )));
            };
            let number = match object.get("number").filter(|value| !value.is_null()) {
                None => None,
                Some(value) => Some(positive_integer(Some(value)).ok_or_else(|| {
                    Failure::usage(marks.format(
                        "edit_docx_story_number",
                        &[("value", &super::super::stringified(Some(value)))],
                    ))
                })?),
            };
            Ok(StorySelector { kind, number })
        }
        _ => Err(Failure::usage(
            marks.get("edit_docx_story_shape").to_string(),
        )),
    }
}

fn parse_cell(value: &Value) -> Result<CellSelector, Failure> {
    let marks = &vocabulary().marks;
    let Value::Object(object) = value else {
        return Err(Failure::usage(
            marks.get("edit_docx_cell_shape").to_string(),
        ));
    };
    super::super::refuse_unknown_properties(
        object,
        &["table", "row", "column"],
        "the cell selector",
    )?;
    let field = |name: &str| -> Result<u64, Failure> {
        let value = object.get(name).filter(|value| !value.is_null());
        positive_integer(value).ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_docx_cell_number",
                &[("what", name), ("value", &super::super::stringified(value))],
            ))
        })
    };
    Ok(CellSelector {
        table: field("table")?,
        row: field("row")?,
        column: field("column")?,
    })
}

fn parse_occurrence(value: &Value) -> Result<Occurrence, Failure> {
    let marks = &vocabulary().marks;
    if value.as_str() == Some("all") {
        return Ok(Occurrence::All);
    }
    positive_integer(Some(value))
        .map(Occurrence::One)
        .ok_or_else(|| {
            Failure::usage(marks.format(
                "edit_docx_occurrence_shape",
                &[("value", &super::super::stringified(Some(value)))],
            ))
        })
}

/// One part's relationships, read once per call: the parsed list and the `.rels` text they came
/// from, kept together so an add or removal updates both without re-reading the part.
struct RelationshipCache {
    list: Vec<Relationship>,
    text: RelationshipText,
}

/// The `.rels` part a part's relationships were read from.
enum RelationshipText {
    /// The package holds no relationship part for the part.
    Missing,
    /// The relationship part's text.
    Readable(String),
    /// A relationship part exists but could not be read, so it is never overwritten.
    Unreadable,
}

fn remember_part(
    originals: &mut BTreeMap<String, Option<String>>,
    current: &mut BTreeMap<String, String>,
    fresh: &mut HashSet<String>,
    part: &str,
    text: String,
) {
    originals.insert(part.to_string(), Some(text.clone()));
    current.insert(part.to_string(), text);
    fresh.insert(part.to_string());
}

/// The parts one call has loaded and edited so far: what they held when first read, and what the
/// edits so far wrote.
#[derive(Default)]
pub(super) struct Working {
    originals: BTreeMap<String, Option<String>>,
    current: BTreeMap<String, String>,
    /// Each part's relationships, read once per call.
    relationships: BTreeMap<String, RelationshipCache>,
    /// The parts read from the editor during the edit now being carried out.
    fresh: HashSet<String>,
    /// The reading walk's addressing session, loaded once per call while the parts it preloads
    /// stay unchanged.
    session: Option<super::revisions::Session>,
}

impl Working {
    /// Whether `part` was read from the editor during this edit.
    pub(super) fn was_read(&self, part: &str) -> bool {
        self.fresh.contains(part)
    }

    /// Load `part` into the working set, charging its read once.
    pub(super) fn load(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<Option<&mut String>, Failure> {
        if !self.current.contains_key(part) {
            let text = editor.read(part)?;
            self.originals.insert(part.to_string(), text.clone());
            if let Some(text) = text {
                self.current.insert(part.to_string(), text);
                self.fresh.insert(part.to_string());
            }
        }
        Ok(self.current.get_mut(part))
    }

    /// `part`'s text in the working set, or `None` when the package holds no such part.
    pub(super) fn load_clone(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<Option<String>, Failure> {
        Ok(self.load(editor, part)?.cloned())
    }

    /// `part`'s text in the working set, or the empty string when the package holds no such part.
    pub(super) fn text_or_empty(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<String, Failure> {
        Ok(self.load_clone(editor, part)?.unwrap_or_default())
    }

    /// `part`'s text for a package-wide scan: a part the package does not hold, or holds in a state
    /// it cannot read back safely, is skipped and noted by [`Editor::read_skippable`], while a
    /// work-budget refusal still stops the call.
    pub(super) fn scan_text(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<Option<String>, Failure> {
        if let Some(text) = self.current.get(part) {
            return Ok(Some(text.clone()));
        }
        let Some(text) = editor.read_skippable(part)? else {
            return Ok(None);
        };
        self.remember(part, text.clone());
        Ok(Some(text))
    }

    /// Put `text` read from the editor for `part` into the working set, already charged.
    pub(super) fn remember(&mut self, part: &str, text: String) {
        remember_part(
            &mut self.originals,
            &mut self.current,
            &mut self.fresh,
            part,
            text,
        );
    }

    /// The part's text if it is loaded.
    pub(super) fn current(&self, part: &str) -> Option<&str> {
        self.current.get(part).map(String::as_str)
    }

    /// Put a newly created part into the working set.
    pub(super) fn create(&mut self, editor: &mut Editor, part: &str, text: String) {
        self.refresh_address(editor, &text);
        self.originals.entry(part.to_string()).or_insert(None);
        self.current.insert(part.to_string(), text);
    }

    /// Whether `part` is held by the working set.
    pub(super) fn holds(&self, part: &str) -> bool {
        self.current.contains_key(part)
    }

    /// A part's relationships, read once per call and charged once. A malformed relationship list
    /// is noted and skipped, so a reader gets none; an edit that must write one refuses instead.
    pub(super) fn relationship_list(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<Vec<Relationship>, Failure> {
        Ok(self.relationship_cache(editor, part)?.list.clone())
    }

    /// `part`'s relationship cache, reading its `.rels` part once per call through the working set
    /// when it already holds it.
    fn relationship_cache(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<&mut RelationshipCache, Failure> {
        let Self {
            originals,
            current,
            relationships,
            fresh,
            ..
        } = self;
        match relationships.entry(part.to_string()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let rels_part = crate::support::rels_part_for(part);
                let cached = current.get(&rels_part).cloned();
                let text = if let Some(text) = cached {
                    RelationshipText::Readable(text)
                } else if editor.holds(&rels_part) {
                    match editor.read_skippable(&rels_part)? {
                        Some(text) => {
                            remember_part(originals, current, fresh, &rels_part, text.clone());
                            RelationshipText::Readable(text)
                        }
                        None => RelationshipText::Unreadable,
                    }
                } else {
                    RelationshipText::Missing
                };
                let list = match &text {
                    RelationshipText::Readable(text) => opc::relationships(text),
                    RelationshipText::Missing | RelationshipText::Unreadable => Vec::new(),
                };
                Ok(entry.insert(RelationshipCache { list, text }))
            }
        }
    }

    /// Record a part written through the editor directly, so the working set answers the bytes the
    /// package now has and the commit does not write it again.
    fn record_direct_write(&mut self, part: &str, text: &str) {
        self.originals
            .insert(part.to_string(), Some(text.to_string()));
        self.current.insert(part.to_string(), text.to_string());
    }

    /// Edit a part through the working set: a part it already holds is not read or charged again,
    /// and a part it cannot read is noted and skipped.
    pub(super) fn edit_part(
        &mut self,
        editor: &mut Editor,
        part: &str,
        change: impl FnOnce(&str) -> Result<String, Failure>,
    ) -> Result<(), Failure> {
        let edited = self.scan_text(editor, part).and_then(|text| {
            let Some(text) = text else {
                return Ok(None);
            };
            let written = change(&text)?;
            Ok(Some((text, written)))
        });
        let (text, written) = match edited {
            Ok(Some(pair)) => pair,
            Ok(None) => return Ok(()),
            Err(failure) => {
                self.drain_address_notes(editor);
                return Err(failure);
            }
        };
        if written == text {
            return Ok(());
        }
        editor.rewrite(part, &text, &written);
        self.record_direct_write(part, &written);
        self.refresh_address(editor, &written);
        Ok(())
    }

    /// Remove `part` from the package and forget it from the working set, including a
    /// relationships cache entry keyed by it or by the part its own `.rels` file belongs to.
    pub(super) fn remove(&mut self, editor: &mut Editor, part: &str) {
        editor.remove(part);
        self.forget(part);
    }

    fn forget(&mut self, part: &str) {
        self.current.remove(part);
        self.originals.remove(part);
        self.fresh.remove(part);
        self.relationships.remove(part);
        if let Some(owner) = crate::support::rels_owner(part) {
            self.relationships.remove(&owner);
        }
    }

    /// A part's relationships, `(id, kind, resolved target)`, read once per call and charged once.
    pub(super) fn relationship_entries(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<Vec<RelationshipEntry>, Failure> {
        let base = crate::support::part_directory(part);
        Ok(self
            .relationship_list(editor, part)?
            .into_iter()
            .map(|rel| {
                (
                    rel.id,
                    rel.kind,
                    crate::support::resolve_part(base, &rel.target),
                )
            })
            .collect())
    }

    /// A part's relationships by id, each target resolved against the part's own directory.
    pub(super) fn relationship_map(
        &mut self,
        editor: &mut Editor,
        part: &str,
    ) -> Result<HashMap<String, String>, Failure> {
        Ok(self
            .relationship_entries(editor, part)?
            .into_iter()
            .map(|(id, _, target)| (id, target))
            .collect())
    }

    /// Add a relationship to `part` from the cached relationship list, keeping the cache and the
    /// session's document relationships in step without re-reading the part.
    pub(super) fn add_relationship(
        &mut self,
        editor: &mut Editor,
        part: &str,
        rel_type: &str,
        target: &str,
    ) -> Result<Relationship, Failure> {
        let rels_part = crate::support::rels_part_for(part);
        // A missing relationship part is created from the holder's existing ids, loaded through the
        // working set before the cache is borrowed.
        let missing = !self.holds(&rels_part) && !editor.holds(&rels_part);
        let holder = if missing {
            self.load_clone(editor, part)?.unwrap_or_default()
        } else {
            String::new()
        };
        let (relationship, written) = {
            let cache = self.relationship_cache(editor, part)?;
            match &cache.text {
                RelationshipText::Readable(rels) => {
                    let (updated, relationship) =
                        opc::with_added_relationship(part, rels, rel_type, target)?;
                    editor.rewrite(&rels_part, rels, &updated);
                    cache.text = RelationshipText::Readable(updated.clone());
                    cache.list.push(relationship.clone());
                    (relationship, updated)
                }
                RelationshipText::Unreadable => {
                    return Err(super::super::package::unreadable_failure(&rels_part));
                }
                RelationshipText::Missing => {
                    let (content, relationship) =
                        opc::fresh_relationship_part(&holder, part, rel_type, target);
                    editor.add(&rels_part, content.clone())?;
                    cache.text = RelationshipText::Readable(content.clone());
                    cache.list.push(relationship.clone());
                    (relationship, content)
                }
            }
        };
        self.record_direct_write(&rels_part, &written);
        if part == DOCX_DOCUMENT {
            self.refresh_address_relationships(editor)?;
        }
        Ok(relationship)
    }

    /// Remove every relationship of `part` that `matches` selects, through the cached relationship
    /// list, keeping the cache and the session's document relationships in step without re-reading
    /// the part.
    pub(super) fn remove_relationships(
        &mut self,
        editor: &mut Editor,
        part: &str,
        matches: impl Fn(&Relationship) -> bool,
    ) -> Result<(), Failure> {
        let rels_part = crate::support::rels_part_for(part);
        let mut written = None;
        {
            let cache = self.relationship_cache(editor, part)?;
            match &cache.text {
                RelationshipText::Readable(rels) => {
                    let updated = opc::without_relationships(rels, &matches);
                    editor.rewrite(&rels_part, rels, &updated);
                    cache.text = RelationshipText::Readable(updated.clone());
                    cache.list.retain(|relationship| !matches(relationship));
                    written = Some(updated);
                }
                RelationshipText::Unreadable => {
                    return Err(super::super::package::unreadable_failure(&rels_part));
                }
                RelationshipText::Missing => {}
            }
        }
        if let Some(text) = written {
            self.record_direct_write(&rels_part, &text);
        }
        if part == DOCX_DOCUMENT {
            self.refresh_address_relationships(editor)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn session_is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Keep the addressing session in step after `text` changed, delivering its notes and dropping
    /// it when it cannot follow the part.
    fn refresh_address(&mut self, editor: &mut Editor, text: &str) {
        if refresh_address_part(&mut self.session, text) {
            self.drain_address_notes(editor);
        } else {
            self.clear_address(editor);
        }
    }

    /// Refresh the ids a notes part defines after the part changed, keeping the session's
    /// package-wide state.
    pub(super) fn refresh_address_definitions(&mut self, kind: NoteKind, xml: &str) {
        if let Some(session) = self.session.as_mut() {
            session.addresses.refresh_definitions(kind, xml.as_bytes());
        }
    }

    /// Refresh the comment reply parents after the extended comments part changed.
    pub(super) fn refresh_address_comment_parents(
        &mut self,
        editor: &mut Editor,
        xml: Option<&str>,
    ) {
        if let Some(session) = self.session.as_mut() {
            session
                .addresses
                .refresh_comment_parents(xml.map(str::as_bytes));
        }
        self.drain_address_notes(editor);
    }

    /// Refresh the session's document relationships after one was added or removed.
    fn refresh_address_relationships(&mut self, editor: &mut Editor) -> Result<(), Failure> {
        if self.session.is_none() {
            return Ok(());
        }
        let rels = self.relationship_list(editor, DOCX_DOCUMENT)?;
        if let Some(session) = self.session.as_mut() {
            session.addresses.refresh_relationships(&rels);
        }
        Ok(())
    }

    /// Open the reading walk's addressing session when the call holds none.
    pub(super) fn ensure_session(&mut self, editor: &mut Editor) -> Result<(), Failure> {
        if self.session.is_none() {
            let mut session = super::revisions::Session::open(editor, self)?;
            for note in session.addresses.take_notes() {
                editor.note(note, false);
            }
            self.session = Some(session);
        }
        Ok(())
    }

    /// Take the addressing session out for a walk over parts it does not own, reset for the walk.
    pub(super) fn take_session(
        &mut self,
        editor: &mut Editor,
    ) -> Result<super::revisions::Session, Failure> {
        self.ensure_session(editor)?;
        let mut session = self.session.take().expect("a session was just ensured");
        for note in session.addresses.take_notes() {
            editor.note(note, false);
        }
        session.addresses.reset();
        Ok(session)
    }

    /// Deliver the notes the addressing session raised about parts it could not read.
    fn drain_address_notes(&mut self, editor: &mut Editor) {
        let notes = self
            .session
            .as_mut()
            .map_or_else(Vec::new, |session| session.addresses.take_notes());
        for note in notes {
            editor.note(note, false);
        }
    }

    /// Drop the addressing session after delivering its notes.
    fn clear_address(&mut self, editor: &mut Editor) {
        self.drain_address_notes(editor);
        self.session = None;
    }

    /// Put the addressing session back after a walk.
    pub(super) fn put_session(&mut self, session: super::revisions::Session) {
        self.session = Some(session);
    }

    /// Write every changed part back through the editor, and keep the working set as the base for
    /// the next edit.
    pub(super) fn commit(&mut self, editor: &mut Editor) -> Result<(), Failure> {
        let mut changed: Vec<String> = Vec::new();
        for (part, text) in &self.current {
            match self.originals.get(part) {
                Some(Some(before)) => {
                    if before != text {
                        editor.rewrite(part, before, text);
                        changed.push(part.clone());
                    }
                }
                Some(None) => {
                    editor.add(part, text.clone())?;
                    changed.push(part.clone());
                }
                None => {}
            }
        }
        for part in &changed {
            if let Some(text) = self.current.get(part).cloned() {
                self.refresh_address(editor, &text);
            }
        }
        for (part, text) in &self.current {
            self.originals.insert(part.clone(), Some(text.clone()));
        }
        self.fresh.clear();
        Ok(())
    }

    /// Bring the working set back in step after an operation wrote parts through the editor
    /// directly, keeping the parts it already read charged and the addressing session when the
    /// parts it preloaded still stand.
    pub(super) fn sync_direct_writes(&mut self, editor: &mut Editor) {
        let parts: Vec<String> = self.current.keys().cloned().collect();
        let mut dropped = false;
        for part in parts {
            let Some(bytes) = editor.peek_bytes(&part) else {
                self.forget(&part);
                dropped = true;
                continue;
            };
            let text = String::from_utf8_lossy(bytes);
            if self
                .current
                .get(&part)
                .is_some_and(|current| current != &text)
            {
                let text = text.into_owned();
                self.originals.insert(part.clone(), Some(text.clone()));
                self.current.insert(part.clone(), text.clone());
                if let Some(owner) = crate::support::rels_owner(&part) {
                    self.relationships.remove(&owner);
                }
                self.refresh_address(editor, &text);
            }
        }
        let stale: Vec<String> = self
            .relationships
            .iter()
            .filter(|(owner, cache)| !self.cache_current(editor, owner, cache))
            .map(|(owner, _)| owner.clone())
            .collect();
        dropped |= !stale.is_empty();
        for owner in stale {
            self.relationships.remove(&owner);
        }
        if dropped {
            self.clear_address(editor);
        }
    }

    /// Whether `cache` still matches the editor's own state: its owner is held (the package root
    /// always is) and its `.rels` part is still absent, still the same text, or still unreadable.
    fn cache_current(&self, editor: &Editor, owner: &str, cache: &RelationshipCache) -> bool {
        if !owner.is_empty() && !self.current.contains_key(owner) && !editor.holds(owner) {
            return false;
        }
        let rels_part = crate::support::rels_part_for(owner);
        match &cache.text {
            RelationshipText::Missing => !editor.holds(&rels_part),
            RelationshipText::Readable(text) => {
                editor
                    .peek_bytes(&rels_part)
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    == Some(text.as_str())
            }
            RelationshipText::Unreadable => {
                editor.holds(&rels_part)
                    && (editor.held_failure(&rels_part).is_some()
                        || editor
                            .peek_bytes(&rels_part)
                            .and_then(|bytes| std::str::from_utf8(bytes).ok())
                            .is_none())
            }
        }
    }
}

/// Keep the reading walk's addressing session in step after a part changed to `text`: a note or
/// comment part refreshes the definitions it preloaded, the body and header/footer parts are
/// walked fresh, and a part the session cannot refresh drops it.
fn refresh_address_part(session: &mut Option<super::revisions::Session>, text: &str) -> bool {
    let Some(open) = session.as_mut() else {
        return true;
    };
    let root = xml::root_local(text);
    match super::story_kind_of_root(root.as_deref()) {
        Some(StoryKind::Body | StoryKind::Header | StoryKind::Footer) => true,
        Some(kind @ (StoryKind::Footnote | StoryKind::Endnote | StoryKind::Comment)) => {
            if let Some(note_kind) = kind.note_kind() {
                open.addresses
                    .refresh_definitions(note_kind, text.as_bytes());
            }
            true
        }
        None if root.as_deref() == Some(super::comments::COMMENTS_EXTENDED_ROOT) => {
            open.addresses
                .refresh_comment_parents(Some(text.as_bytes()));
            true
        }
        None => false,
    }
}

/// The story an edit resolved to: its part, the definition it names inside a notes part, and the
/// label a refusal calls it by.
#[derive(Debug)]
pub(super) struct ResolvedStory {
    pub(super) part: String,
    pub(super) scope: Option<(usize, usize)>,
    pub(super) label: String,
}

/// The parts a reading walks for the document's stories, in the reading's own order.
fn story_parts(editor: &mut Editor, working: &mut Working) -> Result<StoryParts, Failure> {
    let body = working.text_or_empty(editor, DOCX_DOCUMENT)?;
    let mut session = working.take_session(editor)?;
    let result = match session.addresses.story_parts(body.as_bytes()) {
        Some(parts) => Ok(parts),
        None => Err(super::revisions::body_failure(&session)),
    };
    working.put_session(session);
    working.drain_address_notes(editor);
    result
}

/// The stories the reading shows, in the reading's own order, with the notes its walk raised about
/// parts it could not read.
fn story_index(editor: &mut Editor, working: &mut Working) -> Result<StoryIndex, Failure> {
    let body = working.text_or_empty(editor, DOCX_DOCUMENT)?;
    let mut session = working.take_session(editor)?;
    let result = {
        let mut archive = EditorArchive::with_working(editor, working);
        let index = session.addresses.story_index(&mut archive, body.as_bytes());
        let finished = archive.finish();
        match (index, finished) {
            (_, Err(failure)) => Err(failure),
            (Some(index), Ok(())) => Ok(index),
            (None, Ok(())) => Err(super::revisions::body_failure(&session)),
        }
    };
    working.put_session(session);
    let index = result?;
    for note in &index.notes {
        editor.note(note.clone(), false);
    }
    Ok(index)
}

/// Resolve a story selector to the part and definition it names, creating an absent story named by
/// its kind alone when `create` is true.
pub(super) fn resolve_story(
    editor: &mut Editor,
    working: &mut Working,
    selector: &StorySelector,
    create: bool,
) -> Result<ResolvedStory, Failure> {
    let marks = &vocabulary().marks;
    if selector.kind == StoryKind::Body {
        if selector.number.is_some_and(|number| number != 1) {
            return Err(Failure::usage(
                marks.get("edit_docx_body_number").to_string(),
            ));
        }
        working.load(editor, DOCX_DOCUMENT)?;
        return Ok(ResolvedStory {
            part: DOCX_DOCUMENT.to_string(),
            scope: None,
            label: selector.kind.label(1),
        });
    }
    if matches!(selector.kind, StoryKind::Header | StoryKind::Footer) {
        let StoryIndex {
            parts,
            headers,
            footers,
            ..
        } = story_index(editor, working)?;
        let shown = if selector.kind == StoryKind::Header {
            headers
        } else {
            footers
        };
        if let Some(number) = selector.number {
            let at = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
            let Some(part) = shown.get(at).cloned() else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_story_missing",
                    &[
                        ("kind", selector.kind.as_str()),
                        ("number", &number.to_string()),
                        ("count", &shown.len().to_string()),
                    ],
                )));
            };
            return Ok(ResolvedStory {
                label: selector.kind.label(number),
                part,
                scope: None,
            });
        }
        if let Some(part) = shown.first().cloned() {
            return Ok(ResolvedStory {
                label: selector.kind.label(1),
                part,
                scope: None,
            });
        }
        let existing = if selector.kind == StoryKind::Header {
            parts.headers
        } else {
            parts.footers
        };
        if let Some(part) = existing
            .into_iter()
            .find(|part| working.holds(part) || editor.holds(part))
        {
            return Ok(ResolvedStory {
                label: selector.kind.label(1),
                part,
                scope: None,
            });
        }
        if !create {
            return Err(Failure::usage(marks.format(
                "edit_docx_story_missing",
                &[
                    ("kind", selector.kind.as_str()),
                    ("number", "1"),
                    ("count", "0"),
                ],
            )));
        }
        let part = create_header_footer(editor, working, selector.kind, &shown)?;
        return Ok(ResolvedStory {
            label: selector.kind.label(1),
            part,
            scope: None,
        });
    }
    resolve_note_story(editor, working, selector, create)
}

/// The next free part name for a header or footer of `kind`.
fn next_header_footer_part(editor: &Editor, kind: StoryKind) -> String {
    let part = if kind == StoryKind::Header {
        DOCX_HEADER_PART
    } else {
        DOCX_FOOTER_PART
    };
    let stem = part
        .strip_suffix(".xml")
        .unwrap_or(part)
        .trim_end_matches(|character: char| character.is_ascii_digit());
    let mut next = 1_u64;
    for name in editor.part_names() {
        if let Some(rest) = name.strip_prefix(stem)
            && let Some(number) = rest.strip_suffix(".xml")
            && let Ok(number) = number.parse::<u64>()
        {
            next = next.max(number.saturating_add(1));
        }
    }
    format!("{stem}{next}.xml")
}

/// Ensure a story part has its relationship from the body and its content type, answering the
/// relationship id and the body's relationships as they were read.
fn attach_story_part(
    editor: &mut Editor,
    working: &mut Working,
    kind: StoryKind,
    part: &str,
    dialect: Dialect,
) -> Result<(String, Vec<RelationshipEntry>), Failure> {
    let rels = working.relationship_entries(editor, DOCX_DOCUMENT)?;
    let rel_type = format!("{}{}", dialect.relationship_ns(), kind.rel_suffix());
    let id = if let Some((id, _, _)) = rels
        .iter()
        .find(|(_, rel_kind, target)| rel_kind.ends_with(kind.rel_suffix()) && target == part)
    {
        id.clone()
    } else {
        working
            .add_relationship(editor, DOCX_DOCUMENT, &rel_type, part)?
            .id
    };
    let content_type = kind
        .content_type()
        .expect("a story part states its content type");
    editor.part_edit(CONTENT_TYPES, |types| {
        opc::with_override(types, part, content_type)
    })?;
    Ok((id, rels))
}

/// Create an absent header or footer story: its part, relationship, content type, and a reference
/// in every section that has none of that kind, replacing a dangling one and adding a section when
/// the body has none.
fn create_header_footer(
    editor: &mut Editor,
    working: &mut Working,
    kind: StoryKind,
    shown: &[String],
) -> Result<String, Failure> {
    editor.require_content_types()?;
    let document = working.text_or_empty(editor, DOCX_DOCUMENT)?;
    if !super::page::has_body(&document) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_docx_story_no_body",
            &[("kind", &kind.with_article())],
        )));
    }
    let dialect = Dialect::of(&document);
    let part = next_header_footer_part(editor, kind);
    let content = empty_story_part(kind, dialect);
    working.create(editor, &part, content);
    let (id, rels) = attach_story_part(editor, working, kind, &part, dialect)?;
    let mut resolvable: HashSet<String> = rels
        .iter()
        .filter(|(_, rel_kind, target)| {
            rel_kind.ends_with(kind.rel_suffix()) && shown.contains(target)
        })
        .map(|(id, _, _)| id.clone())
        .collect();
    resolvable.insert(id.clone());
    // A reference goes in every section that states none of that kind.
    let mut document = document;
    let rel = if let Some(prefix) = super::declared_prefix(&document, dialect.relationship_ns()) {
        prefix
    } else {
        let root = xml::root_local(&document).expect("a document has a root element");
        document = opc::with_namespace(&document, &root, "r", dialect.relationship_ns());
        "r:".to_string()
    };
    let word = super::word_prefix(&document, dialect);
    let (reference, reference_name) = match kind {
        StoryKind::Header => (
            format!("<{word}headerReference {word}type=\"default\" {rel}id=\"{id}\"/>"),
            "headerReference",
        ),
        _ => (
            format!("<{word}footerReference {word}type=\"default\" {rel}id=\"{id}\"/>"),
            "footerReference",
        ),
    };
    let updated = with_section_reference(
        &document,
        &word,
        kind,
        reference_name,
        &reference,
        &resolvable,
    )?;
    if let Some(current) = working.load(editor, DOCX_DOCUMENT)? {
        *current = updated;
    }
    Ok(part)
}

/// `document` with `reference` added to every live section that states no resolvable reference of
/// `reference_name`, and a section added at the body's end when it has none. A self-closing section
/// is expanded first; a dangling reference of the same kind is replaced.
fn with_section_reference(
    document: &str,
    word: &str,
    kind: StoryKind,
    reference_name: &str,
    reference: &str,
    resolvable: &HashSet<String>,
) -> Result<String, Failure> {
    let spans = super::blocks::section_tag_spans(document);
    if spans.is_empty() {
        let section = format!("<{word}sectPr>{reference}</{word}sectPr>");
        return super::page::append_body(document, &section).ok_or_else(|| {
            Failure::usage(
                vocabulary()
                    .marks
                    .format("edit_docx_story_no_body", &[("kind", &kind.with_article())]),
            )
        });
    }
    let mut updated = document.to_string();
    let reference_local = xml::local_of(reference_name);
    for (start, end) in spans.into_iter().rev() {
        let section = &updated[start..end];
        let Some(parts) = xml::element_parts_local(section, "sectPr") else {
            continue;
        };
        let children = xml::any_element_spans(&parts.body);
        let stated = children.iter().any(|(child_start, child_end, child)| {
            xml::local_of(child) == reference_local
                && xml::local_attribute_value(&parts.body[*child_start..*child_end], "id")
                    .is_some_and(|id| resolvable.contains(id))
        });
        if stated {
            continue;
        }
        let mut body = parts.body;
        for (child_start, child_end, child) in children.into_iter().rev() {
            if xml::local_of(&child) == reference_local {
                body.replace_range(child_start..child_end, "");
            }
        }
        let body =
            xml::insert_ordered_child(&body, reference_local, reference, super::page::SECTPR_ORDER);
        let close = format!("</{}sectPr>", xml::tag_prefix(&parts.open));
        updated.replace_range(start..end, &format!("{}{body}{close}", parts.open));
    }
    Ok(updated)
}

/// The parts a reading visits, in its own order: the body, the headers and footers in section
/// order, then the notes and comments parts.
pub(super) fn reading_order_parts(
    editor: &mut Editor,
    working: &mut Working,
) -> Result<Vec<String>, Failure> {
    let parts = story_parts(editor, working)?;
    let mut ordered = vec![DOCX_DOCUMENT.to_string()];
    ordered.extend(parts.headers);
    ordered.extend(parts.footers);
    for part in [parts.footnotes, parts.endnotes, parts.comments] {
        if working.holds(&part) || editor.holds(&part) {
            ordered.push(part);
        }
    }
    Ok(ordered)
}

fn resolve_note_story(
    editor: &mut Editor,
    working: &mut Working,
    selector: &StorySelector,
    create: bool,
) -> Result<ResolvedStory, Failure> {
    let marks = &vocabulary().marks;
    let kind = selector.kind;
    let StoryIndex {
        parts,
        footnotes,
        endnotes,
        comments,
        ..
    } = story_index(editor, working)?;
    let definitions = match kind {
        StoryKind::Footnote => footnotes,
        StoryKind::Endnote => endnotes,
        _ => comments,
    };
    if let Some(number) = selector.number {
        let at = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
        let Some((part, span)) = definitions.get(at).cloned() else {
            return Err(Failure::usage(marks.format(
                "edit_docx_story_missing",
                &[
                    ("kind", kind.as_str()),
                    ("number", &number.to_string()),
                    ("count", &definitions.len().to_string()),
                ],
            )));
        };
        return Ok(ResolvedStory {
            part,
            scope: Some(span),
            label: kind.label(number),
        });
    }
    if let Some((part, span)) = definitions.first().cloned() {
        return Ok(ResolvedStory {
            part,
            scope: Some(span),
            label: kind.label(1),
        });
    }
    // An absent story named by its kind alone is created; an existing part without a shown
    // definition is still that story.
    let part = match kind {
        StoryKind::Footnote => parts.footnotes,
        StoryKind::Endnote => parts.endnotes,
        _ => parts.comments,
    };
    if create {
        let scope = Some(create_note_definition(editor, working, kind, &part)?);
        return Ok(ResolvedStory {
            part,
            scope,
            label: kind.label(1),
        });
    }
    if working.holds(&part) || editor.holds(&part) {
        return Ok(ResolvedStory {
            part,
            scope: None,
            label: kind.label(1),
        });
    }
    Err(Failure::usage(marks.format(
        "edit_docx_story_missing",
        &[("kind", kind.as_str()), ("number", "1"), ("count", "0")],
    )))
}

/// A fresh story part: a header, footer or comments part is empty, and a notes part carries the
/// two separator definitions Word expects.
fn empty_story_part(kind: StoryKind, dialect: Dialect) -> String {
    let root = kind
        .root_tag()
        .expect("a note or comment story names its root element");
    let head = format!(
        "<w:{root} xmlns:w=\"{}\" xmlns:r=\"{}\">",
        dialect.word_ns(),
        dialect.relationship_ns()
    );
    let (Some(tag), Some(reference)) = (kind.definition_tag(), kind.reference_mark()) else {
        return format!("{head}</w:{root}>");
    };
    let style = if kind == StoryKind::Footnote {
        "FootnoteReference"
    } else {
        "EndnoteReference"
    };
    let separator = |kind: &str, id: &str, mark: &str| {
        format!(
            "<w:{tag} w:type=\"{kind}\" w:id=\"{id}\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:rPr><w:rStyle w:val=\"{style}\"/></w:rPr><w:{reference}/></w:r><w:r><w:{mark}/></w:r></w:p></w:{tag}>"
        )
    };
    format!(
        "{head}{}{}</w:{root}>",
        separator("separator", "-1", "separator"),
        separator("continuationSeparator", "0", "continuationSeparator")
    )
}

/// Create a notes part or one definition in it, answering the definition's span.
fn create_note_definition(
    editor: &mut Editor,
    working: &mut Working,
    kind: StoryKind,
    part: &str,
) -> Result<(usize, usize), Failure> {
    editor.require_content_types()?;
    let document = working.text_or_empty(editor, DOCX_DOCUMENT)?;
    if !super::page::has_body(&document) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_docx_story_no_body",
            &[("kind", &kind.with_article())],
        )));
    }
    let dialect = Dialect::of(&document);
    let mut text = if let Some(text) = working.load_clone(editor, part)? {
        xml::paired_root(&text).unwrap_or(text)
    } else {
        let content = empty_story_part(kind, dialect);
        working.create(editor, part, content.clone());
        content
    };
    let tag = kind
        .definition_tag()
        .expect("a note or comment story names its definition element");
    let root_tag = kind
        .root_tag()
        .expect("a note or comment story names its root element");
    if !super::word_root_is(&text, root_tag) {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_story_root", &[("name", root_tag)]),
        ));
    }
    let part_dialect = Dialect::of(&text);
    if super::declared_prefix(&text, part_dialect.word_ns()).is_none() {
        let root_local = xml::root_local(&text).expect("a story part has a root element");
        text = opc::with_namespace(&text, &root_local, "w", part_dialect.word_ns());
    }
    let prefix = super::word_prefix(&text, part_dialect);
    let next_id = next_definition_id(&text, tag);
    let definition = match kind {
        StoryKind::Comment => {
            format!(
                "<{prefix}comment {prefix}id=\"{next_id}\" {prefix}author=\"\"></{prefix}comment>"
            )
        }
        _ => format!("<{prefix}{tag} {prefix}id=\"{next_id}\"></{prefix}{tag}>"),
    };
    let root = xml::root_element(&text).ok_or_else(|| {
        Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_story_root", &[("name", root_tag)]),
        )
    })?;
    let at = root.edges.close.ok_or_else(|| {
        Failure::usage(vocabulary().marks.format(
            "edit_element_unclosed",
            &[("what", "the notes part"), ("name", root.name)],
        ))
    })?;
    let mut updated = String::with_capacity(text.len() + definition.len());
    updated.push_str(&text[..at]);
    let start = updated.len();
    updated.push_str(&definition);
    let end = updated.len();
    updated.push_str(&text[at..]);
    attach_story_part(editor, working, kind, part, dialect)?;
    if let Some(current) = working.load(editor, part)? {
        *current = updated;
    }
    Ok((start, end))
}

/// The next free id a definition of `tag` in `text` allows.
fn next_definition_id(text: &str, tag: &str) -> u64 {
    let mut max: Option<i64> = None;
    for found in xml::local_tag_pattern(tag).find_iter(text) {
        let tag_text = found.as_str();
        if tag_text.starts_with("</") {
            continue;
        }
        if let Some(id) = xml::local_attribute_value(tag_text, "id")
            && let Ok(id) = id.trim().parse::<i64>()
        {
            max = Some(max.map_or(id, |current| current.max(id)));
        }
    }
    match max {
        Some(max) if max >= 0 => u64::try_from(max).unwrap_or(0).saturating_add(1),
        Some(_) => 1,
        None => 0,
    }
}

// ── tables and cells ────────────────────────────────────────────────────────────────────────────

/// How a cell continues a merge: it starts one, continues one, or is unmerged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MergeState {
    None,
    Restart,
    Continue,
}

/// One cell of a table, with the geometry the reading places it by.
#[derive(Clone, Debug)]
pub(super) struct CellRef {
    /// The cell's own span in the part.
    pub(super) span: (usize, usize),
    /// One-based row and first column it occupies.
    pub(super) row: u64,
    pub(super) column: u64,
    /// How many columns it covers.
    pub(super) width: u64,
    /// The origin cell's (row, column): its own place, or the cell that starts the merge it
    /// continues.
    pub(super) origin: (u64, u64),
    /// The cell's own vertical merge state.
    pub(super) v_merge: MergeState,
    /// Whether the cell states a continuation that matches no merge start.
    pub(super) unresolved_merge: bool,
}

/// One row of a table.
#[derive(Clone, Debug)]
pub(super) struct RowRef {
    pub(super) span: (usize, usize),
    pub(super) cells: Vec<CellRef>,
}

/// One table of a part: its number in the reading's package-wide numbering, its span and its rows.
#[derive(Clone, Debug)]
pub(super) struct TableRef {
    pub(super) number: u64,
    pub(super) part: String,
    pub(super) prefix: String,
    pub(super) span: (usize, usize),
    pub(super) rows: Vec<RowRef>,
}

/// A cell resolved from a selector: the table it belongs to and the origin cell it addresses.
pub(super) struct ResolvedCell {
    pub(super) table: TableRef,
    pub(super) cell: CellRef,
}

impl TableRef {
    /// The origin cell at `row`/`column`, or `None` when the table has no such cell.
    pub(super) fn cell(&self, row: u64, column: u64) -> Option<&CellRef> {
        let covering = self
            .rows
            .iter()
            .flat_map(|row| row.cells.iter())
            .find(|cell| {
                cell.row == row
                    && column >= cell.column
                    && column < cell.column.saturating_add(cell.width)
            })?;
        if covering.origin == (covering.row, covering.column) {
            return Some(covering);
        }
        Some(
            self.rows
                .iter()
                .flat_map(|row| row.cells.iter())
                .find(|cell| (cell.row, cell.column) == covering.origin)
                .unwrap_or(covering),
        )
    }
}

/// Every non-empty table of a part, numbered by opening order, with its geometry, leaving out the
/// branches of `mc:AlternateContent` the reading does not select.
#[cfg(test)]
pub(super) fn part_tables(
    part: &str,
    xml_text: &str,
    excluded: &[(usize, usize)],
) -> Vec<TableRef> {
    let definitions = super::story_kind_of_root(xml::root_local(xml_text).as_deref())
        .and_then(StoryKind::note_kind)
        .map(|kind| crate::reading::ooxml::kept_definition_spans(xml_text, kind));
    part_tables_with(part, xml_text, excluded, definitions.as_deref())
}

/// [`part_tables`] with the kept definitions a walk of the part already answered.
fn part_tables_with(
    part: &str,
    xml_text: &str,
    excluded: &[(usize, usize)],
    kept_definitions: Option<&[(usize, usize)]>,
) -> Vec<TableRef> {
    let mut spans: Vec<(usize, usize)> =
        text::complete_spans(&text::tag_spans(xml_text, &xml::local_tag_pattern("tbl")))
            .filter(|span| {
                !excluded
                    .iter()
                    .any(|(from, to)| *from <= span.start && span.end <= *to)
                    && kept_definitions.is_none_or(|definitions| {
                        definitions
                            .iter()
                            .any(|(from, to)| *from <= span.start && span.end <= *to)
                    })
            })
            .map(|span| (span.start, span.end))
            .collect();
    spans.sort_unstable();
    let mut out = Vec::new();
    let prefix = super::word_prefix(xml_text, Dialect::of(xml_text));
    for (start, end) in spans {
        let rows = table_rows(xml_text, start, end);
        if rows.is_empty() {
            continue;
        }
        let number = u64::try_from(out.len()).unwrap_or(0).saturating_add(1);
        out.push(TableRef {
            number,
            part: part.to_string(),
            prefix: prefix.clone(),
            span: (start, end),
            rows,
        });
    }
    out
}

/// The direct rows of the table occupying `[start, end)`, with their cells' geometry.
#[expect(
    clippy::too_many_lines,
    reason = "one scan places every row's cells and merge state"
)]
fn table_rows(xml_text: &str, start: usize, end: usize) -> Vec<RowRef> {
    let body = &xml_text[start..end];
    let nested: Vec<(usize, usize)> =
        text::complete_spans(&text::tag_spans(body, &xml::local_tag_pattern("tbl")))
            .filter(|span| span.depth > 1)
            .map(|span| (span.start, span.end))
            .collect();
    let in_nested = |at: usize| {
        nested
            .iter()
            .any(|(nested_start, nested_end)| *nested_start <= at && at < *nested_end)
    };
    let row_spans: Vec<(usize, usize)> = text::tag_spans(body, &xml::local_tag_pattern("tr"))
        .into_iter()
        .filter(|span| !in_nested(span.start))
        .map(|span| (span.start, span.end))
        .collect();
    let mut rows = Vec::new();
    let mut previous_merges: Vec<(u64, u64, u64)> = Vec::new();
    for (row_index, (row_start, row_end)) in row_spans.into_iter().enumerate() {
        let row_number = u64::try_from(row_index).unwrap_or(0).saturating_add(1);
        let row_xml = &body[row_start..row_end];
        let row_nested: Vec<(usize, usize)> =
            text::complete_spans(&text::tag_spans(row_xml, &xml::local_tag_pattern("tbl")))
                .map(|span| (span.start, span.end))
                .collect();
        let cell_in_nested = |at: usize| {
            row_nested
                .iter()
                .any(|(nested_start, nested_end)| *nested_start <= at && at < *nested_end)
        };
        let cell_spans: Vec<(usize, usize)> =
            text::tag_spans(row_xml, &xml::local_tag_pattern("tc"))
                .into_iter()
                .filter(|span| !cell_in_nested(span.start))
                .map(|span| (span.start, span.end))
                .collect();
        let max = u64::try_from(vocabulary().limits.docx_table_columns_max).unwrap_or(u64::MAX);
        let mut column = 1_u64
            .saturating_add(row_grid_before(row_xml).min(max.saturating_sub(1)))
            .min(max);
        let mut cells = Vec::new();
        let mut next_merges: Vec<(u64, u64, u64)> = Vec::new();
        let mut hmerge_origin: Option<u64> = None;
        for (cell_start, cell_end) in cell_spans {
            let cell_xml = &row_xml[cell_start..cell_end];
            let properties = cell_properties(cell_xml);
            column = column.min(max);
            let width = properties
                .grid_span
                .max(1)
                .min(max.saturating_add(1).saturating_sub(column));
            let mut origin = (row_number, column);
            let mut unresolved_merge = false;
            match properties.v_merge {
                MergeState::Restart => {
                    next_merges.push((row_number, column, width));
                }
                MergeState::Continue => {
                    if let Some((origin_row, origin_column, _)) = previous_merges
                        .iter()
                        .find(|(_, merge_column, merge_width)| {
                            *merge_column == column && *merge_width == width
                        })
                        .copied()
                    {
                        origin = (origin_row, origin_column);
                        next_merges.push((origin_row, origin_column, width));
                    } else {
                        unresolved_merge = true;
                    }
                }
                MergeState::None => match properties.h_merge {
                    MergeState::Restart => hmerge_origin = Some(column),
                    MergeState::Continue => {
                        if let Some(origin_column) = hmerge_origin {
                            origin = (row_number, origin_column);
                        } else {
                            unresolved_merge = true;
                        }
                    }
                    MergeState::None => {}
                },
            }
            cells.push(CellRef {
                span: (
                    start.saturating_add(row_start).saturating_add(cell_start),
                    start.saturating_add(row_start).saturating_add(cell_end),
                ),
                row: row_number,
                column,
                width,
                origin,
                v_merge: properties.v_merge,
                unresolved_merge,
            });
            column = column.saturating_add(width).min(max);
        }
        previous_merges = next_merges;
        rows.push(RowRef {
            span: (
                start.saturating_add(row_start),
                start.saturating_add(row_end),
            ),
            cells,
        });
    }
    rows
}

/// How many leading grid columns a row omits.
pub(super) fn row_grid_before(row_xml: &str) -> u64 {
    row_grid_value(row_xml, "gridBefore")
}

/// How many trailing grid columns a row omits.
pub(super) fn row_grid_after(row_xml: &str) -> u64 {
    row_grid_value(row_xml, "gridAfter")
}

fn row_grid_value(row_xml: &str, name: &str) -> u64 {
    let max = u64::try_from(vocabulary().limits.docx_table_columns_max).unwrap_or(u64::MAX);
    let Some(row) = xml::element_parts_local(row_xml, "tr") else {
        return 0;
    };
    let Some(properties) = xml::direct_child(&row.body, "trPr") else {
        return 0;
    };
    let Some(properties) = xml::element_parts_local(&properties.text, "trPr") else {
        return 0;
    };
    xml::direct_child(&properties.body, name)
        .and_then(|found| xml::local_attribute_value(&found.text, "val").map(str::to_string))
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0)
        .min(max)
}

struct CellProperties {
    grid_span: u64,
    v_merge: MergeState,
    h_merge: MergeState,
}

fn cell_properties(cell_xml: &str) -> CellProperties {
    let mut properties = CellProperties {
        grid_span: 1,
        v_merge: MergeState::None,
        h_merge: MergeState::None,
    };
    let Some(cell) = xml::element_parts_local(cell_xml, "tc") else {
        return properties;
    };
    let Some(found) = xml::direct_child(&cell.body, "tcPr") else {
        return properties;
    };
    let Some(pr) = xml::element_parts_local(&found.text, "tcPr") else {
        return properties;
    };
    let body = &pr.body;
    if let Some(span) = xml::direct_child(body, "gridSpan") {
        let max = u64::try_from(vocabulary().limits.docx_table_columns_max).unwrap_or(u64::MAX);
        properties.grid_span = xml::local_attribute_value(&span.text, "val")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(1)
            .clamp(1, max);
    }
    if let Some(merge) = xml::direct_child(body, "vMerge") {
        properties.v_merge = merge_state(&merge.text);
    }
    if let Some(merge) = xml::direct_child(body, "hMerge") {
        properties.h_merge = merge_state(&merge.text);
    }
    properties
}

fn merge_state(element: &str) -> MergeState {
    match xml::local_attribute_value(element, "val") {
        Some("restart") => MergeState::Restart,
        _ => MergeState::Continue,
    }
}

/// Every non-empty table of the package, numbered in the reading's order: the body, the headers and
/// footers in section order, then the notes and comments parts.
pub(super) fn all_tables(
    editor: &mut Editor,
    working: &mut Working,
) -> Result<Vec<TableRef>, Failure> {
    let parts = reading_order_parts(editor, working)?;
    let mut seen = HashSet::new();
    let mut loaded = Vec::new();
    for part in parts {
        if !seen.insert(part.clone()) {
            continue;
        }
        if let Some(text) = working.scan_text(editor, &part)? {
            loaded.push((part, text));
        }
    }
    let mut out = Vec::new();
    let mut number = 1_u64;
    for (part, text) in loaded {
        let branches = alternate_branches(editor, working, &part, &text)?;
        for mut table in part_tables_with(
            &part,
            &text,
            &branches.unselected,
            branches.definitions.as_deref(),
        ) {
            table.number = number;
            number = number.saturating_add(1);
            out.push(table);
        }
    }
    Ok(out)
}

/// The `mc:AlternateContent` branch spans the reading does not use in `part`, through the one
/// addressing session the call keeps.
pub(super) fn alternate_branches(
    editor: &mut Editor,
    working: &mut Working,
    part: &str,
    text: &str,
) -> Result<AlternateBranches, Failure> {
    let Some(kind) = address_part(xml::root_local(text).as_deref()) else {
        return Ok(AlternateBranches {
            unselected: Vec::new(),
            discarded: Vec::new(),
            pictures: Vec::new(),
            definitions: None,
            notes: Vec::new(),
        });
    };
    let mut session = working.take_session(editor)?;
    let mut branches = {
        let mut archive = EditorArchive::with_working(editor, working);
        let branches =
            session
                .addresses
                .alternate_branches(&mut archive, part, text.as_bytes(), kind);
        archive.finish()?;
        branches
    };
    working.put_session(session);
    for note in std::mem::take(&mut branches.notes) {
        editor.note(note, false);
    }
    Ok(branches)
}

fn address_part(root: Option<&str>) -> Option<AddressPart> {
    match super::story_kind_of_root(root)? {
        StoryKind::Body => Some(AddressPart::Body),
        StoryKind::Header | StoryKind::Footer => Some(AddressPart::HeaderFooter),
        kind => kind.note_kind().map(AddressPart::Definitions),
    }
}

/// The table numbered `number` in the reading's package-wide numbering, or the refusal naming the
/// tables the package has.
pub(super) fn table_by_number(
    editor: &mut Editor,
    working: &mut Working,
    number: u64,
) -> Result<TableRef, Failure> {
    let tables = all_tables(editor, working)?;
    let count = tables.len();
    tables
        .into_iter()
        .find(|table| table.number == number)
        .ok_or_else(|| {
            Failure::usage(vocabulary().marks.format(
                "edit_docx_table_missing",
                &[
                    ("number", &number.to_string()),
                    ("count", &count.to_string()),
                    ("s", crate::support::plural(count)),
                ],
            ))
        })
}

/// Resolve a cell selector to the origin cell it names.
pub(super) fn resolve_cell(
    editor: &mut Editor,
    working: &mut Working,
    selector: &CellSelector,
) -> Result<ResolvedCell, Failure> {
    let table = table_by_number(editor, working, selector.table)?;
    let Some(cell) = table.cell(selector.row, selector.column).cloned() else {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_docx_cell_outside",
            &[
                ("table", &selector.table.to_string()),
                ("row", &selector.row.to_string()),
                ("column", &selector.column.to_string()),
            ],
        )));
    };
    Ok(ResolvedCell { table, cell })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::ooxml::AddressSession;
    use crate::testing::{edited_package, opened_docx, opened_edit_docx};
    use serde_json::json;

    /// A docx whose document relationships are malformed, with the relationship list read once.
    fn unreadable_relationships() -> (tempfile::TempDir, Editor, Working, u64) {
        let bytes = edited_package(&crate::test_support::build::docx_edit(), |parts| {
            let rels = parts
                .iter_mut()
                .find(|(name, _)| name == "word/_rels/document.xml.rels")
                .expect("document relationships");
            rels.1 = b"<not xml".to_vec();
        });
        let (mut editor, directory) = opened_docx(bytes);
        let mut working = Working::default();
        let _ = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the unreadable relationship list is skipped");
        let charged = editor.work();
        (directory, editor, working, charged)
    }

    #[test]
    fn story_kinds_name_their_root_elements() {
        let expected = |kind: StoryKind| match kind {
            StoryKind::Body => None,
            StoryKind::Header => Some("hdr"),
            StoryKind::Footer => Some("ftr"),
            StoryKind::Footnote => Some("footnotes"),
            StoryKind::Endnote => Some("endnotes"),
            StoryKind::Comment => Some("comments"),
        };
        for rule in crate::vocabulary::story_kinds() {
            let kind = StoryKind::parse(rule.word.as_str()).expect("a vocabulary story kind");
            assert_eq!(kind.as_str(), rule.word.as_str());
            assert_eq!(kind.root_tag(), expected(kind));
            if let Some(root) = expected(kind) {
                let part = empty_story_part(kind, Dialect::Transitional);
                assert_eq!(xml::root_local(&part).as_deref(), Some(root));
            }
        }
    }

    #[test]
    fn the_selectors_default_to_the_body_all_and_no_cell() {
        let target = Target::parse(&json!({ "op": "replace_text" })).expect("defaults");
        assert_eq!(target.story.kind, StoryKind::Body);
        assert_eq!(target.story.number, None);
        assert!(target.cell.is_none());
        assert_eq!(target.occurrence, Occurrence::All);
        assert!(!target.named_story && !target.named_cell && !target.named_occurrence);
    }

    #[test]
    fn a_story_selector_names_its_kind_and_number() {
        let target = Target::parse(&json!({ "story": { "kind": "header", "number": 2 } }))
            .expect("a numbered header");
        assert_eq!(target.story.kind, StoryKind::Header);
        assert_eq!(target.story.number, Some(2));
        let failure = Target::parse(&json!({ "story": "endnote" }))
            .expect_err("a bare string is not the stated shape");
        assert!(
            failure.reason.contains("story must be an object"),
            "{failure:?}"
        );
        let failure =
            Target::parse(&json!({ "story": { "kind": "sidebar" } })).expect_err("an unknown kind");
        assert!(
            failure.reason.contains("story kind must be one of"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_cell_selector_names_table_row_and_column() {
        let target = Target::parse(&json!({ "cell": { "table": 1, "row": 2, "column": 3 } }))
            .expect("a cell");
        assert_eq!(
            target.cell,
            Some(CellSelector {
                table: 1,
                row: 2,
                column: 3
            })
        );
        let failure = Target::parse(&json!({ "cell": { "table": 1, "row": 0, "column": 1 } }))
            .expect_err("a zero row");
        assert!(
            failure.reason.contains("whole number of at least 1"),
            "{failure:?}"
        );
    }

    #[test]
    fn an_occurrence_is_one_or_all() {
        assert_eq!(
            Target::parse(&json!({ "occurrence": 3 }))
                .expect("one")
                .occurrence,
            Occurrence::One(3)
        );
        assert_eq!(
            Target::parse(&json!({ "occurrence": "all" }))
                .expect("all")
                .occurrence,
            Occurrence::All
        );
        let failure = Target::parse(&json!({ "occurrence": 0 })).expect_err("zero");
        assert!(
            failure.reason.contains("whole number of at least 1"),
            "{failure:?}"
        );
    }

    #[test]
    fn tables_number_in_opening_order_and_skip_empty_ones() {
        let xml = concat!(
            r#"<w:body><w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid></w:tbl>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body>"#,
        );
        let tables = part_tables("word/document.xml", xml, &[]);
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].number, 1);
        assert_eq!(tables[0].rows.len(), 2);
        assert_eq!(tables[0].cell(2, 2).expect("a cell").origin, (2, 2));
    }

    #[test]
    fn a_merged_cell_resolves_to_its_origin() {
        let xml = concat!(
            r#"<w:body><w:tbl><w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr><w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body>"#,
        );
        let tables = part_tables("word/document.xml", xml, &[]);
        let origin = tables[0].cell(2, 1).expect("a continuation cell");
        assert_eq!(origin.origin, (1, 1));
        assert_eq!(origin.row, 1);
    }

    #[test]
    fn a_fresh_notes_part_carries_word_s_separators_and_a_new_definition_does_not_claim_an_author()
    {
        let footnotes = empty_story_part(StoryKind::Footnote, Dialect::Transitional);
        let kinds: Vec<(String, String)> = xml::tag_pattern("w:footnote")
            .find_iter(&footnotes)
            .filter(|found| !found.as_str().starts_with("</"))
            .map(|found| {
                let tag = found.as_str();
                (
                    xml::attribute_value(tag, "w:type")
                        .unwrap_or_default()
                        .to_string(),
                    xml::attribute_value(tag, "w:id")
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect();
        assert_eq!(
            kinds,
            [
                ("separator".to_string(), "-1".to_string()),
                ("continuationSeparator".to_string(), "0".to_string())
            ]
        );
        let comments = empty_story_part(StoryKind::Comment, Dialect::Transitional);
        assert!(
            xml::tag_pattern("w:comment")
                .find_iter(&comments)
                .all(|found| found.as_str().starts_with("</")),
            "{comments}"
        );
    }

    #[test]
    fn a_self_closing_cell_is_an_ordinary_empty_cell() {
        let xml = concat!(
            r#"<w:body><w:tbl><w:tr>"#,
            r#"<w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc/>"#,
            r#"</w:tr></w:tbl></w:body>"#,
        );
        let tables = part_tables("word/document.xml", xml, &[]);
        assert_eq!(tables.len(), 1);
        let row = &tables[0].rows[0];
        assert_eq!(row.cells.len(), 2);
        let empty = &row.cells[1];
        assert_eq!((empty.row, empty.column, empty.width), (1, 2, 1));
        assert_eq!(
            &xml[empty.span.0..empty.span.1],
            "<w:tc/>",
            "the self-closing cell is addressed as itself"
        );
    }

    #[test]
    fn huge_table_geometry_is_clamped_to_the_column_bound() {
        let xml = concat!(
            r#"<w:body><w:tbl>"#,
            r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="4000000000"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:gridBefore w:val="4000000000"/></w:trPr><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl></w:body>"#,
        );
        let max = u64::try_from(vocabulary().limits.docx_table_columns_max).unwrap_or(u64::MAX);
        let tables = part_tables("word/document.xml", xml, &[]);
        assert_eq!(tables[0].rows[0].cells[0].width, max);
        assert_eq!(tables[0].rows[1].cells[0].column, max);
        assert!(tables[0].cell(1, u64::MAX).is_none());
        assert!(tables[0].cell(2, max).is_some());
        assert!(tables[0].cell(2, max.saturating_add(1)).is_none());
    }

    /// Each live section's own `(header r:id, pgSz w)` as the document states them.
    fn section_refs_and_width(xml_text: &str) -> Vec<(Option<String>, Option<String>)> {
        super::super::blocks::section_tag_spans(xml_text)
            .into_iter()
            .map(|(start, end)| {
                let body = xml::element_parts(&xml_text[start..end], "w:sectPr")
                    .map(|parts| parts.body)
                    .unwrap_or_default();
                let reference = xml::direct_child(&body, "w:headerReference").and_then(|found| {
                    xml::attribute_value(&found.text, "r:id").map(str::to_string)
                });
                let width = xml::direct_child(&body, "w:pgSz")
                    .and_then(|found| xml::attribute_value(&found.text, "w:w").map(str::to_string));
                (reference, width)
            })
            .collect()
    }

    #[test]
    fn a_self_closing_section_takes_a_reference() {
        let resolvable = HashSet::from(["rId9".to_string()]);
        let document = r"<w:document><w:body><w:p/><w:sectPr/></w:body></w:document>";
        let out = with_section_reference(
            document,
            "w:",
            StoryKind::Header,
            "w:headerReference",
            r#"<w:headerReference w:type="default" r:id="rId9"/>"#,
            &resolvable,
        )
        .expect("a reference");
        assert_eq!(
            section_refs_and_width(&out),
            [(Some("rId9".to_string()), None)]
        );
        let paired = r#"<w:document><w:body><w:p/><w:sectPr><w:pgSz w:w="100"/></w:sectPr></w:body></w:document>"#;
        let out = with_section_reference(
            paired,
            "w:",
            StoryKind::Header,
            "w:headerReference",
            r#"<w:headerReference w:type="default" r:id="rId9"/>"#,
            &resolvable,
        )
        .expect("a reference");
        assert_eq!(
            section_refs_and_width(&out),
            [(Some("rId9".to_string()), Some("100".to_string()))]
        );
        let dangling = r#"<w:document><w:body><w:p/><w:sectPr><w:headerReference w:type="default" r:id="rIdOld"/></w:sectPr></w:body></w:document>"#;
        let out = with_section_reference(
            dangling,
            "w:",
            StoryKind::Header,
            "w:headerReference",
            r#"<w:headerReference w:type="default" r:id="rId9"/>"#,
            &resolvable,
        )
        .expect("a reference");
        assert_eq!(
            section_refs_and_width(&out),
            [(Some("rId9".to_string()), None)]
        );
        let self_closing_body = r"<w:document><w:body/></w:document>";
        assert!(super::super::page::append_body(self_closing_body, "").is_some());
        let out = with_section_reference(
            self_closing_body,
            "w:",
            StoryKind::Header,
            "w:headerReference",
            r#"<w:headerReference w:type="default" r:id="rId9"/>"#,
            &resolvable,
        )
        .expect("a reference");
        assert_eq!(
            section_refs_and_width(&out),
            [(Some("rId9".to_string()), None)]
        );
        assert!(
            super::super::page::append_body("<w:document><w:body><w:p/></w:document>", "")
                .is_none()
        );
    }

    #[test]
    fn a_header_created_on_a_self_closing_body_is_referenced_and_not_repeated() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let document = format!(
            r#"<w:document xmlns:w="{}" xmlns:r="{}"><w:body/></w:document>"#,
            Dialect::Transitional.word_ns(),
            Dialect::Transitional.relationship_ns()
        );
        working.create(&mut editor, DOCX_DOCUMENT, document);
        let part = create_header_footer(&mut editor, &mut working, StoryKind::Header, &[])
            .expect("a created header");
        let document = working.current(DOCX_DOCUMENT).expect("the body");
        let sections = super::super::blocks::section_tag_spans(document);
        assert_eq!(sections.len(), 1);
        let body = xml::element_parts(&document[sections[0].0..sections[0].1], "w:sectPr")
            .expect("the section")
            .body;
        let reference = xml::direct_child(&body, "w:headerReference").expect("a reference");
        assert!(xml::attribute_value(&reference.text, "r:id").is_some());
        let parts = story_parts(&mut editor, &mut working)
            .expect("the header parts")
            .headers;
        assert_eq!(parts, [part]);
    }

    #[test]
    fn a_dangling_header_relationship_is_reused_not_duplicated() {
        let (mut editor, _directory) = opened_edit_docx();
        let rels_part = crate::support::rels_part_for(DOCX_DOCUMENT);
        editor
            .part_edit(&rels_part, |rels| {
                Ok(rels.replace(
                    "</Relationships>",
                    r#"<Relationship Id="rIdDangling" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/></Relationships>"#,
                ))
            })
            .expect("the relationship added");
        let mut working = Working::default();
        let part = create_header_footer(&mut editor, &mut working, StoryKind::Header, &[])
            .expect("a created header");
        assert_eq!(part, "word/header2.xml");
        let map = working
            .relationship_map(&mut editor, DOCX_DOCUMENT)
            .expect("the document relationships");
        assert_eq!(
            map.values().filter(|target| *target == &part).count(),
            1,
            "{map:?}"
        );
        let document = working.current(DOCX_DOCUMENT).expect("the body");
        let section = super::super::blocks::section_tag_spans(document)
            .into_iter()
            .next()
            .expect("a section");
        let body = xml::element_parts(&document[section.0..section.1], "w:sectPr")
            .expect("the section")
            .body;
        let reference = xml::direct_child(&body, "w:headerReference").expect("a reference");
        let id = xml::attribute_value(&reference.text, "r:id").expect("a relationship id");
        assert_eq!(map.get(id).map(String::as_str), Some(part.as_str()));
    }

    #[test]
    fn creating_a_header_on_an_unclosed_body_is_refused_without_a_part() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_strict());
        let mut working = Working::default();
        working.create(
            &mut editor,
            DOCX_DOCUMENT,
            r#"<w:document xmlns:w="w" xmlns:r="r"><w:body><w:p/>"#.to_string(),
        );
        let failure = create_header_footer(&mut editor, &mut working, StoryKind::Header, &[])
            .expect_err("an unclosed body");
        assert!(
            failure.reason.contains("no body to attach a header"),
            "{failure:?}"
        );
        assert!(!editor.holds("word/header1.xml"));
    }

    #[test]
    fn a_dangling_notes_relationship_is_reused_not_duplicated() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_strict());
        editor
            .part_edit("word/_rels/document.xml.rels", |rels| {
                Ok(rels.replace(
                    "</Relationships>",
                    r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/></Relationships>"#,
                ))
            })
            .expect("the relationship added");
        let mut working = Working::default();
        let part = story_parts(&mut editor, &mut working)
            .expect("the notes part")
            .footnotes;
        assert_eq!(part, "word/footnotes.xml");
        create_note_definition(&mut editor, &mut working, StoryKind::Footnote, &part)
            .expect("a created definition");
        let rels = editor
            .peek("word/_rels/document.xml.rels")
            .expect("the relationships");
        let notes: Vec<String> = xml::element_pattern("Relationship")
            .find_iter(&rels)
            .filter(|found| {
                xml::attribute_value(found.as_str(), "Type")
                    .is_some_and(|kind| kind.ends_with("/footnotes"))
            })
            .filter_map(|found| xml::attribute_value(found.as_str(), "Id").map(str::to_string))
            .collect();
        assert_eq!(notes, ["rId9"]);
    }

    #[test]
    fn note_references_in_headers_are_seen_in_story_order() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit("word/header1.xml", |text| {
                Ok(text.replace(
                    "</w:hdr>",
                    r#"<w:p><w:r><w:footnoteReference w:id="9"/></w:r></w:p></w:hdr>"#,
                ))
            })
            .expect("the header rewritten");
        editor
            .part_edit("word/footnotes.xml", |text| {
                Ok(text.replace(
                    "</w:footnotes>",
                    r#"<w:footnote w:id="9"><w:p><w:r><w:t>Header note</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
                ))
            })
            .expect("the footnote added");
        let mut working = Working::default();
        for (number, id) in [(1_u64, "1"), (2, "9")] {
            let selector = StorySelector {
                kind: StoryKind::Footnote,
                number: Some(number),
            };
            let resolved =
                resolve_story(&mut editor, &mut working, &selector, false).expect("a footnote");
            let text = working
                .text_or_empty(&mut editor, &resolved.part)
                .expect("the footnotes part");
            let span = resolved.scope.expect("a definition");
            assert!(
                text[span.0..span.1].contains(&format!(r#"w:id="{id}""#)),
                "{text}"
            );
        }
    }

    #[test]
    fn a_hidden_header_reference_is_not_a_story() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let hidden = format!(
            concat!(
                r#"<w:document xmlns:w="{}" xmlns:r="{}"><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p>"#,
                r#"<w:sectPr><w:sectPrChange w:id="1"><w:sectPr><w:headerReference w:type="default" r:id="rId3"/></w:sectPr></w:sectPrChange></w:sectPr>"#,
                r#"</w:body></w:document>"#,
            ),
            Dialect::Transitional.word_ns(),
            Dialect::Transitional.relationship_ns()
        );
        working.create(&mut editor, DOCX_DOCUMENT, hidden);
        let parts = story_parts(&mut editor, &mut working)
            .expect("header parts")
            .headers;
        assert!(parts.is_empty(), "{parts:?}");
        let textbox = format!(
            concat!(
                r#"<w:document xmlns:w="{}" xmlns:r="{}"><w:body>"#,
                r#"<w:p><w:r><w:txbxContent><w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId3"/></w:sectPr></w:pPr></w:p></w:txbxContent></w:r></w:p>"#,
                r#"<w:sectPr/></w:body></w:document>"#,
            ),
            Dialect::Transitional.word_ns(),
            Dialect::Transitional.relationship_ns()
        );
        working.create(&mut editor, DOCX_DOCUMENT, textbox);
        let parts = story_parts(&mut editor, &mut working)
            .expect("header parts")
            .headers;
        assert!(parts.is_empty(), "{parts:?}");
    }

    #[test]
    fn tables_in_an_unselected_alternate_branch_are_not_numbered() {
        let xml = concat!(
            r#"<w:body "#,
            crate::docx_test_namespaces!(),
            r#"><w:tbl><w:tr><w:tc><w:p><w:r><w:t>One</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Chosen</w:t></w:r></w:p></w:tc></w:tr></w:tbl></mc:Choice>"#,
            r#"<mc:Fallback><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Fallback</w:t></w:r></w:p></w:tc></w:tr></w:tbl></mc:Fallback></mc:AlternateContent></w:r></w:p>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Three</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body>"#,
        );
        let mut archive = crate::package::EmptyArchive;
        let mut session = AddressSession::new(&mut archive, &[]);
        let branches = session.alternate_branches(
            &mut archive,
            "word/document.xml",
            xml.as_bytes(),
            AddressPart::Body,
        );
        let tables = part_tables("word/document.xml", xml, &branches.unselected);
        let texts: Vec<String> = tables
            .iter()
            .map(|table| text::spelled_text(&xml[table.span.0..table.span.1]))
            .collect();
        assert_eq!(texts, ["One", "Chosen", "Three"]);
        assert_eq!(
            tables.iter().map(|table| table.number).collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }

    #[test]
    fn table_addressing_reuses_the_loaded_package_state() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let _ = all_tables(&mut editor, &mut working).expect("the tables");
        let charged = editor.work();
        let _ = all_tables(&mut editor, &mut working).expect("the tables again");
        assert_eq!(editor.work(), charged, "the second pass rereads nothing");
    }

    #[test]
    fn an_absent_note_story_on_a_bodyless_document_is_refused() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_bodyless());
        let mut working = Working::default();
        let selector = StorySelector {
            kind: StoryKind::Footnote,
            number: None,
        };
        let failure = resolve_story(&mut editor, &mut working, &selector, true)
            .expect_err("no body to attach a footnote to");
        assert!(
            failure.reason.contains("no body to attach a footnote"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_note_definition_created_in_a_self_closing_part_stays_inside_its_root() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let part = "word/footnotes.xml";
        working.create(
            &mut editor,
            part,
            concat!(r#"<w:footnotes "#, crate::docx_test_namespaces!(), r#"/>"#).to_string(),
        );
        create_note_definition(&mut editor, &mut working, StoryKind::Footnote, part)
            .expect("a created definition");
        let text = working.current(part).expect("the notes part");
        let root = xml::element_parts(text, "w:footnotes").expect("the notes root");
        assert!(xml::direct_child(&root.body, "w:footnote").is_some());
        let rels = editor
            .peek("word/_rels/document.xml.rels")
            .expect("the document relationships");
        assert!(rels.contains("relationships/footnotes"), "{rels}");
        let types = editor
            .peek("[Content_Types].xml")
            .expect("the content types");
        assert!(types.contains("/word/footnotes.xml"), "{types}");
    }

    #[test]
    fn a_note_definition_appends_to_an_existing_part_it_did_not_load() {
        let (mut editor, _directory) = opened_edit_docx();
        let part = "word/comments.xml";
        let before = editor.peek(part).expect("the comments part").clone();
        let definitions = |text: &str| {
            xml::local_tag_pattern("comment")
                .find_iter(text)
                .filter(|found| !found.as_str().starts_with("</"))
                .count()
        };
        let mut working = Working::default();
        create_note_definition(&mut editor, &mut working, StoryKind::Comment, part)
            .expect("a created definition");
        let after = working.current(part).expect("the comments part");
        assert_eq!(definitions(after), definitions(&before) + 1, "{after}");
        assert!(
            after.contains(r#"<w:comment w:id="2" w:author="""#),
            "{after}"
        );
        assert!(
            after.contains("Comment text here"),
            "the existing definition is kept: {after}"
        );
    }

    #[test]
    fn a_note_definition_created_in_a_prefixed_part_stays_inside_its_root() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let part = "word/footnotes.xml";
        working.create(
            &mut editor,
            part,
            r#"<x:footnotes xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><x:footnote x:id="5"><x:p/></x:footnote></x:footnotes>"#
                .to_string(),
        );
        create_note_definition(&mut editor, &mut working, StoryKind::Footnote, part)
            .expect("a created definition");
        let text = working.current(part).expect("the notes part");
        let root = xml::root_element(text).expect("the notes root");
        let close = root.edges.close.expect("a closed root");
        let body = &text[root.edges.body_start..close];
        let definitions: Vec<String> = xml::local_tag_pattern("footnote")
            .find_iter(body)
            .filter(|found| !found.as_str().starts_with("</"))
            .filter_map(|found| {
                xml::local_attribute_value(found.as_str(), "id").map(str::to_string)
            })
            .collect();
        assert_eq!(definitions, ["5", "6"], "{text}");
        assert!(!text.contains("<w:"), "{text}");
    }

    #[test]
    fn a_note_definition_is_refused_in_a_part_with_another_root() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let part = "word/footnotes.xml";
        let wrong = concat!(
            "<w:document ",
            crate::docx_test_namespaces!(),
            "><w:body><w:p/></w:body></w:document>",
        );
        working.create(&mut editor, part, wrong.to_string());
        let failure = create_note_definition(&mut editor, &mut working, StoryKind::Footnote, part)
            .expect_err("another root");
        assert!(
            failure.reason.contains("has no <footnotes> root element"),
            "{failure:?}"
        );
        assert_eq!(working.current(part), Some(wrong));
    }

    #[test]
    fn a_prefixed_section_takes_a_reference_in_its_own_prefix() {
        let doc = concat!(
            r#"<x:document xmlns:x="urn:w" xmlns:r="urn:rel"><x:body><x:p/>"#,
            r#"<x:sectPr><x:pgSz x:w="11906" x:h="16838"/></x:sectPr></x:body></x:document>"#,
        );
        let reference = r#"<x:headerReference x:type="default" r:id="rId9"/>"#;
        let out = with_section_reference(
            doc,
            "x:",
            StoryKind::Header,
            "headerReference",
            reference,
            &HashSet::from(["rId9".to_string()]),
        )
        .expect("a reference");
        assert!(out.contains(reference), "{out}");
        assert!(!out.contains("<w:"), "{out}");
    }

    #[test]
    fn tables_in_notes_parts_follow_the_readings_definitions() {
        let xml = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#" xmlns:other="urn:other">"#,
            r#"<w:footnote w:type="separator" w:id="-1"><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Separator</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:footnote w:id="2"><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Nested</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:footnote></w:footnote>"#,
            r#"<w:footnote w:id="1"><w:p><w:r><w:t>Note</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Kept</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:footnote>"#,
            r#"<other:footnote other:id="2"><other:tbl><other:tr><other:tc><other:p><other:r><other:t>Foreign</other:t></other:r></other:p></other:tc></other:tr></other:tbl></other:footnote>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Outside</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"</w:footnotes>"#,
        );
        let tables = part_tables("word/footnotes.xml", xml, &[]);
        let texts: Vec<String> = tables
            .iter()
            .map(|table| text::spelled_text(&xml[table.span.0..table.span.1]))
            .collect();
        assert_eq!(texts, ["Kept"]);
    }

    #[test]
    fn prefixed_tables_and_cells_resolve_by_local_name() {
        let xml = concat!(
            r#"<x:body xmlns:x="urn:w"><x:tbl><x:tr>"#,
            r#"<x:tc><x:tcPr><x:gridSpan x:val="2"/></x:tcPr><x:p/></x:tc>"#,
            r#"</x:tr><x:tr><x:tc><x:p/></x:tc></x:tr></x:tbl></x:body>"#,
        );
        let tables = part_tables("word/document.xml", xml, &[]);
        assert_eq!(tables.len(), 1);
        let cell = tables[0].cell(1, 2).expect("a spanned cell");
        assert_eq!(cell.origin, (1, 1));
        assert_eq!(cell.width, 2);
        assert_eq!(tables[0].rows.len(), 2);
    }

    #[test]
    fn a_created_comment_states_its_required_author() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let part = "word/comments.xml";
        working.create(
            &mut editor,
            part,
            concat!(r#"<w:comments "#, crate::docx_test_namespaces!(), r#"/>"#).to_string(),
        );
        create_note_definition(&mut editor, &mut working, StoryKind::Comment, part)
            .expect("a created comment");
        let text = working.current(part).expect("the comments part");
        let root = xml::element_parts(text, "w:comments").expect("the comments root");
        let comment = xml::direct_child(&root.body, "w:comment").expect("a comment");
        assert!(xml::attribute_value(&comment.text, "w:author").is_some());
    }

    #[test]
    fn an_empty_header_part_does_not_take_a_story_number() {
        let (mut editor, _directory) = opened_edit_docx();
        let dialect = Dialect::Transitional;
        let empty = format!(r#"<w:hdr xmlns:w="{}"></w:hdr>"#, dialect.word_ns());
        editor
            .part_edit("word/header1.xml", |_| Ok(empty.clone()))
            .expect("the empty header");
        let shown = format!(
            r#"<w:hdr xmlns:w="{}"><w:p><w:r><w:t>Shown</w:t></w:r></w:p></w:hdr>"#,
            dialect.word_ns()
        );
        editor
            .add("word/header2.xml", shown)
            .expect("the second header");
        let rel_type = format!("{}{REL_HEADER}", dialect.relationship_ns());
        let id = opc::add_relationship(&mut editor, DOCX_DOCUMENT, &rel_type, "word/header2.xml")
            .expect("the header relationship")
            .id;
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                let reference = format!(r#"<w:headerReference w:type="default" r:id="{id}"/>"#);
                Ok(text.replacen(
                    r#"<w:headerReference w:type="default" r:id="rId3"/>"#,
                    &format!(r#"<w:headerReference w:type="default" r:id="rId3"/>{reference}"#),
                    1,
                ))
            })
            .expect("the second reference");
        let mut working = Working::default();
        let first = StorySelector {
            kind: StoryKind::Header,
            number: Some(1),
        };
        let resolved = resolve_story(&mut editor, &mut working, &first, true).expect("header 1");
        assert_eq!(resolved.part, "word/header2.xml");
        let second = StorySelector {
            kind: StoryKind::Header,
            number: Some(2),
        };
        let failure = resolve_story(&mut editor, &mut working, &second, true)
            .expect_err("only one shown header");
        assert!(failure.reason.contains('1'), "{failure:?}");
        let unnamed = StorySelector {
            kind: StoryKind::Header,
            number: None,
        };
        let resolved = resolve_story(&mut editor, &mut working, &unnamed, true).expect("a header");
        assert_eq!(resolved.part, "word/header2.xml");
    }

    #[test]
    fn a_create_false_header_selector_names_the_existing_empty_part() {
        let (mut editor, _directory) = opened_edit_docx();
        let empty = format!(
            r#"<w:hdr xmlns:w="{}"></w:hdr>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .part_edit("word/header1.xml", |_| Ok(empty))
            .expect("the empty header");
        let mut working = Working::default();
        let selector = StorySelector {
            kind: StoryKind::Header,
            number: None,
        };
        let resolved = resolve_story(&mut editor, &mut working, &selector, false)
            .expect("the existing empty header");
        assert_eq!(resolved.part, "word/header1.xml");
    }

    #[test]
    fn a_malformed_story_part_is_named_as_malformed() {
        let (mut editor, _directory) =
            opened_docx(crate::test_support::build::docx_malformed_header());
        let mut working = Working::default();
        let index = story_index(&mut editor, &mut working).expect("a story index");
        assert!(
            index
                .notes
                .iter()
                .any(|note| note.contains("word/header1.xml is not readable XML")),
            "{:?}",
            index.notes
        );
    }

    #[test]
    fn an_unsafe_story_part_is_named_as_unsafe() {
        let (mut editor, _directory) =
            opened_docx(crate::test_support::build::docx_unsafe_header());
        let mut working = Working::default();
        let index = story_index(&mut editor, &mut working).expect("a story index");
        assert!(
            index
                .notes
                .iter()
                .any(|note| note.contains("word/header1.xml")
                    && note.contains("cannot be rewritten")),
            "{:?}",
            index.notes
        );
        assert!(
            index
                .notes
                .iter()
                .all(|note| !note.contains("could not be read")),
            "{:?}",
            index.notes
        );
    }

    #[test]
    fn a_create_false_header_selector_without_a_part_is_refused() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_bodyless());
        let mut working = Working::default();
        let selector = StorySelector {
            kind: StoryKind::Header,
            number: None,
        };
        let failure = resolve_story(&mut editor, &mut working, &selector, false)
            .expect_err("no header part exists");
        assert!(failure.reason.contains("no header story 1"), "{failure:?}");
    }

    #[test]
    fn a_story_index_reports_an_unreadable_story_relationships_part() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .add("word/_rels/header1.xml.rels", "<not xml".to_string())
            .expect("an unreadable relationships part");
        let mut working = Working::default();
        let index = story_index(&mut editor, &mut working).expect("a story index");
        assert!(
            index
                .notes
                .iter()
                .any(|note| note.contains("header1.xml.rels")),
            "{:?}",
            index.notes
        );
    }

    #[test]
    fn alternate_branches_reports_an_unreadable_story_relationships_part() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .add("word/_rels/header1.xml.rels", "<not xml".to_string())
            .expect("an unreadable relationships part");
        let header = editor.peek("word/header1.xml").expect("the header");
        let mut working = Working::default();
        let _ = alternate_branches(&mut editor, &mut working, "word/header1.xml", &header)
            .expect("the branches");
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("header1.xml.rels")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn adding_a_document_relationship_reuses_the_cached_relationships() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let _ = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the document relationships");
        let charged = editor.work();
        let relationship = working
            .add_relationship(
                &mut editor,
                DOCX_DOCUMENT,
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable",
                "word/fontTable.xml",
            )
            .expect("an added relationship");
        assert_eq!(
            editor.work(),
            charged,
            "the cache answers without re-reading the relationships"
        );
        assert!(
            working
                .relationships
                .get(DOCX_DOCUMENT)
                .is_some_and(|cache| cache.list.iter().any(|rel| rel.id == relationship.id))
        );
        assert!(working.session_is_open());
    }

    #[test]
    fn adding_a_relationship_without_a_relationship_part_loads_the_holder() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let _ = working
            .scan_text(&mut editor, DOCX_DOCUMENT)
            .expect("the body")
            .expect("the body text");
        let _ = working
            .scan_text(&mut editor, "word/footer1.xml")
            .expect("the footer")
            .expect("the footer text");
        assert!(
            !working.holds("word/header1.xml"),
            "the holder is not loaded yet"
        );
        let charged = editor.work();
        let relationship = working
            .add_relationship(
                &mut editor,
                "word/header1.xml",
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image",
                "word/media/image1.png",
            )
            .expect("an added relationship");
        let header = editor.peek("word/header1.xml").expect("the header");
        assert_eq!(
            editor.work() - charged,
            super::super::super::code_units(&header) as u64,
            "the holder is read through the working set"
        );
        assert!(
            working.holds("word/header1.xml"),
            "the holder is loaded through the working set"
        );
        assert!(
            working.holds("word/_rels/header1.xml.rels"),
            "the created relationships part joins the working set"
        );
        let rels = editor
            .peek("word/_rels/header1.xml.rels")
            .expect("the created relationships");
        assert!(rels.contains(&relationship.id), "{rels}");
        let charged = editor.work();
        let _ = story_index(&mut editor, &mut working).expect("a story index");
        assert_eq!(
            editor.work(),
            charged,
            "the created relationships part is not read again"
        );
    }

    #[test]
    fn a_story_relationships_part_is_read_once_and_keeps_added_relationships() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .add(
                "word/_rels/header1.xml.rels",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
                    r#"</Relationships>"#,
                )
                .to_string(),
            )
            .expect("a story relationships part");
        let mut working = Working::default();
        let _ = story_index(&mut editor, &mut working).expect("a story index");
        let charged = editor.work();
        let relationship = working
            .add_relationship(
                &mut editor,
                "word/header1.xml",
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image",
                "word/media/image2.png",
            )
            .expect("an added relationship");
        assert_eq!(editor.work(), charged, "the cached relationships answer");
        let rels = editor
            .peek("word/_rels/header1.xml.rels")
            .expect("the story relationships");
        assert!(rels.contains(&relationship.id), "{rels}");
        let _ = story_index(&mut editor, &mut working).expect("a second story index");
        assert_eq!(
            editor.work(),
            charged,
            "the story relationships part is read once"
        );
    }

    #[test]
    fn removing_a_part_forgets_its_cached_relationships() {
        let bytes = edited_package(&crate::test_support::build::docx_edit(), |parts| {
            parts.push((
                "word/_rels/header1.xml.rels".to_owned(),
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/old.png"/>"#,
                    r#"</Relationships>"#,
                )
                .as_bytes()
                .to_vec(),
            ));
        });
        let (mut editor, _directory) = opened_docx(bytes);
        let mut working = Working::default();
        let first = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the header relationships");
        assert!(
            first.iter().any(|rel| rel.target == "media/old.png"),
            "{first:?}"
        );
        working.remove(&mut editor, "word/_rels/header1.xml.rels");
        editor
            .add(
                "word/_rels/header1.xml.rels",
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/new.png"/>"#,
                    r#"</Relationships>"#,
                )
                .to_string(),
            )
            .expect("re-added relationships");
        let second = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the new header relationships");
        assert!(
            second.iter().any(|rel| rel.target == "media/new.png"),
            "{second:?}"
        );
        assert!(
            second.iter().all(|rel| rel.target != "media/old.png"),
            "{second:?}"
        );
        working.remove(&mut editor, "word/header1.xml");
        assert!(
            !working.relationships.contains_key("word/header1.xml"),
            "removing the owner forgets its cached relationships"
        );
    }

    #[test]
    fn adding_a_relationship_refuses_an_unreadable_relationship_list() {
        let (_directory, mut editor, mut working, charged) = unreadable_relationships();
        let failure = working
            .add_relationship(
                &mut editor,
                DOCX_DOCUMENT,
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable",
                "word/fontTable.xml",
            )
            .expect_err("the unreadable relationship list is not overwritten");
        assert!(failure.is_usage(), "{failure:?}");
        assert_eq!(editor.work(), charged, "the cached failure is reused");
        assert_eq!(
            editor.peek("word/_rels/document.xml.rels").as_deref(),
            Some("<not xml")
        );
    }

    #[test]
    fn removing_a_relationship_refuses_an_unreadable_relationship_list() {
        let (_directory, mut editor, mut working, charged) = unreadable_relationships();
        let failure = working
            .remove_relationships(&mut editor, DOCX_DOCUMENT, |rel| {
                rel.kind.ends_with(REL_HEADER)
            })
            .expect_err("the unreadable relationship list is not rewritten");
        assert!(failure.is_usage(), "{failure:?}");
        assert_eq!(editor.work(), charged, "the cached failure is reused");
        assert_eq!(
            editor.peek("word/_rels/document.xml.rels").as_deref(),
            Some("<not xml")
        );
    }

    #[test]
    fn removing_a_document_relationship_reuses_the_cached_relationships() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let before = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the document relationships");
        let charged = editor.work();
        working
            .remove_relationships(&mut editor, DOCX_DOCUMENT, |rel| {
                rel.kind.ends_with(REL_HEADER)
            })
            .expect("a removed relationship");
        assert_eq!(
            editor.work(),
            charged,
            "the cache answers without re-reading the relationships"
        );
        let after = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the cached relationships");
        assert!(
            after.len() < before.len(),
            "the removed relationship left the cache"
        );
        assert!(after.iter().all(|rel| !rel.kind.ends_with(REL_HEADER)));
        assert!(working.session_is_open());
    }

    #[test]
    fn syncing_a_body_direct_write_keeps_the_addressing_session() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let _ = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the document relationships");
        let _ = working.load(&mut editor, DOCX_DOCUMENT).expect("the body");
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace("Alpha paragraph one", "Omega paragraph one"))
            })
            .expect("a direct body write");
        working.sync_direct_writes(&mut editor);
        assert!(
            working.session_is_open(),
            "the session survives a body write"
        );
        assert!(
            working.relationships.contains_key(DOCX_DOCUMENT),
            "the relationship cache survives a body write"
        );
    }

    #[test]
    fn committing_a_note_part_keeps_the_addressing_session() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        {
            let text = working
                .load(&mut editor, "word/footnotes.xml")
                .expect("the notes part")
                .expect("a footnotes part");
            text.push_str("<!-- touched -->");
        }
        working.commit(&mut editor).expect("the commit");
        assert!(working.session_is_open(), "a note edit keeps the session");
    }

    #[test]
    fn syncing_a_direct_note_write_keeps_the_addressing_session() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let _ = working
            .load(&mut editor, "word/footnotes.xml")
            .expect("the notes part");
        editor
            .part_edit("word/footnotes.xml", |text| {
                Ok(text.replace("<w:footnotes", "<w:footnotes "))
            })
            .expect("a direct note write");
        working.sync_direct_writes(&mut editor);
        assert!(
            working.session_is_open(),
            "a direct note write keeps the session"
        );
    }

    #[test]
    fn syncing_a_direct_removal_forgets_its_cached_relationships() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let _ = working
            .relationship_list(&mut editor, DOCX_DOCUMENT)
            .expect("the document relationships");
        editor.remove("word/_rels/document.xml.rels");
        working.sync_direct_writes(&mut editor);
        assert!(
            !working.relationships.contains_key(DOCX_DOCUMENT),
            "the removed relationship list's owner is forgotten"
        );
    }

    #[test]
    fn syncing_a_direct_relationship_write_refreshes_a_missing_cache() {
        let (mut editor, _directory) = opened_edit_docx();
        let rels = "word/_rels/header1.xml.rels";
        editor.remove(rels);
        let mut working = Working::default();
        let cache = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the missing relationships");
        assert!(cache.is_empty(), "{cache:?}");
        editor
            .add(
                rels,
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#
                    .to_string(),
            )
            .expect("the relationships restored");
        working.sync_direct_writes(&mut editor);
        assert!(
            !working.relationships.contains_key("word/header1.xml"),
            "the relationship cache is forgotten"
        );
    }

    #[test]
    fn syncing_a_direct_relationship_write_refreshes_an_unreadable_cache() {
        let (mut editor, _directory) = opened_edit_docx();
        let rels = "word/_rels/header1.xml.rels";
        editor
            .add_bytes(rels, vec![0xff])
            .expect("an unreadable relationships part");
        let mut working = Working::default();
        let cache = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the unreadable relationships");
        assert!(cache.is_empty(), "{cache:?}");
        editor
            .add(rels, "<Relationships/>".to_string())
            .expect("the relationships rewritten");
        working.sync_direct_writes(&mut editor);
        assert!(
            !working.relationships.contains_key("word/header1.xml"),
            "the relationship cache is forgotten"
        );
    }

    #[test]
    fn syncing_keeps_a_matching_missing_relationship_cache_and_the_session() {
        let (mut editor, _directory) = opened_edit_docx();
        editor.remove("word/_rels/header1.xml.rels");
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let cache = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the missing relationships");
        assert!(cache.is_empty(), "{cache:?}");
        working.sync_direct_writes(&mut editor);
        assert!(
            working.relationships.contains_key("word/header1.xml"),
            "a matching missing cache stays"
        );
        assert!(
            working.session_is_open(),
            "a matching missing cache keeps the session"
        );
    }

    #[test]
    fn syncing_keeps_the_package_root_relationship_cache_and_the_session() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .add(
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#
                    .to_string(),
            )
            .expect("the package relationships");
        let mut working = Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let _ = working
            .relationship_list(&mut editor, "")
            .expect("the package relationships");
        working.sync_direct_writes(&mut editor);
        assert!(
            working.relationships.contains_key(""),
            "the package root relationship cache stays"
        );
        assert!(
            working.session_is_open(),
            "the package root relationship cache keeps the session"
        );
    }

    #[test]
    fn syncing_a_direct_owner_removal_forgets_its_cached_relationships() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let _ = working
            .relationship_list(&mut editor, "word/header1.xml")
            .expect("the header relationships");
        editor.remove("word/header1.xml");
        working.sync_direct_writes(&mut editor);
        assert!(
            !working.relationships.contains_key("word/header1.xml"),
            "the removed owner's cached relationships are forgotten"
        );
    }

    #[test]
    fn a_story_index_keeps_the_story_parts_it_read_in_the_working_set() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = Working::default();
        let _ = story_index(&mut editor, &mut working).expect("a story index");
        assert!(working.current("word/header1.xml").is_some());
        assert!(working.was_read("word/header1.xml"));
    }

    #[test]
    fn an_empty_unreferenced_note_does_not_take_a_story_number() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit("word/footnotes.xml", |text| {
                Ok(text.replace(
                    r#"<w:footnote w:id="1">"#,
                    r#"<w:footnote w:id="9"><w:p/></w:footnote><w:footnote w:id="1">"#,
                ))
            })
            .expect("the empty footnote");
        editor
            .part_edit("word/comments.xml", |text| {
                Ok(text.replace(
                    r#"<w:comment w:id="1">"#,
                    r#"<w:comment w:id="9"><w:p/></w:comment><w:comment w:id="1">"#,
                ))
            })
            .expect("the empty comment");
        let mut working = Working::default();
        for kind in [StoryKind::Footnote, StoryKind::Comment] {
            let selector = StorySelector {
                kind,
                number: Some(1),
            };
            let resolved = resolve_story(&mut editor, &mut working, &selector, false)
                .expect("the first shown note");
            let parts = story_parts(&mut editor, &mut working).expect("the notes part");
            let part = match kind {
                StoryKind::Footnote => parts.footnotes,
                StoryKind::Endnote => parts.endnotes,
                _ => parts.comments,
            };
            assert_eq!(resolved.part, part);
            let text = working
                .text_or_empty(&mut editor, &resolved.part)
                .expect("the notes part text");
            let scope = resolved.scope.expect("a definition");
            assert!(
                text[scope.0..scope.1].contains(r#"w:id="1""#),
                "{kind:?}: {}",
                &text[scope.0..scope.1]
            );
        }
    }

    #[test]
    fn a_header_showing_an_equation_is_a_story() {
        let (mut editor, _directory) = opened_edit_docx();
        let math = crate::vocabulary::vocabulary().namespaces.uri("m", 0);
        let header = format!(
            r#"<w:hdr xmlns:w="{}" xmlns:m="{math}"><w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p></w:hdr>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .part_edit("word/header1.xml", |_| Ok(header))
            .expect("the header rewritten");
        let mut working = Working::default();
        let numbered = StorySelector {
            kind: StoryKind::Header,
            number: Some(1),
        };
        let resolved = resolve_story(&mut editor, &mut working, &numbered, false)
            .expect("an equation-only header is a story");
        assert_eq!(resolved.part, "word/header1.xml");
        let unnamed = StorySelector {
            kind: StoryKind::Header,
            number: None,
        };
        let resolved = resolve_story(&mut editor, &mut working, &unnamed, false)
            .expect("the default header story");
        assert_eq!(resolved.part, "word/header1.xml");
    }

    #[test]
    fn a_hidden_footnote_reference_does_not_order_stories() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace(
                    r#"<w:r><w:t xml:space="preserve">Chapter one</w:t></w:r>"#,
                    r#"<w:r><w:rPr><w:vanish/></w:rPr><w:footnoteReference w:id="9"/></w:r><w:r><w:t xml:space="preserve">Chapter one</w:t></w:r>"#,
                ))
            })
            .expect("the hidden reference added");
        editor
            .part_edit("word/footnotes.xml", |text| {
                Ok(text.replace(
                    r#"<w:footnote w:id="1">"#,
                    r#"<w:footnote w:id="9"><w:p><w:r><w:t>Hidden note</w:t></w:r></w:p></w:footnote><w:footnote w:id="1">"#,
                ))
            })
            .expect("the footnote added");
        let mut working = Working::default();
        for (number, id) in [(1_u64, "1"), (2, "9")] {
            let selector = StorySelector {
                kind: StoryKind::Footnote,
                number: Some(number),
            };
            let resolved =
                resolve_story(&mut editor, &mut working, &selector, false).expect("a footnote");
            let text = working
                .text_or_empty(&mut editor, &resolved.part)
                .expect("the footnotes part");
            let span = resolved.scope.expect("a definition");
            assert!(
                text[span.0..span.1].contains(&format!(r#"w:id="{id}""#)),
                "{text}"
            );
        }
    }

    #[test]
    fn an_unreadable_sibling_header_is_skipped_and_named() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .add_bytes("word/header1.xml", vec![0xff, 0xfe])
            .expect("an unreadable header");
        let mut working = Working::default();
        let tables = all_tables(&mut editor, &mut working).expect("the body tables still resolve");
        assert!(!tables.is_empty());
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("word/header1.xml")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn an_unsafe_sibling_header_is_skipped_and_named() {
        let bytes = edited_package(&crate::test_support::build::docx_edit(), |parts| {
            let header = parts
                .iter_mut()
                .find(|(name, _)| name == "word/header1.xml")
                .expect("the header");
            header.1 =
                br#"<w:hdr xmlns:w="urn:other"><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:hdr>"#
                    .to_vec();
        });
        let (mut editor, _directory) = opened_docx(bytes);
        let mut working = Working::default();
        let tables = all_tables(&mut editor, &mut working).expect("the body tables still resolve");
        assert!(!tables.is_empty());
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("word/header1.xml")
                    && note.contains("cannot be rewritten")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn an_empty_header_is_not_numbered_and_an_unnamed_edit_reuses_its_part() {
        let (mut editor, _directory) = opened_edit_docx();
        let empty = format!(
            r#"<w:hdr xmlns:w="{}"></w:hdr>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .part_edit("word/header1.xml", |_| Ok(empty))
            .expect("the empty header");
        let mut working = Working::default();
        let numbered = StorySelector {
            kind: StoryKind::Header,
            number: Some(1),
        };
        let failure = resolve_story(&mut editor, &mut working, &numbered, false)
            .expect_err("an empty header is not a story");
        assert!(failure.reason.contains('0'), "{failure:?}");
        let unnamed = StorySelector {
            kind: StoryKind::Header,
            number: None,
        };
        let resolved = resolve_story(&mut editor, &mut working, &unnamed, true).expect("a header");
        assert_eq!(resolved.part, "word/header1.xml");
        assert!(!editor.holds("word/header2.xml"));
        let parts = story_parts(&mut editor, &mut working)
            .expect("the header parts")
            .headers;
        assert_eq!(parts, ["word/header1.xml"]);
    }
}
