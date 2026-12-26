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
//! - A text edit rewrites the body; a comment edit rewrites the comments part and its companions,
//!   and revision resolution rewrites the body and every story part that carries a revision. A
//!   picture or a list writes its media part, declaration, relationship and numbering part.
//! - A part the edit does not name keeps its exact content; a part it names is rewritten with
//!   string surgery, so the elements, their order and their identifiers are the ones the edit
//!   writes. Comment companion parts are re-serialized from their models, keeping the root the
//!   document wrote and the unknown data the model carries.
//! - Every walk over a part's text is charged against the call's budget, through [`Editor::read`];
//!   the body's own edit list charges each edit's walk.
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

mod blocks;
mod comments;
mod contents;
pub(crate) mod create;
mod find;
mod format;
pub(crate) mod layout;
mod marks;
mod numbering;
mod revisions;
mod text;

use std::sync::{Arc, LazyLock};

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
use crate::vocabulary::vocabulary;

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
/// transitional URI first, the strict one second. [`Dialect::transitional`] and [`Dialect::strict`]
/// read that table directly, so a prefix the table states with one URI only cannot be asked for the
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
        if crate::names::root_uri(part).as_deref() == Some(Self::strict("w")) {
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

    /// The transitional URI the vocabulary states for `prefix`.
    fn transitional(prefix: &str) -> &'static str {
        crate::vocabulary::vocabulary().namespaces.uri(prefix, 0)
    }

    /// The strict URI the vocabulary states for `prefix`.
    fn strict(prefix: &str) -> &'static str {
        crate::vocabulary::vocabulary().namespaces.uri(prefix, 1)
    }

    /// The URI this dialect spells the namespace `prefix` with.
    fn uri(self, prefix: &str) -> &'static str {
        match self {
            Self::Transitional => Self::transitional(prefix),
            Self::Strict => Self::strict(prefix),
        }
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
                left: "w:start",
                left_chars: "w:startChars",
                right: "w:end",
                right_chars: "w:endChars",
            },
            Self::Transitional => EdgeIndents {
                left: "w:left",
                left_chars: "w:leftChars",
                right: "w:right",
                right_chars: "w:rightChars",
            },
        }
    }

    /// The DrawingML namespaces a picture is written in, per dialect: the wordprocessing drawing
    /// one, the main one and the picture one.
    pub(super) fn drawing_namespaces(self) -> (&'static str, &'static str, &'static str) {
        (self.uri("wp"), self.uri("a"), self.uri("pic"))
    }
}

/// The `<w:ind>` attributes each edge indent is stated in.
#[derive(Clone, Copy)]
pub(super) struct EdgeIndents {
    pub(super) left: &'static str,
    pub(super) left_chars: &'static str,
    pub(super) right: &'static str,
    pub(super) right_chars: &'static str,
}

/// A text edit addresses the joined, unescaped text of a `<w:p>` paragraph's `<w:t>` runs.
static DOCX_PARAGRAPH: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:p"));
static DOCX_RUN: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:r"));
static DOCX_FIELD: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:fldSimple"));
static DOCX_CELL: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:tc"));
static DOCX_TXBX: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:txbxContent"));
static DOCX_TABLE: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::tag_pattern("w:tbl"));
static DOCX_TEXT: LazyLock<Arc<Regex>> = LazyLock::new(|| {
    xml::pattern(format!(
        "{}([\\s\\S]*?){}",
        xml::open_tag("w:t"),
        xml::close_tag("w:t")
    ))
});

/// Carry out the Word edits, in the order the call states them, and raise the note a document with
/// revisions tracking switched on owes when the call changed something.
///
/// # Errors
///
/// An edit the package cannot carry out: a fragment the body does not hold, a part it cannot write
/// into, a heading the table of contents lists. The refusal is the vocabulary's own sentence.
pub(super) fn edit(editor: &mut Editor, edits: &[Value]) -> Result<(), Failure> {
    let Some(before) = editor.read(DOCX_DOCUMENT)? else {
        return Ok(());
    };
    let mut current = before.clone();
    let mut session = None;
    for edit in edits {
        // Each edit walks the whole body text, and what it walks is a part it does not open through
        // `part` — so it charges its own walk.
        editor.charge(super::code_units(&current))?;
        current = apply_in(editor, &mut session, &current, edit)?;
    }
    if current != before && tracked_changes_on(editor)? {
        editor.note(
            vocabulary().marks.get("note_docx_tracked_on").to_string(),
            false,
        );
    }
    editor.rewrite(DOCX_DOCUMENT, &before, &current);
    Ok(())
}

/// Whether the document's settings part turns recorded revisions on.
fn tracked_changes_on(editor: &mut Editor) -> Result<bool, Failure> {
    let part = find::document_part(editor, "/settings", DOCX_SETTINGS_PART)?
        .unwrap_or_else(|| DOCX_SETTINGS_PART.to_string());
    let Some(settings) = editor.read(&part)? else {
        return Ok(false);
    };
    Ok(states_track_revisions(&settings))
}

/// Whether a settings part states `<w:trackRevisions>` as on.
fn states_track_revisions(settings: &str) -> bool {
    xml::element_pattern("w:trackRevisions")
        .find_iter(settings)
        .any(
            |found| match xml::attribute_value(found.as_str(), "w:val") {
                None => true,
                Some(value) => !OFF_VALUES.contains(&value),
            },
        )
}

/// One docx edit applied to `xml`.
#[cfg(test)]
fn apply(editor: &mut Editor, xml_text: &str, edit: &Value) -> Result<String, Failure> {
    let mut session = None;
    apply_in(editor, &mut session, xml_text, edit)
}

#[expect(
    clippy::too_many_lines,
    reason = "every sub-operation is dispatched in one place"
)]
fn apply_in(
    editor: &mut Editor,
    session: &mut revisions::SessionSlot,
    xml_text: &str,
    edit: &Value,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let op = edit.get("op").and_then(Value::as_str).unwrap_or_default();
    match op {
        "add_image" => return blocks::add_image(editor, xml_text, edit),
        "add_table" => return blocks::add_table(editor, xml_text, edit),
        "add_comment" => return comments::add_comment(editor, session, xml_text, edit),
        "edit_comment" => return comments::edit_comment(editor, session, xml_text, edit),
        "remove_comment" => return comments::remove_comment(editor, session, xml_text, edit),
        "accept_revisions" => return revisions::accept_in(editor, session, xml_text, edit),
        "reject_revisions" => return revisions::reject_in(editor, session, xml_text, edit),
        _ => {}
    }
    // The table of contents, read once for the ops that refuse or report against it. `format_text`
    // changes no text and no level, so it never pays for the scan.
    let listed = op != "format_text" && contents::docx_has_contents(xml_text);
    if op == "add_paragraph" {
        return blocks::add_paragraph(editor, xml_text, edit, listed);
    }
    let find = edit_text(edit.get("find"), "find")?;
    if find.is_empty() {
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
        refuse_inside_revisions(editor, session, xml_text, &find)?;
    }
    if op == "remove_paragraph" {
        let mut found = false;
        let out = text::remove_paragraphs(
            xml_text,
            &find,
            &mut found,
            &mut |message, loss| editor.note(message, loss),
            listed,
        )?;
        if !found {
            return Err(Failure::usage(find::docx_find_refusal(
                editor, xml_text, &find, false,
            )?));
        }
        return Ok(out);
    }
    if op == "format_paragraph" {
        return format::format_paragraph(editor, xml_text, edit, &find, listed);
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
            let position = match edit.get("position") {
                None => "after".to_string(),
                Some(value) => value
                    .as_str()
                    .map_or_else(|| stringified(Some(value)), str::to_string),
            };
            if position != "after" && position != "before" {
                return Err(Failure::usage(marks.format(
                    "edit_docx_position",
                    &[("value", &stringified(edit.get("position")))],
                )));
            }
            if position == "before" {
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
    let out = text::map_paragraphs(xml_text, &mut |_, element, excluded| {
        let runs = text::docx_runs(element, excluded);
        let offsets = text::occurrences(&text::joined(&runs.slots), &find);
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
            let formatted = format::format_runs(element, &runs.runs, &run_indices, &format);
            marks::note_unnamed(element, &formatted.spans, &mut |message, loss| {
                editor.note(message, loss);
            });
            return Ok(Some(formatted.xml));
        }
        text::require_no_bridged_markup(element, &runs.slots, &offsets, &find, text::Markup::Word)?;
        let written = text::replace_occurrences(
            element,
            &runs.runs,
            &runs.slots,
            &offsets,
            &replacement,
            &mut |message, loss| editor.note(message, loss),
            text::Markup::Word,
        );
        marks::note_unnamed(element, &written.spans, &mut |message, loss| {
            editor.note(message, loss);
        });
        Ok(Some(written.xml))
    })?;
    if !inserted {
        return Err(Failure::usage(find::docx_find_refusal(
            editor, xml_text, &find, false,
        )?));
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
    Ok(out)
}

/// Refuse a content edit whose matched text lands inside an unaccepted tracked revision, naming
/// the revisions it found — their count and kinds.
fn refuse_inside_revisions(
    editor: &mut Editor,
    session: &mut revisions::SessionSlot,
    xml_text: &str,
    find: &str,
) -> Result<(), Failure> {
    editor.charge(super::code_units(xml_text))?;
    let analysis = revisions::Analysis::new_with(editor, session, xml_text)?;
    if analysis.unaccepted().is_none() {
        return Ok(());
    }
    let mut spans = Vec::new();
    editor.charge(super::code_units(xml_text))?;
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
                start.saturating_add(first_slot.start),
                start.saturating_add(last_slot.end),
            ));
        }
        Ok(None)
    })?;
    spans.sort_unstable();
    if let Some((count, kinds)) = analysis.unaccepted_in_any(&spans) {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_revision_inside",
            &[
                ("count", &count.to_string()),
                ("s", crate::support::plural(count)),
                ("kinds", &kinds.join(", ")),
            ],
        )));
    }
    Ok(())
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
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;
    use crate::vocabulary::Family;

    /// A Word document opened for an edit, with the directory that holds it kept alive.
    fn opened() -> (Editor, tempfile::TempDir) {
        let directory = scratch();
        let path = directory.path().join("edit.docx");
        std::fs::write(&path, crate::test_support::build::docx_edit())
            .expect("a generated document");
        let editor = Editor::open(&path, Family::Docx).expect("an opened document");
        (editor, directory)
    }

    #[test]
    fn every_prefix_the_dialect_writes_states_both_spellings() {
        // `Dialect::strict` reads the second URI of the entry it names, and the vocabulary answers a
        // missing one by panicking with the namespace: this is what holds that an edit can be asked
        // for either dialect of every prefix it writes.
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
        let (mut editor, _directory) = opened();
        let body = editor
            .read(DOCX_DOCUMENT)
            .expect("a walk")
            .expect("a body part");
        editor.work = vocabulary().limits.edit_work_max_code_units;
        let failure = apply(
            &mut editor,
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
        let (mut editor, _directory) = opened();
        let failure = apply(
            &mut editor,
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
            let failure = apply(&mut editor, &nested(max + 1), &edit).expect_err("a refusal");
            assert_eq!(failure.reason, reason, "{edit}");
        }
    }

    #[test]
    fn an_edit_the_surface_never_routes_is_refused_by_name() {
        // The refusal names the sub-operation it does not know, so
        // this is a refusal the caller can fix rather than an engine defect.
        let (mut editor, _directory) = opened();
        let body = editor
            .read(DOCX_DOCUMENT)
            .expect("a walk")
            .expect("a body part");
        let failure = apply(
            &mut editor,
            &body,
            &serde_json::json!({ "op": "no_such_op", "find": "Alpha" }),
        )
        .expect_err("a refusal");
        assert!(failure.reason.contains("no_such_op"), "{failure:?}");
    }

    #[test]
    fn an_edit_inside_two_revisions_names_both() {
        let (mut editor, _directory) = opened();
        let body = concat!(
            r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p>"#,
            r#"<w:ins w:id="1" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins>"#,
            r#"<w:ins w:id="2" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins>"#,
            r#"</w:p></w:body>"#,
        );
        let failure = apply(
            &mut editor,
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
        let (mut editor, _directory) = opened();
        let body = concat!(
            r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:rPr>"#,
            r#"<w:rPrChange w:id="1" w:author="A"><w:rPr/></w:rPrChange>"#,
            r#"</w:rPr><w:t>Alpha</w:t></w:r></w:p></w:body>"#,
        );
        let failure = apply(
            &mut editor,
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
        let (mut editor, _directory) = opened();
        let mut session = None;
        revisions::begin_session(&mut editor, &mut session).expect("a session");
        let limit = vocabulary().limits.edit_work_max_code_units;
        let plain = r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:body>"#;
        let units = u64::try_from(super::super::code_units(plain)).expect("a length");
        editor.work = limit.saturating_sub(units).saturating_add(1);
        let failure = apply_in(
            &mut editor,
            &mut session,
            plain,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("the revision walk is charged");
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
        let revised = r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:ins w:id="1" w:author="A"><w:r><w:t>Alpha</w:t></w:r></w:ins></w:p></w:body>"#;
        let units = u64::try_from(super::super::code_units(revised)).expect("a length");
        editor.work = limit.saturating_sub(units);
        let failure = apply_in(
            &mut editor,
            &mut session,
            revised,
            &serde_json::json!({ "op": "replace_text", "find": "Alpha", "replace": "x" }),
        )
        .expect_err("the matching walk is charged");
        assert!(
            failure.reason.contains("more than one call applies"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_multi_edit_call_carries_each_edit_in_order() {
        let (mut editor, _directory) = opened();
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
}
