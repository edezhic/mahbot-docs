//! The workbook comparison: the engine's own computed cell values against the reference's record.
//!
//! A page shows what a formula computed, formatted; it cannot say whether the cell's own answer is
//! right. This half compares values: [`document_engine::test_support::formula_cells`] answers every
//! cell the engine's formula evaluation computed, and the record holds every cell the reference's
//! own export stated, read after it recalculated the workbook
//! ([`crate::oracle::reference::RECALCULATION`]).
//!
//! # What is compared
//!
//! Every cell either side states, in every sheet:
//!
//! - a number agrees at fifteen significant digits — [`document_engine::test_support::same_number`],
//!   the rule the engine itself compares two numbers with, so a value that reached the same answer
//!   by another path is not a disagreement;
//! - text, a boolean and an error's literal are compared exactly;
//! - `Empty` agrees with a missing engine value, because a cell the engine's model does not hold and
//!   one it holds empty state the same thing;
//! - a cell the engine answered but the record does not state, and a cell the record states but the
//!   engine answered nothing for, are disagreements.
//!
//! A cell whose formula reads the clock or a random source is **volatile**: the corpus declares it,
//! the record holds a marker instead of a value, and the comparison skips it and counts it as
//! volatile. The engine's own value there is neither right nor wrong — it is computed from the
//! moment and seed the document declares, which the reference cannot share.
//!
//! # What a decision has to cover
//!
//! A recorded cell decision names a document and a selector — a cell (`Calc!B5`), a range
//! (`Calc!B2:B9`) or a function family (`function:VLOOKUP`) — and states the side it blames, its
//! own cause, and why. It is used when it covers at least one disagreement this run; a decision that
//! covers none is **stale** and fails the run, exactly as a page decision does. An unreviewed
//! disagreement is reported and does not fail the run: the gate's verdict is about what a page
//! shows, and the next review reads the printed cell line.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use document_engine::test_support::{
    FormulaCell, FormulaValue, column_index, column_letters, same_number,
};

use crate::oracle::compare::RecordEntry;
use crate::oracle::compare::words::{named, named_readable};
use crate::oracle::corpus::Document;
use crate::oracle::engine::Built;
use crate::oracle::record::CellValue;
use crate::oracle::workbook;

named! {
    /// What the comparison itself can show a cell disagreement to be.
    CellCause {
        /// The engine answered no value for a cell it could not compute.
        Uncomputed => "uncomputed",
        /// Both sides answered, with different values.
        Value => "value",
        /// The record states a cell the engine answered nothing for.
        Missing => "missing",
        /// The engine answered a cell the record does not state.
        Extra => "extra",
    }
}

/// One cell the two sides disagree about.
#[derive(Clone, Debug, Serialize)]
pub struct Disagreement {
    /// The sheet's name.
    pub sheet: String,
    /// The cell's address.
    pub cell: String,
    /// What the comparison showed the disagreement to be.
    pub cause: CellCause,
    /// The engine's value, as the report states it.
    pub engine: String,
    /// The reference's value, as the report states it.
    pub reference: String,
    /// The engine's own sentence for a cell it could not compute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncomputed: Option<String>,
    /// Every function the cell's formula names, so a `function:` decision can cover it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<String>,
    /// The selector of the decision that covers it, when one does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
}

/// One workbook's cell comparison.
#[derive(Clone, Debug, Serialize)]
pub struct CellOutcome {
    /// Its key, `xlsx/<name>`.
    pub document: String,
    /// Why its cells were not compared, when they were not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_compared: Option<String>,
    /// How many cells were judged: every cell either side stated, volatile cells aside.
    pub compared: usize,
    /// How many of them agreed.
    pub agreed: usize,
    /// How many disagreements a recorded decision covers.
    pub decided: usize,
    /// How many cells were skipped because their formula is volatile.
    pub volatile: usize,
    /// How many disagreements no decision covers.
    pub unreviewed: usize,
    /// Every disagreement, in the order the record states the cells.
    pub disagreements: Vec<Disagreement>,
}

impl CellOutcome {
    /// An outcome for `document` whose cells were not compared, with the reason.
    #[must_use]
    pub fn uncovered(document: &str, reason: String) -> Self {
        Self {
            document: document.to_string(),
            not_compared: Some(reason),
            compared: 0,
            agreed: 0,
            decided: 0,
            volatile: 0,
            unreviewed: 0,
            disagreements: Vec::new(),
        }
    }

    /// Recompute the counts a decision check changes.
    fn tally(&mut self) {
        self.decided = self
            .disagreements
            .iter()
            .filter(|disagreement| disagreement.decided_by.is_some())
            .count();
        self.unreviewed = self.disagreements.len().saturating_sub(self.decided);
        self.agreed = self.compared.saturating_sub(self.disagreements.len());
    }

    /// Replace the run's machine paths with a stable word in the reason the outcome states, so the
    /// report does not change from run to run because a temporary area's name does.
    pub fn redact(&mut self, paths: &[&Path]) {
        let prefixes: Vec<String> = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|prefix| !prefix.is_empty())
            .collect();
        if prefixes.is_empty() {
            return;
        }
        if let Some(reason) = &mut self.not_compared {
            for prefix in &prefixes {
                if reason.contains(prefix.as_str()) {
                    *reason = reason.replace(prefix.as_str(), "<machine>");
                }
            }
        }
    }
}

/// Compare one workbook's engine values against its record entry, or report why the record
/// refused the document.
#[must_use]
pub fn compare(document: &Document, built: &Built, entry: RecordEntry<'_>) -> CellOutcome {
    let entry = match entry {
        RecordEntry::Entry(entry) => entry,
        RecordEntry::Refused(reason) => {
            return CellOutcome::uncovered(
                document.id,
                format!("the record refused {}: {reason}", document.id),
            );
        }
        RecordEntry::Missing => {
            return CellOutcome::uncovered(
                document.id,
                format!(
                    "the record holds no entry for {}: run the oracle's `record` mode to cover it",
                    document.id
                ),
            );
        }
    };
    let Some(table) = &entry.cells else {
        return CellOutcome::uncovered(
            document.id,
            format!(
                "the record holds no cell values for {}: run the oracle's `record` mode to cover it",
                document.id
            ),
        );
    };
    let exported = match workbook::read(&built.bytes) {
        Ok(exported) => exported,
        Err(reason) => return CellOutcome::uncovered(document.id, reason),
    };
    let engine_cells = document_engine::test_support::formula_cells(&built.path, &document.formula);
    // Keyed by a lower-cased sheet name, because a sheet's name is not case-sensitive and the two
    // sides spell it as they read it.
    let mut engine: BTreeMap<(String, u32, u32), FormulaCell> = engine_cells
        .into_iter()
        .map(|cell| ((cell.sheet.to_lowercase(), cell.column, cell.row), cell))
        .collect();
    let mut outcome = CellOutcome {
        document: document.id.to_string(),
        not_compared: None,
        compared: 0,
        agreed: 0,
        decided: 0,
        volatile: 0,
        unreviewed: 0,
        disagreements: Vec::new(),
    };
    for sheet in &table.sheets {
        for record in &sheet.cells {
            let Some((column, row)) = address(&record.cell) else {
                outcome.compared += 1;
                outcome.disagreements.push(Disagreement {
                    sheet: sheet.name.clone(),
                    cell: record.cell.clone(),
                    cause: CellCause::Missing,
                    engine: "none".to_string(),
                    reference: show_reference(&record.value),
                    uncomputed: None,
                    functions: Vec::new(),
                    decided_by: None,
                });
                continue;
            };
            let key = (sheet.name.to_lowercase(), column, row);
            if matches!(record.value, CellValue::Volatile)
                || workbook::is_volatile(document.volatile_cells, &sheet.name, &record.cell)
            {
                outcome.volatile += 1;
                engine.remove(&key);
                continue;
            }
            outcome.compared += 1;
            let functions = exported
                .formula(&sheet.name, &record.cell)
                .map_or_else(Vec::new, functions);
            match engine.remove(&key) {
                None => {
                    if matches!(record.value, CellValue::Empty) {
                        // An empty cell and a cell the engine's model does not hold state the same
                        // thing; there is nothing to disagree about.
                        continue;
                    }
                    outcome.disagreements.push(Disagreement {
                        sheet: sheet.name.clone(),
                        cell: record.cell.clone(),
                        cause: CellCause::Missing,
                        engine: "none".to_string(),
                        reference: show_reference(&record.value),
                        uncomputed: None,
                        functions,
                        decided_by: None,
                    });
                }
                Some(cell) => match &cell.value {
                    None => outcome.disagreements.push(Disagreement {
                        sheet: sheet.name.clone(),
                        cell: record.cell.clone(),
                        cause: CellCause::Uncomputed,
                        engine: "none".to_string(),
                        reference: show_reference(&record.value),
                        uncomputed: cell.uncomputed.clone(),
                        functions,
                        decided_by: None,
                    }),
                    Some(value) if agrees(value, &record.value) => {}
                    Some(value) => outcome.disagreements.push(Disagreement {
                        sheet: sheet.name.clone(),
                        cell: record.cell.clone(),
                        cause: CellCause::Value,
                        engine: show_engine(value),
                        reference: show_reference(&record.value),
                        uncomputed: None,
                        functions,
                        decided_by: None,
                    }),
                },
            }
        }
    }
    // Every engine cell the record does not state: the record was read sheet by sheet, so what is
    // left answered a cell it never held.
    for ((_, column, row), cell) in engine {
        if workbook::is_volatile(
            document.volatile_cells,
            &cell.sheet,
            &address_text(column, row),
        ) {
            outcome.volatile += 1;
            continue;
        }
        outcome.compared += 1;
        let cell_address = address_text(column, row);
        let functions = exported
            .formula(&cell.sheet, &cell_address)
            .map_or_else(Vec::new, functions);
        outcome.disagreements.push(Disagreement {
            sheet: cell.sheet.clone(),
            cell: cell_address,
            cause: CellCause::Extra,
            engine: cell
                .value
                .as_ref()
                .map_or_else(|| "none".to_string(), show_engine),
            reference: "absent".to_string(),
            uncomputed: cell.uncomputed.clone(),
            functions,
            decided_by: None,
        });
    }
    outcome.tally();
    outcome
}

/// Whether the engine's value and the reference's state the same thing.
#[must_use]
fn agrees(engine: &FormulaValue, reference: &CellValue) -> bool {
    match (engine, reference) {
        (FormulaValue::Number(one), CellValue::Number(other)) => same_number(*one, *other),
        (FormulaValue::Text(one), CellValue::Text(other)) => one == other,
        (FormulaValue::Bool(one), CellValue::Bool(other)) => one == other,
        (FormulaValue::Error(one), CellValue::Error(other)) => one == other,
        (FormulaValue::Empty, CellValue::Empty) => true,
        _ => false,
    }
}

/// One value, as a report line states it.
fn show_engine(value: &FormulaValue) -> String {
    match value {
        FormulaValue::Number(number) => show_number(*number),
        FormulaValue::Text(text) => format!("\"{text}\""),
        FormulaValue::Bool(flag) => flag.to_string(),
        FormulaValue::Error(error) => error.clone(),
        FormulaValue::Empty => "empty".to_string(),
    }
}

/// One value, as a report line states it.
fn show_reference(value: &CellValue) -> String {
    match value {
        CellValue::Number(number) => show_number(*number),
        CellValue::Text(text) => format!("\"{text}\""),
        CellValue::Bool(flag) => flag.to_string(),
        CellValue::Error(error) => error.clone(),
        CellValue::Empty => "empty".to_string(),
        CellValue::Volatile => "volatile".to_string(),
    }
}

/// A number without a trailing `.0` on a whole value, so the report reads as the workbook does.
fn show_number(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

/// A cell address's column and row, both one-based: `B5` is column 2, row 5.
#[must_use]
pub fn address(cell: &str) -> Option<(u32, u32)> {
    let split = cell.find(|character: char| character.is_ascii_digit())?;
    let (letters, digits) = cell.split_at(split);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let column = column_index(letters)?.checked_add(1)?;
    let row = digits.parse::<u32>().ok()?;
    (row > 0).then_some((column, row))
}

/// A column and row as a workbook spells them.
#[must_use]
pub fn address_text(column: u32, row: u32) -> String {
    let letters = column_letters(usize::try_from(column.saturating_sub(1)).unwrap_or(0));
    format!("{letters}{row}")
}

/// Every function a formula names, in the order it names them, with a quoted string's own text set
/// aside: `IF(A1=1,VLOOKUP(...),0)` names `IF` and `VLOOKUP`.
///
/// A file stores a function it added after the format's first edition behind an `_xlfn.` or
/// `_xlws.` prefix, so the name is stripped of both before it is answered: the function the formula
/// names is `FILTER`, however the file spells it.
#[must_use]
fn functions(formula: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut name = String::new();
    let mut quoted = false;
    let mut characters = formula.chars().peekable();
    while let Some(character) = characters.next() {
        if quoted {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                } else {
                    quoted = false;
                }
            }
            continue;
        }
        match character {
            '"' => {
                quoted = true;
                name.clear();
            }
            '(' => {
                if !name.is_empty() && !name.starts_with(|first: char| first.is_ascii_digit()) {
                    out.push(bare(&name).to_owned());
                }
                name.clear();
            }
            character if character.is_ascii_alphanumeric() || matches!(character, '_' | '.') => {
                name.push(character);
            }
            _ => name.clear(),
        }
    }
    out
}

/// `name` with the prefixes a file stores a future function behind removed, in any order and any
/// number of times: Excel writes `_xlfn._xlws.FILTER` for `FILTER`.
///
/// The engine's own rule is `formula::manifest::base_name`; this is the oracle's restatement of it,
/// because the oracle is a test target of another crate root and cannot reach a crate-private item.
fn bare(name: &str) -> &str {
    let mut name = name;
    loop {
        let stripped = ["_xlfn.", "_xlws."].into_iter().find_map(|prefix| {
            (name.len() >= prefix.len()
                && name.is_char_boundary(prefix.len())
                && name[..prefix.len()].eq_ignore_ascii_case(prefix))
            .then(|| &name[prefix.len()..])
        });
        match stripped {
            Some(rest) => name = rest,
            None => return name,
        }
    }
}

/// The committed cell decisions.
#[derive(Clone, Debug, Deserialize)]
pub struct CellDecisions {
    /// The shape version.
    pub schema: u32,
    /// The decisions, in the file's order.
    pub decisions: Vec<CellDecision>,
}

/// One recorded cell decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellDecision {
    /// The corpus document's id, `xlsx/formulas`.
    pub document: String,
    /// What it covers: a cell (`Calc!B5`), a range (`Calc!B2:B9`) or a function family
    /// (`function:VLOOKUP`). The most specific selector that covers the disagreement is the one to
    /// state.
    pub cell: String,
    /// Why.
    pub reason: String,
    /// Which side the reviewer judged wrong.
    pub side: CellSide,
    /// What the reviewer judged the disagreement to be. The reviewer's own word — `uncomputed`,
    /// `formatting`, `function` — not the comparison's cause, which is stated separately.
    pub cause: String,
}

named_readable! {
    /// Which side a reviewer judged wrong.
    CellSide {
        /// The engine's own computation.
        Engine => "engine",
        /// The reference's own computation.
        Reference => "reference",
    }
}

impl CellDecisions {
    /// Read the cell decisions under `root`, with the digest of the bytes they were parsed from, so
    /// the report's identity names the bytes the run actually used.
    ///
    /// # Errors
    ///
    /// The file cannot be read or parsed, its shape is not this tool's, a decision states no
    /// document, reason or cause, a selector is none of the three shapes, or one document and
    /// selector repeat.
    pub fn read_with_digest(root: &Path) -> Result<(Self, String), String> {
        let path = root.join("cell-decisions.json");
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let decisions: Self = serde_json::from_slice(&bytes)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if decisions.schema != 1 {
            return Err(format!(
                "{} states shape {}, not 1",
                path.display(),
                decisions.schema
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for decision in &decisions.decisions {
            if decision.document.trim().is_empty()
                || decision.reason.trim().is_empty()
                || decision.cause.trim().is_empty()
            {
                return Err(format!(
                    "{} holds a decision with no document, reason or cause",
                    path.display()
                ));
            }
            if !selector_is_valid(&decision.cell) {
                return Err(format!(
                    "{} holds a decision for {} whose cell {} is none of a cell, a range or a function family",
                    path.display(),
                    decision.document,
                    decision.cell
                ));
            }
            if !seen.insert((decision.document.clone(), decision.cell.clone())) {
                return Err(format!(
                    "{} states {} for {} twice",
                    path.display(),
                    decision.cell,
                    decision.document
                ));
            }
        }
        let digest = crate::oracle::canonical::digest(&bytes);
        Ok((decisions, digest))
    }

    /// The decisions that cover a disagreement this run, and the ones that no longer do.
    ///
    /// A decision whose document was not compared this run — the record could not be read, the
    /// document was narrowed out, or the record holds no cell values for it — is neither used nor
    /// stale: the absence is the stated reason rather than a stale judgement. One whose document no
    /// run declares, or that covers no disagreement, is stale.
    #[must_use]
    pub fn check(&self, outcomes: &mut [CellOutcome]) -> (Vec<CellDecision>, Vec<String>) {
        let mut used = Vec::new();
        let mut stale = Vec::new();
        for decision in &self.decisions {
            let Some(outcome) = outcomes
                .iter_mut()
                .find(|outcome| outcome.document == decision.document)
            else {
                // A document this run did not compare judged nothing; one no run declares at all is
                // a stale decision.
                if !crate::oracle::compare::declared(&decision.document) {
                    stale.push(format!(
                        "{}/{} (no run declares such a document)",
                        decision.document, decision.cell
                    ));
                }
                continue;
            };
            if outcome.not_compared.is_some() {
                continue;
            }
            let mut covered = 0usize;
            for disagreement in &mut outcome.disagreements {
                if disagreement.decided_by.is_some() {
                    continue;
                }
                if covers(&decision.cell, disagreement) {
                    disagreement.decided_by = Some(decision.cell.clone());
                    covered += 1;
                }
            }
            if covered == 0 {
                stale.push(format!("{}/{}", decision.document, decision.cell));
            } else {
                used.push(decision.clone());
            }
        }
        for outcome in outcomes {
            outcome.tally();
        }
        (used, stale)
    }
}

/// Whether a selector is one of the three shapes a decision may state.
fn selector_is_valid(selector: &str) -> bool {
    if let Some(function) = selector.strip_prefix("function:") {
        return !function.trim().is_empty()
            && function.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '.')
            });
    }
    let Some((sheet, target)) = selector.split_once('!') else {
        return false;
    };
    if sheet.trim().is_empty() {
        return false;
    }
    match target.split_once(':') {
        Some((start, end)) => address(start).is_some() && address(end).is_some(),
        None => address(target).is_some(),
    }
}

/// Whether a decision's selector covers a disagreement.
fn covers(selector: &str, disagreement: &Disagreement) -> bool {
    if let Some(function) = selector.strip_prefix("function:") {
        return disagreement
            .functions
            .iter()
            .any(|named| named.eq_ignore_ascii_case(function));
    }
    let Some((sheet, target)) = selector.split_once('!') else {
        return false;
    };
    if !sheet.eq_ignore_ascii_case(&disagreement.sheet) {
        return false;
    }
    let Some((column, row)) = address(&disagreement.cell) else {
        return false;
    };
    match target.split_once(':') {
        Some((start, end)) => {
            let Some((first_column, first_row)) = address(start) else {
                return false;
            };
            let Some((last_column, last_row)) = address(end) else {
                return false;
            };
            column >= first_column && column <= last_column && row >= first_row && row <= last_row
        }
        None => target.eq_ignore_ascii_case(&disagreement.cell),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_reads_as_a_column_and_a_row() {
        assert_eq!(address("A1"), Some((1, 1)));
        assert_eq!(address("B5"), Some((2, 5)));
        assert_eq!(address("Z1"), Some((26, 1)));
        assert_eq!(address("AA1"), Some((27, 1)));
        assert_eq!(address_text(27, 1), "AA1");
        assert_eq!(address("5"), None);
        assert_eq!(address("A"), None);
    }

    #[test]
    fn a_formula_names_the_functions_it_calls_and_not_its_text() {
        assert_eq!(
            functions("IF(A1=1,VLOOKUP(B1,C1:D2,2,FALSE),\"N/A\")"),
            vec!["IF".to_string(), "VLOOKUP".to_string()]
        );
        assert_eq!(functions("\"SUM(1)\"&A1").len(), 0);
    }

    #[test]
    fn same_number_compares_at_fifteen_significant_digits_and_text_does_not() {
        assert!(same_number(0.1 + 0.2, 0.3));
        assert!(!same_number(1.0, 1.000_001));
        // The tenth digit is inside the fifteen the engine holds, so it is a real disagreement.
        assert!(!same_number(1.0, 1.000_000_001));
        assert!(agrees(
            &FormulaValue::Text("a".to_string()),
            &CellValue::Text("a".to_string())
        ));
        assert!(!agrees(
            &FormulaValue::Text("a".to_string()),
            &CellValue::Text("A".to_string())
        ));
        assert!(agrees(&FormulaValue::Empty, &CellValue::Empty));
    }

    #[test]
    fn a_decision_covers_a_cell_a_range_or_a_function_family() {
        let disagreement = Disagreement {
            sheet: "Calc".to_string(),
            cell: "B5".to_string(),
            cause: CellCause::Value,
            engine: String::new(),
            reference: String::new(),
            uncomputed: None,
            functions: vec!["VLOOKUP".to_string()],
            decided_by: None,
        };
        assert!(covers("Calc!B5", &disagreement));
        assert!(covers("calc!b5", &disagreement));
        assert!(covers("Calc!B2:B9", &disagreement));
        assert!(!covers("Calc!B6:B9", &disagreement));
        assert!(!covers("Lookup!B5", &disagreement));
        assert!(covers("function:vlookup", &disagreement));
        assert!(!covers("function:SUM", &disagreement));
    }

    #[test]
    fn a_decision_that_covers_a_disagreement_is_used_and_one_that_covers_none_is_stale() {
        let disagreement = Disagreement {
            sheet: "Calc".to_string(),
            cell: "B5".to_string(),
            cause: CellCause::Value,
            engine: "1".to_string(),
            reference: "2".to_string(),
            uncomputed: None,
            functions: Vec::new(),
            decided_by: None,
        };
        let mut outcomes = vec![CellOutcome {
            document: "xlsx/sample".to_string(),
            not_compared: None,
            compared: 1,
            agreed: 0,
            decided: 0,
            volatile: 0,
            unreviewed: 0,
            disagreements: vec![disagreement],
        }];
        let decisions = CellDecisions {
            schema: 1,
            decisions: vec![
                CellDecision {
                    document: "xlsx/sample".to_string(),
                    cell: "Calc!B5".to_string(),
                    reason: "reviewed".to_string(),
                    side: CellSide::Engine,
                    cause: "uncomputed".to_string(),
                },
                CellDecision {
                    document: "xlsx/sample".to_string(),
                    cell: "Calc!B9".to_string(),
                    reason: "reviewed".to_string(),
                    side: CellSide::Reference,
                    cause: "function".to_string(),
                },
            ],
        };
        let (used, stale) = decisions.check(&mut outcomes);
        assert_eq!(used.len(), 1);
        assert_eq!(used[0].cell, "Calc!B5");
        assert_eq!(stale, vec!["xlsx/sample/Calc!B9".to_string()]);
        assert_eq!(outcomes[0].decided, 1);
        assert_eq!(outcomes[0].unreviewed, 0);
        assert_eq!(outcomes[0].agreed, 0);
    }
}
