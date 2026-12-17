//! The recorded statements: a reviewed allowance at the document level, beside the per-key
//! decisions and with the same teeth.
//!
//! The one statement today is the line-height drift the witness documents show: its key names the
//! document, its count states how many unexplained text divergences (moved, missing or extra) and
//! page-count divergences the run had there when it was reviewed, and its reason says why. A
//! statement attaches to exactly that count; one that no longer attaches — no divergence now, or a
//! different count — is stale and fails the run, exactly as a stale decision does. A divergence an
//! attached statement covers is decided; one no decision or statement covers still fails the run.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::oracle::compare::metric::{
    Cause, Divergence, DivergenceKind, DocumentOutcome, document_of,
};

/// The committed statements.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Statements {
    /// The shape version.
    pub schema: u32,
    /// The statements, in the file's order.
    pub statements: Vec<Statement>,
}

/// One recorded statement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Statement {
    /// The stable key: `<family>/<document>/document/line-height`.
    pub key: String,
    /// How many divergences the statement covered when it was reviewed.
    pub count: u32,
    /// Why.
    pub reason: String,
}

impl Statements {
    /// Read the statements under `root`, with the digest of the bytes they were parsed from.
    ///
    /// # Errors
    ///
    /// The file cannot be read or parsed, its shape is not this tool's, a key repeats, or a
    /// statement states no count or no reason.
    pub fn read_with_digest(root: &Path) -> Result<(Self, String), String> {
        let path = root.join("statements.json");
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let statements: Self = serde_json::from_slice(&bytes)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if statements.schema != 1 {
            return Err(format!(
                "{} states shape {}, not 1",
                path.display(),
                statements.schema
            ));
        }
        let mut seen = BTreeSet::new();
        for statement in &statements.statements {
            if statement.key.is_empty() || statement.reason.trim().is_empty() {
                return Err(format!(
                    "{} holds a statement with no key or reason",
                    path.display()
                ));
            }
            if statement.count == 0 {
                return Err(format!(
                    "{} holds a statement for {} that states no divergences",
                    path.display(),
                    statement.key
                ));
            }
            if !seen.insert(statement.key.clone()) {
                return Err(format!(
                    "{} states the key {} twice",
                    path.display(),
                    statement.key
                ));
            }
        }
        let digest = crate::oracle::canonical::digest(&bytes);
        Ok((statements, digest))
    }

    /// The statements that attach to this run's divergences, and the ones that no longer do.
    #[must_use]
    pub fn check(
        &self,
        counts: &BTreeMap<String, u32>,
        documents: &BTreeSet<&str>,
    ) -> (Vec<Statement>, Vec<String>) {
        let mut used = Vec::new();
        let mut stale = Vec::new();
        for statement in &self.statements {
            let document = document_of(&statement.key);
            if !documents.contains(document.as_str()) {
                if !crate::oracle::compare::declared(&document) {
                    stale.push(format!(
                        "{} (no run declares such a document)",
                        statement.key
                    ));
                }
                continue;
            }
            let Some(count) = counts.get(&statement.key) else {
                stale.push(statement.key.clone());
                continue;
            };
            if *count != statement.count {
                stale.push(format!(
                    "{} (the run states {} and the statement states {})",
                    statement.key, count, statement.count
                ));
                continue;
            }
            used.push(statement.clone());
        }
        stale.sort();
        (used, stale)
    }
}

/// Whether the line-height statement can cover a divergence: unexplained text drift — a line
/// moved, missing or extra because the recorded line height differs — or the page-count change
/// that drift can cause. A colour or size divergence is a different finding.
#[must_use]
pub fn line_height(divergence: &Divergence) -> bool {
    divergence.cause == Cause::Unexplained
        && match divergence.kind {
            DivergenceKind::PageCount => true,
            DivergenceKind::Text => {
                matches!(divergence.sub.as_str(), "moved" | "missing" | "extra")
            }
            _ => false,
        }
}

/// How many of one document's divergences the line-height statement covers.
#[must_use]
pub fn line_height_count(outcome: &DocumentOutcome) -> u32 {
    outcome
        .divergences
        .iter()
        .filter(|divergence| line_height(divergence))
        .count() as u32
}

/// Whether this document is one the line-height statement covers: a witness document whose
/// divergences include unexplained text drift or the page-count change that drift can cause.
#[must_use]
pub fn line_height_document(outcome: &DocumentOutcome) -> bool {
    outcome.family != document_engine::vocabulary::Family::Pdf
        && crate::oracle::corpus::is_witness(&outcome.document)
        && line_height_count(outcome) > 0
}

/// Every compared Office document's statement count, keyed by its statement key.
#[must_use]
pub fn counts(outcomes: &[DocumentOutcome], compared: &BTreeSet<&str>) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for outcome in outcomes {
        if !compared.contains(outcome.document.as_str()) || !line_height_document(outcome) {
            continue;
        }
        counts.insert(
            key(outcome.family.as_str(), &outcome.document),
            line_height_count(outcome),
        );
    }
    counts
}

/// The statement key for a document.
#[must_use]
pub fn key(family: &str, document: &str) -> String {
    let name = document
        .strip_prefix(family)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(document);
    format!("{family}/{name}/document/line-height")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_attaches_to_its_count_and_goes_stale_when_it_moves() {
        let statements = Statements {
            schema: 1,
            statements: vec![Statement {
                key: key("docx", "docx/arabic"),
                count: 3,
                reason: "the line-height drift".to_string(),
            }],
        };
        assert_eq!(
            key("docx", "docx/arabic"),
            "docx/arabic/document/line-height"
        );
        let documents: BTreeSet<&str> = ["docx/arabic"].into_iter().collect();
        let mut counts = BTreeMap::new();
        counts.insert("docx/arabic/document/line-height".to_string(), 3);
        let (used, stale) = statements.check(&counts, &documents);
        assert_eq!(used.len(), 1);
        assert!(stale.is_empty());

        counts.insert("docx/arabic/document/line-height".to_string(), 4);
        let (used, stale) = statements.check(&counts, &documents);
        assert!(used.is_empty());
        assert_eq!(stale.len(), 1);

        counts.remove("docx/arabic/document/line-height");
        let (used, stale) = statements.check(&counts, &documents);
        assert!(used.is_empty());
        assert_eq!(stale.len(), 1);
    }

    fn divergence(kind: DivergenceKind, sub: &str, cause: Cause) -> Divergence {
        Divergence {
            key: String::new(),
            page: Some(1),
            kind,
            sub: sub.to_string(),
            attribution: crate::oracle::compare::metric::Attribution::Undetermined,
            cause,
            observed_cause: None,
            detail: String::new(),
        }
    }

    #[test]
    fn the_line_height_statement_covers_text_drift_and_not_colour_or_size() {
        assert!(line_height(&divergence(
            DivergenceKind::Text,
            "moved",
            Cause::Unexplained
        )));
        assert!(line_height(&divergence(
            DivergenceKind::Text,
            "missing",
            Cause::Unexplained
        )));
        assert!(line_height(&divergence(
            DivergenceKind::PageCount,
            "",
            Cause::Unexplained
        )));
        assert!(!line_height(&divergence(
            DivergenceKind::Text,
            "colour",
            Cause::Unexplained
        )));
        assert!(!line_height(&divergence(
            DivergenceKind::Text,
            "resized",
            Cause::Unexplained
        )));
        assert!(!line_height(&divergence(
            DivergenceKind::Text,
            "moved",
            Cause::WordsAgree
        )));
        assert!(!line_height(&divergence(
            DivergenceKind::Fill,
            "moved",
            Cause::Unexplained
        )));
    }
}
