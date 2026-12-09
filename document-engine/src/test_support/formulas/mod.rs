//! One witness per function the engine implements: the call that shows it computing, the calls
//! whose shape changes its answer, and, where a function lifts over an array, the call that shows
//! it lifting.
//!
//! The list is the corpus's answer to a real risk: a function whose range form, array form, error
//! form or omitted argument is wrong passes every test that only checks the one cell a family
//! example states. [`witnesses`] is therefore complete over
//! [`manifest::IMPLEMENTED`](crate::formula::manifest::IMPLEMENTED) — the completeness test fails
//! on a function it does not name — and every witness states the shapes that make a function answer
//! differently.
//!
//! # The workbook
//!
//! [`build::xlsx_formulas_witnesses`](super::build::xlsx_formulas_witnesses) writes one row block
//! of five rows per witness on a sheet named `Witnesses`: the function's name in `A`, its ordinary
//! call in `B`, one call per shape kind in `C`..`F` — range, error, omitted argument, text — and
//! the array call in `G`, as an array formula whose `ref` covers the shape the call answers.
//!
//! Every call reads the `Data` sheet, whose regions are the whole vocabulary a witness may use:
//!
//! | region | what it holds |
//! |---|---|
//! | `Data!A1:A4` | the numbers 1, 2, 3, 4 |
//! | `Data!B1:B4` | the numbers 10, 20, 30, 40 |
//! | `Data!C1:C4` | the text `alpha`, `Beta`, `gamma`, `delta` |
//! | `Data!D1:D4` | the numbers 0.1, 0.5, 0.25, 1.5 |
//! | `Data!E1:E4` | the date serials 45292, 45293, 45294, 45300 (2024-01-01 onwards) |
//! | `Data!F1:F2` | the logicals `TRUE`, `FALSE` |
//! | `Data!G1:G3` | the errors `#DIV/0!`, `#N/A`, `#VALUE!` |
//! | `Data!H1`, `Data!H3` | the text `2` and the text `x` |
//! | `Data!I1:J4` | a vertical lookup table: 1..4 beside `one`..`four` |
//! | `Data!I6:L7` | a horizontal lookup table: 1..4 above `one`..`four` |
//! | `Data!K1:K3` | the text `  padded  `, `Hello,World`, `abc` |
//! | `Data!L1:N4` | a database with headers `Item`, `Amount`, `Qty` and three rows |
//! | `Data!P1:P2` | the criteria `Amount`, `>20` |
//! | `Data!R1:R3`, `Data!S1:S3` | 1, 2, 3 and 10, 20, 30, a sorted vector and its result |
//! | `Data!T1` | a formula cell, `SUM(Data!A1:A2)`, which `FORMULATEXT` and `ISFORMULA` read |
//! | `Data!U1:U2` | a blocked spill anchor, `{1;2}`, and the value `7` in its way |
//!
//! A witness is a claim about Excel, and the outside opinion is what checks it: the same workbook
//! is compared cell by cell against the reference's own recalculation, so a witness whose engine
//! answer differs from Excel's is either a defect in the engine or a reviewed decision.
//!
//! The five functions whose answer depends on the moment — `NOW`, `RAND`, `RANDARRAY`, `RANDBETWEEN`
//! and `TODAY` — are witnessed by `formulas-volatile` instead: that document states the moment and
//! the seed they read and holds a marker for every cell whose value moves, which this workbook states
//! neither of.

mod a_to_l;
mod m_to_z;

use a_to_l::WITNESSES as A_TO_L;
use m_to_z::WITNESSES as M_TO_Z;

/// One function the engine implements, and the calls that witness it.
pub(crate) struct Witness {
    /// The function's name, as [`manifest::IMPLEMENTED`](crate::formula::manifest::IMPLEMENTED)
    /// spells it.
    pub(crate) function: &'static str,
    /// The call that shows it computing on ordinary arguments.
    pub(crate) call: &'static str,
    /// The calls whose shape changes its answer.
    pub(crate) shapes: &'static [Shape],
    /// The call that shows it answering one value per element, and the shape it answers.
    pub(crate) array: Option<Over>,
}

/// One call whose argument shape changes what a function answers.
pub(crate) struct Shape {
    /// The call, as a formula's body.
    pub(crate) call: &'static str,
    /// What makes it different.
    pub(crate) kind: ShapeKind,
}

/// The shape a [`Shape`] changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ShapeKind {
    /// A range where the function reads a scalar, or where it aggregates the range's cells.
    Range,
    /// An argument that is an error value, which the function propagates or refuses.
    Error,
    /// An argument the call leaves out, so the function's default is what answers.
    Omitted,
    /// Text where the function reads a number, so its coercion is what answers.
    Text,
}

/// A call that answers one value per element, and the shape it answers.
pub(crate) struct Over {
    /// The call, as a formula's body.
    pub(crate) call: &'static str,
    /// The rows it answers, which is part of the `ref` an array formula states.
    pub(crate) rows: u32,
    /// The columns it answers.
    pub(crate) cols: u32,
}

/// Every witness, in one list.
pub(crate) fn witnesses() -> Vec<&'static Witness> {
    A_TO_L.iter().chain(M_TO_Z).collect()
}

/// The row the first witness's block starts at, below the sheet's header row.
pub(crate) const FIRST_ROW: u32 = 2;

/// The rows one witness's block occupies: the row its ordinary call is written on and the four
/// below it, one per shape kind.
pub(crate) const BLOCK_ROWS: u32 = 5;

/// The column, counted from zero, that the array call is written in.
pub(crate) const ARRAY_COLUMN: usize = 6;

/// The row a witness's block starts at.
///
/// # Panics
///
/// When the index is past the rows a sheet holds, which no table this crate builds is.
#[must_use]
pub(crate) fn block_row(index: usize) -> u32 {
    FIRST_ROW + BLOCK_ROWS * u32::try_from(index).expect("a witness index that fits a row")
}

impl ShapeKind {
    /// The column, counted from zero, this shape's call is written in.
    #[must_use]
    pub(crate) const fn column(self) -> usize {
        match self {
            Self::Range => 2,
            Self::Error => 3,
            Self::Omitted => 4,
            Self::Text => 5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ShapeKind, witnesses};
    use crate::formula::{IMPLEMENTED, LIFTS, Value};

    /// The functions that take no argument at all, so there is no argument position an error value
    /// could stand in and no shape for a witness to state.
    const NO_ARGUMENTS: &[&str] = &["FALSE", "NA", "NOW", "PI", "RAND", "TODAY", "TRUE"];

    /// The functions whose value depends on the moment or the random source. They are witnessed by
    /// `formulas-volatile` instead, which states the moment and the seed its formulas read and holds
    /// a marker for every cell whose value moves — a value one run computed is not one a record can
    /// keep, and this workbook states neither.
    const VOLATILE: &[&str] = &["NOW", "RAND", "RANDARRAY", "RANDBETWEEN", "TODAY"];

    /// Every function the engine implements has a witness, and every witness names one.
    #[test]
    fn every_implemented_function_has_a_witness() {
        let list = witnesses();
        let mut named: Vec<&str> = list.iter().map(|witness| witness.function).collect();
        named.sort_unstable();
        let before = named.len();
        named.dedup();
        assert_eq!(before, named.len(), "a function is witnessed twice");
        for function in IMPLEMENTED {
            if VOLATILE.contains(function) {
                assert!(
                    named.binary_search(function).is_err(),
                    "{function} reads the moment, so its witness belongs to `formulas-volatile`"
                );
                continue;
            }
            assert!(
                named.binary_search(function).is_ok(),
                "{function} is implemented and no witness names it"
            );
        }
        for function in &named {
            assert!(
                IMPLEMENTED.contains(function),
                "the witness for {function} names a function the engine does not implement"
            );
        }
    }

    /// Every witness states a shape, and a function that lifts states the array it lifts over.
    #[test]
    fn every_witness_states_its_shapes() {
        for witness in witnesses() {
            assert!(
                !witness.shapes.is_empty() || NO_ARGUMENTS.contains(&witness.function),
                "{} states no shape: a function whose range, error, omitted or text form is wrong \
                 would pass unnoticed",
                witness.function
            );
            if LIFTS.contains(&witness.function) {
                assert!(
                    witness.array.is_some(),
                    "{} lifts over an array and states no array call",
                    witness.function
                );
            }
            let mut kinds: Vec<ShapeKind> = witness.shapes.iter().map(|shape| shape.kind).collect();
            kinds.sort_unstable_by_key(|kind| format!("{kind:?}"));
            let before = kinds.len();
            kinds.dedup();
            assert_eq!(
                before,
                kinds.len(),
                "{} states one shape kind twice, and the sheet has one column per kind",
                witness.function
            );
            assert!(
                kinds.contains(&ShapeKind::Error) || NO_ARGUMENTS.contains(&witness.function),
                "{} states no error argument, so its propagation is unwitnessed",
                witness.function
            );
        }
    }

    /// Every witness's call computes, and every array call answers exactly the shape it states.
    ///
    /// A call the engine cannot read would be compared against the reference's answer as "nothing"
    /// and read as an engine gap; a call whose array answers another shape would be laid out over
    /// the wrong cells. Both are the table's own mistakes, so both are caught here rather than in a
    /// comparison against another program.
    #[test]
    fn every_witness_call_computes_and_every_array_answers_its_shape() {
        let bytes = super::super::build::xlsx_formulas_witnesses();
        let parts =
            crate::writing::read_package(&bytes).expect("the witness workbook is a package");
        let computed = crate::formula::compute(
            &mut crate::formula::MemoryPackage::new(&parts),
            &crate::FormulaInput::default(),
        );
        let sheet = computed
            .sheets
            .iter()
            .find(|sheet| sheet.name == "Witnesses")
            .expect("the witness sheet");
        let mut wrong: Vec<String> = Vec::new();
        for (index, witness) in witnesses().iter().enumerate() {
            let row = super::block_row(index);
            let cell = |column: usize| sheet.cells.get(&(u32::try_from(column + 1).ok()?, row));
            let stated = |column: usize, call: &str, wrong: &mut Vec<String>| {
                let Some(cell) = cell(column) else {
                    wrong.push(format!(
                        "{}: no cell at ({column}, {row})",
                        witness.function
                    ));
                    return None;
                };
                if let Some(reason) = &cell.uncomputed {
                    wrong.push(format!(
                        "{}: `{call}` is not computed ({reason:?})",
                        witness.function
                    ));
                }
                cell.value.as_ref()
            };
            if let Some(value) = stated(1, witness.call, &mut wrong)
                && value.error().is_some()
                && witness.function != "NA"
            {
                wrong.push(format!(
                    "{}: `{}` answers an error instead of a value",
                    witness.function, witness.call
                ));
            }
            for shape in witness.shapes {
                stated(shape.kind.column(), shape.call, &mut wrong);
            }
            if let Some(array) = &witness.array
                && let Some(value) = stated(super::ARRAY_COLUMN, array.call, &mut wrong)
            {
                match value {
                    Value::Array(answer)
                        if (answer.rows, answer.cols) == (array.rows, array.cols) => {}
                    Value::Array(answer) => wrong.push(format!(
                        "{}: `{}` answers {}x{} and the table states {}x{}",
                        witness.function,
                        array.call,
                        answer.rows,
                        answer.cols,
                        array.rows,
                        array.cols
                    )),
                    other => wrong.push(format!(
                        "{}: `{}` answers {other:?} instead of an array",
                        witness.function, array.call
                    )),
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} witnesses are wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }
}
