//! The reviewed allowance's generator: one entry per divergence from the run's own output, written
//! for a person to review in the diff. An ordinary run never reaches this; `--generate-decisions`
//! asks for it deliberately.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::oracle::compare::decisions::{Category, Decision, Decisions};
use crate::oracle::compare::metric::{
    Cause, DocumentOutcome, Occurrences, StatedKind, document_of,
};
use crate::oracle::compare::statements::{Statement, Statements, key, line_height};
use document_engine::vocabulary::Family;

/// Write `decisions.json` and `statements.json` under `root` from this run's divergences, preserving
/// entries for documents this run did not compare, and return the two sets the run then checks with.
///
/// # Errors
///
/// A key carries more than one cause the decision mechanism cannot state as one, the generated
/// allowance does not attach to this run, or a file cannot be serialised or written.
pub fn allowance(
    decisions: &Decisions,
    statements: &Statements,
    outcomes: &[DocumentOutcome],
    counts: &BTreeMap<String, Occurrences>,
    statement_counts: &BTreeMap<String, u32>,
    compared: &BTreeSet<&str>,
    root: &Path,
) -> Result<(Decisions, Statements), String> {
    let mut details: BTreeMap<&str, &str> = BTreeMap::new();
    let mut line_height_reasons: BTreeMap<String, String> = BTreeMap::new();
    let mut covered: BTreeSet<String> = BTreeSet::new();
    for outcome in outcomes {
        let statement_key = key(outcome.family.as_str(), &outcome.document);
        let covered_by_statement = statement_counts.contains_key(&statement_key);
        for divergence in &outcome.divergences {
            details
                .entry(divergence.key.as_str())
                .or_insert(&divergence.detail);
            if covered_by_statement && line_height(divergence) {
                covered.insert(divergence.key.clone());
            }
        }
        if let Some(detail) = outcome
            .stated
            .iter()
            .find(|stated| stated.kind == StatedKind::LineHeight)
        {
            line_height_reasons.insert(statement_key, detail.detail.clone());
        }
    }
    let pdf_documents: BTreeSet<&str> = outcomes
        .iter()
        .filter(|outcome| outcome.family == Family::Pdf)
        .map(|outcome| outcome.document.as_str())
        .collect();
    let existing: BTreeMap<&str, &Decision> = decisions
        .decisions
        .iter()
        .map(|decision| (decision.key.as_str(), decision))
        .collect();
    let mut generated = Vec::new();
    for (key, occurrences) in counts {
        let document = document_of(key);
        if pdf_documents.contains(document.as_str()) {
            continue;
        }
        if covered.contains(key)
            && occurrences.causes.len() == 1
            && occurrences.causes.contains(Cause::Unexplained.as_str())
        {
            continue;
        }
        if occurrences.causes.len() > 1 {
            return Err(format!(
                "the divergence key {key} carries more than one cause ({}); a decision states one",
                occurrences
                    .causes
                    .iter()
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let preserve = existing
            .get(key.as_str())
            .filter(|decision| {
                compared.contains(document.as_str())
                    && occurrences
                        .causes
                        .iter()
                        .any(|cause| *cause == decision.cause.as_str())
            })
            .map(|decision| (*decision).clone());
        if let Some(decision) = preserve {
            generated.push(Decision {
                count: occurrences.count,
                ..decision
            });
            continue;
        }
        let word = occurrences
            .causes
            .iter()
            .next()
            .ok_or_else(|| format!("the divergence key {key} states no cause"))?;
        let cause = Cause::from_word(word)
            .ok_or_else(|| format!("the divergence key {key} states the unknown cause {word}"))?;
        let detail = details.get(key.as_str()).copied().unwrap_or("");
        generated.push(Decision {
            key: key.clone(),
            count: occurrences.count,
            cause,
            observed_cause: None,
            category: Category::EngineDefect,
            reason: format!(
                "the comparison shows: {detail}. Recorded as a known gap until the drawing work \
                 closes it."
            ),
        });
    }
    for decision in &decisions.decisions {
        let document = document_of(&decision.key);
        if pdf_documents.contains(document.as_str())
            || (!compared.contains(document.as_str()) && !counts.contains_key(&decision.key))
        {
            generated.push(decision.clone());
        }
    }
    generated.sort_by(|one, other| one.key.cmp(&other.key));
    let decisions_out = Decisions {
        schema: 1,
        decisions: generated,
    };
    let (_, stale_decisions) = decisions_out.check(counts, compared);
    if !stale_decisions.is_empty() {
        return Err(format!(
            "the generated decisions do not attach: {}",
            stale_decisions.join("; ")
        ));
    }

    let mut generated_statements = Vec::new();
    for (key, count) in statement_counts {
        let reason = line_height_reasons.get(key).cloned().unwrap_or_else(|| {
            "the record's line height is a fraction of a point taller than the engine's own for \
             the same face and size; the difference accumulates down a long page"
                .to_string()
        });
        generated_statements.push(Statement {
            key: key.clone(),
            count: *count,
            reason,
        });
    }
    for statement in &statements.statements {
        let document = document_of(&statement.key);
        if !compared.contains(document.as_str()) && !statement_counts.contains_key(&statement.key) {
            generated_statements.push(statement.clone());
        }
    }
    generated_statements.sort_by(|one, other| one.key.cmp(&other.key));
    let statements_out = Statements {
        schema: 1,
        statements: generated_statements,
    };
    let (_, stale_statements) = statements_out.check(statement_counts, compared);
    if !stale_statements.is_empty() {
        return Err(format!(
            "the generated statements do not attach: {}",
            stale_statements.join("; ")
        ));
    }
    write_json_pair(
        root,
        "decisions.json",
        &decisions_out,
        "statements.json",
        &statements_out,
    )?;
    Ok((decisions_out, statements_out))
}

/// Serialise two JSON files before publishing either, so a serialisation failure leaves both
/// committed files untouched.
fn write_json_pair<A: serde::Serialize, B: serde::Serialize>(
    root: &Path,
    first_name: &str,
    first: &A,
    second_name: &str,
    second: &B,
) -> Result<(), String> {
    let first_path = root.join(first_name);
    let second_path = root.join(second_name);
    let first_text = json_text(&first_path, first)?;
    let second_text = json_text(&second_path, second)?;
    let first_temp = first_path.with_extension("json.tmp");
    let second_temp = second_path.with_extension("json.tmp");
    if let Err(error) = std::fs::write(&first_temp, first_text) {
        let _ = std::fs::remove_file(&first_temp);
        return Err(format!("cannot write {}: {error}", first_temp.display()));
    }
    if let Err(error) = std::fs::write(&second_temp, second_text) {
        let _ = std::fs::remove_file(&first_temp);
        let _ = std::fs::remove_file(&second_temp);
        return Err(format!("cannot write {}: {error}", second_temp.display()));
    }
    let first_old = match std::fs::read(&first_path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            let _ = std::fs::remove_file(&first_temp);
            let _ = std::fs::remove_file(&second_temp);
            return Err(format!("cannot read {}: {error}", first_path.display()));
        }
    };
    if let Err(error) = std::fs::rename(&first_temp, &first_path) {
        let _ = std::fs::remove_file(&first_temp);
        let _ = std::fs::remove_file(&second_temp);
        return Err(format!("cannot write {}: {error}", first_path.display()));
    }
    if let Err(error) = std::fs::rename(&second_temp, &second_path) {
        let _ = std::fs::remove_file(&second_temp);
        let restored = match first_old {
            Some(bytes) => std::fs::write(&first_temp, bytes)
                .and_then(|()| std::fs::rename(&first_temp, &first_path)),
            None => std::fs::remove_file(&first_path),
        };
        let _ = std::fs::remove_file(&first_temp);
        let cleanup = if restored.is_ok() {
            String::new()
        } else {
            "; the first file could not be restored".to_string()
        };
        return Err(format!(
            "cannot write {}: {error}{cleanup}",
            second_path.display()
        ));
    }
    Ok(())
}

/// Pretty, newline-terminated JSON, so a deliberate record diffs by line.
fn json_text<T: serde::Serialize>(path: &Path, value: &T) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot serialise {}: {error}", path.display()))?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::compare::cases::Class;
    use crate::oracle::compare::metric::{Attribution, Divergence, DivergenceKind};
    use document_engine::vocabulary::Family;

    fn outcome(document: &str, family: Family, divergence: Divergence) -> DocumentOutcome {
        DocumentOutcome {
            document: document.to_string(),
            family,
            class: Class::Text,
            engine_pages: Some(1),
            outside_pages: Some(1),
            pages: Vec::new(),
            divergences: vec![divergence],
            stated: Vec::new(),
            not_compared: Vec::new(),
            mechanism_failures: Vec::new(),
        }
    }

    fn divergence(key: &str) -> Divergence {
        Divergence {
            key: key.to_string(),
            page: Some(1),
            kind: DivergenceKind::Pixels,
            sub: String::new(),
            attribution: Attribution::Undetermined,
            cause: Cause::Unexplained,
            observed_cause: None,
            detail: "a difference".to_string(),
        }
    }

    #[test]
    fn the_generator_never_writes_a_new_pdf_decision() {
        let temp = crate::oracle::TempArea::new("generate-pdf").unwrap();
        let document = outcome("pdf/text", Family::Pdf, divergence("pdf/text/1/pixels"));
        let mut counts = BTreeMap::new();
        counts.insert(
            "pdf/text/1/pixels".to_string(),
            Occurrences {
                count: 1,
                causes: BTreeSet::from([Cause::Unexplained.as_str()]),
                observed: std::collections::BTreeSet::new(),
            },
        );
        let (decisions, statements) = allowance(
            &Decisions {
                schema: 1,
                decisions: Vec::new(),
            },
            &Statements {
                schema: 1,
                statements: Vec::new(),
            },
            &[document],
            &counts,
            &BTreeMap::new(),
            &BTreeSet::from(["pdf/text"]),
            temp.path(),
        )
        .unwrap();
        assert!(decisions.decisions.is_empty());
        assert!(statements.statements.is_empty());
    }

    #[test]
    fn a_stale_pdf_decision_is_refused_before_any_file_is_written() {
        let temp = crate::oracle::TempArea::new("generate-stale-pdf").unwrap();
        let document = outcome("pdf/text", Family::Pdf, divergence("pdf/text/1/pixels"));
        let mut counts = BTreeMap::new();
        counts.insert(
            "pdf/text/1/pixels".to_string(),
            Occurrences {
                count: 1,
                causes: BTreeSet::from([Cause::Unexplained.as_str()]),
                observed: std::collections::BTreeSet::new(),
            },
        );
        let existing = Decisions {
            schema: 1,
            decisions: vec![Decision {
                key: "pdf/text/1/pixels".to_string(),
                count: 1,
                cause: Cause::WordsAgree,
                observed_cause: None,
                category: Category::EngineDefect,
                reason: "a reviewed PDF decision".to_string(),
            }],
        };
        let decisions_path = temp.path().join("decisions.json");
        let statements_path = temp.path().join("statements.json");
        std::fs::write(&decisions_path, "kept").unwrap();
        std::fs::write(&statements_path, "kept").unwrap();
        let error = allowance(
            &existing,
            &Statements {
                schema: 1,
                statements: Vec::new(),
            },
            &[document],
            &counts,
            &BTreeMap::new(),
            &BTreeSet::from(["pdf/text"]),
            temp.path(),
        )
        .unwrap_err();
        assert!(error.contains("do not attach"), "{error}");
        assert_eq!(std::fs::read_to_string(&decisions_path).unwrap(), "kept");
        assert_eq!(std::fs::read_to_string(&statements_path).unwrap(), "kept");
    }

    #[test]
    fn a_multi_cause_key_is_refused_even_when_a_decision_exists() {
        let temp = crate::oracle::TempArea::new("generate-causes").unwrap();
        let document = outcome(
            "docx/report",
            Family::Docx,
            divergence("docx/report/1/fill/extra"),
        );
        let mut counts = BTreeMap::new();
        counts.insert(
            "docx/report/1/fill/extra".to_string(),
            Occurrences {
                count: 1,
                causes: BTreeSet::from([Cause::Unexplained.as_str(), Cause::WordsAgree.as_str()]),
                observed: std::collections::BTreeSet::new(),
            },
        );
        let existing = Decisions {
            schema: 1,
            decisions: vec![Decision {
                key: "docx/report/1/fill/extra".to_string(),
                count: 1,
                cause: Cause::Unexplained,
                observed_cause: None,
                category: Category::EngineDefect,
                reason: "a decision this test records".to_string(),
            }],
        };
        let error = allowance(
            &existing,
            &Statements {
                schema: 1,
                statements: Vec::new(),
            },
            &[document],
            &counts,
            &BTreeMap::new(),
            &BTreeSet::from(["docx/report"]),
            temp.path(),
        )
        .unwrap_err();
        assert!(error.contains("more than one cause"), "{error}");
    }
}
