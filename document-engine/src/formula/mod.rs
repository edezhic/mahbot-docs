//! Spreadsheet formulas: the workbook's own formula text, read and computed.
//!
//! One call, [`compute`], reads a package into a [`Book`](book::Book) — a sheet's cells, the names
//! the workbook defines, the tables it states, its date system and its iteration settings — and
//! answers a [`Computed`]: every cell's value, the value the file states for it, and the reason a
//! formula could not be computed. The rules this module owns are stated once, here.
//!
//! - **A formula is read, never trusted.** The text is lexed and parsed by [`lexer`] and
//!   [`parser`] under the engine's own bounds ([`vocabulary`](crate::vocabulary)'s `engine`
//!   section): its length, its nesting, the arguments one call states, the cells an array may
//!   cover, the cells a workbook may hold, the work one cell's evaluation and the whole call may
//!   take, and the passes a circular reference's iteration may make. A formula past a bound is
//!   uncomputed and the cell says which bound, in the vocabulary's own sentence — it is never a
//!   panic and never a truncated answer — except that the iteration bound is the workbook's own
//!   count of passes, clamped to the engine's, and the last pass's answer stands; a defined name
//!   past the name-length bound is dropped so a reference to it is `#NAME?`; a result past the
//!   text-output bound is `#VALUE!`; and nesting and depth share the depth reason. The depth bound
//!   is the deepest recursion that fits a default thread stack in an optimised build: an
//!   unoptimised one needs a wider stack for the same depth, which the module's own tests supply.
//! - **Uncomputed is per cell.** [`CellComputed`] carries the file's cached value (`stated`), the
//!   computed value (`value`) and, when the engine could not compute one, the [`Uncomputed`]
//!   reason. A cell the engine cannot compute still shows the file's value to a reader; the
//!   reason is what tells the two apart.
//! - **A defect costs the computation, not the document.** [`compute`] runs inside the crate's
//!   containment, so a panic in the engine answers a [`Computed`] that holds no value instead of
//!   unwinding into the caller: the reading shows the file's own values and names the pass, the
//!   page draws them, and a written workbook asks for a recalculation.
//! - **A value is Excel's.** An arithmetic result is the double the operation makes, carried at its
//!   own precision: fifteen significant digits ([`crate::number`]) is what a comparison and a
//!   display round to, never what a value is held at. Text compares case-insensitively, an error
//!   propagates through every operator and function that reads it, and a reference used as a scalar
//!   is Excel's implicit intersection.
//! - **Nothing volatile is invented.** `TODAY`, `NOW`, `RAND` and their kin read
//!   [`crate::FormulaInput`]; with no moment stated the date functions are uncomputed, and with no
//!   seed stated the random ones use one derived from the shape of the workbook's formulas — its
//!   sheets and the cells that state one — so one workbook always answers the same way.
//! - **A macro sheet and a foreign workbook are named, not guessed.** A formula on an XLM macro
//!   sheet, a reference to one, and a reference to another workbook are uncomputed with their
//!   reason; a function name the format does not define is `#NAME?` unless the package carries a
//!   macro project, in which case it is a macro function.
//!
//! The module is a reader: it never writes a part and reads no clock, no entropy and no file of its
//! own. The two things it states for a caller to print — a formula's [`Uncomputed`] reason and the
//! pass's own [`pass_notes`] — are the vocabulary's own sentences.

mod ast;
mod book;
pub(crate) use book::holds_formula;
mod criteria;
mod dates;
mod eval;
mod functions;
mod lexer;
mod manifest;
mod parser;
mod refs;

pub(crate) use eval::compute;
pub(crate) use lexer::{is_word_character, verbatim};
#[cfg(test)]
pub(crate) use manifest::{IMPLEMENTED, LIFTS};
pub(crate) use manifest::{base_name, stored_prefix};

use std::collections::HashMap;

use crate::vocabulary::vocabulary;

/// A workbook package as the formula reader asks for it: one named part's bytes, and the names of
/// every part the package holds.
///
/// A caller supplies the ZIP it already has; nothing here opens a container, so the reader costs
/// exactly the parts it asks for.
pub(crate) trait Package {
    /// The bytes of the part `name`, or `None` when the package does not hold it.
    fn part(&mut self, name: &str) -> Option<Vec<u8>>;
    /// Every part's name, in the archive's order.
    fn names(&mut self) -> Vec<String>;
}

/// A package a caller already holds in memory: its parts, in the order the archive states them.
///
/// A render arm and a refresh already hold every part they need, so they read the workbook through
/// this rather than unzipping the file a second time.
pub(crate) struct MemoryPackage<'a> {
    parts: &'a [(String, Vec<u8>)],
}

impl<'a> MemoryPackage<'a> {
    /// The package `parts` states.
    #[must_use]
    pub(crate) fn new(parts: &'a [(String, Vec<u8>)]) -> Self {
        Self { parts }
    }
}

impl Package for MemoryPackage<'_> {
    fn part(&mut self, name: &str) -> Option<Vec<u8>> {
        self.parts
            .iter()
            .find(|(part, _)| part == name)
            .map(|(_, bytes)| bytes.clone())
    }

    fn names(&mut self) -> Vec<String> {
        self.parts.iter().map(|(part, _)| part.clone()).collect()
    }
}

/// A package a caller already holds as a ZIP: its parts read one at a time, under the same bound and
/// the same warning every other part the crate reads is held to.
///
/// A caller that opens a package to read it as a document and then asks the formula half about it
/// adapts the archive it already has, rather than reading the file twice or copying every part into
/// memory first.
pub(crate) struct ZipPackage<'a, R: std::io::Read + std::io::Seek>(
    pub(crate) &'a mut zip::ZipArchive<R>,
);

impl<R: std::io::Read + std::io::Seek> Package for ZipPackage<'_, R> {
    fn part(&mut self, name: &str) -> Option<Vec<u8>> {
        use std::io::Read as _;
        let mut entry = self.0.by_name(name).ok()?;
        let bound = vocabulary().limits.zip_entry_max_bytes;
        // The declared size is checked first, so a bomb that admits its size is rejected before any
        // inflation; the read then goes through the same cap so a lying header cannot exceed it
        // either.
        if entry.size() > bound {
            tracing::warn!(
                %name,
                declared_bytes = entry.size(),
                "document: ZIP entry exceeds the decompression bound"
            );
            return None;
        }
        let mut bytes = Vec::new();
        // One byte past the bound, so an entry exactly at the limit is accepted whole while a larger
        // one is detected instead of silently truncated.
        if entry
            .by_ref()
            .take(bound + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return None;
        }
        if bytes.len() as u64 > bound {
            tracing::warn!(%name, "document: ZIP entry exceeds the decompression bound");
            return None;
        }
        Some(bytes)
    }

    fn names(&mut self) -> Vec<String> {
        self.0
            .file_names()
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .collect()
    }
}

/// Everything one evaluation computed: each sheet in workbook order, the count of the cells it could
/// not compute, the seed the random functions used when the caller stated none, and whether the
/// computation ran at all.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Computed {
    /// The workbook's sheets, in the order the workbook states them.
    pub(crate) sheets: Vec<SheetComputed>,
    /// Each sheet's index by its name in lower case, which is what [`Computed::sheet`] matches by.
    by_name: HashMap<String, usize>,
    /// The formula cells the engine could not compute.
    pub(crate) uncomputed: usize,
    /// The seed the random functions used, when the engine derived it from the shape of the
    /// workbook's formulas rather than reading it from [`crate::FormulaInput::seed`].
    pub(crate) seed_derived: Option<u64>,
    /// Whether the computation could not run at all, so no sheet holds a value and the file's own
    /// values are all there is.
    pub(crate) failed: bool,
}

impl Computed {
    /// The answer, with each sheet's name indexed for [`Computed::sheet`].
    #[must_use]
    fn new(sheets: Vec<SheetComputed>, uncomputed: usize, seed_derived: Option<u64>) -> Self {
        let by_name = sheets
            .iter()
            .enumerate()
            .map(|(index, sheet)| (sheet.name.to_lowercase(), index))
            .collect();
        Self {
            sheets,
            by_name,
            uncomputed,
            seed_derived,
            failed: false,
        }
    }

    /// The answer of a computation that could not run: no sheet holds a value.
    #[must_use]
    pub(crate) fn failed() -> Self {
        Self {
            failed: true,
            ..Self::new(Vec::new(), 0, None)
        }
    }

    /// The marks this answer raises for the pass as a whole, from [`pass_notes`].
    #[must_use]
    pub(crate) fn notes(&self) -> Vec<String> {
        pass_notes(self.failed, self.seed_derived)
    }

    /// The sheet `name`, matched case-insensitively as a workbook matches its own sheet names —
    /// the same rule the workbook's own name map matches them by.
    #[must_use]
    pub(crate) fn sheet(&self, name: &str) -> Option<&SheetComputed> {
        self.by_name
            .get(&name.to_lowercase())
            .and_then(|&index| self.sheets.get(index))
    }
}

/// The marks a pass states about itself, in the order a reader meets them: one naming a computation
/// that could not run, then one naming a seed the engine derived. The reading, the render and the
/// writer each state them beside their own answer, from this one place.
#[must_use]
pub(crate) fn pass_notes(failed: bool, seed_derived: Option<u64>) -> Vec<String> {
    let marks = &vocabulary().marks;
    let mut notes = Vec::new();
    if failed {
        notes.push(marks.get("formula_not_computed").to_string());
    }
    if seed_derived.is_some() {
        notes.push(marks.get("formula_seed_derived").to_string());
    }
    notes
}

/// One sheet's computed cells and its array formulas' results, one entry per anchor.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SheetComputed {
    /// The sheet's name with the part's escape undone, which is what [`Computed::sheet`] matches.
    pub(crate) name: String,
    /// The part the sheet is read from, which a refresh writes the sheet's caches back into.
    pub(crate) part: String,
    /// Every cell the model holds, by `(column, row)`, both 1-based.
    pub(crate) cells: HashMap<(u32, u32), CellComputed>,
    /// Each array formula's result — the range it filled, or the one cell it filled — with the
    /// rectangle the file declares for it when the two are not the same.
    pub(crate) spills: Vec<Spill>,
}

impl SheetComputed {
    /// The cell at `column` and `row`, both 1-based.
    #[must_use]
    pub(crate) fn cell(&self, column: u32, row: u32) -> Option<&CellComputed> {
        self.cells.get(&(column, row))
    }

    /// The spill `column` and `row` anchor, when the cell anchors one.
    ///
    /// `spills` is built in anchor order (`evaluate` sorts the anchors before placing them), so this
    /// is a binary search rather than a scan of every spill for every cell.
    #[must_use]
    pub(crate) fn spill(&self, column: u32, row: u32) -> Option<&Spill> {
        self.spills
            .binary_search_by_key(&(column, row), |spill| spill.anchor)
            .ok()
            .map(|index| &self.spills[index])
    }
}

/// One cell: its formula text, what the engine made of it, and what the file said.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CellComputed {
    /// The formula's text, translated for a shared formula and without its leading `=`.
    pub(crate) formula: Option<String>,
    /// The value the engine computed, or `None` when it could not compute one.
    pub(crate) value: Option<Value>,
    /// The value the file caches for the cell, parsed.
    pub(crate) stated: Option<Value>,
    /// Why the engine could not compute a value, when it could not.
    pub(crate) uncomputed: Option<Uncomputed>,
    /// Whether this cell is one of an array formula's cells: the computation put its value here, or
    /// would have — the cells a result fills, and the cells of a rectangle whose formula could not be
    /// placed — never the anchor that holds the formula itself.
    pub(crate) spill: bool,
    /// Whether the cell is a what-if data table's own cell, which states no formula text of its
    /// own: the table's formula is the cell beside it and the file states it once.
    pub(crate) data_table: bool,
}

/// One array formula's result: the cell that computed it, the rectangle it filled and the rectangle
/// the file declares for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spill {
    /// The cell holding the formula, by `(column, row)`.
    pub(crate) anchor: (u32, u32),
    /// The rectangle the result filled, the anchor's own cell included — the rectangle the array
    /// owns for a legacy array formula, which is the range its `ref` states with its corners in
    /// order, and the result's own shape from the anchor for a dynamic one or one whose `ref` is no
    /// rectangle at all (a whole column). `None` for an array that filled nothing, whose declaration
    /// then stands as the file states it. The cases in which an array fills nothing are these, and
    /// only these: the engine computed no value for it; a dynamic one's formula answered an error,
    /// where a legacy one's error is an answer [`Spill::element`] repeats across the rectangle; a
    /// bound refused it, its own or one its fill's builder passed; a cell in its way blocked it; or
    /// its result would run off the sheet.
    pub(crate) filled: Option<(u32, u32, u32, u32)>,
    /// The rectangle the file declares for the array, when it is not the one the result filled — wider
    /// when the file claims cells the engine did not compute, narrower when the result outgrows it. A
    /// reading names it, and a writer holds the `ref` to the range the refresh filled.
    pub(crate) declared: Option<(u32, u32, u32, u32)>,
}

impl Spill {
    /// The range the result filled, spelled `A1:C3`: the range a writer's `ref` is held to, and the
    /// range a reading names when the result fills more than the anchor's own cell. `None` when it
    /// filled nothing.
    #[must_use]
    pub(crate) fn range(&self) -> Option<String> {
        self.filled
            .map(|(first_column, first_row, last_column, last_row)| {
                Self::spell((first_column, first_row), (last_column, last_row))
            })
    }

    /// Whether the result fills more than the anchor's own cell, which is when a reading names the
    /// range it filled and when an array that claims nothing is one at all.
    #[must_use]
    pub(crate) fn spills_beyond_the_anchor(&self) -> bool {
        self.filled
            .is_some_and(|filled| filled != Self::own_cell(self.anchor))
    }

    /// The element of `array` at the cell `at`, counted inside the rectangle whose first cell is
    /// `first`. This is the one statement of what a cell of an array holds — the cells a result
    /// fills, what a reading prints, a page draws, a writer stores and a formula reading the cell is
    /// answered: a result of one value repeats across the whole rectangle, a result shorter than it
    /// leaves `#N/A` in the surplus, as Excel answers it, and a cell outside the rectangle — a
    /// malformed `ref` that does not cover its anchor — counts from the rectangle's first cell.
    pub(crate) fn element(array: &Array, first: (u32, u32), at: (u32, u32)) -> &Value {
        static SURPLUS: Value = Value::Error(Error::Na);
        if array.rows == 1 && array.cols == 1 {
            return array.get(1, 1);
        }
        let column = at.0.saturating_sub(first.0).saturating_add(1);
        let row = at.1.saturating_sub(first.1).saturating_add(1);
        if row > array.rows || column > array.cols {
            return &SURPLUS;
        }
        array.get(row, column)
    }

    /// The element of `value` a cell shows: the element at the anchor's own position in the
    /// rectangle the result filled ([`Spill::element`]) for a cell that anchors an array, and `value`
    /// itself for any other — so reading, the page, the written file and a formula reading the cell
    /// agree by construction.
    #[must_use]
    pub(crate) fn shown<'value>(spill: Option<&Self>, value: &'value Value) -> &'value Value {
        let Some(Self {
            anchor,
            filled: Some((first_column, first_row, ..)),
            ..
        }) = spill
        else {
            return value;
        };
        let Value::Array(array) = value else {
            return value;
        };
        Self::element(array, (*first_column, *first_row), *anchor)
    }

    /// The rectangle an anchor's own cell covers, which is what an array that filled nothing stands
    /// on.
    pub(crate) fn own_cell(anchor: (u32, u32)) -> (u32, u32, u32, u32) {
        (anchor.0, anchor.1, anchor.0, anchor.1)
    }

    /// The range the file declares for the array, when it is not the range the result fills: the
    /// cells the file claims that the engine did not fill when the declaration is wider, and the
    /// cells the result fills past the file's claim when it is narrower. A reading names it beside
    /// the range filled, and a writer holds the `ref` to the range the refresh filled.
    #[must_use]
    pub(crate) fn declared(&self) -> Option<String> {
        let (first_column, first_row, last_column, last_row) = self.declared?;
        Some(Self::spell(
            (first_column, first_row),
            (last_column, last_row),
        ))
    }

    /// A rectangle spelled `A1:C3`, from its top-left and bottom-right corners.
    fn spell((first_column, first_row): (u32, u32), (last_column, last_row): (u32, u32)) -> String {
        let cell = |column: u32, row: u32| ast::CellRef {
            column: Some(column),
            row: Some(row),
            column_absolute: false,
            row_absolute: false,
        };
        refs::format_area(&ast::Area {
            first: cell(first_column, first_row),
            last: cell(last_column, last_row),
        })
    }
}

/// Why a formula has no computed value. Each variant is one sentence of the vocabulary, read
/// through [`Uncomputed::sentence`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Uncomputed {
    /// A function the package's macro project defines.
    Vba,
    /// An XLM macro sheet, or a reference to one.
    Xlm,
    /// A reference to another workbook.
    External,
    /// A function the format defines and this engine does not implement, by its written name.
    Function(String),
    /// A date or time function with no moment stated.
    Volatile,
    /// The evaluation is deeper than the engine's bound.
    Depth,
    /// The array is larger than the engine's bound.
    Array,
    /// A call states more arguments than the engine's bound.
    Arguments,
    /// The formula's own text is longer than the engine's bound.
    Text,
    /// The evaluation takes more work than the engine's bound.
    Work,
    /// The whole call reached the engine's total work bound before this formula could run.
    Budget,
    /// The workbook holds more cells than the engine's model bound.
    Model,
    /// A circular reference in a workbook that does not iterate.
    Circular,
    /// The answer is the caller's environment — a file name, a directory, a column width — which
    /// the engine does not read.
    Environment,
    /// The formula's text is not one the engine can read.
    Syntax,
    /// A structured reference the engine cannot resolve.
    Structured,
}

impl Uncomputed {
    /// The sentence a reader prints for this reason.
    #[must_use]
    pub(crate) fn sentence(&self) -> String {
        let marks = &vocabulary().marks;
        match self {
            Self::Vba => marks.get("formula_reason_vba").to_owned(),
            Self::Xlm => marks.get("formula_reason_xlm").to_owned(),
            Self::External => marks.get("formula_reason_external").to_owned(),
            Self::Function(name) => marks.format("formula_reason_function", &[("function", name)]),
            Self::Volatile => marks.get("formula_reason_volatile").to_owned(),
            Self::Depth => marks.get("formula_reason_depth").to_owned(),
            Self::Array => marks.get("formula_reason_array").to_owned(),
            Self::Arguments => marks.get("formula_reason_arguments").to_owned(),
            Self::Text => marks.get("formula_reason_text").to_owned(),
            Self::Work => marks.get("formula_reason_work").to_owned(),
            Self::Budget => marks.get("formula_reason_budget").to_owned(),
            Self::Model => marks.get("formula_reason_model").to_owned(),
            Self::Circular => marks.get("formula_reason_circular").to_owned(),
            Self::Environment => marks.get("formula_reason_environment").to_owned(),
            Self::Syntax => marks.get("formula_reason_syntax").to_owned(),
            Self::Structured => marks.get("formula_reason_structured").to_owned(),
        }
    }
}

/// A computed value: the six things a cell can hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    /// An empty cell, or an argument a call omits.
    Empty,
    /// A number: the double the operation made, carried at its own precision. Fifteen significant
    /// digits is what a comparison and a display round to, never what the value is.
    Number(f64),
    /// Text.
    Text(String),
    /// A logical value.
    Bool(bool),
    /// One of Excel's error values.
    Error(Error),
    /// An array result: an array constant, a spilled range, or a function's array answer.
    Array(Array),
}

impl Value {
    /// The number this value is, when it is one.
    #[must_use]
    pub(crate) fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    /// The error this value is, when it is one.
    #[must_use]
    pub(crate) fn error(&self) -> Option<Error> {
        match self {
            Self::Error(error) => Some(*error),
            _ => None,
        }
    }

    /// The scalar this value is: an array's top-left element, anything else itself. A cell of an
    /// array shows the element at its own position, which is [`Spill::shown`]; this is the reduction
    /// for a place only one value fits.
    #[must_use]
    pub(crate) fn scalar(&self) -> &Self {
        match self {
            Self::Array(array) => array.get(1, 1),
            other => other,
        }
    }

    /// This value with every number the double cannot hold — an infinity or a NaN — answered as
    /// `#NUM!`, which is what Excel says when a result leaves its range. A function that overflows
    /// therefore answers an error rather than a number no reader and no part can take.
    ///
    /// Nothing is copied unless a number has to change, because this is the last step of every
    /// function call.
    #[must_use]
    pub(crate) fn sanitized(self) -> Self {
        match self {
            Self::Number(number) if !number.is_finite() => Self::Error(Error::Num),
            Self::Array(array) => {
                if array.cells.iter().all(finite) {
                    Self::Array(array)
                } else {
                    Self::Array(Array {
                        rows: array.rows,
                        cols: array.cols,
                        cells: array.cells.into_iter().map(Self::sanitized).collect(),
                    })
                }
            }
            other => other,
        }
    }
}

/// Whether `value` holds no number the double cannot state.
fn finite(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.is_finite(),
        Value::Array(array) => array.cells.iter().all(finite),
        _ => true,
    }
}

/// A rectangular array of values, row-major.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Array {
    /// The rows it holds, at least one.
    pub(crate) rows: u32,
    /// The columns it holds, at least one.
    pub(crate) cols: u32,
    /// The cells, row by row.
    pub(crate) cells: Vec<Value>,
}

impl Array {
    /// The value at `row` and `col`, both 1-based as Excel addresses an array.
    ///
    /// A cell outside the array answers `#REF!` rather than panicking: an index a formula computes
    /// is the formula's to get wrong.
    #[must_use]
    pub(crate) fn get(&self, row: u32, col: u32) -> &Value {
        static REFUSAL: Value = Value::Error(Error::Ref);
        if row == 0 || col == 0 || row > self.rows || col > self.cols {
            return &REFUSAL;
        }
        let offset = (row - 1)
            .checked_mul(self.cols)
            .and_then(|offset| offset.checked_add(col - 1));
        offset
            .and_then(|offset| usize::try_from(offset).ok())
            .and_then(|offset| self.cells.get(offset))
            .unwrap_or(&REFUSAL)
    }

    /// The value a one-cell block is, or the array a larger one is: what a function answers when it
    /// named a block and a single value is wanted.
    #[must_use]
    pub(crate) fn into_value(self) -> Value {
        if self.rows == 1 && self.cols == 1 {
            return self.cells.into_iter().next().unwrap_or(Value::Empty);
        }
        Value::Array(self)
    }

    /// The array holding one value: the shape a scalar takes when an array is wanted.
    #[must_use]
    pub(crate) fn single(value: Value) -> Self {
        Self {
            rows: 1,
            cols: 1,
            cells: vec![value],
        }
    }
}

/// The error values, and the literal each one is spelled with.
///
/// One table states both, so the enum, the literal set the lexer matches and the spelling a writer
/// emits cannot drift, and a variant without a literal is a build error rather than a run-time
/// `expect`.
macro_rules! errors {
    ($($(#[$doc:meta])* $variant:ident = $literal:literal),* $(,)?) => {
        /// One of Excel's error values.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Error {
            $($(#[$doc])* $variant,)*
        }

        impl Error {
            /// Every error literal the format spells, and the value it names.
            pub(crate) const LITERALS: &'static [(&'static str, Self)] = &[
                $(($literal, Self::$variant),)*
            ];

            /// The literal the format spells this error with, which is also what a cell shows.
            #[must_use]
            pub(crate) fn literal(self) -> &'static str {
                match self {
                    $(Self::$variant => $literal,)*
                }
            }

            /// The error a literal spells, or `None` when it is not an error literal.
            #[must_use]
            pub(crate) fn from_literal(text: &str) -> Option<Self> {
                Self::LITERALS
                    .iter()
                    .find(|(literal, _)| literal.eq_ignore_ascii_case(text))
                    .map(|(_, error)| *error)
            }
        }
    };
}

errors! {
    /// `#NULL!`: an intersection of two ranges that do not meet.
    Null = "#NULL!",
    /// `#DIV/0!`: a division by zero.
    Div0 = "#DIV/0!",
    /// `#VALUE!`: a value of the wrong type.
    Value = "#VALUE!",
    /// `#REF!`: a reference to a cell that is not there.
    Ref = "#REF!",
    /// `#NAME?`: a name the workbook does not define.
    Name = "#NAME?",
    /// `#NUM!`: a number outside the domain of the operation.
    Num = "#NUM!",
    /// `#N/A`: a value that is not available.
    Na = "#N/A",
    /// `#GETTING_DATA`: a value an outside source has not delivered yet.
    GettingData = "#GETTING_DATA",
    /// `#SPILL!`: an array that has no room to spill into.
    Spill = "#SPILL!",
    /// `#CALC!`: a calculation this engine cannot make.
    Calc = "#CALC!",
    /// `#FIELD!`: a field a data type does not hold.
    Field = "#FIELD!",
    /// `#BLOCKED!`: a value the environment blocks.
    Blocked = "#BLOCKED!",
    /// `#CONNECT!`: a value whose connection failed.
    Connect = "#CONNECT!",
    /// `#UNKNOWN!`: a value of an unknown data type.
    Unknown = "#UNKNOWN!",
    /// `#BUSY!`: a value an outside source is still computing.
    Busy = "#BUSY!",
    /// `#EXTERNAL!`: a value of another workbook that is not there.
    External = "#EXTERNAL!",
    /// `#PLACEHOLDER!`: a value a placeholder stands for.
    Placeholder = "#PLACEHOLDER!",
    /// `#PYTHON!`: a Python value that could not be computed.
    Python = "#PYTHON!",
    /// `#DATA!`: a data-type value that is not available.
    Data = "#DATA!",
}

#[cfg(test)]
mod tests {
    use super::{Computed, SheetComputed};
    use crate::vocabulary::vocabulary;

    /// A workbook matches its sheet names case-insensitively over the whole alphabet, so a name
    /// stated in another case still finds its computed cells.
    #[test]
    fn a_computed_sheet_is_found_by_its_name_in_another_case() {
        let computed = Computed::new(
            vec![SheetComputed {
                name: "Ärger".to_owned(),
                ..SheetComputed::default()
            }],
            0,
            None,
        );
        assert!(computed.sheet("ärger").is_some());
        assert!(computed.sheet("ÄRGER").is_some());
        assert!(computed.sheet("Arger").is_none());
    }

    /// The pass's own marks are one statement, whichever half prints them: a computation that could
    /// not run is named, and so is a seed the engine derived.
    #[test]
    fn a_pass_names_itself_with_the_marks_that_state_it() {
        let marks = &vocabulary().marks;
        assert_eq!(
            Computed::failed().notes(),
            [marks.get("formula_not_computed")]
        );
        let seeded = Computed::new(Vec::new(), 0, Some(7));
        assert_eq!(seeded.notes(), [marks.get("formula_seed_derived")]);
        assert_eq!(
            Computed::new(Vec::new(), 0, None).notes(),
            Vec::<String>::new()
        );
    }
}
