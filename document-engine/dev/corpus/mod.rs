//! The corpus: every input document is generated in code at run time, never by asking the engine
//! under test to create it. No sample or fixture document is committed.
//!
//! A [`Case`] is one scenario: the documents it needs, the request the engine is given, the
//! outputs it names, the change it promises ([`Effect`]), and what kind of answer it expects. The
//! names of the edit sub-operations repeat across families, so a case's key is
//! (family, operation, sub-operation).
//!
//! The builders have one home — `document_engine::test_support` — because the crate's own tests and
//! this harness read the very same documents. Re-exported here so the rest of the harness keeps
//! naming them through `corpus`.

pub mod cases;
pub mod effect;
#[cfg(test)]
mod ledger;

pub use document_engine::test_support::{
    Document, arabic_case_heading, arabic_case_text, build, documents, legacy_formats, same_number,
    tall_cell_text,
};
pub use effect::Effect;

use crate::engine::{Family, Key};
use serde_json::Value;

/// What a case expects the engine's reason to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reason {
    /// The engine's own words. With `variable`, `{}` marks where a third-party library's own
    /// message sits; without it, this is a fragment the reason must contain.
    pub text: &'static str,
    /// Whether `text` is a template with a `{}` variable span.
    pub variable: bool,
}

impl Reason {
    /// A fragment the engine's reason must contain.
    #[must_use]
    pub const fn contains(text: &'static str) -> Self {
        Self {
            text,
            variable: false,
        }
    }

    /// The engine's own words with a `{}` where a third-party library's message sits. The words
    /// around the `{}` are the product's and must match, so a template keeps at least one of them;
    /// [`Reason::third_party`] is the one exception.
    #[must_use]
    pub const fn template(text: &'static str) -> Self {
        Self {
            text,
            variable: true,
        }
    }

    /// A reason that is wholly a third-party library's message, with no words of the product's own.
    ///
    /// Only an internal failure may state this: its reason is a diagnostic, not the caller's
    /// contract, so the case asserts the class and that nothing was written rather than the
    /// library's wording. A refusal always has product words, and the corpus test refuses a
    /// template that lost them.
    #[must_use]
    pub const fn third_party() -> Self {
        Self {
            text: "{}",
            variable: true,
        }
    }

    /// Whether the whole reason is a third-party library's message.
    #[must_use]
    pub fn is_third_party(&self) -> bool {
        self.variable && self.text == "{}"
    }
}

/// What a case expects the engine to answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// The request is carried out.
    Produced,
    /// The engine refuses it as the caller's to fix (`class: "usage"`), for a reason matching this.
    Refused(Reason),
    /// The engine accepts the request and fails to carry it out (`class: "internal"`), for a reason
    /// matching this.
    Failed(Reason),
}

impl Expect {
    /// The `{}` template when the expectation's reason is one, so the transcript can replace the
    /// variable before a baseline comparison.
    #[must_use]
    pub fn reason_template(&self) -> Option<&'static str> {
        match self {
            Self::Refused(reason) | Self::Failed(reason) if reason.variable => Some(reason.text),
            Self::Produced | Self::Refused(_) | Self::Failed(_) => None,
        }
    }
}

/// One scenario.
///
/// `family` is the family the operation itself names, never the family of an input file: an
/// `xlsx_edit` case over a Word input keys as `xlsx/xlsx_edit`, and the refusal is the case's own
/// expectation rather than a missing port.
pub struct Case {
    pub family: Family,
    pub operation: &'static str,
    pub sub_operation: Option<&'static str>,
    /// The case's own identifier when several cases share one (family, operation, sub-operation).
    pub id: Option<&'static str>,
    /// The documents this case builds. A request names one as `$in/<name>`.
    pub documents: Vec<Document>,
    /// The request, with `$in/<name>` and `$out/<name>` standing for the case's own paths.
    pub request: Value,
    /// The output names the request asks for, in order. The first is the default an [`Effect`]
    /// reads when it names none.
    pub outputs: Vec<&'static str>,
    pub effects: Vec<Effect>,
    pub expect: Expect,
    /// Whether the transcript is a picture drawn with the machine's faces.
    ///
    /// A case declares this when the engine draws a character no face the crate carries can draw, so
    /// it comes from a face the machine installs: its transcript is the same on every machine only
    /// under the face set the baseline was recorded with. A run whose set differs reports such a case
    /// as not compared, with the reason, rather than comparing a picture nobody asked about. Its
    /// declared effect must be one that holds on any machine — a page count, not a picture — so the
    /// declaration never stands for a case whose outcome depends on the faces.
    pub machine_faces: bool,
}

impl Case {
    #[must_use]
    pub fn key(&self) -> Key {
        match self.id {
            Some(id) => Key::named(self.family, self.operation, self.sub_operation, id),
            None => Key::new(self.family, self.operation, self.sub_operation),
        }
    }

    /// The same case under its own identifier, for a sub-operation another case already covers.
    ///
    /// An identifier is part of the case's key, so a case named from the start keeps its key when a
    /// sibling appears; a case left unnamed gains a discriminator only when it gets one, which
    /// renames it and orphans its recorded entry.
    #[must_use]
    pub fn named(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }

    /// The same case, declared to draw with the machine's faces: its transcript is a picture, and
    /// only comparable under the face set the baseline was recorded with.
    #[must_use]
    pub fn machine_faces(mut self) -> Self {
        self.machine_faces = true;
        self
    }
}

/// Every writer case the gate runs.
#[must_use]
pub fn writer_cases() -> Vec<Case> {
    cases::all()
}

/// How many entries a full walk decides: one verdict per writer case and one per reading. The corpus
/// is generated in code and fixed for the process, so the answer is computed once.
#[must_use]
pub fn size() -> (usize, usize) {
    static SIZE: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| (writer_cases().len(), reader_documents().len()))
}

/// Which corpus entries one run walks.
///
/// The gate walks [`Selection::All`]. A test that observes what supervision does to one case walks
/// that case alone: replaying the other entries would spend the run watching them do nothing. A
/// subset run computes no staleness — the entries it did not walk say nothing about the corpus —
/// while the full walk still checks staleness in both directions.
pub enum Selection {
    /// Every recorded case and reading.
    All,
    /// Only the named writer cases, by slug; no readings.
    Cases(Vec<String>),
    /// Only the named readings, by document name; no writer cases.
    Readings(Vec<String>),
}

impl Selection {
    /// The corpus's first `count` writer cases, by slug, and no reading.
    #[must_use]
    pub fn first(count: usize) -> Self {
        Self::Cases(
            writer_cases()
                .into_iter()
                .take(count)
                .map(|case| case.key().slug())
                .collect(),
        )
    }

    /// The writer cases this walk examines, in corpus order.
    #[must_use]
    pub fn cases(&self) -> Vec<Case> {
        let names = match self {
            Self::All => return writer_cases(),
            Self::Cases(names) => names,
            Self::Readings(_) => return Vec::new(),
        };
        let selected: Vec<Case> = writer_cases()
            .into_iter()
            .filter(|case| names.contains(&case.key().slug()))
            .collect();
        assert_eq!(
            selected.len(),
            names.len(),
            "the selection names a writer case the corpus does not hold: {names:?}"
        );
        selected
    }

    /// The readings this walk examines, in corpus order.
    #[must_use]
    pub fn documents(&self) -> Vec<Document> {
        let names = match self {
            Self::All => return reader_documents(),
            Self::Readings(names) => names,
            Self::Cases(_) => return Vec::new(),
        };
        let selected: Vec<Document> = reader_documents()
            .into_iter()
            .filter(|document| names.iter().any(|name| name.as_str() == document.name))
            .collect();
        assert_eq!(
            selected.len(),
            names.len(),
            "the selection names a reading the corpus does not hold: {names:?}"
        );
        selected
    }
}

/// Every document the product reader is recorded on.
#[must_use]
pub fn reader_documents() -> Vec<Document> {
    document_engine::test_support::reader_documents()
}

/// Every document a writer case builds that the reader corpus does not record.
#[must_use]
pub fn writer_documents() -> Vec<Document> {
    document_engine::test_support::writer_documents()
}
