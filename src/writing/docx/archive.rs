//! The writing half's package as the reading walk sees it: the parts an edit already holds in its
//! working set first, then the editor's own, every part read charged against the edit work budget.
//! A story part or a relationship part read from the editor joins the working set, so the edit
//! does not read and charge it again.

use super::super::{Editor, code_units};
use super::target::Working;
use crate::operation::Failure;
use crate::package::{Entry, Head, PartSource};
use crate::support::is_rels_part;

pub(super) struct EditorArchive<'a> {
    editor: &'a mut Editor,
    working: &'a mut Working,
    error: Option<Failure>,
}

impl<'a> EditorArchive<'a> {
    pub(super) fn with_working(editor: &'a mut Editor, working: &'a mut Working) -> Self {
        Self {
            editor,
            working,
            error: None,
        }
    }

    fn charge(&mut self, bytes: usize) {
        if self.error.is_none()
            && let Err(failure) = self.editor.charge(bytes)
        {
            self.error = Some(failure);
        }
    }

    pub(super) fn finish(&mut self) -> Result<(), Failure> {
        self.error.take().map_or(Ok(()), Err)
    }

    /// The failure of a part held unsafe to rewrite, rather than malformed XML it may still read.
    fn unsafe_held(&self, name: &str) -> Option<Failure> {
        self.editor
            .held_failure(name)
            .filter(|_| !self.editor.held_malformed(name))
    }
}

impl PartSource for EditorArchive<'_> {
    fn names(&self) -> Vec<String> {
        self.editor.part_names()
    }

    fn read(&mut self, name: &str) -> Entry {
        if self.error.is_some() {
            return Entry::Unreadable;
        }
        if let Some(text) = self.working.current(name) {
            return Entry::Bytes(text.as_bytes().to_vec());
        }
        if self.unsafe_held(name).is_some() {
            return Entry::Unreadable;
        }
        let Some(bytes) = self.editor.peek_bytes(name).map(<[u8]>::to_vec) else {
            return Entry::Missing;
        };
        self.charge(code_units_of(&bytes));
        if self.error.is_some() {
            return Entry::Unreadable;
        }
        if self.editor.held_failure(name).is_none()
            && let Ok(text) = std::str::from_utf8(&bytes)
            && (super::story_kind_of_root(super::super::xml::root_local(text).as_deref()).is_some()
                || is_rels_part(name))
        {
            self.working.remember(name, text.to_owned());
        }
        Entry::Bytes(bytes)
    }

    fn unreadable_note(&self, name: &str) -> String {
        self.unsafe_held(name).map_or_else(
            || crate::support::part_unreadable_note(name),
            |failure| failure.reason,
        )
    }

    fn read_head(&mut self, name: &str, head: usize, accept: impl FnOnce(&[u8]) -> bool) -> Head {
        if self.error.is_some() {
            return Head::Unreadable;
        }
        if let Some(text) = self.working.current(name) {
            let (accepted, bytes) = head_bytes(text.as_bytes(), head, accept);
            return head_answer(accepted, bytes);
        }
        if self.unsafe_held(name).is_some() {
            return Head::Unreadable;
        }
        let (accepted, bytes) = {
            let Some(part) = self.editor.peek_bytes(name) else {
                return Head::Missing;
            };
            head_bytes(part, head, accept)
        };
        self.charge(code_units_of(&bytes));
        if self.error.is_some() {
            Head::Unreadable
        } else {
            head_answer(accepted, bytes)
        }
    }
}

/// Slice the head, ask `accept`, and answer the full bytes when accepted or the head when declined.
fn head_bytes(bytes: &[u8], head: usize, accept: impl FnOnce(&[u8]) -> bool) -> (bool, Vec<u8>) {
    let head_len = head.min(bytes.len());
    if accept(&bytes[..head_len]) {
        (true, bytes.to_vec())
    } else {
        (false, bytes[..head_len].to_vec())
    }
}

fn head_answer(accepted: bool, bytes: Vec<u8>) -> Head {
    if accepted {
        Head::Bytes(bytes)
    } else {
        Head::Declined(bytes)
    }
}

fn code_units_of(bytes: &[u8]) -> usize {
    std::str::from_utf8(bytes).map_or(bytes.len(), code_units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_part_is_read_as_the_reading_reads_it() {
        let (mut editor, _directory) =
            crate::testing::opened_docx(crate::test_support::build::docx_malformed_header());
        let mut working = Working::default();
        {
            let mut archive = EditorArchive::with_working(&mut editor, &mut working);
            assert!(matches!(archive.read("word/header1.xml"), Entry::Bytes(_)));
            assert!(matches!(
                archive.read_head("word/header1.xml", 4, |_| true),
                Head::Bytes(_)
            ));
            archive.finish().expect("within budget");
        }
        assert!(
            working.current("word/header1.xml").is_none(),
            "a held part must not enter the editable working set"
        );
        let (mut editor, _directory) =
            crate::testing::opened_docx(crate::test_support::build::docx_unsafe_header());
        let mut working = Working::default();
        {
            let mut archive = EditorArchive::with_working(&mut editor, &mut working);
            assert!(matches!(
                archive.read("word/header1.xml"),
                Entry::Unreadable
            ));
            assert!(matches!(
                archive.read_head("word/header1.xml", 4, |_| true),
                Head::Unreadable
            ));
            archive.finish().expect("within budget");
        }
        assert!(working.current("word/header1.xml").is_none());
    }

    #[test]
    fn read_head_bounds_the_head_and_answers_the_contract() {
        let (mut editor, _directory) = crate::testing::opened_edit_docx();
        let mut working = Working::default();
        working.create(&mut editor, "word/head-test.xml", "abcdefghij".to_string());
        let mut archive = EditorArchive::with_working(&mut editor, &mut working);
        let mut seen = Vec::new();
        let declined = archive.read_head("word/head-test.xml", 4, |head| {
            seen.extend_from_slice(head);
            false
        });
        assert_eq!(seen, b"abcd");
        match declined {
            Head::Declined(bytes) => assert_eq!(bytes, b"abcd"),
            _ => panic!("a declined head must answer its head bytes"),
        }
        match archive.read_head("word/head-test.xml", 4, |head| head == b"abcd") {
            Head::Bytes(bytes) => assert_eq!(bytes, b"abcdefghij"),
            _ => panic!("an accepted head must answer the full part"),
        }
        archive.finish().expect("within budget");
    }
}
