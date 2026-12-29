//! Why a Word edit found nothing, naming the scope it searched.
//!
//! A miss has several causes and the caller can act on each differently, so the reason is named
//! rather than passed over as "not in the story": a fragment that reaches across a paragraph
//! boundary, a fragment a table of contents' own field holds, text the story's own tracked revision
//! holds, one carrying leading whitespace the file does not hold, one carrying the reader's own
//! label, and one holding a tab or a line break. Each check VERIFIES the reason it states and they
//! are asked most-specific first, so a message never claims a reason that is not true.

use std::sync::LazyLock;

use regex::Regex;

use super::super::text::{Markup, break_reason, without_indent};
use super::super::{Editor, code_units, quoted};
use super::text;
use crate::operation::Failure;
use crate::vocabulary::{docx_marks, vocabulary};

/// The longest mark `text` carries — the reader's label a miss names, or `None` when it names none.
pub(super) fn named_docx_mark(text: &str) -> Option<String> {
    static MARKS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        docx_marks()
            .iter()
            .filter_map(|mark| Regex::new(&mark.pattern).ok())
            .collect()
    });
    let mut longest: Option<&str> = None;
    for mark in MARKS.iter() {
        for found in mark.find_iter(text) {
            // Two marks are compared by a JavaScript string's length, which is UTF-16 code
            // units: a character outside the BMP counts as two.
            if longest.is_none_or(|held| code_units(found.as_str()) > code_units(held)) {
                longest = Some(found.as_str());
            }
        }
    }
    longest.map(str::to_string)
}

/// The refusal every Word op that searched and found nothing states, naming the scope it searched.
///
/// # Errors
///
/// The body holds more paragraphs open at once than the engine walks.
pub(super) fn docx_find_refusal(
    xml_text: &str,
    find: &str,
    block: bool,
    miss: &str,
    word: &str,
) -> Result<String, Failure> {
    let marks = &vocabulary().marks;
    let found = quoted(find);
    let edited = marks.get(if block {
        "edit_docx_edited_block"
    } else {
        "edit_docx_edited_text"
    });
    let addressed = marks.get(if block {
        "edit_docx_addressed_block"
    } else {
        "edit_docx_addressed_text"
    });
    let paragraphs = text::docx_paragraph_texts(xml_text)?;
    let joined = paragraphs
        .iter()
        .map(|paragraph| paragraph.text.clone())
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = without_indent(find);
    if trimmed.contains('\n') && joined.contains(&trimmed) {
        return Ok(marks.format(
            "edit_docx_find_across",
            &[("find", &found), ("story", miss)],
        ));
    }
    if !trimmed.is_empty()
        && trimmed != find
        && paragraphs
            .iter()
            .any(|paragraph| paragraph.text.contains(&trimmed))
    {
        return Ok(marks.format(
            "edit_docx_find_indent",
            &[
                ("find", &found),
                ("story", miss),
                ("trimmed", &quoted(&trimmed)),
            ],
        ));
    }
    if !trimmed.is_empty() {
        if super::contents::docx_contents_holds(xml_text, &trimmed) {
            return Ok(marks.format(
                "edit_docx_find_contents",
                &[("find", &found), ("story", miss), ("edited", edited)],
            ));
        }
        if text::docx_field_holds(xml_text, &trimmed) {
            return Ok(marks.format(
                "edit_find_unaddressed",
                &[
                    ("find", &found),
                    ("story", miss),
                    ("what", marks.get("edit_find_field")),
                ],
            ));
        }
    }
    if !trimmed.is_empty()
        && text::docx_deleted_texts(xml_text)
            .iter()
            .any(|line| line.contains(&trimmed))
    {
        return Ok(marks.format(
            "edit_docx_find_revised",
            &[("find", &found), ("story", miss)],
        ));
    }
    if let Some(mark) = named_docx_mark(&trimmed)
        && !text::spelled_text(xml_text).contains(&mark)
    {
        return Ok(marks.format(
            "edit_docx_find_label",
            &[("find", &found), ("story", miss), ("mark", &quoted(&mark))],
        ));
    }
    if crate::math::part_states(xml_text.as_bytes(), &trimmed) {
        return Ok(marks.format(
            "edit_docx_find_equation",
            &[("find", &found), ("story", miss)],
        ));
    }
    if find
        .chars()
        .any(|character| matches!(character, '\t' | '\n' | '\r'))
    {
        return Ok(marks.format(
            "edit_docx_find_break",
            &[
                ("find", &found),
                ("story", miss),
                ("reason", &break_reason(Markup::Word { prefix: word })),
            ],
        ));
    }
    Ok(marks.format(
        "edit_docx_find_absent",
        &[("find", &found), ("story", miss), ("addressed", addressed)],
    ))
}

/// The parts a document's own relationships name for the relationship type whose tail is `suffix`,
/// with the conventional name as the fallback for a package that names none.
///
/// # Errors
///
/// Reading the relationship part takes the call past its work budget.
pub(super) fn document_parts(
    editor: &mut Editor,
    working: &mut super::target::Working,
    suffix: &str,
    conventional: Option<&str>,
) -> Result<Vec<String>, Failure> {
    let named: Vec<String> = working
        .relationship_entries(editor, super::DOCX_DOCUMENT)?
        .into_iter()
        .filter(|(_, kind, _)| kind.ends_with(suffix))
        .map(|(_, _, target)| target)
        .collect();
    if !named.is_empty() {
        return Ok(named);
    }
    Ok(conventional.map(str::to_string).into_iter().collect())
}

/// The one part of that kind a styles, numbering or settings lookup reads.
///
/// # Errors
///
/// Reading the relationship part takes the call past its work budget.
pub(super) fn document_part(
    editor: &mut Editor,
    working: &mut super::target::Working,
    suffix: &str,
    conventional: &str,
) -> Result<Option<String>, Failure> {
    Ok(document_parts(editor, working, suffix, Some(conventional))?
        .into_iter()
        .next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_label_a_text_carries_is_the_one_named() {
        let text = "[the reader's own [heading 1] label]";
        assert_eq!(named_docx_mark(text).as_deref(), Some("[heading 1]"));
        assert_eq!(named_docx_mark("no label at all"), None);
    }

    #[test]
    fn a_miss_in_another_story_does_not_claim_the_body_contents() {
        let header = concat!(
            r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:p><w:r><w:t>Header text</w:t></w:r></w:p></w:hdr>"#,
        );
        let reason = docx_find_refusal(header, "Contents entry", false, "the header", "w:")
            .expect("a refusal");
        assert!(reason.contains("is not in the header"), "{reason}");
        assert!(!reason.contains("table of contents"), "{reason}");
    }
}
