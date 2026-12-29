//! The WordprocessingML family: the `docx_edit` arm, and `create`'s Word writer with the layout pass
//! that fills its contents numbers.
//!
//! [`edit`] carries out a call's edits and [`apply`] one of them: the modules below hold the
//! paragraphs and text slots an edit addresses ([`text`]), the run and paragraph formatting
//! ([`mod@format`]), the numbering part a list is written to ([`numbering`]), the blocks an edit
//! adds ([`blocks`]), the table of contents a heading is protected by ([`contents`]), the markup an
//! edit reached without naming it ([`marks`]), the reasons a miss states ([`find`]), comments and
//! their modern companions ([`comments`]) and revision acceptance and rejection ([`revisions`]).
//!
//! `create` writes a new document from one ordered content list ([`create`]), and [`layout`] reads
//! the parts that writer produced — not the request's blocks — to work out the page numbers its
//! contents entries and its page-count token show. The layout's model of a formatted body is its own:
//! `reading` projects the same XML into text for a caller, and the edit arm rewrites it, so a fix to
//! one of the three does not reach the others.
//!
//! # Invariants
//!
//! - An edit names its story ([`target::StorySelector`]), its table cell and its occurrence; the
//!   selectors default to the body, no cell and all. A story named by its kind alone is created when
//!   the package has none, except by revision resolution, which changes only a story the package
//!   has; a story several sections share is one part.
//! - A text edit rewrites the story it names; a comment edit rewrites the comments part and its
//!   companions, and revision resolution rewrites the story the selector names (or every story
//!   that carries a revision when it names none). A picture or a list writes its media part,
//!   declaration, relationship and numbering part.
//! - A part the edit does not name keeps its exact content; a part it names is rewritten with
//!   string surgery, so the elements, their order and their identifiers are the ones the edit
//!   writes. Comment companion parts are re-serialized from their models, keeping the root the
//!   document wrote and the unknown data the model carries.
//! - Every walk over a part's text is charged against the call's budget, through [`Editor::read`];
//!   each edit charges the story it walks.
//! - Every bound is read through the vocabulary's typed rule views (`rule_view!`), and every
//!   printed sentence from `vocabulary()`. A length a bound is stated against is counted in
//!   characters, one per code point; the work budget is the one exception, charged in UTF-16 code
//!   units because it counts a JavaScript string's own length.
//! - A part of a malformed package is refused with the vocabulary's own sentence rather than
//!   answered with a panic: a part whose paragraphs, runs or root cannot be read. A body that opens
//!   more paragraphs at once than the engine walks is refused the same way, with `edit_docx_nested`,
//!   before the scan whose cost grows with the number of paragraphs open at once — the recursive
//!   walk and the pass that reads every paragraph's own text. The cap bounds paragraph nesting
//!   alone: a crafted shape's cost it does not cover — a deeply nested table's scan, say — is not
//!   bounded by it.

pub(crate) mod anchor;
mod archive;
mod blocks;
mod comments;
mod contents;
pub(crate) mod create;
mod find;
mod format;
pub(crate) mod layout;
mod marks;
mod numbering;
mod page;
mod revisions;
mod table_ops;
mod target;
mod text;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;

use super::Editor;
use super::edit_text;
use super::in_span;
use super::js_number;
use super::js_round;
use super::js_truthy;
use super::quoted;
use super::span_bounds;
use super::stringified;
use super::xml;
use crate::operation::Failure;
use crate::vocabulary::{SelectorUnit, StoryKind, vocabulary};

/// The body part every Word edit rewrites, and the parts a package that saved one of the
/// conventional files elsewhere names through its own relationships.
use crate::package::family::{
    DOCX_BODY_PART as DOCX_DOCUMENT, DOCX_MEDIA_PREFIX, DOCX_NUMBERING_PART as DOCX_NUMBERING,
    DOCX_SETTINGS_PART, DOCX_STYLES_PART as DOCX_STYLES,
};

/// The first name of `names` a field's instruction states, with the value it is paired with, and the
/// rest of the instruction after that name.
///
/// An instruction is read with `^\s*(NAME|…)\b(.*)$` under the `i` flag, so a name is
/// matched whatever its case and answered in upper case — which is why each entry's name is spelled
/// that way here — and the whitespace before it is ECMAScript's own. A name is anchored with `\b`, so
/// `PAGES` and `PAGEREFX` name neither `PAGE` nor `PAGEREF`.
pub(super) fn field_name<'a, T: Copy>(
    instruction: &'a str,
    names: &[(&'static str, T)],
) -> Option<(T, &'a str)> {
    let instruction = super::js_trim_start(instruction);
    names.iter().find_map(|(name, value)| {
        // A name is ASCII, so the same number of bytes compared case-insensitively is JavaScript's
        // `i` flag, and a match leaves a character boundary behind it.
        let head = instruction.as_bytes().get(..name.len())?;
        if !head.eq_ignore_ascii_case(name.as_bytes()) {
            return None;
        }
        let rest = &instruction[name.len()..];
        let boundary = !rest
            .starts_with(|character: char| character.is_ascii_alphanumeric() || character == '_');
        boundary.then_some((*value, rest))
    })
}

/// The `w:val` spellings `ST_OnOff` reads as false: the settings part's tracked-revisions switch, a
/// styles part's `w:default` and a run property's own toggle all read through it.
pub(super) const OFF_VALUES: &[&str] = &["false", "0", "off"];

// ── the dialect a part is written in ─────────────────────────────────────────────────────────

/// The two readings of OOXML a part may be written in.
///
/// A dialect spells the same vocabulary under its own URI, and the invariant this module relies on
/// is that every prefix it writes has both spellings in the vocabulary's `namespaces` table — the
/// transitional URI first, the strict one second. `Dialect::Transitional` and `Dialect::Strict` read
/// that table directly, so a prefix the table states with one URI only cannot be asked for the
/// other in silence: the lookup panics naming the namespace and the URI it lacks. The unit test
/// below checks that every prefix this dialect uses states both spellings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    Transitional,
    Strict,
}

impl Dialect {
    /// The dialect `part` is written in: `Strict` when its root's namespace is the strict one. The
    /// prefix is not consulted — a strict part keeps the conventional `w`, and a re-prefixed one
    /// need not use it at all.
    pub(super) fn of(part: &str) -> Self {
        if crate::names::root_uri(part).as_deref() == Some(Self::Strict.uri("w")) {
            Self::Strict
        } else {
            Self::Transitional
        }
    }

    /// The other dialect's own spelling of a fact a part may state twice.
    pub(super) const fn other(self) -> Self {
        match self {
            Self::Strict => Self::Transitional,
            Self::Transitional => Self::Strict,
        }
    }

    /// The URI this dialect spells the namespace `prefix` with.
    fn uri(self, prefix: &str) -> &'static str {
        let index = match self {
            Self::Transitional => 0,
            Self::Strict => 1,
        };
        crate::vocabulary::vocabulary()
            .namespaces
            .uri(prefix, index)
    }

    /// The wordprocessingml namespace this dialect uses.
    pub(super) fn word_ns(self) -> &'static str {
        self.uri("w")
    }

    /// The relationship namespace this dialect uses.
    pub(super) fn relationship_ns(self) -> &'static str {
        self.uri("r")
    }

    /// The `<w:jc>` value an alignment names: the strict schema spells a paragraph's leading and
    /// trailing edge `start`/`end` where the transitional one spells them `left`/`right`.
    pub(super) fn justification(self, value: &str) -> String {
        match (self, value) {
            (Self::Strict, "left") => "start",
            (Self::Strict, "right") => "end",
            (_, other) => other,
        }
        .to_string()
    }

    /// The `<w:ind>` attributes each edge indent is stated in.
    fn edge_indents(self) -> EdgeIndents {
        match self {
            Self::Strict => EdgeIndents {
                left: "start",
                left_chars: "startChars",
                right: "end",
                right_chars: "endChars",
            },
            Self::Transitional => EdgeIndents {
                left: "left",
                left_chars: "leftChars",
                right: "right",
                right_chars: "rightChars",
            },
        }
    }

    /// The DrawingML namespaces a picture is written in, per dialect: the wordprocessing drawing
    /// one, the main one and the picture one.
    pub(super) fn drawing_namespaces(self) -> (&'static str, &'static str, &'static str) {
        (self.uri("wp"), self.uri("a"), self.uri("pic"))
    }
}

/// The local names of the `<w:ind>` attributes each edge indent is stated in.
#[derive(Clone, Copy)]
pub(super) struct EdgeIndents {
    pub(super) left: &'static str,
    pub(super) left_chars: &'static str,
    pub(super) right: &'static str,
    pub(super) right_chars: &'static str,
}

/// The WordprocessingML prefix the first element of `fragment` spells, or the empty string when it
/// is unprefixed.
pub(super) fn fragment_prefix(fragment: &str) -> String {
    xml::root_element(fragment).map_or_else(String::new, |root| xml::tag_prefix(root.name))
}

/// A pattern built with a prefix the document chose, compiled once per distinct expression in a
/// small bounded cache: unlike [`crate::support::pattern`] its text names a document's own prefix,
/// so the cache is cleared when it fills rather than growing without bound.
pub(super) fn prefixed_regex(expression: &str) -> Arc<Regex> {
    static CACHE: LazyLock<Mutex<HashMap<String, Arc<Regex>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    const MAX: usize = 256;
    if let Some(compiled) = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(expression)
    {
        return Arc::clone(compiled);
    }
    let compiled = Arc::new(
        Regex::new(expression)
            .expect("a pattern built from a tag's prefix and a format element name must compile"),
    );
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if cache.len() >= MAX {
        cache.clear();
    }
    cache.insert(expression.to_string(), Arc::clone(&compiled));
    compiled
}

/// The qualified name `local` spells under a document-chosen `prefix`, with the prefix escaped for
/// a regular expression.
pub(super) fn prefixed_name(prefix: &str, local: &str) -> String {
    format!("{}{}", regex::escape(prefix), local)
}

/// [`xml::tag_pattern`] for `local` under `prefix`.
pub(super) fn prefixed_tag_pattern(prefix: &str, local: &str) -> Arc<Regex> {
    prefixed_regex(&xml::tag_pattern_text(&prefixed_name(prefix, local)))
}

/// The pattern of a `local` element's text under `prefix`.
pub(super) fn prefixed_text_pattern(prefix: &str, local: &str) -> Arc<Regex> {
    let name = prefixed_name(prefix, local);
    prefixed_regex(&format!(
        "{}([\\s\\S]*?){}",
        xml::open_tag(&name),
        xml::close_tag(&name)
    ))
}

/// The story kind whose part root has `local` as its local name, as the vocabulary states it.
pub(super) fn story_kind_of_root(local: Option<&str>) -> Option<StoryKind> {
    let local = local?;
    crate::vocabulary::story_kinds()
        .iter()
        .find(|rule| rule.part == local)
        .map(|rule| rule.word)
}

/// The prefix `xml_text` declares for `uri`, when it states a non-empty one.
pub(super) fn declared_prefix(xml_text: &str, uri: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml_text);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start)) => {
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
            Ok(quick_xml::events::Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// The prefix `xml_text`'s root element spells WordprocessingML with, when it states one: its
/// own prefix, or none when it binds the namespace as its default.
fn root_word_prefix(xml_text: &str, dialect: Dialect) -> Option<String> {
    let root = xml::root_element(xml_text)?;
    let prefix = xml::tag_prefix(root.name);
    if !prefix.is_empty() {
        return Some(prefix);
    }
    (xml::attribute_value(root.edges.open, "xmlns") == Some(dialect.word_ns())).then(String::new)
}

/// The prefix `part_text` spells the WordprocessingML namespace with: the one it declares for
/// `dialect.word_ns()`, else its root element's own prefix, else none when the root binds that
/// namespace as its default, else `w:`.
pub(super) fn word_prefix(part_text: &str, dialect: Dialect) -> String {
    if let Some(prefix) = declared_prefix(part_text, dialect.word_ns()) {
        return prefix;
    }
    root_word_prefix(part_text, dialect).unwrap_or_else(|| "w:".to_string())
}

/// The prefix a fragment of `part_text` spells WordprocessingML elements with: its own root's
/// prefix or default declaration when it states one, else the prefix `part_text` declares.
pub(super) fn fragment_word_prefix(part_text: &str, fragment: &str, dialect: Dialect) -> String {
    root_word_prefix(fragment, dialect).unwrap_or_else(|| word_prefix(part_text, dialect))
}

/// Whether `xml_text`'s root element is `local` in a namespace `accept` takes.
pub(super) fn root_is(xml_text: &str, local: &str, accept: impl FnOnce(&str) -> bool) -> bool {
    xml::root_local(xml_text).as_deref() == Some(local)
        && crate::names::root_uri(xml_text).is_some_and(|uri| accept(&uri))
}

/// Whether `xml_text`'s root element is `local` in either WordprocessingML dialect.
pub(super) fn word_root_is(xml_text: &str, local: &str) -> bool {
    root_is(xml_text, local, |uri| {
        uri == Dialect::Transitional.word_ns() || uri == Dialect::Strict.word_ns()
    })
}

/// The keys every Word edit reads: its operation and the story selector.
const EDIT_COMMON: &[&str] = &["op", "story"];

/// The find-based edits an occurrence selector applies to.
fn takes_occurrence(op: &str) -> bool {
    matches!(
        op,
        "replace_text"
            | "insert_text"
            | "remove_text"
            | "format_text"
            | "remove_paragraph"
            | "format_paragraph"
    )
}

/// The edits a cell selector applies to.
fn takes_cell(op: &str) -> bool {
    matches!(
        op,
        "replace_text"
            | "insert_text"
            | "remove_text"
            | "format_text"
            | "remove_paragraph"
            | "format_paragraph"
            | "add_paragraph"
            | "add_image"
            | "add_table"
            | "anchor_image"
            | "add_comment"
    )
}

/// The keys one Word edit operation reads, beside [`EDIT_COMMON`].
fn allowed_keys(op: &str) -> Option<&'static [&'static str]> {
    Some(match op {
        "replace_text" => &["find", "replace"],
        "insert_text" => &["find", "insert", "position"],
        "remove_text" | "remove_paragraph" => &["find"],
        "format_text" => &[
            "find",
            "bold",
            "italic",
            "underline",
            "strike",
            "size",
            "color",
            "font",
        ],
        "format_paragraph" => &[
            "find",
            "align",
            "style",
            "indent_left",
            "indent_right",
            "indent_first_line",
            "spacing_before",
            "spacing_after",
            "line_spacing",
            "list",
            "level",
        ],
        "add_paragraph" => &["text", "after"],
        "add_image" => &["after", "image", "width", "height", "anchor"],
        "add_table" => &["after", "headers", "rows"],
        "insert_table_row" => &["table", "row", "position"],
        "delete_table_row" => &["table", "row"],
        "insert_table_column" => &["table", "column", "position", "width"],
        "delete_table_column" => &["table", "column"],
        "merge_table_cells" => &["table", "from", "to"],
        "split_table_cell" => &["table", "row", "column"],
        "page_setup" => &[
            "section",
            "size",
            "orientation",
            "margins",
            "columns",
            "start",
        ],
        "section_break" => &[
            "after",
            "size",
            "orientation",
            "margins",
            "columns",
            "start",
        ],
        "anchor_image" => &["picture", "anchor"],
        "add_comment" => &["text", "author", "initials", "date", "find", "reply_to"],
        "edit_comment" => &["comment", "text", "author", "initials", "date"],
        "remove_comment" => &["comment"],
        "accept_revisions" | "reject_revisions" => &["revisions"],
        _ => return None,
    })
}

/// Refuse a property a Word edit states that the operation does not apply, naming a selector the
/// operation does not take in its own sentence.
fn refuse_edit_properties(edit: &Value) -> Result<(), Failure> {
    let Some(object) = edit.as_object() else {
        return Ok(());
    };
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    let Some(keys) = allowed_keys(op) else {
        return Ok(());
    };
    let mut allowed: Vec<&str> = EDIT_COMMON.iter().chain(keys).copied().collect();
    if takes_occurrence(op) {
        allowed.push("occurrence");
    }
    if takes_cell(op) {
        allowed.push("cell");
    }
    let marks = &vocabulary().marks;
    let op_quoted = quoted(op);
    for (key, value) in object {
        if value.is_null() || allowed.contains(&key.as_str()) {
            continue;
        }
        let failure = match key.as_str() {
            "occurrence" => marks.format("edit_docx_selector_occurrence", &[("op", &op_quoted)]),
            "cell" if matches!(op, "page_setup" | "section_break") => {
                marks.format("edit_docx_page_cell", &[("op", &op_quoted)])
            }
            "cell" => marks.format("edit_docx_selector_cell", &[("op", &op_quoted)]),
            _ => marks.format(
                "edit_property_unknown",
                &[("what", "the edit"), ("name", key)],
            ),
        };
        return Err(Failure::usage(failure));
    }
    Ok(())
}

/// Carry out the Word edits, in the order the call states them, and raise the note a document with
/// revisions tracking switched on owes when the call changed something.
///
/// # Errors
///
/// An edit the package cannot carry out: a fragment the story does not hold, a part it cannot write
/// into, a heading the table of contents lists. The refusal is the vocabulary's own sentence.
#[expect(
    clippy::too_many_lines,
    reason = "every edit's target, story and selector is resolved in one place"
)]
pub(super) fn edit(editor: &mut Editor, edits: &[Value]) -> Result<(), Failure> {
    let mut changed = false;
    let mut working = target::Working::default();
    for edit in edits {
        let generation = editor.generation();
        refuse_edit_properties(edit)?;
        let target = target::Target::parse(edit)?;
        let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
        let story_kind = target.story.kind;
        if story_kind != target::StoryKind::Body {
            let story = story_kind.label(target.story.number.unwrap_or(1));
            let refusal = if matches!(op, "page_setup" | "section_break") {
                Some(vocabulary().marks.format(
                    "edit_docx_page_story",
                    &[("op", &quoted(op)), ("story", &story)],
                ))
            } else if matches!(op, "edit_comment" | "remove_comment") {
                Some(vocabulary().marks.format(
                    "edit_docx_comment_story",
                    &[("op", &quoted(op)), ("story", &story)],
                ))
            } else {
                None
            };
            if let Some(reason) = refusal {
                return Err(Failure::usage(reason));
            }
        }
        let resolved_cell = if let Some(cell_selector) = target.cell {
            Some(target::resolve_cell(editor, &mut working, &cell_selector)?)
        } else {
            None
        };
        let resolved = target::resolve_story(
            editor,
            &mut working,
            &target.story,
            resolved_cell.is_none() && !matches!(op, "accept_revisions" | "reject_revisions"),
        )?;
        let story_scope = resolved.scope;
        let miss = match (&target.cell, &resolved_cell) {
            (Some(_), Some(resolved_cell)) => vocabulary().marks.format(
                "edit_docx_cell_scope",
                &[
                    ("story", &resolved.label),
                    ("table", &resolved_cell.table.number.to_string()),
                    ("row", &resolved_cell.cell.row.to_string()),
                    ("column", &resolved_cell.cell.column.to_string()),
                ],
            ),
            _ => resolved.label.clone(),
        };
        let scope = if let Some(resolved_cell) = resolved_cell {
            let inside_story = resolved_cell.table.part == resolved.part
                && story_scope.is_none_or(|(start, end)| {
                    start <= resolved_cell.table.span.0 && resolved_cell.table.span.1 <= end
                });
            if !inside_story {
                return Err(Failure::usage(
                    vocabulary().marks.get("edit_docx_cell_story").to_string(),
                ));
            }
            Some(resolved_cell.cell.span)
        } else {
            story_scope
        };
        let part = resolved.part.clone();
        let current = working.text_or_empty(editor, &part)?;
        let document = working.text_or_empty(editor, DOCX_DOCUMENT)?;
        if !working.was_read(&part) {
            editor.charge(super::code_units(&current))?;
        }
        let (edited, occurrences) = apply_scoped(
            editor,
            &mut working,
            &part,
            &current,
            &document,
            &resolved.label,
            &miss,
            story_scope,
            scope,
            edit,
            &target,
        )?;
        let part_changed = edited != current;
        if part_changed && let Some(slot) = working.load(editor, &part)? {
            *slot = edited;
        }
        let marks = &vocabulary().marks;
        for (named, count, unit) in [
            (
                target.named_occurrence,
                occurrences,
                SelectorUnit::Occurrence,
            ),
            (
                target.named_cell,
                u64::from(part_changed),
                SelectorUnit::Cell,
            ),
            (
                target.named_story,
                u64::from(part_changed),
                SelectorUnit::Story,
            ),
        ] {
            if named {
                let unit = unit.label(usize::try_from(count).unwrap_or(usize::MAX));
                editor.note(
                    marks.format(
                        "edit_selector_changed",
                        &[("count", &count.to_string()), ("unit", unit)],
                    ),
                    false,
                );
            }
        }
        working.commit(editor)?;
        changed = changed || editor.generation() != generation;
        // The comment and revision ops write companion parts directly, so the working copy of a
        // story they may have touched is no longer the package's.
        if matches!(
            op,
            "add_comment"
                | "edit_comment"
                | "remove_comment"
                | "accept_revisions"
                | "reject_revisions"
        ) {
            working.sync_direct_writes(editor);
        }
    }
    let has_cached = changed && cached_results(editor, &mut working)?;
    if changed && tracked_changes_on(editor, &mut working)? {
        editor.note(
            vocabulary().marks.get("note_docx_tracked_on").to_string(),
            false,
        );
    }
    if changed && has_cached {
        editor.note(
            vocabulary()
                .marks
                .get("note_docx_contents_stale")
                .to_string(),
            false,
        );
    }
    Ok(())
}

/// Whether any story part holds cached contents or page-reference results an edit does not
/// recompute.
fn cached_results(editor: &mut Editor, working: &mut target::Working) -> Result<bool, Failure> {
    for name in target::reading_order_parts(editor, working)? {
        let Some(text) = working.scan_text(editor, &name)? else {
            continue;
        };
        if contents::docx_has_cached_fields(&text) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the document's settings part turns recorded revisions on.
fn tracked_changes_on(editor: &mut Editor, working: &mut target::Working) -> Result<bool, Failure> {
    let part = find::document_part(editor, working, "/settings", DOCX_SETTINGS_PART)?
        .unwrap_or_else(|| DOCX_SETTINGS_PART.to_string());
    let Some(settings) = editor.read_skippable(&part)? else {
        return Ok(false);
    };
    Ok(states_track_revisions(&settings))
}

/// Whether a settings part states `<w:trackRevisions>` as on.
fn states_track_revisions(settings: &str) -> bool {
    xml::local_element_pattern("trackRevisions")
        .find_iter(settings)
        .any(
            |found| match xml::local_attribute_value(found.as_str(), "val") {
                None => true,
                Some(value) => !OFF_VALUES.contains(&value),
            },
        )
}

/// One docx edit applied to `xml`, in a working set the caller may already hold.
#[cfg(test)]
fn apply(
    editor: &mut Editor,
    working: Option<&mut target::Working>,
    xml_text: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let target = target::Target::parse(edit)?;
    let mut owned = target::Working::default();
    let working = working.unwrap_or(&mut owned);
    apply_in(
        editor,
        working,
        DOCX_DOCUMENT,
        xml_text,
        xml_text,
        xml_text,
        "the body",
        "the body",
        None,
        None,
        edit,
        &target,
    )
    .map(|(edited, _)| edited)
}

/// One edit applied inside `scope` of `part_text`, splicing the result back, with how many
/// occurrences a text edit changed.
#[expect(
    clippy::too_many_arguments,
    reason = "a scoped edit carries its part, its story, its scope and its selectors"
)]
fn apply_scoped(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
    document: &str,
    story: &str,
    miss: &str,
    story_scope: Option<(usize, usize)>,
    scope: Option<(usize, usize)>,
    edit: &Value,
    target: &target::Target,
) -> Result<(String, u64), Failure> {
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    if matches!(op, "page_setup" | "section_break") {
        let out = if op == "page_setup" {
            page::page_setup_edit(part_text, edit)?
        } else {
            page::section_break_edit(part_text, edit)?
        };
        return Ok((out, 0));
    }
    if let Some(out) = table_ops::apply(editor, working, part, part_text, story, scope, edit)? {
        return Ok((out, 0));
    }
    let (start, end) = scope.unwrap_or((0, part_text.len()));
    let original_fragment = &part_text[start..end];
    let expanded = xml::paired_root(original_fragment);
    let fragment = expanded.as_deref().unwrap_or(original_fragment);
    let (edited, occurrences) = apply_in(
        editor,
        working,
        part,
        part_text,
        fragment,
        document,
        story,
        miss,
        story_scope,
        scope,
        edit,
        target,
    )?;
    if edited == fragment {
        return Ok((part_text.to_string(), occurrences));
    }
    if scope.is_none()
        || (op == "add_comment"
            && story_kind_of_root(xml::root_local(part_text).as_deref())
                == Some(StoryKind::Comment))
    {
        return Ok((edited, occurrences));
    }
    Ok((
        format!("{}{}{}", &part_text[..start], edited, &part_text[end..]),
        occurrences,
    ))
}

/// Every match of `find` in a part's paragraphs, as the paragraph's offset in the part and the
/// match's offset in its joined text, in document order.
fn match_sites(xml_text: &str, find: &str) -> Result<Vec<(usize, usize)>, Failure> {
    let paragraphs = text::docx_paragraph_texts(xml_text)?;
    let mut sites = Vec::new();
    for paragraph in paragraphs {
        for (start, _) in text::occurrences(&paragraph.text, find) {
            sites.push((paragraph.start, start));
        }
    }
    Ok(sites)
}

/// Where an insertion lands relative to its anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Position {
    Before,
    After,
}

impl Position {
    pub(super) fn is_before(self) -> bool {
        self == Self::Before
    }
}

/// The insertion position an edit names, defaulting to the vocabulary's default.
fn edit_position(value: Option<&Value>) -> Result<Position, Failure> {
    let positions = crate::vocabulary::insert_positions();
    let position = match value.filter(|value| !value.is_null()) {
        None => crate::vocabulary::insert_position_default().clone(),
        Some(value) => value
            .as_str()
            .map_or_else(|| stringified(Some(value)), str::to_string),
    };
    let Some(stated) = positions.iter().find(|stated| stated.word == position) else {
        return Err(Failure::usage(
            vocabulary()
                .marks
                .format("edit_docx_position", &[("value", &stringified(value))]),
        ));
    };
    Ok(if stated.before {
        Position::Before
    } else {
        Position::After
    })
}

/// Write `replacement` into the cell `xml_text` holds, under the cell selector's relaxed empty
/// find. The caller hands the cell in its paired form (a self-closing cell opened first), and the
/// inserted elements take `prefix`, the cell fragment's word prefix.
fn write_into_empty_cell(
    xml_text: &str,
    replacement: &str,
    prefix: &str,
) -> Result<String, Failure> {
    let escaped = xml::xml_escape(replacement);
    let run = |prefix: &str| {
        format!("<{prefix}r><{prefix}t xml:space=\"preserve\">{escaped}</{prefix}t></{prefix}r>")
    };
    let Some(cell) = xml::element_edges_local(xml_text, "tc") else {
        return Err(Failure::engine());
    };
    let close = cell.close.unwrap_or(xml_text.len());
    let body = &xml_text[cell.body_start..close];
    if let Some(paragraph) = xml::direct_child(body, "p") {
        let start = cell.body_start.saturating_add(paragraph.start);
        let end = cell.body_start.saturating_add(paragraph.end);
        let element = &xml_text[start..end];
        let paragraph_prefix = xml::tag_prefix(element);
        let Some(edges) = xml::element_edges_local(element, "p") else {
            return Err(Failure::engine());
        };
        if edges.self_closing {
            let open = xml::open_to_paired(edges.open);
            return Ok(xml::replace_span(
                xml_text,
                (start, end),
                &format!("{open}{}</{paragraph_prefix}p>", run(&paragraph_prefix)),
            ));
        }
        let Some(close_at) = edges.close else {
            return Err(Failure::engine());
        };
        let at = start.saturating_add(close_at);
        return Ok(format!(
            "{}{}{}",
            &xml_text[..at],
            run(&paragraph_prefix),
            &xml_text[at..]
        ));
    }
    let paragraph = format!("<{prefix}p>{}</{prefix}p>", run(prefix));
    Ok(format!(
        "{}{paragraph}{}",
        &xml_text[..close],
        &xml_text[close..]
    ))
}

#[expect(
    clippy::too_many_lines,
    reason = "every sub-operation is dispatched in one place"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "an edit carries the part it writes, the story it names and the selectors it states"
)]
fn apply_in(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
    xml_text: &str,
    document: &str,
    story: &str,
    miss: &str,
    story_scope: Option<(usize, usize)>,
    scope: Option<(usize, usize)>,
    edit: &Value,
    target: &target::Target,
) -> Result<(String, u64), Failure> {
    let marks = &vocabulary().marks;
    let dialect = Dialect::of(part_text);
    let word = fragment_word_prefix(part_text, xml_text, dialect);
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    match op {
        "anchor_image" => {
            let out = anchor::anchor_image(
                part, part_text, xml_text, scope, edit, miss, editor, working, document,
            )?;
            return Ok((out, 0));
        }
        "add_image" => {
            return blocks::add_image(
                editor, working, part, xml_text, part_text, scope, document, edit, miss,
            )
            .map(|out| (out, 0));
        }
        "add_table" => {
            return blocks::add_table(
                editor, working, part, xml_text, part_text, scope, document, edit, miss,
            )
            .map(|out| (out, 0));
        }
        "add_comment" => {
            return comments::add_comment(
                editor, working, part, part_text, xml_text, scope, document, miss, edit,
            )
            .map(|out| (out, 0));
        }
        "edit_comment" | "remove_comment" => {
            return if op == "edit_comment" {
                comments::edit_comment(editor, working, xml_text, document, edit)
            } else {
                comments::remove_comment(editor, working, xml_text, document, edit)
            }
            .map(|out| (out, 0));
        }
        "accept_revisions" | "reject_revisions" => {
            let only = Some((part, scope, xml_text));
            return if op == "accept_revisions" {
                revisions::accept_in(editor, working, document, edit, only, story)
            } else {
                revisions::reject_in(editor, working, document, edit, only, story)
            }
            .map(|out| (out, 0));
        }
        _ => {}
    }
    // The table of contents, read once for the ops that refuse or report against it. `format_text`
    // changes no text and no level, so it never pays for the scan.
    let listed = op != "format_text" && contents::docx_has_contents(document);
    if op == "add_paragraph" {
        return blocks::add_paragraph(editor, xml_text, part_text, edit, listed, miss)
            .map(|out| (out, 0));
    }
    let find = edit_text(edit.get("find"), "find")?;
    if find.is_empty() {
        if target.cell.is_some()
            && matches!(op, "replace_text" | "insert_text")
            && !text::docx_paragraph_texts(xml_text)?
                .iter()
                .any(|paragraph| !paragraph.text.is_empty())
        {
            if let target::Occurrence::One(number) = target.occurrence
                && number != 1
            {
                return Err(Failure::usage(marks.format(
                    "edit_docx_occurrence_absent",
                    &[
                        ("find", &quoted(&find)),
                        ("number", &number.to_string()),
                        ("count", "1"),
                        ("s", ""),
                    ],
                )));
            }
            let replacement = if op == "insert_text" {
                let insert = edit_text(edit.get("insert"), "insert")?;
                if insert.is_empty() {
                    return Err(Failure::usage(
                        marks.get("edit_docx_insert_empty").to_string(),
                    ));
                }
                edit_position(edit.get("position"))?;
                insert
            } else {
                edit_text(edit.get("replace"), "replace")?
            };
            if replacement.is_empty() {
                return Err(Failure::usage(
                    marks.get("edit_docx_find_empty").to_string(),
                ));
            }
            refuse_fragment_revisions(
                editor,
                working,
                part,
                part_text,
                scope.unwrap_or((0, part_text.len())),
            )?;
            return Ok((write_into_empty_cell(xml_text, &replacement, &word)?, 1));
        }
        return Err(Failure::usage(
            marks.get("edit_docx_find_empty").to_string(),
        ));
    }
    if matches!(
        op,
        "replace_text"
            | "insert_text"
            | "remove_text"
            | "format_text"
            | "remove_paragraph"
            | "format_paragraph"
    ) {
        refuse_inside_revisions(
            editor,
            working,
            part,
            part_text,
            scope.map_or(0, |(start, _)| start),
            xml_text,
            &find,
        )?;
    }
    let occurrence_site = match target.occurrence {
        target::Occurrence::One(number) => {
            let (story_start, story_end) = story_scope.unwrap_or((0, part_text.len()));
            let sites = match_sites(&part_text[story_start..story_end], &find)?;
            let index = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
            let Some((paragraph, offset)) = sites.get(index).copied() else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_occurrence_absent",
                    &[
                        ("find", &quoted(&find)),
                        ("number", &number.to_string()),
                        ("count", &sites.len().to_string()),
                        ("s", crate::support::plural(sites.len())),
                    ],
                )));
            };
            let paragraph = paragraph.saturating_add(story_start);
            let (edit_start, edit_end) = scope.unwrap_or((0, part_text.len()));
            if paragraph >= edit_start && paragraph < edit_end {
                Some((paragraph - edit_start, offset))
            } else {
                return Err(Failure::usage(marks.format(
                    "edit_docx_occurrence_outside_cell",
                    &[
                        ("find", &quoted(&find)),
                        ("number", &number.to_string()),
                        ("story", story),
                    ],
                )));
            }
        }
        target::Occurrence::All => None,
    };
    let selected = if matches!(op, "remove_paragraph" | "format_paragraph") {
        occurrence_site.map(|(paragraph, _)| paragraph)
    } else {
        None
    };
    let single = matches!(target.occurrence, target::Occurrence::One(_));
    if op == "remove_paragraph" {
        let (out, matched) = text::remove_paragraphs(
            xml_text,
            &find,
            &mut |message, loss| editor.note(message, loss),
            listed,
            selected,
        )?;
        if matched == 0 {
            return Err(Failure::usage(find::docx_find_refusal(
                xml_text, &find, false, miss, &word,
            )?));
        }
        let count = if single { 1 } else { matched };
        return Ok((out, count));
    }
    if op == "format_paragraph" {
        let (out, matched) = format::format_paragraph(
            editor, working, xml_text, &word, dialect, edit, &find, listed, selected, miss,
        )?;
        let count = if single { 1 } else { matched };
        return Ok((out, count));
    }
    if !["replace_text", "insert_text", "remove_text", "format_text"].contains(&op) {
        return Err(Failure::usage(
            marks.format("edit_docx_unknown", &[("op", &quoted(op))]),
        ));
    }
    let format = run_format(edit, op)?;
    let replacement = match op {
        "replace_text" => edit_text(edit.get("replace"), "replace")?,
        "insert_text" => {
            let insert = edit_text(edit.get("insert"), "insert")?;
            if insert.is_empty() {
                return Err(Failure::usage(
                    marks.get("edit_docx_insert_empty").to_string(),
                ));
            }
            let position = edit_position(edit.get("position"))?;
            if position.is_before() {
                format!("{insert}{find}")
            } else {
                format!("{find}{insert}")
            }
        }
        _ => String::new(),
    };
    let mut inserted = false;
    let mut matched = 0usize;
    let mut spilled = false;
    let out = text::map_paragraphs(xml_text, &mut |base, element, excluded| {
        let runs = text::docx_runs(element, excluded);
        let mut offsets = text::occurrences(&text::joined(&runs.slots), &find);
        if let Some((site_paragraph, site_offset)) = occurrence_site {
            if base != site_paragraph {
                return Ok(None);
            }
            offsets.retain(|(start, _)| *start == site_offset);
        }
        if offsets.is_empty() {
            return Ok(None);
        }
        if listed && contents::toc_listed(element) {
            return Err(contents::refuse_listed_heading(&find));
        }
        inserted = true;
        matched = matched.saturating_add(offsets.len());
        if op == "format_text" {
            // Each run's own extent in the joined text, from the slots it holds.
            let mut extents: std::collections::HashMap<usize, (usize, usize)> =
                std::collections::HashMap::new();
            let mut walked = 0usize;
            for slot in &runs.slots {
                let length = slot.chars();
                extents
                    .entry(slot.run)
                    .and_modify(|extent| extent.1 = walked.saturating_add(length))
                    .or_insert((walked, walked.saturating_add(length)));
                walked = walked.saturating_add(length);
            }
            let mut run_indices = Vec::new();
            for (start, end) in &offsets {
                let (first, _) = text::locate_slot(&runs.slots, *start, false);
                let (last, _) = text::locate_slot(&runs.slots, *end, true);
                for index in first..=last {
                    if let Some(slot) = runs.slots.get(index) {
                        run_indices.push(slot.run);
                    }
                }
                if extents
                    .get(&runs.slots[first].run)
                    .is_some_and(|extent| extent.0 < *start)
                    || extents
                        .get(&runs.slots[last].run)
                        .is_some_and(|extent| extent.1 > *end)
                {
                    spilled = true;
                }
            }
            run_indices.sort_unstable();
            run_indices.dedup();
            let formatted = format::format_runs(element, &runs.runs, &run_indices, &format, &word);
            marks::note_unnamed(element, &formatted.spans, &mut |message, loss| {
                editor.note(message, loss);
            });
            return Ok(Some(formatted.xml));
        }
        let markup = text::Markup::Word { prefix: &word };
        text::require_no_bridged_markup(element, &runs.slots, &offsets, &find, markup)?;
        let written = text::replace_occurrences(
            element,
            &runs.runs,
            &runs.slots,
            &offsets,
            &replacement,
            &mut |message, loss| editor.note(message, loss),
            markup,
        );
        marks::note_unnamed(element, &written.spans, &mut |message, loss| {
            editor.note(message, loss);
        });
        Ok(Some(written.xml))
    })?;
    if !inserted {
        return Err(Failure::usage(find::docx_find_refusal(
            xml_text, &find, false, miss, &word,
        )?));
    }
    if let Some(font) = format.font.as_deref() {
        format::ensure_font_in_table(editor, working, font, Dialect::of(document))?;
    }
    if op == "format_text" && matched > 1 {
        editor.note(
            marks.format(
                "note_docx_matched_times",
                &[("count", &matched.to_string())],
            ),
            false,
        );
    }
    if spilled {
        editor.note(marks.get("note_docx_partial_run").to_string(), false);
    }
    Ok((out, u64::try_from(matched).unwrap_or(u64::MAX)))
}

/// The refusal a content edit earns when it lands inside an unaccepted tracked revision.
fn revision_refusal(count: usize, kinds: &[&str]) -> Failure {
    Failure::usage(vocabulary().marks.format(
        "edit_revision_inside",
        &[
            ("count", &count.to_string()),
            ("s", crate::support::plural(count)),
            ("kinds", &kinds.join(", ")),
        ],
    ))
}

/// Refuse a content edit whose matched text lands inside an unaccepted tracked revision, naming
/// the revisions it found — their count and kinds.
fn refuse_inside_revisions(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
    base: usize,
    xml_text: &str,
    find: &str,
) -> Result<(), Failure> {
    let analysis = analyze_revisions(editor, working, part, part_text)?;
    if analysis.unaccepted().is_none() {
        return Ok(());
    }
    let mut spans = Vec::new();
    if xml_text != part_text {
        editor.charge(super::code_units(xml_text))?;
    }
    text::map_paragraphs(xml_text, &mut |start, element, excluded| {
        let runs = text::docx_runs(element, excluded);
        for (match_start, match_end) in text::occurrences(&text::joined(&runs.slots), find) {
            let (first, _) = text::locate_slot(&runs.slots, match_start, false);
            let (last, _) = text::locate_slot(&runs.slots, match_end, true);
            let (Some(first_slot), Some(last_slot)) = (runs.slots.get(first), runs.slots.get(last))
            else {
                continue;
            };
            spans.push((
                base.saturating_add(start).saturating_add(first_slot.start),
                base.saturating_add(start).saturating_add(last_slot.end),
            ));
        }
        Ok(None)
    })?;
    spans.sort_unstable();
    if let Some((count, kinds)) = analysis.unaccepted_in_any(&spans) {
        return Err(revision_refusal(count, &kinds));
    }
    Ok(())
}

/// Refuse a fragment that lies inside an unaccepted tracked revision.
fn refuse_fragment_revisions(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
    span: (usize, usize),
) -> Result<(), Failure> {
    let analysis = analyze_revisions(editor, working, part, part_text)?;
    if let Some((count, kinds)) = analysis.unaccepted_in_any(&[span]) {
        return Err(revision_refusal(count, &kinds));
    }
    Ok(())
}

/// Analyze one part's revisions, charging its walk once.
fn analyze_revisions(
    editor: &mut Editor,
    working: &mut target::Working,
    part: &str,
    part_text: &str,
) -> Result<revisions::Analysis, Failure> {
    editor.charge(super::code_units(part_text))?;
    revisions::Analysis::new_with(editor, working, part, part_text)
}

/// The run formatting a `format_text` request names, with its values normalized.
fn run_format(edit: &Value, op: &str) -> Result<format::RunFormat, Failure> {
    let marks = &vocabulary().marks;
    let flag = |name: &str| {
        edit.get(name)
            .filter(|value| !value.is_null())
            .map(js_truthy)
    };
    let mut format = format::RunFormat {
        bold: flag("bold"),
        italic: flag("italic"),
        underline: flag("underline"),
        strike: flag("strike"),
        size: None,
        color: None,
        font: None,
    };
    if op != "format_text" {
        return Ok(format);
    }
    if format.bold.is_none()
        && format.italic.is_none()
        && format.underline.is_none()
        && format.strike.is_none()
        && edit.get("size").is_none_or(Value::is_null)
        && edit.get("color").is_none_or(Value::is_null)
        && edit.get("font").is_none_or(Value::is_null)
    {
        return Err(Failure::usage(
            marks.get("edit_docx_format_no_property").to_string(),
        ));
    }
    if let Some(value) = edit.get("size").filter(|value| !value.is_null()) {
        let span = crate::vocabulary::text_size_points();
        let Some(size) = value.as_f64().filter(|size| in_span(*size, span)) else {
            return Err(Failure::usage(marks.format(
                "edit_size_span",
                &[
                    ("bounds", &span_bounds(span)),
                    ("value", &stringified(Some(value))),
                ],
            )));
        };
        format.size = Some(js_number(js_round(size * 2.0)));
    }
    if let Some(value) = edit.get("color").filter(|value| !value.is_null()) {
        format.color = Some(super::hex_digits(Some(value))?.to_uppercase());
    }
    if let Some(value) = edit.get("font").filter(|value| !value.is_null()) {
        let name = edit_text(Some(value), "font")?;
        let max = *crate::vocabulary::font_name_max();
        let length = u64::try_from(name.chars().count()).unwrap_or(u64::MAX);
        if name.is_empty() {
            return Err(Failure::usage(marks.get("edit_font_empty").to_string()));
        }
        if length > max {
            return Err(Failure::usage(marks.format(
                "edit_font_too_long",
                &[("max", &max.to_string()), ("length", &length.to_string())],
            )));
        }
        if name.chars().any(char::is_control) {
            return Err(Failure::usage(
                marks.format("edit_docx_font_control", &[("value", &quoted(&name))]),
            ));
        }
        if name.starts_with('+') {
            return Err(Failure::usage(
                marks.format("edit_docx_font_theme", &[("value", &quoted(&name))]),
            ));
        }
        format.font = Some(name);
    }
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraphs(xml_text: &str) -> Vec<String> {
        text::docx_paragraph_texts(xml_text)
            .expect("the paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect()
    }

    fn attr(xml_text: &str, element: &str, name: &str) -> Option<String> {
        xml::first_element(xml_text, element)
            .and_then(|found| xml::attribute_value(&found.text, name).map(str::to_string))
    }
    use crate::testing::{opened_docx, opened_edit_docx};

    #[test]
    fn every_prefix_the_dialect_writes_states_both_spellings() {
        // `Dialect::Strict` reads the second URI of the entry it names, and the vocabulary answers
        // a missing one by panicking with the namespace: this is what holds that an edit can be
        // asked for either dialect of every prefix it writes.
        let namespaces = &crate::vocabulary::vocabulary().namespaces;
        for prefix in ["w", "r", "wp", "a", "pic"] {
            let uris = namespaces.uris(prefix);
            assert_eq!(
                uris.len(),
                2,
                "`{prefix}` states a transitional and a strict spelling"
            );
            assert_ne!(
                uris[0], uris[1],
                "`{prefix}` states two different spellings"
            );
        }
    }

    /// A body whose paragraphs are nested `depth` levels deep, with one text-bearing paragraph at
    /// the bottom.
    fn nested(depth: usize) -> String {
        let mut xml = String::from("<w:body>");
        for _ in 1..depth {
            xml.push_str("<w:p>");
        }
        xml.push_str("<w:p><w:r><w:t>deep</w:t></w:r></w:p>");
        for _ in 1..depth {
            xml.push_str("</w:p>");
        }
        xml.push_str("</w:body>");
        xml
    }

    #[test]
    fn a_settings_part_that_turns_revisions_on_is_read_in_every_spelling() {
        for on in [
            "<w:settings><w:trackRevisions/></w:settings>",
            "<w:settings><w:trackRevisions w:val=\"true\"/></w:settings>",
            "<w:settings><w:trackRevisions w:val=\"on\"/></w:settings>",
        ] {
            assert!(states_track_revisions(on), "{on}");
        }
        for off in [
            "<w:settings><w:trackRevisions w:val=\"false\"/></w:settings>",
            "<w:settings><w:trackRevisions w:val=\"0\"/></w:settings>",
            "<w:settings><w:trackRevisions w:val=\"off\"/></w:settings>",
            "<w:settings/>",
        ] {
            assert!(!states_track_revisions(off), "{off}");
        }
    }

    #[test]
    fn a_miss_past_the_budget_is_refused_rather_than_answered_as_not_found() {
        // A miss reads the parts a fragment it did not find in the body may live in, and a read
        // that takes the call past its budget throws: a swallowed refusal would
        // answer "not found" for a call the caller has to split.
        let (mut editor, _directory) = opened_edit_docx();
        let body = editor
            .read(DOCX_DOCUMENT)
            .expect("a walk")
            .expect("a body part");
        editor.work = vocabulary().limits.edit_work_max_code_units;
        let failure = apply(
            &mut editor,
            None,
            &body,
            &serde_json::json!({ "op": "replace_text", "find": "nowhere", "replace": "x" }),
        )
        .expect_err("the budget refusal");
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_body_nested_deeper_than_the_engine_walks_is_refused() {
        let max = vocabulary().engine.paragraph_nesting_max;
        assert!(text::walk_roots(&nested(max)).is_ok(), "the bound itself");
        let reason = vocabulary().marks.format(
            "edit_docx_nested",
            &[("depth", &(max + 1).to_string()), ("max", &max.to_string())],
        );
        let refusal = text::walk_roots(&nested(max + 1)).expect_err("a refusal");
        assert_eq!(refusal.reason, reason);
        assert_eq!(refusal.class, "internal", "{refusal:?}");
        // A body that opens paragraphs and never closes them holds that many open at once, which is
        // what the sentence states: the measure is the open count, not a nesting the markup lacks.
        let unclosed = format!(
            "<w:body>{}<w:p><w:r><w:t>deep</w:t></w:r></w:p></w:body>",
            "<w:p>".repeat(max)
        );
        assert_eq!(
            text::walk_roots(&unclosed).expect_err("a refusal").reason,
            reason
        );
        // The shape the cap exists for — thousands of levels — is refused by one linear scan rather
        // than walked, which is what makes the answer bounded rather than a hang.
        let thousands = 20_000;
        assert_eq!(
            text::walk_roots(&nested(thousands))
                .expect_err("a refusal")
                .reason,
            vocabulary().marks.format(
                "edit_docx_nested",
                &[("depth", &thousands.to_string()), ("max", &max.to_string())]
            )
        );
    }

    #[test]
    fn the_nesting_cap_is_raised_where_the_walk_starts() {
        // The cap is the walk's own refusal, so it is raised after the sub-operation has been
        // recognised: a request that never walks the body answers its own refusal first.
        let max = vocabulary().engine.paragraph_nesting_max;
        let (mut editor, _directory) = opened_edit_docx();
        let failure = apply(
            &mut editor,
            None,
            &nested(max + 1),
            &serde_json::json!({ "op": "no_such_op", "find": "deep" }),
        )
        .expect_err("a refusal");
        assert!(failure.reason.contains("no_such_op"), "{failure:?}");
        // A body this deep is refused by both the recursive walk and the scan that reads every
        // paragraph's own text, which are the two places a nested body costs more than linear time.
        let reason = vocabulary().marks.format(
            "edit_docx_nested",
            &[("depth", &(max + 1).to_string()), ("max", &max.to_string())],
        );
        for edit in [
            serde_json::json!({ "op": "replace_text", "find": "deep", "replace": "x" }),
            serde_json::json!({ "op": "remove_paragraph", "find": "deep" }),
            serde_json::json!({ "op": "add_paragraph", "after": "deep", "text": "x" }),
            serde_json::json!({ "op": "add_image", "after": "deep" }),
        ] {
            let failure = apply(&mut editor, None, &nested(max + 1), &edit).expect_err("a refusal");
            assert_eq!(failure.reason, reason, "{edit}");
        }
    }

    #[test]
    fn a_deeply_nested_story_part_notes_only_that_part() {
        let (mut editor, _directory) = opened_edit_docx();
        let max = vocabulary().limits.xml_element_depth_max;
        let header = format!(
            concat!(
                r#"<w:hdr "#,
                crate::docx_test_namespaces!(),
                r#"><w:p><w:r><w:t>Deep header</w:t></w:r></w:p>{}{}</w:hdr>"#,
            ),
            "<w:p>".repeat(max),
            "</w:p>".repeat(max),
        );
        editor
            .part_edit("word/header1.xml", |_| Ok(header))
            .expect("a deep header");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "story": { "kind": "header" },
                "find": "Deep header",
                "replace": "Changed header",
            })],
        )
        .expect("a header edit");
        assert!(
            editor
                .notes
                .contains(&crate::support::too_deep_note("word/header1.xml")),
            "{:?}",
            editor.notes
        );
        assert!(
            !editor
                .notes
                .contains(&crate::support::too_deep_note(DOCX_DOCUMENT)),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn a_deep_body_notes_its_depth_on_a_successful_edit() {
        let (mut editor, _directory) = opened_edit_docx();
        let max = vocabulary().limits.xml_element_depth_max;
        let deep = nested(max + 1);
        let inner = deep
            .strip_prefix("<w:body>")
            .and_then(|text| text.strip_suffix("</w:body>"))
            .expect("a nested body");
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                let start = text.find("<w:body>").expect("a body") + "<w:body>".len();
                let end = text.find("</w:body>").expect("a body close");
                Ok(format!("{}{inner}{}", &text[..start], &text[end..]))
            })
            .expect("a deep body");
        edit(
            &mut editor,
            &[serde_json::json!({ "op": "replace_text", "find": "deep", "replace": "x" })],
        )
        .expect("a deep body edit");
        assert!(
            editor
                .notes
                .contains(&crate::support::too_deep_note(DOCX_DOCUMENT)),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn a_zero_change_story_selector_reports_plural_stories() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "story": { "kind": "header" },
                "find": "Header text",
                "replace": "Header text",
            })],
        )
        .expect("a no-op header edit");
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note == "[changed 0 stories]"),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn an_edit_the_surface_never_routes_is_refused_by_name() {
        // The refusal names the sub-operation it does not know, so
        // this is a refusal the caller can fix rather than an engine defect.
        let (mut editor, _directory) = opened_edit_docx();
        let body = editor
            .read(DOCX_DOCUMENT)
            .expect("a walk")
            .expect("a body part");
        let failure = apply(
            &mut editor,
            None,
            &body,
            &serde_json::json!({ "op": "no_such_op", "find": "Alpha" }),
        )
        .expect_err("a refusal");
        assert!(failure.reason.contains("no_such_op"), "{failure:?}");
    }

    #[test]
    fn an_edit_inside_two_revisions_names_both() {
        let (mut editor, _directory) = opened_edit_docx();
        let body = concat!(
            r#"<w:body "#,
            crate::docx_test_namespaces!(),
            r#"><w:p>"#,
            r#"<w:ins w:id="1" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins>"#,
            r#"<w:ins w:id="2" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins>"#,
            r#"</w:p></w:body>"#,
        );
        let failure = apply(
            &mut editor,
            None,
            body,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("a refusal");
        assert_eq!(
            failure.reason,
            "the edit would land inside 2 unaccepted tracked changes: insertion"
        );
    }

    #[test]
    fn an_edit_inside_a_formatting_revision_is_refused() {
        let (mut editor, _directory) = opened_edit_docx();
        let body = concat!(
            r#"<w:body "#,
            crate::docx_test_namespaces!(),
            r#"><w:p><w:r><w:rPr>"#,
            r#"<w:rPrChange w:id="1" w:author="A"><w:rPr/></w:rPrChange>"#,
            r#"</w:rPr><w:t>Alpha</w:t></w:r></w:p></w:body>"#,
        );
        let failure = apply(
            &mut editor,
            None,
            body,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("a refusal");
        assert_eq!(
            failure.reason,
            "the edit would land inside 1 unaccepted tracked change: formatting change"
        );
    }

    #[test]
    fn a_content_edit_charges_its_revision_walks_against_the_budget() {
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = target::Working::default();
        working.ensure_session(&mut editor).expect("a session");
        let limit = vocabulary().limits.edit_work_max_code_units;
        let plain = concat!(
            r#"<w:body "#,
            crate::docx_test_namespaces!(),
            r#"><w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:body>"#
        );
        let units = u64::try_from(super::super::code_units(plain)).expect("a length");
        editor.work = limit.saturating_sub(units).saturating_add(1);
        let failure = apply(
            &mut editor,
            Some(&mut working),
            plain,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("the revision walk is charged");
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
        let revised = concat!(
            r#"<w:body "#,
            crate::docx_test_namespaces!(),
            r#"><w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins></w:p></w:body>"#
        );
        let units = u64::try_from(super::super::code_units(revised)).expect("a length");
        editor.work = limit.saturating_sub(units).saturating_add(1);
        let failure = apply(
            &mut editor,
            Some(&mut working),
            revised,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("the edit is charged once");
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_multi_edit_call_carries_each_edit_in_order() {
        let (mut editor, _directory) = opened_edit_docx();
        let edits = [
            serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "Beta" }),
            serde_json::json!({ "op": "replace_text", "find": "Beta", "replace": "Gamma" }),
        ];
        edit(&mut editor, &edits).expect("a carried-out call");
        let body = editor
            .read(DOCX_DOCUMENT)
            .expect("a walk")
            .expect("a body part");
        assert!(body.contains("Gamma"), "{body}");
        assert!(!body.contains("Alpha") && !body.contains("Beta"), "{body}");
    }

    #[test]
    fn a_story_selector_edits_the_story_it_names() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "story": { "kind": "header" },
                "find": "Header text here",
                "replace": "Changed header",
            })],
        )
        .expect("a header edit");
        let header = editor.peek("word/header1.xml").expect("the header part");
        assert!(text::spelled_text(&header).contains("Changed header"));
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Alpha paragraph one"));
        assert!(!text::spelled_text(&body).contains("Changed header"));
    }

    #[test]
    fn an_absent_story_named_by_kind_alone_is_created() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_strict());
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_paragraph",
                "story": { "kind": "header" },
                "text": "New header",
            })],
        )
        .expect("a created header");
        let header = editor
            .peek("word/header1.xml")
            .expect("the new header part");
        let paragraphs: Vec<String> = text::docx_paragraph_texts(&header)
            .expect("the header's paragraphs")
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect();
        assert_eq!(paragraphs, ["New header"]);
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let referenced = blocks::section_tag_spans(&body)
            .into_iter()
            .any(|(start, end)| {
                let section = &body[start..end];
                xml::element_parts(section, "w:sectPr")
                    .map(|parts| parts.body)
                    .and_then(|body| xml::direct_child(&body, "w:headerReference"))
                    .is_some()
            });
        assert!(referenced, "{body}");
    }

    #[test]
    fn an_occurrence_selects_one_match_across_the_story() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "paragraph",
                "replace": "PARA",
                "occurrence": 2,
            })],
        )
        .expect("a second occurrence");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let texts = paragraphs(&body);
        assert!(
            texts.iter().any(|text| text == "Beta PARA two"),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "Alpha paragraph one"),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "Gamma paragraph three"),
            "{texts:?}"
        );
    }

    #[test]
    fn a_cell_selector_edits_only_that_cell() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "cell": { "table": 1, "row": 1, "column": 1 },
                "find": "Header A",
                "replace": "Top A",
            })],
        )
        .expect("a cell edit");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Top A"));
        assert!(text::spelled_text(&body).contains("Header B"));
        assert!(text::spelled_text(&body).contains("Cell A"));
    }

    #[test]
    fn an_existing_picture_is_anchored_by_ordinal() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "anchor_image",
                "picture": 1,
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "none",
                    "behind": true,
                },
            })],
        )
        .expect("an anchored picture");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(xml::first_element(&body, "wp:anchor").is_some(), "{body}");
        assert_eq!(attr(&body, "wp:anchor", "simplePos").as_deref(), Some("0"));
        assert!(xml::first_element(&body, "wp:wrapNone").is_some(), "{body}");
    }

    #[test]
    fn an_anchored_image_without_an_after_paragraph_is_refused() {
        let (mut editor, _directory) = opened_edit_docx();
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_image",
                "image": "missing.png",
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 0 },
                    "vertical": { "relative": "page", "offset": 0 },
                    "wrap": "none",
                    "behind": false,
                },
            })],
        )
        .expect_err("no after paragraph");
        assert!(failure.reason.contains("after paragraph"), "{failure:?}");
    }

    #[test]
    fn an_image_added_and_anchored_in_one_call_is_numbered() {
        let (mut editor, directory) = opened_edit_docx();
        let image = directory.path().join("pic.png");
        std::fs::write(&image, crate::test_support::build::png()).expect("a png");
        edit(
            &mut editor,
            &[
                serde_json::json!({
                    "op": "add_image",
                    "after": "Alpha paragraph one",
                    "image": image.display().to_string(),
                }),
                serde_json::json!({
                    "op": "anchor_image",
                    "picture": 1,
                    "anchor": {
                        "horizontal": { "relative": "page", "offset": 0 },
                        "vertical": { "relative": "page", "offset": 0 },
                        "wrap": "none",
                        "behind": false,
                    },
                }),
            ],
        )
        .expect("an added and anchored picture");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(xml::first_element(&body, "wp:anchor").is_some(), "{body}");
    }

    #[test]
    fn a_body_scoped_revision_selector_counts_only_the_body() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace(
                    r#"<w:p><w:r><w:t xml:space="preserve">Alpha paragraph one</w:t></w:r></w:p>"#,
                    r#"<w:p><w:ins w:id="1" w:author="A"><w:r><w:t xml:space="preserve">Alpha paragraph one</w:t></w:r></w:ins></w:p>"#,
                ))
            })
            .expect("the body revision");
        editor
            .part_edit("word/header1.xml", |text| {
                Ok(text.replace(
                    "</w:hdr>",
                    r#"<w:p><w:ins w:id="2" w:author="A"><w:r><w:t>Header revision</w:t></w:r></w:ins></w:p></w:hdr>"#,
                ))
            })
            .expect("the header revision");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "accept_revisions",
                "revisions": [4],
            })],
        )
        .expect_err("the body holds three revisions");
        assert!(
            failure
                .reason
                .contains("no revision 4: the body has 3 unaccepted tracked changes"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_run_names_its_face_and_the_font_table_gains_it() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "My Face",
            })],
        )
        .expect("a named face");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let fonts = xml::first_element(&body, "w:rFonts").expect("the run's fonts");
        for slot in ["w:ascii", "w:hAnsi", "w:eastAsia", "w:cs"] {
            assert_eq!(
                xml::attribute_value(&fonts.text, slot),
                Some("My Face"),
                "{slot}"
            );
        }
        let table = editor.peek("word/fontTable.xml").expect("the font table");
        let font = xml::first_element(&table, "w:font").expect("the font table entry");
        assert_eq!(xml::attribute_value(&font.text, "w:name"), Some("My Face"));
    }

    #[test]
    fn a_prefixed_font_table_keeps_its_prefix_and_finds_its_fonts() {
        let (mut editor, _directory) = opened_edit_docx();
        let table = format!(
            r#"<x:fonts xmlns:x="{}"><x:font x:name="Existing"/></x:fonts>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .add("word/fontTable.xml", table)
            .expect("a prefixed font table");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "Existing",
            })],
        )
        .expect("an existing face");
        let table = editor.peek("word/fontTable.xml").expect("the font table");
        assert_eq!(table.matches(r#"x:name="Existing""#).count(), 1, "{table}");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "New Face",
            })],
        )
        .expect("a new face");
        let table = editor.peek("word/fontTable.xml").expect("the font table");
        assert!(table.contains(r#"<x:font x:name="New Face"/>"#), "{table}");
        assert!(table.ends_with("</x:fonts>"), "{table}");
        assert!(!table.contains("<w:font"), "{table}");
    }

    #[test]
    fn a_font_from_another_namespace_does_not_suppress_the_document_font() {
        let (mut editor, _directory) = opened_edit_docx();
        let table = format!(
            r#"<w:fonts xmlns:w="{}" xmlns:other="urn:other"><other:font other:name="Existing"/></w:fonts>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .add("word/fontTable.xml", table)
            .expect("a font table");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "Existing",
            })],
        )
        .expect("a named face");
        let table = editor.peek("word/fontTable.xml").expect("the font table");
        assert!(table.contains(r#"<w:font w:name="Existing"/>"#), "{table}");
    }

    #[test]
    fn a_prefixed_pattern_escapes_its_prefix() {
        let spans = text::tag_spans(r"<x.y:p/>", &prefixed_tag_pattern("x.y:", "p"));
        assert_eq!(spans.len(), 1);
        assert!(text::tag_spans(r"<xzy:p/>", &prefixed_tag_pattern("x.y:", "p")).is_empty());
    }

    #[test]
    fn a_theme_reference_is_not_a_font_name() {
        let (mut editor, _directory) = opened_edit_docx();
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "+mn-lt",
            })],
        )
        .expect_err("a theme reference");
        assert!(
            failure
                .reason
                .contains("a theme reference is not a font name"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_page_setup_edit_states_the_section() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "page_setup",
                "margins": { "unit": "in", "left": 0.5 },
            })],
        )
        .expect("a page setup");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let section = blocks::section_tag_spans(&body)
            .into_iter()
            .next()
            .expect("a section");
        let setup = page::read_section(&body[section.0..section.1]);
        assert_eq!(setup.left, Some(720.0));
    }

    #[test]
    fn a_section_break_splits_the_section_the_anchor_stands_in() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "section_break",
                "after": "Alpha paragraph one",
                "start": "even_page",
                "orientation": "landscape",
            })],
        )
        .expect("a section break");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let sections = blocks::document_sections(&body);
        let following = sections
            .iter()
            .map(|section| &body[section.section.0..section.section.1])
            .find(|section| {
                xml::element_parts(section, "w:sectPr")
                    .map(|parts| parts.body)
                    .and_then(|body| xml::direct_child(&body, "w:type"))
                    .and_then(|kind| xml::attribute_value(&kind.text, "w:val").map(str::to_string))
                    .as_deref()
                    == Some("evenPage")
            })
            .expect("the section break's section");
        let setup = page::read_section(following);
        assert_eq!(setup.orientation, Some(true));
    }

    #[test]
    fn a_header_story_with_an_xml_declaration_takes_block_edits() {
        let (mut editor, directory) = opened_edit_docx();
        let header = editor.peek("word/header1.xml").expect("the header");
        assert!(header.starts_with("<?xml"), "{header}");
        let image = directory.path().join("pic.png");
        std::fs::write(&image, crate::test_support::build::png()).expect("a png");
        let image_path = image.to_string_lossy().to_string();
        edit(
            &mut editor,
            &[
                serde_json::json!({
                    "op": "add_paragraph",
                    "story": { "kind": "header" },
                    "text": "At header end",
                }),
                serde_json::json!({
                    "op": "add_paragraph",
                    "story": { "kind": "header" },
                    "after": "Header text here",
                    "text": "After header",
                }),
                serde_json::json!({
                    "op": "add_table",
                    "story": { "kind": "header" },
                    "after": "Header text here",
                    "headers": ["H"],
                    "rows": [["C"]],
                }),
                serde_json::json!({
                    "op": "add_image",
                    "story": { "kind": "header" },
                    "after": "Header text here",
                    "image": image_path,
                }),
            ],
        )
        .expect("block edits in a header");
        let header = editor.peek("word/header1.xml").expect("the header");
        assert_eq!(xml::root_local(&header).as_deref(), Some("hdr"));
        let text = text::spelled_text(&header);
        assert!(text.contains("At header end") && text.contains("After header"));
        assert!(xml::first_element(&header, "w:tbl").is_some(), "{header}");
        assert!(
            xml::first_element(&header, "w:drawing").is_some(),
            "{header}"
        );
    }

    #[test]
    fn a_prefixed_part_with_a_declaration_takes_a_paragraph_in_its_own_prefix() {
        let (mut editor, _directory) = opened_edit_docx();
        let part = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<x:hdr xmlns:x="urn:w"><x:p><x:r><x:t>Hi</x:t></x:r></x:p></x:hdr>"#,
        );
        let out = blocks::add_paragraph(
            &mut editor,
            part,
            part,
            &serde_json::json!({ "op": "add_paragraph", "text": "Next" }),
            false,
            "the header",
        )
        .expect("a paragraph in a prefixed part");
        assert!(
            out.contains(r#"<x:p><x:r><x:t xml:space="preserve">Next</x:t></x:r></x:p>"#),
            "{out}"
        );
        assert!(!out.contains("<w:"), "{out}");
    }

    #[test]
    fn a_default_namespace_root_takes_unprefixed_elements() {
        let (mut editor, _directory) = opened_edit_docx();
        let part = format!(
            r#"<?xml version="1.0"?><document xmlns="{}"><body><p/></body></document>"#,
            Dialect::Transitional.word_ns()
        );
        assert_eq!(word_prefix(&part, Dialect::Transitional), "");
        let out = blocks::add_paragraph(
            &mut editor,
            &part,
            &part,
            &serde_json::json!({ "op": "add_paragraph", "text": "Next" }),
            false,
            "the body",
        )
        .expect("a paragraph in a default namespace");
        assert!(
            out.contains(r#"<p><r><t xml:space="preserve">Next</t></r></p>"#),
            "{out}"
        );
        assert!(!out.contains("<w:"), "{out}");
    }

    #[test]
    fn a_cell_scoped_edit_refuses_a_listed_heading() {
        let body = concat!(
            r#"<w:body>"#,
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:bookmarkStart w:id="1" w:name="_Toc1"/><w:r><w:t>Listed heading</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"</w:body>"#,
        );
        let table = target::part_tables(DOCX_DOCUMENT, body, &[])
            .into_iter()
            .next()
            .expect("a table");
        let scope = Some(table.rows[0].cells[0].span);
        let edit = serde_json::json!({
            "op": "replace_text",
            "cell": { "table": 1, "row": 1, "column": 1 },
            "find": "Listed heading",
            "replace": "Changed",
        });
        let parsed = target::Target::parse(&edit).expect("a target");
        let (mut editor, _directory) = opened_edit_docx();
        let mut working = target::Working::default();
        working.create(&mut editor, DOCX_DOCUMENT, body.to_string());
        let failure = apply_scoped(
            &mut editor,
            &mut working,
            DOCX_DOCUMENT,
            body,
            body,
            "the body",
            "the body",
            None,
            scope,
            &edit,
            &parsed,
        )
        .expect_err("a listed heading in a cell");
        assert!(failure.reason.contains("table of contents"), "{failure:?}");
    }

    #[test]
    fn paragraph_occurrence_selects_the_nth_match_and_reports_it() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "remove_paragraph",
                "find": "paragraph",
                "occurrence": 2,
            })],
        )
        .expect("the second paragraph removed");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let texts = paragraphs(&body);
        assert!(
            !texts.iter().any(|text| text == "Beta paragraph two"),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "Alpha paragraph one"),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "Gamma paragraph three"),
            "{texts:?}"
        );
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("changed 1 occurrence")),
            "{:?}",
            editor.notes
        );

        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_paragraph",
                "find": "paragraph",
                "align": "center",
                "occurrence": "all",
            })],
        )
        .expect("every paragraph formatted");
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("changed 4 occurrences")),
            "{:?}",
            editor.notes
        );

        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_paragraph",
                "find": "paragraph",
                "align": "center",
                "occurrence": 2,
            })],
        )
        .expect("the second paragraph formatted");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let centered: Vec<String> = xml::element_pattern("w:p")
            .find_iter(&body)
            .filter_map(|found| {
                let element = found.as_str();
                let jc = xml::first_element(element, "w:jc")?;
                (xml::attribute_value(&jc.text, "w:val") == Some("center"))
                    .then(|| text::spelled_text(element))
            })
            .collect();
        assert_eq!(centered, ["Beta paragraph two"]);
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("changed 1 occurrence")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn paragraph_operations_report_occurrences_changed() {
        let (mut editor, _directory) = opened_edit_docx();
        let xml = r"<w:body><w:p><w:r><w:t>Alpha Alpha</w:t></w:r></w:p></w:body>";
        let (_, removed) = text::remove_paragraphs(xml, "Alpha", &mut |_, _| {}, false, None)
            .expect("a removed paragraph");
        assert_eq!(removed, 2);
        let edit = serde_json::json!({
            "op": "format_paragraph",
            "find": "Alpha",
            "align": "center",
        });
        let dialect = Dialect::of(xml);
        let word = fragment_word_prefix(xml, xml, dialect);
        let mut working = target::Working::default();
        let (_, formatted) = format::format_paragraph(
            &mut editor,
            &mut working,
            xml,
            &word,
            dialect,
            &edit,
            "Alpha",
            false,
            None,
            "the body",
        )
        .expect("a formatted paragraph");
        assert_eq!(formatted, 2);
    }

    #[test]
    fn a_staged_comment_story_edit_survives_a_direct_comment_edit() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[
                serde_json::json!({
                    "op": "replace_text",
                    "story": { "kind": "comment", "number": 1 },
                    "find": "Comment text here",
                    "replace": "Staged comment text",
                }),
                serde_json::json!({
                    "op": "add_comment",
                    "find": "Alpha paragraph one",
                    "text": "Added comment",
                }),
            ],
        )
        .expect("both comment edits");
        let comments = editor.peek("word/comments.xml").expect("comments");
        let text = text::spelled_text(&comments);
        assert!(text.contains("Staged comment text") && text.contains("Added comment"));
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(
            xml::first_element(&body, "w:commentReference").is_some(),
            "{body}"
        );
    }

    #[test]
    fn adding_a_comment_to_a_comment_story_keeps_both_comments() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_comment",
                "story": { "kind": "comment", "number": 1 },
                "find": "Comment text here",
                "text": "Reply inside the comment",
            })],
        )
        .expect("a comment in a comment");
        let comments = editor.peek("word/comments.xml").expect("comments");
        let text = text::spelled_text(&comments);
        assert!(text.contains("Comment text here") && text.contains("Reply inside the comment"));
    }

    #[test]
    fn a_cell_scoped_comment_numbers_from_the_full_document() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_comment",
                "cell": { "table": 1, "row": 1, "column": 1 },
                "find": "Header A",
                "text": "Reply to body comment",
                "reply_to": 1,
            })],
        )
        .expect("a reply anchored in a cell");
        let comments = editor.peek("word/comments.xml").expect("comments");
        assert!(text::spelled_text(&comments).contains("Reply to body comment"));
    }

    #[test]
    fn selectors_that_do_not_apply_are_refused_by_name() {
        let (mut editor, _directory) = opened_edit_docx();
        for (case, expected) in [
            (
                serde_json::json!({
                    "op": "page_setup",
                    "cell": { "table": 1, "row": 1, "column": 1 },
                    "orientation": "landscape",
                }),
                "not a table cell",
            ),
            (
                serde_json::json!({
                    "op": "page_setup",
                    "story": { "kind": "header" },
                    "orientation": "landscape",
                }),
                "not header 1",
            ),
            (
                serde_json::json!({
                    "op": "insert_table_row",
                    "table": 1,
                    "row": 1,
                    "cell": { "table": 1, "row": 1, "column": 1 },
                }),
                "does not take a cell selector",
            ),
            (
                serde_json::json!({
                    "op": "insert_table_row",
                    "table": 1,
                    "row": 1,
                    "occurrence": 1,
                }),
                "does not take an occurrence selector",
            ),
            (
                serde_json::json!({
                    "op": "edit_comment",
                    "story": { "kind": "header" },
                    "comment": 1,
                    "text": "x",
                }),
                "comments across the whole document",
            ),
            (
                serde_json::json!({
                    "op": "add_paragraph",
                    "occurrence": 1,
                    "text": "x",
                }),
                "does not take an occurrence selector",
            ),
        ] {
            let failure = edit(&mut editor, std::slice::from_ref(&case)).expect_err("a refusal");
            assert!(failure.reason.contains(expected), "{case}: {failure:?}");
        }
    }

    #[test]
    fn a_refused_body_only_operation_creates_no_story() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_strict());
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "page_setup",
                "story": { "kind": "header" },
                "orientation": "landscape",
            })],
        )
        .expect_err("a page setup on a header");
        assert!(failure.reason.contains("not header 1"), "{failure:?}");
        assert!(!editor.holds("word/header1.xml"));
    }

    #[test]
    fn a_comment_anchors_in_the_named_story() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_comment",
                "story": { "kind": "header" },
                "find": "Header text here",
                "text": "Header comment",
            })],
        )
        .expect("a comment in the header");
        let header = editor.peek("word/header1.xml").expect("the header");
        assert!(
            xml::first_element(&header, "w:commentReference").is_some(),
            "{header}"
        );
        let comments = editor.peek("word/comments.xml").expect("comments");
        assert!(text::spelled_text(&comments).contains("Header comment"));
    }

    #[test]
    fn revisions_resolve_in_the_named_story() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "accept_revisions",
                "story": { "kind": "comment", "number": 1 },
            })],
        )
        .expect("the comment's revisions accepted");
        let comments = editor.peek("word/comments.xml").expect("comments");
        assert!(
            xml::first_element(&comments, "w:del").is_none(),
            "{comments}"
        );
        assert!(!text::spelled_text(&comments).contains("Old comment words"));
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(xml::first_element(&body, "w:ins").is_some(), "{body}");
        assert!(xml::first_element(&body, "w:del").is_some(), "{body}");
    }

    #[test]
    fn a_table_edit_in_a_notes_story_is_limited_to_that_definition() {
        let notes = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#">"#,
            r#"<w:footnote w:id="1"><w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>One</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:footnote>"#,
            r#"<w:footnote w:id="2"><w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>Two</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:footnote>"#,
            r#"</w:footnotes>"#,
        );
        let first_start = notes
            .find("<w:footnote w:id=\"1\">")
            .expect("the first note");
        let first_end = notes
            .find("</w:footnote>")
            .expect("the first note's end")
            .saturating_add("</w:footnote>".len());
        let scope = Some((first_start, first_end));
        let edit = serde_json::json!({
            "op": "insert_table_row",
            "table": 3,
            "row": 1,
        });
        let parsed = target::Target::parse(&edit).expect("a target");
        let (mut editor, _directory) = opened_edit_docx();
        let document = editor.peek(DOCX_DOCUMENT).expect("the body");
        let mut working = target::Working::default();
        working.create(&mut editor, DOCX_DOCUMENT, document.clone());
        working.create(&mut editor, "word/footnotes.xml", notes.to_string());
        let failure = apply_scoped(
            &mut editor,
            &mut working,
            "word/footnotes.xml",
            notes,
            &document,
            "footnote 1",
            "footnote 1",
            scope,
            scope,
            &edit,
            &parsed,
        )
        .expect_err("a table in another footnote");
        assert!(
            failure.reason.contains("is not in footnote 1"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_self_closing_cell_is_addressed_by_its_cell_selector() {
        let (mut editor, _directory) = opened_edit_docx();
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>First</w:t></w:r></w:p></w:tc><w:tc/></w:tr></w:tbl>"#,
        );
        let updated = body.replacen("<w:body>", &format!("<w:body>{table}"), 1);
        editor
            .part_edit(DOCX_DOCUMENT, |_| Ok(updated))
            .expect("the table added");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "cell": { "table": 1, "row": 1, "column": 2 },
                "find": "",
                "replace": "Filled",
            })],
        )
        .expect("the self-closing cell filled");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Filled"));
    }

    #[test]
    fn an_occurrence_counts_across_the_story_even_with_a_cell_selector() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace("Header A", "Alpha paragraph cell"))
            })
            .expect("the cell text changed");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "paragraph",
                "replace": "PARA",
                "occurrence": 5,
                "cell": { "table": 1, "row": 1, "column": 1 },
            })],
        )
        .expect("the fifth occurrence is in the cell");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Alpha PARA cell"));
        assert!(text::spelled_text(&body).contains("Alpha paragraph one"));
    }

    #[test]
    fn a_cell_selector_must_be_in_the_named_story() {
        let (mut editor, _directory) = opened_edit_docx();
        let footnotes = concat!(
            r#"<w:footnotes "#,
            crate::docx_test_namespaces!(),
            r#">"#,
            r#"<w:footnote w:id="1"><w:tbl><w:tblGrid><w:gridCol w:w="100"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>NoteCell</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:footnote>"#,
            r#"<w:footnote w:id="2"><w:p><w:r><w:t>Second note</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
        );
        editor
            .add("word/footnotes.xml", footnotes.to_string())
            .expect("a footnotes part");
        crate::writing::opc::add_relationship(
            &mut editor,
            DOCX_DOCUMENT,
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes",
            "word/footnotes.xml",
        )
        .expect("a footnotes relationship");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "NoteCell",
                "replace": "X",
                "story": { "kind": "footnote", "number": 2 },
                "cell": { "table": 2, "row": 1, "column": 1 },
            })],
        )
        .expect_err("a table in another footnote");
        assert!(
            failure.reason.contains("not in the named story"),
            "{failure:?}"
        );
    }

    #[test]
    fn an_empty_cell_takes_its_text_in_its_own_paragraph() {
        let cell = concat!(
            r#"<w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t></w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p/></w:tc>"#,
        );
        let out = write_into_empty_cell(cell, "X", "w:").expect("the cell text");
        let parts = xml::element_parts(&out, "w:tc").expect("the cell");
        let own = xml::direct_child(&parts.body, "w:p").expect("the cell's own paragraph");
        assert_eq!(text::spelled_text(&own.text), "X");
        let table = xml::direct_child(&parts.body, "w:tbl").expect("the nested table");
        assert_eq!(text::spelled_text(&table.text), "");
    }

    #[test]
    fn a_paired_empty_cell_takes_its_text_in_its_own_paragraph() {
        let out = write_into_empty_cell("<w:tc></w:tc>", "X", "w:").expect("the cell text");
        let parts = xml::element_parts(&out, "w:tc").expect("the cell");
        let own = xml::direct_child(&parts.body, "w:p").expect("the cell's own paragraph");
        assert_eq!(text::spelled_text(&own.text), "X");
    }

    #[test]
    fn a_differently_prefixed_empty_paragraph_is_filled_in_place() {
        let out = write_into_empty_cell("<x:tc><x:p/></x:tc>", "X", "x:").expect("the cell text");
        let cell = xml::element_edges_local(&out, "tc").expect("the cell");
        let close = cell.close.expect("a closed cell");
        let body = &out[cell.body_start..close];
        let own = xml::direct_child(body, "p").expect("the cell's own paragraph");
        let text = xml::local_element_pattern("t")
            .find(&own.text)
            .map(|found| found.as_str().to_string())
            .expect("the paragraph's text");
        assert!(text.contains(">X</x:t>"), "{text}");
        assert!(!out.contains("<w:p>"), "{out}");
    }

    #[test]
    fn accepting_a_revision_in_a_header_still_notes_stale_cached_results() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                let revised = concat!(
                    r#"<w:p><w:ins w:id="1" w:author="Anna"><w:r><w:t xml:space="preserve">Lambda inserted</w:t></w:r></w:ins>"#,
                    r#"<w:del w:id="2" w:author="Anna"><w:r><w:delText xml:space="preserve">Mu deleted</w:delText></w:r></w:del></w:p>"#,
                );
                assert!(text.contains(revised), "the body states the revision");
                Ok(text.replace(revised, r"<w:p><w:r><w:t>Lambda</w:t></w:r></w:p>"))
            })
            .expect("the body revised away");
        editor
            .part_edit("word/header1.xml", |text| {
                Ok(text.replace(
                    "</w:hdr>",
                    r#"<w:p><w:ins w:id="9" w:author="A"><w:r><w:t>New</w:t></w:r></w:ins></w:p></w:hdr>"#,
                ))
            })
            .expect("the header revised");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "accept_revisions",
                "story": { "kind": "header", "number": 1 },
            })],
        )
        .expect("the revisions accepted");
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("cached table of contents")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn a_cell_takes_a_block_edit_in_its_own_root() {
        let (mut editor, _directory) = opened_edit_docx();
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_paragraph",
                "text": "New cell line",
                "after": "Header A",
                "cell": { "table": 1, "row": 1, "column": 1 },
            })],
        )
        .expect("a paragraph in the cell");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let tables = target::part_tables(DOCX_DOCUMENT, &body, &[]);
        let cell = tables[0].cell(1, 1).expect("the first cell");
        let cell_text = text::spelled_text(&body[cell.span.0..cell.span.1]);
        assert!(cell_text.contains("Header A"), "{cell_text:?}");
        assert!(cell_text.contains("New cell line"), "{cell_text:?}");
    }

    #[test]
    fn an_empty_cell_write_checks_occurrence_and_revisions() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| Ok(text.replace("Cell B", "")))
            .expect("the cell emptied");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "",
                "replace": "Filled",
                "occurrence": 2,
                "cell": { "table": 1, "row": 2, "column": 2 },
            })],
        )
        .expect_err("no second occurrence");
        assert!(
            failure.reason.contains("occurrence 2 does not exist"),
            "{failure:?}"
        );
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "",
                "replace": "Filled",
                "cell": { "table": 1, "row": 2, "column": 2 },
            })],
        )
        .expect("the empty cell filled");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Filled"));

        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace(
                    r#"<w:p><w:r><w:t xml:space="preserve">Cell B</w:t></w:r></w:p>"#,
                    r#"<w:p><w:ins w:id="9" w:author="Anna"><w:r><w:t xml:space="preserve"></w:t></w:r></w:ins></w:p>"#,
                ))
            })
            .expect("the cell revised");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "",
                "replace": "Filled",
                "cell": { "table": 1, "row": 2, "column": 2 },
            })],
        )
        .expect_err("the cell is inside a revision");
        assert!(
            failure.reason.contains("unaccepted tracked change"),
            "{failure:?}"
        );
    }

    #[test]
    fn an_absent_note_story_takes_a_paragraph_without_an_empty_one() {
        for (kind, part) in [
            ("footnote", "word/footnotes.xml"),
            ("comment", "word/comments.xml"),
        ] {
            let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_strict());
            edit(
                &mut editor,
                &[serde_json::json!({
                    "op": "add_paragraph",
                    "story": { "kind": kind },
                    "text": "Note text",
                })],
            )
            .expect("a created note story");
            let text = editor.peek(part).expect("the note part");
            let definition = if kind == "footnote" {
                "footnote"
            } else {
                "comment"
            };
            let found = xml::local_element_pattern(definition)
                .find_iter(&text)
                .filter(|found| !found.as_str().starts_with("</"))
                .last()
                .map(|found| found.as_str().to_string())
                .expect("a definition");
            let paragraphs: Vec<String> = text::docx_paragraph_texts(&found)
                .expect("the paragraphs")
                .into_iter()
                .map(|paragraph| paragraph.text)
                .collect();
            assert_eq!(paragraphs, ["Note text"], "{text}");
            if kind == "comment" {
                assert!(found.contains(r#"author="""#), "{found}");
            }
        }
    }

    #[test]
    fn a_note_story_created_by_an_edit_takes_an_image() {
        let (mut editor, directory) = opened_docx(crate::test_support::build::docx_strict());
        let image = directory.path().join("pic.png");
        std::fs::write(&image, crate::test_support::build::png()).expect("a png");
        edit(
            &mut editor,
            &[
                serde_json::json!({
                    "op": "add_paragraph",
                    "story": { "kind": "footnote" },
                    "text": "Note text",
                }),
                serde_json::json!({
                    "op": "add_image",
                    "story": { "kind": "footnote" },
                    "after": "Note text",
                    "image": image.display().to_string(),
                }),
            ],
        )
        .expect("a picture in the created note story");
        let notes = editor.peek("word/footnotes.xml").expect("the notes part");
        assert!(
            xml::local_element_pattern("drawing").is_match(&notes),
            "{notes}"
        );
        let rels = editor
            .peek("word/_rels/footnotes.xml.rels")
            .expect("the note relationships");
        assert!(rels.contains("relationships/image"), "{rels}");
    }

    #[test]
    fn a_cell_scoped_miss_names_the_cell_scope() {
        let (mut editor, _directory) = opened_edit_docx();
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "Not in this cell",
                "replace": "x",
                "cell": { "table": 1, "row": 1, "column": 1 },
            })],
        )
        .expect_err("a miss in the cell");
        assert!(
            failure
                .reason
                .contains("is not in the body, table 1, row 1, column 1"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_self_closing_cell_takes_an_added_paragraph() {
        let (mut editor, _directory) = opened_edit_docx();
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let table = concat!(
            r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:p><w:r><w:t>First</w:t></w:r></w:p></w:tc><w:tc/></w:tr></w:tbl>"#,
        );
        let updated = body.replacen("<w:body>", &format!("<w:body>{table}"), 1);
        editor
            .part_edit(DOCX_DOCUMENT, |_| Ok(updated))
            .expect("the table added");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_paragraph",
                "text": "Added",
                "cell": { "table": 1, "row": 1, "column": 2 },
            })],
        )
        .expect("the paragraph added to the self-closing cell");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(text::spelled_text(&body).contains("Added"));
    }

    #[test]
    fn a_default_namespace_fragment_takes_unprefixed_elements() {
        let (mut editor, _directory) = opened_edit_docx();
        let part = format!(
            r#"<document xmlns="{}"><body><tbl><tr><tc><p><r><t>Cell</t></r></p></tc></tr></tbl></body></document>"#,
            Dialect::Transitional.word_ns()
        );
        let cell = r"<tc><p><r><t>Cell</t></r></p></tc>";
        let out = blocks::add_paragraph(
            &mut editor,
            cell,
            &part,
            &serde_json::json!({ "op": "add_paragraph", "text": "Next", "after": "Cell" }),
            false,
            "the body",
        )
        .expect("a paragraph in a default namespace fragment");
        assert!(
            out.contains(r#"<p><r><t xml:space="preserve">Next</t></r></p>"#),
            "{out}"
        );
        assert!(!out.contains("<w:"), "{out}");
        let out = write_into_empty_cell("<tc><p/></tc>", "X", "").expect("the cell text");
        assert!(
            out.contains(r#"<p><r><t xml:space="preserve">X</t></r></p>"#),
            "{out}"
        );
        assert!(!out.contains("<w:"), "{out}");
    }

    #[test]
    fn an_empty_cell_insert_validates_its_position() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| Ok(text.replace("Cell B", "")))
            .expect("the cell emptied");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "insert_text",
                "find": "",
                "insert": "Filled",
                "position": "sideways",
                "cell": { "table": 1, "row": 2, "column": 2 },
            })],
        )
        .expect_err("an unknown position");
        assert!(failure.reason.contains("sideways"), "{failure:?}");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(!text::spelled_text(&body).contains("Filled"));
    }

    #[test]
    fn resolving_revisions_in_an_absent_story_is_refused() {
        let (mut editor, _directory) = opened_edit_docx();
        editor.remove("word/comments.xml");
        let before = editor.part_names();
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "accept_revisions",
                "story": { "kind": "comment" },
            })],
        )
        .expect_err("no comment story");
        assert!(
            failure.reason.contains("there is no comment story 1"),
            "{failure:?}"
        );
        assert!(!editor.holds("word/comments.xml"));
        assert_eq!(editor.part_names(), before);
    }

    #[test]
    fn cached_fields_in_note_and_comment_parts_are_reported() {
        for (part, root) in [
            ("word/footnotes.xml", "footnotes"),
            ("word/endnotes.xml", "endnotes"),
            ("word/comments.xml", "comments"),
        ] {
            let (mut editor, _directory) = opened_edit_docx();
            let field = concat!(
                r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r#"<w:r><w:instrText> PAGE </w:instrText></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:t>1</w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            );
            editor
                .part_edit(part, |text| {
                    Ok(text.replace(&format!("</w:{root}>"), &format!("{field}</w:{root}>")))
                })
                .expect("the field added");
            edit(
                &mut editor,
                &[serde_json::json!({
                    "op": "replace_text",
                    "find": "Alpha paragraph one",
                    "replace": "Alpha paragraph one!",
                })],
            )
            .expect("an edit");
            assert!(
                editor
                    .notes
                    .iter()
                    .any(|note| note.contains("cached table of contents")),
                "{part}: {:?}",
                editor.notes
            );
        }
    }

    #[test]
    fn a_no_op_edit_does_not_scan_for_cached_fields() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit(DOCX_DOCUMENT, |text| {
                Ok(text.replace(
                    "</w:body>",
                    r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:body>"#,
                ))
            })
            .expect("the field added");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "Alpha paragraph one",
                "replace": "Alpha paragraph one",
            })],
        )
        .expect("an unchanged edit");
        assert!(
            !editor
                .notes
                .iter()
                .any(|note| note.contains("cached table of contents")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn cached_results_ignores_a_non_story_xml_part() {
        let (mut editor, _directory) = opened_docx(crate::test_support::build::docx_basic());
        editor
            .add(
                "customXml/document.xml",
                concat!(r#"<w:document "#, crate::docx_test_namespaces!(), r#"><w:body><w:p><w:r><w:docPartGallery w:val="Table of Contents"/></w:r></w:p></w:body></w:document>"#).to_string(),
            )
            .expect("a non-story part");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "Alpha paragraph one",
                "replace": "Alpha paragraph one!",
            })],
        )
        .expect("an edit");
        assert!(
            !editor
                .notes
                .iter()
                .any(|note| note.contains("cached table of contents")),
            "{:?}",
            editor.notes
        );
    }

    #[test]
    fn accept_revisions_with_the_body_selector_leaves_other_stories() {
        let (mut editor, _directory) = opened_edit_docx();
        editor
            .part_edit("word/header1.xml", |text| {
                Ok(text.replace(
                    "</w:hdr>",
                    r#"<w:p><w:ins w:id="9" w:author="A"><w:r><w:t>New</w:t></w:r></w:ins></w:p></w:hdr>"#,
                ))
            })
            .expect("the header revised");
        edit(
            &mut editor,
            &[serde_json::json!({ "op": "accept_revisions" })],
        )
        .expect("the body revisions accepted");
        let header = editor.peek("word/header1.xml").expect("the header");
        assert!(xml::first_element(&header, "w:ins").is_some(), "{header}");
        let body = editor.peek(DOCX_DOCUMENT).expect("the body");
        assert!(xml::first_element(&body, "w:ins").is_none(), "{body}");
        assert!(xml::first_element(&body, "w:del").is_none(), "{body}");
    }

    #[test]
    fn a_malformed_document_relationship_list_does_not_fail_an_unrelated_edit() {
        let mut parts = crate::writing::read_package(&crate::test_support::build::docx_edit())
            .expect("a package");
        let rels = parts
            .iter_mut()
            .find(|(name, _)| name == "word/_rels/document.xml.rels")
            .expect("document relationships");
        rels.1 = b"<not xml".to_vec();
        let (mut editor, _directory) =
            opened_docx(crate::writing::package::write_package(&parts).expect("a package"));
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "replace_text",
                "find": "Alpha paragraph one",
                "replace": "Changed paragraph",
            })],
        )
        .expect("an edit to the body");
        assert!(
            editor
                .notes
                .iter()
                .any(|note| note.contains("word/_rels/document.xml.rels")),
            "{:?}",
            editor.notes
        );
        assert!(
            editor
                .peek(DOCX_DOCUMENT)
                .is_some_and(|body| body.contains("Changed paragraph")),
            "the edit went through"
        );
    }

    #[test]
    fn an_unnamed_header_edit_over_a_dangling_reference_creates_the_story() {
        let (mut editor, _directory) = opened_edit_docx();
        editor.remove("word/header1.xml");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_paragraph",
                "story": { "kind": "header" },
                "text": "Fresh header",
            })],
        )
        .expect("a created header");
        let header = editor.peek("word/header1.xml").expect("the header");
        assert!(text::spelled_text(&header).contains("Fresh header"));
    }

    #[test]
    fn a_malformed_table_property_is_refused_before_writing() {
        for (extra, expected) in [
            (
                serde_json::json!({ "headers": "H" }),
                "table headers must be a list of cells",
            ),
            (
                serde_json::json!({ "headers": ["H"], "rows": "C" }),
                "every table row must be a list of cells",
            ),
            (
                serde_json::json!({ "rows": [["C"], "bad"] }),
                "every table row must be a list of cells",
            ),
        ] {
            let (mut editor, _directory) = opened_edit_docx();
            let before = editor.peek(DOCX_DOCUMENT).expect("the body");
            let mut request = serde_json::Map::new();
            request.insert("op".to_string(), serde_json::json!("add_table"));
            request.insert(
                "after".to_string(),
                serde_json::json!("Alpha paragraph one"),
            );
            if let serde_json::Value::Object(extra) = extra {
                request.extend(extra);
            }
            let failure = edit(&mut editor, &[serde_json::Value::Object(request)])
                .expect_err("a malformed table property");
            assert!(failure.reason.contains(expected), "{failure:?}");
            assert_eq!(editor.peek(DOCX_DOCUMENT).expect("the body"), before);
        }
    }

    #[test]
    fn a_refused_image_size_leaves_the_package_untouched() {
        let (mut editor, directory) = opened_edit_docx();
        let image = directory.path().join("pic.png");
        std::fs::write(&image, crate::test_support::build::png()).expect("a png");
        let before_parts = editor.part_names();
        let before_body = editor.peek(DOCX_DOCUMENT).expect("the body");
        let failure = edit(
            &mut editor,
            &[serde_json::json!({
                "op": "add_image",
                "after": "Alpha paragraph one",
                "image": image.to_string_lossy(),
                "width": -5,
            })],
        )
        .expect_err("a negative width");
        assert!(failure.reason.contains("width and height"), "{failure:?}");
        assert_eq!(editor.part_names(), before_parts);
        assert_eq!(editor.peek(DOCX_DOCUMENT).expect("the body"), before_body);
    }

    #[test]
    fn a_prefixed_part_text_rewrite_keeps_its_prefix_and_sees_its_tab() {
        let (mut editor, _directory) = opened_edit_docx();
        let part = concat!(
            r#"<x:hdr xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<x:p><x:r><x:t>Alpha</x:t></x:r><x:r><x:tab/></x:r>"#,
            r#"<x:r><x:t>Beta</x:t></x:r></x:p></x:hdr>"#,
        );
        let out = apply(
            &mut editor,
            None,
            part,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "Gamma" }),
        )
        .expect("a prefixed rewrite");
        assert!(
            out.contains(r#"<x:t xml:space="preserve">Gamma</x:t>"#),
            "{out}"
        );
        assert!(!out.contains("<w:"), "{out}");
        let failure = apply(
            &mut editor,
            None,
            part,
            &serde_json::json!({ "op": "replace_text", "find": "AlphaBeta", "replace": "Gamma" }),
        )
        .expect_err("a match across a prefixed tab");
        assert!(failure.reason.contains("tab"), "{failure:?}");
    }

    #[test]
    fn a_default_namespace_break_reason_names_no_prefix() {
        let (mut editor, _directory) = opened_edit_docx();
        let xml = concat!(
            r#"<document xmlns="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><body>"#,
            r#"<p><r><t>Alpha</t></r></p></body></document>"#,
        );
        let failure = apply(
            &mut editor,
            None,
            xml,
            &serde_json::json!({
                "op": "replace_text",
                "find": "Al\tpha",
                "replace": "Gamma",
            }),
        )
        .expect_err("a break in the find");
        assert!(failure.reason.contains("<tab/>"), "{failure:?}");
        assert!(!failure.reason.contains("<w:tab/>"), "{failure:?}");
    }

    #[test]
    fn an_equivalent_font_prefix_does_not_duplicate_the_font() {
        let (mut editor, _directory) = opened_edit_docx();
        let table = format!(
            r#"<w:fonts xmlns:w="{0}" xmlns:x="{0}"><x:font x:name="Existing"/></w:fonts>"#,
            Dialect::Transitional.word_ns()
        );
        editor
            .add("word/fontTable.xml", table)
            .expect("a font table");
        edit(
            &mut editor,
            &[serde_json::json!({
                "op": "format_text",
                "find": "Alpha",
                "font": "Existing",
            })],
        )
        .expect("an existing face");
        let table = editor.peek("word/fontTable.xml").expect("the font table");
        assert_eq!(
            xml::local_tag_pattern("font")
                .find_iter(&table)
                .filter(|found| !found.as_str().starts_with("</"))
                .count(),
            1,
            "{table}"
        );
    }
}
