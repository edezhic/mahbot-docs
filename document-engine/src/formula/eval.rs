//! The evaluator: one formula cell's value, from the workbook around it.
//!
//! A cell's value is computed once and remembered, so a formula that reads another cell's formula
//! reads its value rather than computing it again. Re-entering a cell that is still being computed
//! is a circular reference: with iteration off it is [`Uncomputed::Circular`], and with iteration
//! on the workbook's own settings drive a fixed-point pass over every formula — each pass reads the
//! previous pass's value where the cycle closes, the loop stops when every value agrees at fifteen
//! significant digits ([`number::same`]) or when the workbook's own count of passes runs out, and
//! the last pass's values are the answer, as they are Excel's.
//!
//! A reference resolves to a [`Range`] of cells, which is a value only when something asks for
//! one: used as a scalar it is Excel's implicit intersection, and used where an array is wanted it
//! is materialised, bounded by the engine's array bound. An operator that meets an array
//! broadcasts elementwise over a shape the two sides can both take (the same shape, a single row,
//! a single column, or one cell); a shape they cannot both take is `#VALUE!`.
//!
//! An arithmetic result is the double the operation makes, carried at its own precision: fifteen
//! significant digits is what a comparison and a display round to, never what an intermediate is
//! held at, so `100/3*3` is 100. An expression is evaluated by walking its left spine and its
//! chains of signs rather than descending them, and the recursion that remains — brackets, calls,
//! arrays — is counted against the engine's depth bound, so a crafted formula answers a reason
//! instead of exhausting the stack.
//!
//! A what-if data table's body is the table's result formula evaluated with the table's input
//! values substituted for the cells that formula reads, written into the cells the file states as
//! the table's own — Excel writes `<f t="dataTable"/>` on every one of them — so a page draws them.
//! A table whose result formula cannot be found is uncomputed with its reason rather than answered
//! with a guessed number.
//!
//! The model bound counts the cells the model holds: every cell the file states, and every cell a
//! computation adds that the file does not state — the cells of an array a formula keeps and of the
//! rectangle it fills, and a data table's body a file declares without stating its cells. Each
//! is counted once when it is added — an array before the model stores it, a table's body before it
//! is built — and an array's cells given back when the value that held them is replaced or dropped,
//! so the counter's own peak is the model plus the one array being decided, and a workbook of a few
//! cells whose formulas each answer a million cells is named rather than allowed to hold them all at
//! once.
//!
//! Nothing here reads a clock, a random source or a file: the moment and the seed are
//! [`crate::FormulaInput`]'s, and the seed a caller does not state is derived from the shape of the
//! workbook's formulas — see [`derive_seed`] — so one workbook always answers the same way, before
//! and after the writer refreshes its caches.

use super::ast::{
    Area, BinaryOp, CellRef, Expr, Reference, SheetScope, StructuredItem, StructuredSpec, UnaryOp,
};
use super::book::{Book, Cell, DataTable, FormulaCell, Sheet, Table};
use super::{
    Array, CellComputed, Computed, Error, Package, SheetComputed, Spill, Uncomputed, Value,
};
use super::{functions, manifest, parser};
use crate::number;
use crate::vocabulary::vocabulary;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::HashMap;

/// A cell's address: its sheet's index, its column and its row.
type Key = (usize, u32, u32);

/// What one formula's evaluation has made of one cell.
#[derive(Clone, Debug)]
enum State {
    /// The cell is being computed, so meeting it again is a circular reference.
    InProgress,
    /// The cell's value.
    Done(Value),
    /// The cell could not be computed, and why.
    Failed(Uncomputed),
}

/// What an expression evaluates to before something forces it into a value.
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    /// A value, or an array.
    Value(Value),
    /// A reference, which is a value only when it is read as one.
    Range(Range),
}

/// A resolved reference: the sheets it reads and the rectangle it covers on each of them.
#[derive(Clone, Debug)]
pub(crate) struct Range {
    /// The sheets, in workbook order.
    pub(crate) sheets: Vec<usize>,
    /// The first column of the rectangle, 1-based.
    pub(crate) first_column: u32,
    /// The first row of the rectangle, 1-based.
    pub(crate) first_row: u32,
    /// The last column of the rectangle, 1-based.
    pub(crate) last_column: u32,
    /// The last row of the rectangle, 1-based.
    pub(crate) last_row: u32,
}

impl Range {
    /// The rows the rectangle covers.
    #[must_use]
    pub(crate) fn rows(&self) -> u32 {
        self.last_row
            .saturating_sub(self.first_row)
            .saturating_add(1)
    }

    /// The columns the rectangle covers.
    #[must_use]
    pub(crate) fn cols(&self) -> u32 {
        self.last_column
            .saturating_sub(self.first_column)
            .saturating_add(1)
    }

    /// The cells every sheet of it holds.
    #[must_use]
    pub(crate) fn count(&self) -> u64 {
        u64::from(self.rows())
            .saturating_mul(u64::from(self.cols()))
            .saturating_mul(u64::try_from(self.sheets.len()).unwrap_or(u64::MAX))
    }

    /// The one cell it names, when it names one.
    #[must_use]
    fn single(&self) -> Option<(usize, u32, u32)> {
        let sheet = *self.sheets.first()?;
        (self.sheets.len() == 1 && self.rows() == 1 && self.cols() == 1).then_some((
            sheet,
            self.first_column,
            self.first_row,
        ))
    }
}

/// Why a reference could not be resolved: it is uncomputed, or it is an error value.
enum Refusal {
    /// The cell is uncomputed.
    Uncomputed(Uncomputed),
    /// The reference is an error value.
    Error(Error),
}

impl From<Uncomputed> for Refusal {
    fn from(uncomputed: Uncomputed) -> Self {
        Self::Uncomputed(uncomputed)
    }
}

/// One argument of a function call.
///
/// A function that reads its arguments eagerly is handed them already evaluated; the few that
/// decide which of their arguments to evaluate at all ([`functions::is_lazy`]) are handed the
/// expression and evaluate it themselves through [`Operand::value`].
#[derive(Clone, Debug)]
pub(crate) struct Operand {
    /// The argument's own expression, when it has not been evaluated.
    source: Option<Expr>,
    /// The argument's value or reference, when the evaluator has already computed it.
    ready: Option<Outcome>,
    /// Whether the call states the argument at all: `LOG(8,)` states an empty second argument where
    /// `LOG(8)` states none, and the difference decides which default a function applies.
    stated: bool,
}

impl Operand {
    /// An argument the function evaluates itself.
    #[must_use]
    pub(crate) fn source(expr: Expr) -> Self {
        let stated = !matches!(expr, Expr::Empty);
        Self {
            source: Some(expr),
            ready: None,
            stated,
        }
    }

    /// An argument the evaluator has already evaluated.
    #[must_use]
    pub(crate) fn ready(outcome: Outcome, stated: bool) -> Self {
        Self {
            source: None,
            ready: Some(outcome),
            stated,
        }
    }

    /// The expression the argument was written as, when it has not been evaluated.
    #[must_use]
    pub(crate) fn expression(&self) -> Option<&Expr> {
        self.source.as_ref()
    }

    /// Whether the argument is a reference the formula writes, which an aggregation reads as the
    /// values it holds rather than as values to coerce.
    pub(crate) fn reference(&self) -> bool {
        matches!(self.ready, Some(Outcome::Range(_)))
    }

    /// The argument as a scalar.
    pub(crate) fn value(&self, ev: &mut Evaluator<'_>) -> Value {
        match (&self.ready, &self.source) {
            (Some(outcome), _) => ev.scalar(outcome.clone()),
            (None, Some(expr)) => ev.force(expr),
            (None, None) => Value::Empty,
        }
    }

    /// The argument as an outcome: a reference stays one, so a `LET` binds a range to the range
    /// and a caller that wants its values reads them.
    pub(crate) fn outcome(&self, ev: &mut Evaluator<'_>) -> Outcome {
        match (&self.ready, &self.source) {
            (Some(outcome), _) => outcome.clone(),
            (None, Some(expr)) => match ev.eval(expr) {
                Ok(outcome) => outcome,
                Err(uncomputed) => {
                    ev.trap(uncomputed);
                    Outcome::Value(Value::Error(Error::Value))
                }
            },
            (None, None) => Outcome::Value(Value::Empty),
        }
    }

    /// The argument as a value: a reference is materialised into an array.
    pub(crate) fn array(&self, ev: &mut Evaluator<'_>) -> Value {
        match (&self.ready, &self.source) {
            (Some(outcome), _) => ev.materialize(outcome.clone()),
            (None, Some(expr)) => ev.force_array(expr),
            (None, None) => Value::Empty,
        }
    }

    /// The reference the argument names, when it names one.
    pub(crate) fn range(&self, ev: &mut Evaluator<'_>) -> Option<Range> {
        match (&self.ready, &self.source) {
            (Some(Outcome::Range(range)), _) => Some(range.clone()),
            (Some(Outcome::Value(_)), _) | (None, None) => None,
            (None, Some(expr)) => match ev.eval(expr) {
                Ok(Outcome::Range(range)) => Some(range),
                Ok(Outcome::Value(_)) => None,
                Err(uncomputed) => {
                    ev.trap(uncomputed);
                    None
                }
            },
        }
    }

    /// Whether the call states this argument at all.
    #[must_use]
    pub(crate) fn given(&self) -> bool {
        self.stated
    }
}

/// The workbook, the input and everything one evaluation remembers.
pub(crate) struct Evaluator<'a> {
    book: &'a Book,
    input: &'a crate::FormulaInput,
    rng: u64,
    memo: HashMap<Key, State>,
    provisional: HashMap<Key, Value>,
    parsed: HashMap<Key, Result<Expr, Uncomputed>>,
    used: HashMap<usize, (u32, u32, u32, u32)>,
    bindings: Vec<(String, Outcome)>,
    /// The defined names being resolved, folded as a workbook folds them, so a name that reaches
    /// itself is the circular reference it is.
    resolving: Vec<String>,
    reason: Option<Uncomputed>,
    position: Key,
    depth: usize,
    /// How deep the expression being evaluated stands: one per [`Evaluator::eval`], counted from
    /// the start of each cell's formula so the cells a chain reads are not shortened by the
    /// expressions they state.
    nesting: usize,
    work: u64,
    total_work: u64,
    /// The cells of the model this pass holds: the cells the file states, and the cells a computation
    /// adds that the file does not state — the cells of an array a formula keeps, which are the cells
    /// a spill fills, and a data table's body a file declares without stating its cells. One counter
    /// for the whole model is what keeps a workbook of a few cells from taking the machine however
    /// many cells its formulas answer with.
    model_cells: u64,
    /// What each cell's own value holds of the model, so that keeping a new value for a cell gives
    /// back the cells its last one held: the count is what the model holds, not what it has held.
    kept: HashMap<Key, u64>,
    /// What a data table's body cells have changed of that accounting, while the table computes:
    /// each cell they kept or re-kept, with the charge it held before. A body cell's arrays are
    /// dropped with the memo when the cell is done, so the table puts the accounting back as it
    /// found it.
    scratch: Option<Vec<(Key, Option<u64>)>>,
    iterating: bool,
    delta: f64,
    cycle_seen: bool,
    started: bool,
    /// The seed the random functions derived from the workbook, when the caller stated none.
    seed_derived: Option<u64>,
    /// The cells a what-if data table substitutes for the cells its formula reads.
    overrides: HashMap<Key, Value>,
    /// The values the previous pass computed for cells the file does not state — a spill's targets
    /// and a data table's body — which this pass reads where the book holds no value. A refusal a
    /// spill met is carried here too, so the cells that read a blocked anchor answer its error.
    overlay: HashMap<Key, Value>,
    /// The cell the walk over the workbook's own formulas is computing, when it is one: the overlay
    /// never answers for that cell, so a refusal recorded against it is what the cells reading it
    /// see and never what it computes itself.
    walking: Option<Key>,
    /// Each table's index by its name in lower case, and each defined name's by its own: the maps
    /// this workbook's names are matched by, built once rather than scanned for every reference.
    /// Every one of them is keyed by the name folded with `str::to_lowercase`, as the sheet map is,
    /// so a name is one name whatever script and case it is written in.
    tables_by_name: HashMap<String, usize>,
    /// The workbook-wide defined names, by folded name; a sheet-scoped one shadows these.
    names_global: HashMap<String, usize>,
    /// The sheet-scoped defined names, by folded name and then by sheet index.
    names_scoped: HashMap<String, HashMap<usize, usize>>,
}

impl<'a> Evaluator<'a> {
    /// An evaluator over `book`, using `input`'s moment and `seed`.
    #[must_use]
    pub(crate) fn new(book: &'a Book, input: &'a crate::FormulaInput, seed: u64) -> Self {
        let delta = book.iterate.map_or(0.0, |iteration| iteration.delta);
        let mut tables_by_name = HashMap::with_capacity(book.tables.len());
        for (index, table) in book.tables.iter().enumerate() {
            tables_by_name
                .entry(table.name.to_lowercase())
                .or_insert(index);
        }
        let mut names_global = HashMap::new();
        let mut names_scoped: HashMap<String, HashMap<usize, usize>> = HashMap::new();
        for (index, defined) in book.names.iter().enumerate() {
            let folded = defined.name.to_lowercase();
            match defined.scope {
                Some(sheet) => {
                    names_scoped
                        .entry(folded)
                        .or_default()
                        .entry(sheet)
                        .or_insert(index);
                }
                None => {
                    names_global.entry(folded).or_insert(index);
                }
            }
        }
        Self {
            book,
            input,
            rng: seed,
            memo: HashMap::new(),
            provisional: HashMap::new(),
            parsed: HashMap::new(),
            used: HashMap::new(),
            bindings: Vec::new(),
            resolving: Vec::new(),
            reason: None,
            position: (0, 1, 1),
            depth: 0,
            nesting: 0,
            work: 0,
            total_work: 0,
            model_cells: 0,
            kept: HashMap::new(),
            scratch: None,
            iterating: false,
            delta,
            cycle_seen: false,
            started: false,
            seed_derived: None,
            overrides: HashMap::new(),
            overlay: HashMap::new(),
            walking: None,
            tables_by_name,
            names_global,
            names_scoped,
        }
    }

    /// The workbook being evaluated.
    #[must_use]
    pub(crate) fn book(&self) -> &'a Book {
        self.book
    }

    /// The cell the formula being evaluated stands in, by column and row.
    #[must_use]
    pub(crate) fn position(&self) -> (u32, u32) {
        (self.position.1, self.position.2)
    }

    /// The sheet the formula being evaluated stands on.
    #[must_use]
    pub(crate) fn sheet(&self) -> usize {
        self.position.0
    }

    /// Whether the cell being evaluated has already met a reason it cannot finish. A function whose
    /// own loop is bounded by the length of what it reads asks this at the head of the loop, so a
    /// call past the work bound stops rather than building an answer it will not be allowed to give.
    #[must_use]
    pub(crate) fn stopped(&self) -> bool {
        self.reason.is_some()
    }

    /// The workbook's date system.
    #[must_use]
    pub(crate) fn date1904(&self) -> bool {
        self.book.date1904
    }

    /// The moment the volatile functions read, when the caller stated one.
    #[must_use]
    pub(crate) fn moment(&self) -> Option<crate::Moment> {
        self.input.moment
    }

    /// A number in `[0, 1)`, from the evaluator's own deterministic sequence.
    ///
    /// The sequence starts from the caller's seed, or from one derived from the shape of the
    /// workbook's formulas the first time a random number is asked for — a workbook that asks for
    /// none pays nothing for the digest.
    pub(crate) fn random(&mut self) -> f64 {
        if !self.started {
            self.started = true;
            if self.input.seed.is_none() {
                let derived = derive_seed(self.book);
                self.seed_derived = Some(derived);
                self.rng = derived;
            }
        }
        // SplitMix64, whose whole state is one word: a workbook's random functions are
        // reproducible from the seed and need no generator to be carried around.
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let bits = z >> 11;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a 53-bit mantissa is what a double holds exactly"
        )]
        let value = bits as f64 / 9_007_199_254_740_992.0;
        value
    }

    /// Record that the evaluation met something it cannot compute.
    pub(crate) fn trap(&mut self, uncomputed: Uncomputed) {
        if self.reason.is_none() {
            self.reason = Some(uncomputed);
        }
    }

    /// Where the name bindings stand, so a `LET` can put them back.
    #[must_use]
    pub(crate) fn mark(&self) -> usize {
        self.bindings.len()
    }

    /// Bind `name` to `value` until [`Evaluator::restore`]. The binding is what the call gave the
    /// name, a reference included, so `LET(r,A1:A4,SUM(r))` sums the range rather than its corner.
    pub(crate) fn bind(&mut self, name: &str, value: Outcome) {
        self.bindings.push((name.to_owned(), value));
    }

    /// Drop every binding past `mark`.
    pub(crate) fn restore(&mut self, mark: usize) {
        self.bindings.truncate(mark);
    }

    /// The cell at `column` and `row` of `sheet`, when the model holds one.
    #[must_use]
    pub(crate) fn cell(&self, sheet: usize, column: u32, row: u32) -> Option<&'a Cell> {
        self.book.cell(sheet, column, row)
    }

    /// The table `name` names, matched as a workbook matches its own names.
    #[must_use]
    pub(crate) fn table(&self, name: &str) -> Option<&'a Table> {
        self.tables_by_name
            .get(&name.to_lowercase())
            .and_then(|&index| self.book.tables.get(index))
    }

    /// The index of the sheet `name` names.
    #[must_use]
    pub(crate) fn sheet_named(&self, name: &str) -> Option<usize> {
        self.book.by_name.get(&name.to_lowercase()).copied()
    }

    /// Whether the sheet at `index` is an XLM macro sheet.
    #[must_use]
    pub(crate) fn is_macro_sheet(&self, index: usize) -> bool {
        self.book
            .sheets
            .get(index)
            .is_some_and(|sheet| sheet.macro_sheet)
    }

    /// Evaluate `expr` and force it into a scalar, trapping a reason it could not be.
    pub(crate) fn force(&mut self, expr: &Expr) -> Value {
        match self.eval(expr) {
            Ok(outcome) => self.scalar(outcome),
            Err(uncomputed) => {
                self.trap(uncomputed);
                Value::Error(Error::Value)
            }
        }
    }

    /// Evaluate `expr` and force it into a value, trapping a reason it could not be.
    pub(crate) fn force_array(&mut self, expr: &Expr) -> Value {
        match self.eval(expr) {
            Ok(outcome) => self.materialize(outcome),
            Err(uncomputed) => {
                self.trap(uncomputed);
                Value::Error(Error::Value)
            }
        }
    }

    /// The value of the cell at `sheet`, `column` and `row`, trapping a reason it could not be
    /// computed.
    pub(crate) fn value_at(&mut self, sheet: usize, column: u32, row: u32) -> Value {
        self.cell_as_value(sheet, column, row)
            .unwrap_or_else(|uncomputed| {
                self.trap(uncomputed);
                Value::Error(Error::Value)
            })
    }

    /// The range a reference names, when it names one.
    pub(crate) fn range_of(&mut self, reference: &Reference) -> Option<Range> {
        match self.resolve(reference) {
            Ok(range) => Some(range),
            Err(Refusal::Uncomputed(uncomputed)) => {
                self.trap(uncomputed);
                None
            }
            Err(Refusal::Error(_)) => None,
        }
    }

    /// Whether an array of this shape is inside the engine's bound, without charging it: a caller
    /// that is about to build one holds the shape it is building to the bound before it starts.
    pub(crate) fn fits_array(rows: u32, cols: u32) -> bool {
        Self::fits_cells(u64::from(rows).saturating_mul(u64::from(cols)))
    }

    /// Whether a count of cells is inside the engine's array bound: the bound counts cells, so a
    /// shape, a range and a list of cells are all held to it here.
    pub(crate) fn fits_cells(cells: u64) -> bool {
        cells <= u64::try_from(vocabulary().engine.formula_array_cells_max).unwrap_or(u64::MAX)
    }

    /// Whether `added` more cells would stay inside the engine's model bound, which one counter
    /// states for the cells the file states and the cells a computation adds that the file does not.
    /// A caller asks it once it knows what it is about to add and before the model takes it — an
    /// array before it is stored, a table's body before it is built — so a refusal costs no memory
    /// beyond the value already in hand.
    fn fits_model(&self, added: u64) -> bool {
        self.model_cells.saturating_add(added)
            <= u64::try_from(vocabulary().engine.formula_model_cells_max).unwrap_or(u64::MAX)
    }

    /// Keep the value a cell's formula answered with, charging the cells it adds to the model bound
    /// before the model stores it: past the bound the cell is uncomputed with the bound's reason and
    /// the array is dropped where it was made, so a refused array never reaches the memo.
    fn keep(&mut self, key: Key, value: Value) -> Result<Value, Uncomputed> {
        let Value::Array(array) = &value else {
            self.charge_cell(key, 0);
            return Ok(value);
        };
        let added = self.unstated(
            key.0,
            (
                key.1,
                key.2,
                key.1.saturating_add(array.cols.saturating_sub(1)),
                key.2.saturating_add(array.rows.saturating_sub(1)),
            ),
        )?;
        if self.charge_cell(key, added) {
            return Ok(value);
        }
        Err(Uncomputed::Model)
    }

    /// A cell's charge, given back and taken again as the value it holds changes: `added` cells, or
    /// none for a value that adds no cell and for one the bound refuses. The counter is what the
    /// model holds now rather than what it has ever held, and the change is recorded while a data
    /// table's body cell runs, so the table can put the accounting back when that cell's arrays are
    /// dropped with the memo. Answers whether the value fits.
    fn charge_cell(&mut self, key: Key, added: u64) -> bool {
        let held = self.kept.get(&key).copied();
        self.release(key);
        let fits = self.fits_model(added);
        let now = if fits && added > 0 {
            self.model_cells = self.model_cells.saturating_add(added);
            self.kept.insert(key, added);
            Some(added)
        } else {
            None
        };
        if held != now
            && let Some(scratch) = &mut self.scratch
        {
            scratch.push((key, held));
        }
        fits
    }

    /// The cells of `rectangle` the file does not state, charging the walk that counts them. A cell
    /// the file states is counted already, so an array formula's own range — which the file writes out
    /// with its cached values — adds nothing, while a dynamic array adds every cell it spills into;
    /// a data table's body adds nothing when the file states it and every cell when it does not.
    fn unstated(
        &mut self,
        sheet: usize,
        (first_column, first_row, last_column, last_row): (u32, u32, u32, u32),
    ) -> Result<u64, Uncomputed> {
        if last_column < first_column || last_row < first_row {
            return Ok(0);
        }
        self.charge(area((first_column, first_row, last_column, last_row)))?;
        let Some(sheet) = self.book.sheets.get(sheet) else {
            return Ok(0);
        };
        let mut added = 0u64;
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                if !sheet.cells.contains_key(&(column, row)) {
                    added = added.saturating_add(1);
                }
            }
        }
        Ok(added)
    }

    /// Give back the cells a cell's value held, for a value that is replaced or dropped.
    fn release(&mut self, key: Key) {
        if let Some(held) = self.kept.remove(&key) {
            self.model_cells = self.model_cells.saturating_sub(held);
        }
    }

    /// Charge `steps` to the cell's work and the call's, trapping the bound the step passed: a
    /// function whose own loop is bounded only by the length of what it reads states its cost here,
    /// so a crafted input is uncomputed and named rather than run to the end.
    pub(crate) fn spend(&mut self, steps: u64) -> bool {
        match self.charge(steps) {
            Ok(()) => true,
            Err(uncomputed) => {
                self.trap(uncomputed);
                false
            }
        }
    }

    /// Charge the bytes a text costs, which is what an array of text holds: a cell's text is held to
    /// one length, and the text an array builds is held to the work bound in the bytes it actually
    /// costs, so a million cells of thirty kilobytes each is named rather than held.
    fn charge_text(&mut self, value: &Value) -> Result<(), Uncomputed> {
        match value {
            Value::Text(text) => self.charge(u64::try_from(text.len()).unwrap_or(u64::MAX)),
            _ => Ok(()),
        }
    }

    /// [`Evaluator::charge_text`] answered as the boolean a function building an array by hand needs,
    /// trapping the bound the text passed.
    pub(crate) fn spend_text(&mut self, value: &Value) -> bool {
        match self.charge_text(value) {
            Ok(()) => true,
            Err(uncomputed) => {
                self.trap(uncomputed);
                false
            }
        }
    }

    /// `outcome` as a scalar, by Excel's implicit intersection.
    pub(crate) fn scalar(&mut self, outcome: Outcome) -> Value {
        match outcome {
            Outcome::Value(value) => scalar_of(value),
            Outcome::Range(range) => self.intersect(&range),
        }
    }

    /// `outcome` as a value: a one-cell reference is its cell, and a larger one the array it
    /// covers.
    pub(crate) fn materialize(&mut self, outcome: Outcome) -> Value {
        self.value_from(outcome).unwrap_or_else(|uncomputed| {
            self.trap(uncomputed);
            Value::Error(Error::Value)
        })
    }

    /// Clear what one top-level cell evaluation leaves behind, before the next: the work counter
    /// that bounds it and the reason a trap raised. A trap met on a path that ends in an error is
    /// not taken by the cell that raised it, so a reason left standing would be taken by the next
    /// cell that computes cleanly and would report it uncomputed for something it never met.
    fn reset_cell(&mut self) {
        self.work = 0;
        self.reason = None;
    }

    /// Charge `amount` steps against the bound one cell's evaluation is held to and the bound the
    /// whole call is held to. A step past the cell's own bound is uncomputed with the work reason;
    /// one past the call's is [`Uncomputed::Budget`], because the cell was starved by the work every
    /// other formula did rather than by its own.
    fn charge(&mut self, amount: u64) -> Result<(), Uncomputed> {
        self.work = self.work.saturating_add(amount);
        self.total_work = self.total_work.saturating_add(amount);
        let engine = &vocabulary().engine;
        if self.work > engine.formula_work_max {
            return Err(Uncomputed::Work);
        }
        if self.total_work > engine.formula_total_work_max {
            return Err(Uncomputed::Budget);
        }
        Ok(())
    }

    /// The value of one of the workbook's own formula cells.
    ///
    /// The walk over the workbook's formulas asks this rather than [`Evaluator::cell_value`], so a
    /// refusal recorded against the cell is what the cells that read it see and never what the cell
    /// itself computes: a spill blocked on one pass is re-decided on the next, and the answer to
    /// "did the thing in its way move" is the cell's own formula, not the refusal.
    fn stated_value(&mut self, sheet: usize, column: u32, row: u32) -> Result<Value, Uncomputed> {
        let saved = self.walking.replace((sheet, column, row));
        let result = self.cell_value(sheet, column, row);
        self.walking = saved;
        result
    }

    /// The value of the cell at `sheet`, `column` and `row`, computed if it is a formula.
    fn cell_value(&mut self, sheet: usize, column: u32, row: u32) -> Result<Value, Uncomputed> {
        let key = (sheet, column, row);
        // A what-if data table substitutes its own input values for the cells its formula reads.
        if let Some(value) = self.overrides.get(&key) {
            return Ok(value.clone());
        }
        // A spill's target and a data table's body are values the file does not state: the previous
        // pass computed them, and this pass reads them rather than the file's stale cache. A
        // blocked anchor's refusal stands here too, but never for the anchor itself.
        if self.walking != Some(key)
            && let Some(value) = self.overlay.get(&key)
        {
            return Ok(value.clone());
        }
        match self.memo.get(&key) {
            Some(State::Done(value)) => return Ok(value.clone()),
            Some(State::Failed(uncomputed)) => return Err(uncomputed.clone()),
            Some(State::InProgress) => {
                self.cycle_seen = true;
                if self.iterating {
                    return Ok(self
                        .provisional
                        .get(&key)
                        .cloned()
                        .unwrap_or(Value::Number(0.0)));
                }
                return Err(Uncomputed::Circular);
            }
            None => {}
        }
        let book = self.book;
        let Some(cell) = book.cell(sheet, column, row) else {
            return Ok(Value::Empty);
        };
        let Some(formula) = &cell.formula else {
            return Ok(cell.stated.clone().unwrap_or(Value::Empty));
        };
        // A cell that states no formula of its own — a data table's, or one of an array's
        // rectangle — is the table's, computed by [`apply_data_tables`], or the anchor's, placed by
        // [`place_spills`]. Until the overlay holds what the computation put there, the value the
        // file caches stands — the `#N/A` a legacy array's surplus states — exactly as it does for a
        // cell that states no formula at all.
        if !formula.states_formula() {
            return Ok(cell.stated.clone().unwrap_or(Value::Empty));
        }
        if self.depth >= vocabulary().engine.formula_depth_max {
            return Err(Uncomputed::Depth);
        }
        if book
            .sheets
            .get(sheet)
            .is_some_and(|sheet| sheet.macro_sheet)
        {
            return Err(Uncomputed::Xlm);
        }
        self.memo.insert(key, State::InProgress);
        // A reason is the cell's own. The one standing when this cell was reached belongs to the
        // formula that read it, so it is set aside here and given back below: a cell computed as a
        // side effect of another — one a dynamic range reads — can neither be blamed for that
        // formula's reason nor take its blame.
        let outer = self.reason.take();
        let parsed = self.parse(key, formula);
        let result = match parsed {
            Err(uncomputed) => Err(uncomputed),
            Ok(expr) => {
                self.depth += 1;
                let saved = std::mem::replace(&mut self.position, key);
                // Each formula is counted from its own start, so the chain of cells the model
                // allows is not shortened by the expressions those cells state.
                let saved_nesting = std::mem::take(&mut self.nesting);
                let result = self.eval(&expr);
                self.nesting = saved_nesting;
                self.position = saved;
                self.depth = self.depth.saturating_sub(1);
                match result {
                    Ok(outcome) => {
                        let value = self.materialize(outcome);
                        // A reason a reference or a function met inside the formula is this
                        // cell's reason too, however deep it was met.
                        match self.reason.take() {
                            Some(uncomputed) => Err(uncomputed),
                            None => self.keep(key, value),
                        }
                    }
                    Err(uncomputed) => Err(uncomputed),
                }
            }
        };
        self.reason = outer;
        match &result {
            Ok(value) => {
                self.memo.insert(key, State::Done(value.clone()));
            }
            Err(uncomputed) => {
                self.memo.insert(key, State::Failed(uncomputed.clone()));
            }
        }
        result
    }

    /// The parsed formula of a cell, parsed once.
    fn parse(&mut self, key: Key, formula: &FormulaCell) -> Result<Expr, Uncomputed> {
        if let Some(parsed) = self.parsed.get(&key) {
            return parsed.clone();
        }
        let parsed = parser::parse(&formula.text).map_err(|error| error.uncomputed);
        self.parsed.insert(key, parsed.clone());
        parsed
    }

    /// Evaluate one expression, holding the recursion to the engine's depth bound.
    fn eval(&mut self, expr: &Expr) -> Result<Outcome, Uncomputed> {
        self.charge(1)?;
        if self.nesting >= vocabulary().engine.formula_depth_max {
            return Err(Uncomputed::Depth);
        }
        self.nesting += 1;
        let outcome = self.eval_node(expr);
        self.nesting = self.nesting.saturating_sub(1);
        outcome
    }

    /// One expression's own node, with its operands evaluated beneath it.
    fn eval_node(&mut self, expr: &Expr) -> Result<Outcome, Uncomputed> {
        match expr {
            Expr::Number(value) => Ok(Outcome::Value(Value::Number(*value))),
            Expr::Text(text) => Ok(Outcome::Value(Value::Text(text.clone()))),
            Expr::Bool(value) => Ok(Outcome::Value(Value::Bool(*value))),
            Expr::Error(error) => Ok(Outcome::Value(Value::Error(*error))),
            Expr::Empty => Ok(Outcome::Value(Value::Empty)),
            Expr::Ref(reference) => match self.resolve(reference) {
                Ok(range) => Ok(Outcome::Range(range)),
                Err(Refusal::Uncomputed(uncomputed)) => Err(uncomputed),
                Err(Refusal::Error(error)) => Ok(Outcome::Value(Value::Error(error))),
            },
            Expr::Name(name) => self.name(name),
            Expr::Unary(..) | Expr::Percent(..) => self.signs(expr),
            Expr::Binary(operator, left, right) => self.chain(*operator, left, right),
            Expr::Call { name, args } => self.call(name, args),
            Expr::Array(rows) => self.array_constant(rows),
            Expr::Spill(anchor) => self.spill(anchor),
            Expr::Implicit(operand) => {
                let outcome = self.eval(operand)?;
                Ok(Outcome::Value(self.scalar(outcome)))
            }
            Expr::Structured { table, spec } => self.structured(table, spec),
            Expr::External => Err(Uncomputed::External),
        }
    }

    /// A chain of signs and percentages, applied from the innermost operand out: `-----1` and
    /// `1%%%%` are one walk rather than one recursive evaluation per operator.
    fn signs(&mut self, expr: &Expr) -> Result<Outcome, Uncomputed> {
        let mut steps: Vec<UnaryStep> = Vec::new();
        let mut innermost = expr;
        loop {
            match innermost {
                Expr::Unary(operator, operand) => {
                    steps.push(UnaryStep::Sign(*operator));
                    innermost = operand;
                }
                Expr::Percent(operand) => {
                    steps.push(UnaryStep::Percent);
                    innermost = operand;
                }
                _ => break,
            }
        }
        let mut value = self.value_of(innermost)?;
        for step in steps.into_iter().rev() {
            value = step.apply(&value, self)?;
        }
        Ok(Outcome::Value(value))
    }

    /// A binary operator over its operands.
    ///
    /// The left spine is walked rather than descended: `a+b+c+…` parses to a left-deep tree, and a
    /// few thousand terms of it would otherwise be a few thousand recursive [`Evaluator::eval`]
    /// calls. Every operator here but the reference ones is strict, so folding the spine outward
    /// from the innermost left operand reads the operands in the same order and answers the same
    /// value.
    fn chain(
        &mut self,
        operator: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<Outcome, Uncomputed> {
        if is_reference_operator(operator) {
            return self.binary(operator, left, right);
        }
        let mut spine: Vec<(BinaryOp, &Expr)> = vec![(operator, right)];
        let mut innermost = left;
        while let Expr::Binary(inner, inner_left, inner_right) = innermost {
            if is_reference_operator(*inner) {
                break;
            }
            spine.push((*inner, inner_right));
            innermost = inner_left;
        }
        let mut value = self.value_of(innermost)?;
        for (operator, right) in spine.into_iter().rev() {
            let right = self.value_of(right)?;
            value = self.operate(operator, value, right)?;
        }
        Ok(Outcome::Value(value))
    }

    /// `expr` as a value, materialising a reference.
    fn value_of(&mut self, expr: &Expr) -> Result<Value, Uncomputed> {
        let outcome = self.eval(expr)?;
        self.value_from(outcome)
    }

    /// `outcome` as a value, the way [`Evaluator::materialize`] reads it, without trapping.
    fn value_from(&mut self, outcome: Outcome) -> Result<Value, Uncomputed> {
        match outcome {
            Outcome::Value(value) => Ok(value),
            Outcome::Range(range) => match range.single() {
                Some((sheet, column, row)) => self.cell_as_value(sheet, column, row),
                None => self.array_of(&range),
            },
        }
    }

    /// The value one cell contributes where a value is wanted: the element at its own position in
    /// the array it holds ([`Spill::element`]). A cell that computed an array holds the whole array —
    /// which is what the `#` operator names — but a reference to the cell names the one element it
    /// shows.
    fn cell_as_value(&mut self, sheet: usize, column: u32, row: u32) -> Result<Value, Uncomputed> {
        let value = self.cell_value(sheet, column, row)?;
        let Value::Array(array) = &value else {
            return Ok(value);
        };
        let Some(formula) = self
            .cell(sheet, column, row)
            .and_then(|cell| cell.formula.as_ref())
        else {
            return Ok(value);
        };
        let first = array_origin(owned_rectangle(formula), (column, row));
        Ok(Spill::element(array, first, (column, row)).clone())
    }

    /// The value of a name: a `LET` binding, a table's data body, a defined name, or `#NAME?`.
    fn name(&mut self, name: &str) -> Result<Outcome, Uncomputed> {
        if let Some(value) = self
            .bindings
            .iter()
            .rev()
            .find(|(bound, _)| bound.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
        {
            return Ok(value);
        }
        // A table's name is a reference to the table, which a bare name reads as its data body:
        // `SUM(Table1)` sums the rows under the headers.
        if self.table(name).is_some() {
            return self.structured(
                name,
                &StructuredSpec {
                    item: StructuredItem::Data,
                    columns: Vec::new(),
                },
            );
        }
        let sheet = self.position.0;
        let folded = name.to_lowercase();
        let found = self
            .names_scoped
            .get(&folded)
            .and_then(|scoped| scoped.get(&sheet))
            .or_else(|| self.names_global.get(&folded))
            .and_then(|&index| self.book.names.get(index));
        let Some(defined) = found else {
            return Ok(Outcome::Value(Value::Error(Error::Name)));
        };
        if self.resolving.contains(&folded) {
            return Err(Uncomputed::Circular);
        }
        if self.depth >= vocabulary().engine.formula_depth_max {
            return Err(Uncomputed::Depth);
        }
        let text = defined.text.clone();
        let expr = parser::parse(&text).map_err(|error| error.uncomputed)?;
        self.resolving.push(folded);
        self.depth += 1;
        let result = self.eval(&expr);
        self.depth = self.depth.saturating_sub(1);
        self.resolving.pop();
        result
    }

    /// One function call.
    fn call(&mut self, written: &str, args: &[Expr]) -> Result<Outcome, Uncomputed> {
        let base = super::base_name(written);
        if !manifest::is_implemented(base) {
            if manifest::is_defined(base) {
                // The bare name, because the `_xlfn.` prefixes say how the file stored the name and
                // not which function it is.
                return Err(Uncomputed::Function(base.to_ascii_uppercase()));
            }
            if self.book.has_macros {
                return Err(Uncomputed::Vba);
            }
            return Ok(Outcome::Value(Value::Error(Error::Name)));
        }
        let operands = if functions::is_lazy(base) {
            args.iter()
                .map(|argument| Operand::source(argument.clone()))
                .collect::<Vec<_>>()
        } else {
            let mut operands = Vec::with_capacity(args.len());
            for argument in args {
                let outcome = self.eval(argument)?;
                operands.push(Operand::ready(outcome, !matches!(argument, Expr::Empty)));
            }
            operands
        };
        let value = functions::call(base, &operands, self);
        if let Some(uncomputed) = self.reason.take() {
            return Err(uncomputed);
        }
        Ok(value)
    }

    /// An array constant.
    fn array_constant(&mut self, rows: &[Vec<Expr>]) -> Result<Outcome, Uncomputed> {
        if rows.is_empty() {
            return Ok(Outcome::Value(Value::Array(Array::single(Value::Empty))));
        }
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        let rows_count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let cols_count = u32::try_from(cols).unwrap_or(u32::MAX);
        let value = build_array(self, (rows_count, cols_count), |ev, row, column| {
            let line = usize::try_from(row.saturating_sub(1)).unwrap_or(0);
            let at = usize::try_from(column.saturating_sub(1)).unwrap_or(0);
            Ok(match rows.get(line).and_then(|line| line.get(at)) {
                Some(expr) => ev.force(expr),
                None => Value::Error(Error::Na),
            })
        })?;
        if self.reason.is_some() {
            return Err(self.reason.take().unwrap_or(Uncomputed::Syntax));
        }
        Ok(Outcome::Value(value))
    }

    /// Refuse an array larger than the engine's bound, charging the work its cells cost.
    pub(crate) fn check_array(&mut self, rows: u32, cols: u32) -> Result<(), Uncomputed> {
        if !Self::fits_array(rows, cols) {
            return Err(Uncomputed::Array);
        }
        self.charge(u64::from(rows).saturating_mul(u64::from(cols)))
    }

    /// One binary operator over two values, broadcasting over an array when either side is one.
    fn operate(
        &mut self,
        operator: BinaryOp,
        left: Value,
        right: Value,
    ) -> Result<Value, Uncomputed> {
        if let Some(error) = left.error().or_else(|| right.error()) {
            return Ok(Value::Error(error));
        }
        match (left, right) {
            (Value::Array(left), Value::Array(right)) => self.broadcast(operator, &left, &right),
            (Value::Array(left), right) => self.broadcast(operator, &left, &Array::single(right)),
            (left, Value::Array(right)) => self.broadcast(operator, &Array::single(left), &right),
            (left, right) => Ok(scalar_operate(operator, &left, &right)),
        }
    }

    /// Apply the operator to two arrays elementwise, over the shape both can take.
    fn broadcast(
        &mut self,
        operator: BinaryOp,
        left: &Array,
        right: &Array,
    ) -> Result<Value, Uncomputed> {
        let Some(shape) = shape((left.rows, left.cols), (right.rows, right.cols)) else {
            return Ok(Value::Error(Error::Value));
        };
        build_array(self, shape, |_, row, column| {
            Ok(scalar_operate(
                operator,
                element(left, row, column, shape.0, shape.1),
                element(right, row, column, shape.0, shape.1),
            ))
        })
    }

    /// The sheets a scope names.
    fn sheets_of(&mut self, scope: &SheetScope) -> Result<Vec<usize>, Refusal> {
        let indices = match scope {
            SheetScope::Current => vec![self.position.0],
            SheetScope::One(name) => match self.sheet_named(name) {
                Some(index) => vec![index],
                None => return Err(Refusal::Error(Error::Ref)),
            },
            SheetScope::Span(first, last) => {
                let Some(first) = self.sheet_named(first) else {
                    return Err(Refusal::Error(Error::Ref));
                };
                let Some(last) = self.sheet_named(last) else {
                    return Err(Refusal::Error(Error::Ref));
                };
                let (low, high) = if first <= last {
                    (first, last)
                } else {
                    (last, first)
                };
                (low..=high).collect()
            }
        };
        // A macro sheet is not a place a normal formula reads a value from.
        if indices.iter().any(|index| self.is_macro_sheet(*index)) {
            return Err(Refusal::Uncomputed(Uncomputed::Xlm));
        }
        Ok(indices)
    }

    /// The used rectangle of a sheet: what a whole-column or whole-row reference is clipped to.
    fn used(&mut self, sheet: usize) -> (u32, u32, u32, u32) {
        if let Some(bounds) = self.used.get(&sheet) {
            return *bounds;
        }
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        if let Some(entry) = self.book.sheets.get(sheet) {
            for (column, row) in entry.cells.keys() {
                bounds = Some(match bounds {
                    None => (*column, *row, *column, *row),
                    Some((first_column, first_row, last_column, last_row)) => (
                        first_column.min(*column),
                        first_row.min(*row),
                        last_column.max(*column),
                        last_row.max(*row),
                    ),
                });
            }
        }
        let bounds = bounds.unwrap_or((1, 1, 1, 1));
        self.used.insert(sheet, bounds);
        bounds
    }

    /// Resolve a reference to the rectangle of cells it names.
    fn resolve(&mut self, reference: &Reference) -> Result<Range, Refusal> {
        let sheets = self.sheets_of(&reference.sheet)?;
        let area = reference.area.normalized();
        let mut used: Option<(u32, u32, u32, u32)> = None;
        for sheet in &sheets {
            let bounds = self.used(*sheet);
            used = Some(match used {
                None => bounds,
                Some((first_column, first_row, last_column, last_row)) => {
                    let (used_column, used_row, used_last_column, used_last_row) = bounds;
                    (
                        first_column.min(used_column),
                        first_row.min(used_row),
                        last_column.max(used_last_column),
                        last_row.max(used_last_row),
                    )
                }
            });
        }
        let used = used.unwrap_or((1, 1, 1, 1));
        let (used_column, used_row, used_last_column, used_last_row) = used;
        let first_column = area.first.column.unwrap_or(used_column).max(1);
        let first_row = area.first.row.unwrap_or(used_row).max(1);
        let last_column = area
            .last
            .column
            .unwrap_or(used_last_column)
            .max(first_column);
        let last_row = area.last.row.unwrap_or(used_last_row).max(first_row);
        Ok(Range {
            sheets,
            first_column,
            first_row,
            last_column,
            last_row,
        })
    }

    /// A reference to a structured part of a table.
    fn structured(&mut self, name: &str, spec: &StructuredSpec) -> Result<Outcome, Uncomputed> {
        let Some(table) = self.table(name) else {
            return Err(Uncomputed::Structured);
        };
        // A column is found by scanning the table's own header, so the scan is charged: a table
        // stating more columns than the call can afford leaves the reference uncomputed.
        if !spec.columns.is_empty() {
            let steps = u64::try_from(table.columns.len()).unwrap_or(u64::MAX);
            if let Err(uncomputed) = self.charge(steps) {
                self.trap(uncomputed.clone());
                return Err(uncomputed);
            }
        }
        let area = table_area(table, spec, self.position.2).ok_or(Uncomputed::Structured)?;
        Ok(Outcome::Range(Range {
            sheets: vec![table.sheet],
            first_column: area.first.column.unwrap_or(1),
            first_row: area.first.row.unwrap_or(1),
            last_column: area.last.column.unwrap_or(u32::MAX),
            last_row: area.last.row.unwrap_or(u32::MAX),
        }))
    }

    /// The value a range is as a scalar: Excel's implicit intersection.
    fn intersect(&mut self, range: &Range) -> Value {
        let (column, row) = (self.position.1, self.position.2);
        let Some(sheet) = range.sheets.first().copied() else {
            return Value::Error(Error::Ref);
        };
        if range.sheets.len() != 1 {
            return Value::Error(Error::Value);
        }
        let column = if range.cols() == 1 {
            range.first_column
        } else if range.rows() == 1 && (range.first_column..=range.last_column).contains(&column) {
            column
        } else {
            return Value::Error(Error::Value);
        };
        let row = if range.rows() == 1 {
            range.first_row
        } else if range.cols() == 1 && (range.first_row..=range.last_row).contains(&row) {
            row
        } else {
            return Value::Error(Error::Value);
        };
        self.cell_as_value(sheet, column, row)
            .unwrap_or_else(|uncomputed| {
                self.trap(uncomputed);
                Value::Error(Error::Value)
            })
    }

    /// The array a range covers: each sheet's rectangle in turn, one sheet's rows below the
    /// previous sheet's.
    fn array_of(&mut self, range: &Range) -> Result<Value, Uncomputed> {
        let rows = range.rows().max(1);
        let cols = range.cols().max(1);
        let sheets = u32::try_from(range.sheets.len()).unwrap_or(1);
        build_array(
            self,
            (rows.saturating_mul(sheets), cols),
            |ev, row, column| {
                let at = row.saturating_sub(1);
                let index = usize::try_from(at / rows).unwrap_or(0);
                let Some(sheet) = range.sheets.get(index).copied() else {
                    return Ok(Value::Error(Error::Ref));
                };
                // A cell read as one cell of a range contributes the element at its own position:
                // the anchor of an array whose rectangle starts before it contributes its own
                // element there, as Excel reads it.
                ev.cell_as_value(
                    sheet,
                    range.first_column.saturating_add(column).saturating_sub(1),
                    range.first_row.saturating_add(at % rows),
                )
            },
        )
    }

    /// The spill operator: the array the anchor cell spilled.
    fn spill(&mut self, anchor: &Expr) -> Result<Outcome, Uncomputed> {
        let outcome = self.eval(anchor)?;
        let Outcome::Range(range) = outcome else {
            return Ok(Outcome::Value(Value::Error(Error::Ref)));
        };
        let Some((sheet, column, row)) = range.single() else {
            return Ok(Outcome::Value(Value::Error(Error::Ref)));
        };
        let value = self.cell_value(sheet, column, row)?;
        if matches!(value, Value::Array(_) | Value::Error(Error::Spill)) {
            return Ok(Outcome::Value(value));
        }
        // The cells an array formula's `#` names: the rectangle a legacy array formula was entered
        // over, even when its own value is a scalar, and the value read above for a dynamic one —
        // which is the array it spilled — with its own cell standing where it spilled one value. A
        // cell that states no array names no cells.
        let Some(formula) = self
            .cell(sheet, column, row)
            .and_then(|cell| cell.formula.as_ref())
        else {
            return Ok(Outcome::Value(Value::Error(Error::Ref)));
        };
        if let Some((first_column, first_row, last_column, last_row)) = owned_rectangle(formula) {
            let resolved = Range {
                sheets: vec![sheet],
                first_column,
                first_row,
                last_column,
                last_row,
            };
            return self.array_of(&resolved).map(Outcome::Value);
        }
        if formula.dynamic {
            return Ok(Outcome::Value(Value::Array(Array::single(value))));
        }
        Ok(Outcome::Value(Value::Error(Error::Ref)))
    }

    /// A binary operator.
    fn binary(
        &mut self,
        operator: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<Outcome, Uncomputed> {
        match operator {
            BinaryOp::Range => {
                let left = self.reference_of(left)?;
                let right = self.reference_of(right)?;
                match (left, right) {
                    (Some(left), Some(right)) => Ok(Outcome::Range(bounding(&left, &right))),
                    _ => Ok(Outcome::Value(Value::Error(Error::Value))),
                }
            }
            BinaryOp::Union => {
                let left = self.reference_of(left)?;
                let right = self.reference_of(right)?;
                match (left, right) {
                    (Some(left), Some(right)) => Ok(Outcome::Value(self.union(&left, &right)?)),
                    _ => Ok(Outcome::Value(Value::Error(Error::Value))),
                }
            }
            BinaryOp::Intersect => {
                let left = self.reference_of(left)?;
                let right = self.reference_of(right)?;
                match (left, right) {
                    (Some(left), Some(right)) => {
                        Ok(Outcome::Value(self.intersection(&left, &right)?))
                    }
                    _ => Ok(Outcome::Value(Value::Error(Error::Value))),
                }
            }
            _ => {
                let left = self.value_of(left)?;
                let right = self.value_of(right)?;
                Ok(Outcome::Value(self.operate(operator, left, right)?))
            }
        }
    }

    /// The reference an expression names, when it names one.
    fn reference_of(&mut self, expr: &Expr) -> Result<Option<Range>, Uncomputed> {
        match self.eval(expr)? {
            Outcome::Range(range) => Ok(Some(range)),
            Outcome::Value(_) => Ok(None),
        }
    }

    /// The array two ranges unioned cover: the cells of both, one after the other.
    fn union(&mut self, left: &Range, right: &Range) -> Result<Value, Uncomputed> {
        let ranges = [left, right];
        // The cell each range ends at, so a row knows which range it falls in.
        let mut ends: Vec<u32> = Vec::with_capacity(ranges.len());
        let mut at = 0u32;
        for range in ranges {
            at = at.saturating_add(u32::try_from(range.count()).unwrap_or(u32::MAX));
            ends.push(at);
        }
        build_array(self, (at, 1), |ev, row, _| {
            let index = ends.partition_point(|&end| end < row);
            let Some(range) = ranges.get(index) else {
                return Ok(Value::Error(Error::Ref));
            };
            let first = if index == 0 {
                1
            } else {
                ends[index - 1].saturating_add(1)
            };
            let offset = row.saturating_sub(first);
            let cols = range.cols().max(1);
            // The cells one sheet's range contributes, which is what an offset within the range
            // counts across.
            let per_sheet = range.rows().max(1).saturating_mul(cols);
            let Some(sheet) = range
                .sheets
                .get(usize::try_from(offset / per_sheet).unwrap_or(0))
                .copied()
            else {
                return Ok(Value::Error(Error::Ref));
            };
            let within = offset % per_sheet;
            ev.cell_as_value(
                sheet,
                range.first_column.saturating_add(within % cols),
                range.first_row.saturating_add(within / cols),
            )
        })
    }

    /// The cells two ranges share.
    fn intersection(&mut self, left: &Range, right: &Range) -> Result<Value, Uncomputed> {
        let sheets: Vec<usize> = left
            .sheets
            .iter()
            .filter(|sheet| right.sheets.contains(sheet))
            .copied()
            .collect();
        let first_column = left.first_column.max(right.first_column);
        let last_column = left.last_column.min(right.last_column);
        let first_row = left.first_row.max(right.first_row);
        let last_row = left.last_row.min(right.last_row);
        if sheets.is_empty() || first_column > last_column || first_row > last_row {
            return Ok(Value::Error(Error::Null));
        }
        self.array_of(&Range {
            sheets,
            first_column,
            first_row,
            last_column,
            last_row,
        })
    }

    /// Evaluate every cell of the workbook once, in workbook order.
    fn evaluate_all(&mut self) -> Vec<HashMap<(u32, u32), CellComputed>> {
        let book = self.book;
        self.model_cells = stated_cells(book);
        self.kept.clear();
        let mut sheets = Vec::with_capacity(book.sheets.len());
        for (index, sheet) in book.sheets.iter().enumerate() {
            let mut cells = HashMap::with_capacity(sheet.cells.len());
            let mut keys: Vec<(u32, u32)> = sheet.cells.keys().copied().collect();
            keys.sort_unstable();
            for key in keys {
                let Some(cell) = sheet.cells.get(&key) else {
                    continue;
                };
                let computed = match &cell.formula {
                    None => CellComputed {
                        formula: None,
                        value: None,
                        stated: cell.stated.clone(),
                        uncomputed: None,
                        spill: false,
                        data_table: false,
                    },
                    Some(formula) if !formula.states_formula() => CellComputed {
                        // The cell states its array's rectangle or its table's area and no formula
                        // of its own: its value is the anchor's, placed into this cell by the
                        // computation, and until then the file's own cache stands. A workbook the
                        // reader refused whole names the reason for every cell of it.
                        formula: None,
                        value: None,
                        stated: cell.stated.clone(),
                        uncomputed: refused_workbook(book, sheet),
                        spill: false,
                        data_table: false,
                    },
                    Some(formula) => {
                        let (value, uncomputed) =
                            if let Some(uncomputed) = refused_workbook(book, sheet) {
                                (None, Some(uncomputed))
                            } else {
                                self.reset_cell();
                                match self.stated_value(index, key.0, key.1) {
                                    Ok(value) => (Some(value.sanitized()), None),
                                    Err(uncomputed) => (None, Some(uncomputed)),
                                }
                            };
                        CellComputed {
                            formula: Some(formula.text.clone()),
                            value,
                            stated: cell.stated.clone(),
                            uncomputed,
                            spill: false,
                            data_table: formula.table,
                        }
                    }
                };
                cells.insert(key, computed);
            }
            sheets.push(cells);
        }
        sheets
    }
}

/// Why every formula of a workbook is uncomputed before one of them is read: the reader refused the
/// workbook whole for its size, or the sheet is an XLM macro sheet. `None` for a workbook the engine
/// computes.
fn refused_workbook(book: &Book, sheet: &Sheet) -> Option<Uncomputed> {
    if book.too_large {
        Some(Uncomputed::Model)
    } else if sheet.macro_sheet {
        Some(Uncomputed::Xlm)
    } else {
        None
    }
}

/// Compute every formula of `book`.
pub(crate) fn evaluate(book: &Book, input: &crate::FormulaInput) -> Computed {
    let mut ev = Evaluator::new(book, input, input.seed.unwrap_or(0));
    let mut sheets = ev.evaluate_all();
    if ev.cycle_seen && book.iterate.is_some_and(|iteration| iteration.enabled) {
        sheets = iterate(&mut ev, sheets);
    }
    let mut spills = Vec::new();
    let mut settled = false;
    for _ in 0..vocabulary().engine.formula_derived_passes_max {
        // A table's body and a spill's targets are cells the model counts where they are made — a
        // spill's targets are the array the anchor kept, and a table's body is the file's own cells
        // or the cells its computation adds — so placing them is work, and the cells a file states
        // none of are charged as the model gains them.
        apply_data_tables(book, &mut ev, &mut sheets);
        // A refusal is this pass's own: the cell that was blocked is re-decided from its own formula
        // on every pass, so a spill whose way is cleared spills, and one still blocked answers the
        // error again.
        let mut refused: HashMap<Key, Value> = HashMap::new();
        spills = place_spills(book, &mut ev, &mut sheets, &mut refused);
        let mut derived = derived_values(book, &sheets);
        // An anchor whose spill is blocked answers the error, not the array it computed, and the
        // cells that read it answer that error too.
        derived.extend(refused.iter().map(|(&key, value)| (key, value.clone())));
        if derived == ev.overlay {
            settled = true;
            break;
        }
        ev.overlay = derived;
        ev.memo.clear();
        ev.cycle_seen = false;
        sheets = ev.evaluate_all();
        if ev.cycle_seen && book.iterate.is_some_and(|iteration| iteration.enabled) {
            sheets = iterate(&mut ev, sheets);
        }
    }
    if !settled {
        // The passes ran out before the derived cells settled, so the last pass's evaluation
        // replaced the cells the rectangles were placed over. Placing them once more over the final
        // cells is what keeps the answer's own spill rectangles consistent with what it prints. The
        // last evaluation restarted the model accounting from the cells the file states, so the
        // table bodies the pass before it charged are gone from it and the bodies placed here are
        // counted once.
        apply_data_tables(book, &mut ev, &mut sheets);
        let mut refused: HashMap<Key, Value> = HashMap::new();
        spills = place_spills(book, &mut ev, &mut sheets, &mut refused);
    }
    let mut uncomputed = 0usize;
    for sheet in &sheets {
        for cell in sheet.values() {
            if cell.formula.is_some() && cell.uncomputed.is_some() {
                uncomputed = uncomputed.saturating_add(1);
            }
        }
    }
    Computed::new(
        book.sheets
            .iter()
            .zip(sheets)
            .zip(spills)
            .map(|((sheet, cells), spills)| SheetComputed {
                name: sheet.name.clone(),
                part: sheet.part.clone(),
                cells,
                spills,
            })
            .collect(),
        uncomputed,
        ev.seed_derived,
    )
}

/// The values the computation derived for cells the file does not state, which the next pass reads
/// where the book holds none: a spill's targets, a data table's body and its own anchor.
fn derived_values(
    book: &Book,
    sheets: &[HashMap<(u32, u32), CellComputed>],
) -> HashMap<Key, Value> {
    let mut values = HashMap::new();
    for (index, cells) in sheets.iter().enumerate() {
        let Some(sheet) = book.sheets.get(index) else {
            continue;
        };
        for (key, cell) in cells {
            let stated = sheet.cell(key.0, key.1);
            let derived = cell.spill
                || stated.is_none()
                || stated
                    .is_some_and(|held| held.formula.as_ref().is_some_and(|formula| formula.table));
            if derived && let Some(value) = &cell.value {
                values.insert((index, key.0, key.1), value.clone());
            }
        }
    }
    values
}

/// Run the workbook's fixed-point iteration over its circular references.
///
/// The workbook states how many passes it wants and how small a change counts as settled; the pass
/// count is held to the engine's own bound. Excel stops after the stated number of passes and keeps
/// the value the last one computed, so this does too: a cycle that never settles is a number rather
/// than an error, and the same workbook always answers the same number.
fn iterate(
    ev: &mut Evaluator<'_>,
    mut sheets: Vec<HashMap<(u32, u32), CellComputed>>,
) -> Vec<HashMap<(u32, u32), CellComputed>> {
    let book = ev.book;
    let max = vocabulary().engine.formula_iterations_max;
    let limit = book
        .iterate
        .map_or(0, |iteration| iteration.count.clamp(1, max));
    ev.provisional = provisional(&sheets, book);
    ev.iterating = true;
    for _ in 0..limit {
        ev.memo.clear();
        let next = ev.evaluate_all();
        let settled = agrees(&next, &sheets, ev.delta);
        sheets = next;
        ev.provisional = provisional(&sheets, book);
        if settled {
            break;
        }
    }
    ev.iterating = false;
    sheets
}

/// Every formula cell's value, which is what the next pass reads where a cycle closes.
fn provisional(sheets: &[HashMap<(u32, u32), CellComputed>], book: &Book) -> HashMap<Key, Value> {
    let mut values = HashMap::new();
    for (index, sheet) in book.sheets.iter().enumerate() {
        let Some(cells) = sheets.get(index) else {
            continue;
        };
        for key in sheet.cells.keys() {
            if let Some(cell) = cells.get(key) {
                values.insert(
                    (index, key.0, key.1),
                    cell.value.clone().unwrap_or(Value::Number(0.0)),
                );
            }
        }
    }
    values
}

/// Whether every formula cell's value this pass agrees with the last one's.
fn agrees(
    next: &[HashMap<(u32, u32), CellComputed>],
    previous: &[HashMap<(u32, u32), CellComputed>],
    delta: f64,
) -> bool {
    for (index, cells) in next.iter().enumerate() {
        for (key, cell) in cells {
            if cell.formula.is_none() || cell.uncomputed.is_some() {
                continue;
            }
            let before = previous
                .get(index)
                .and_then(|cells| cells.get(key))
                .and_then(|cell| cell.value.as_ref());
            let after = cell.value.as_ref();
            let same = match (before, after) {
                (Some(before), Some(after)) => values_agree(before, after, delta),
                (None, None) => true,
                _ => false,
            };
            if !same {
                return false;
            }
        }
    }
    true
}

/// Whether two values agree: numbers at fifteen significant digits, everything else as it stands.
fn values_agree(before: &Value, after: &Value, delta: f64) -> bool {
    match (before, after) {
        (Value::Number(before), Value::Number(after)) => {
            number::same(*before, *after) || (delta > 0.0 && (before - after).abs() <= delta)
        }
        _ => before == after,
    }
}

/// The cells the workbook's parts state, which is what the model bound is measured from before a
/// computation adds the cells the file does not state. A well-formed file states a data table's body
/// — Excel writes `<f t="dataTable"/>` on every cell the table fills — so a table adds nothing; a
/// file that declares a body and states none of its cells adds every one the engine fills in.
fn stated_cells(book: &Book) -> u64 {
    u64::try_from(
        book.sheets
            .iter()
            .map(|sheet| sheet.cells.len())
            .sum::<usize>(),
    )
    .unwrap_or(u64::MAX)
}

/// Fill every array formula's result into the cells it fills, and record each array.
///
/// A legacy array formula owns the rectangle it was entered over, which is the `ref` it states, and a
/// cell of it holds the element at its own position ([`Spill::element`]); a dynamic array fills the
/// cells its result reaches, and its `ref` states only where that result last stood. An array that
/// fills nothing — for any of the reasons [`Spill::filled`] names — leaves its declaration standing
/// as the file states it, and the cells of it keep the values the file states: the anchor's own
/// reason, where it has one, is theirs too.
#[expect(
    clippy::too_many_lines,
    reason = "one anchor's steps are its shape: what it owns, what it is blocked by, its targets and its record"
)]
fn place_spills(
    book: &Book,
    ev: &mut Evaluator<'_>,
    sheets: &mut [HashMap<(u32, u32), CellComputed>],
    refused: &mut HashMap<Key, Value>,
) -> Vec<Vec<Spill>> {
    // A pass's placements are one unit of work, as a cell's evaluation is: the charge below is the
    // pass's, not the one the last cell left standing.
    ev.reset_cell();
    let mut placed = Vec::with_capacity(sheets.len());
    for (index, sheet) in book.sheets.iter().enumerate() {
        let Some(cells) = sheets.get_mut(index) else {
            placed.push(Vec::new());
            continue;
        };
        let mut anchors: Vec<(u32, u32)> = sheet.cells.keys().copied().collect();
        anchors.sort_unstable();
        let mut spills = Vec::new();
        for anchor in anchors {
            let Some(formula) = sheet
                .cells
                .get(&anchor)
                .and_then(|cell| cell.formula.as_ref())
                .filter(|formula| formula.states_formula())
            else {
                continue;
            };
            // The rectangle the file declares for the array: the claim a reading names beside the
            // anchor, and the range whose cells are the array's own output rather than in its way.
            let declared = formula.array.as_ref().and_then(rectangle_of);
            let owned = owned_rectangle(formula);
            let Some(value) = cells.get(&anchor).and_then(|cell| cell.value.clone()) else {
                let reason = cells.get(&anchor).and_then(|cell| cell.uncomputed.clone());
                unplaced(ev, cells, anchor, declared, reason.as_ref());
                record(&mut spills, anchor, None, declared);
                continue;
            };
            // An array that answered an error filled nothing: a dynamic array's `ref` states a shape
            // the result never made, and it stands rather than being narrowed to the anchor. A legacy
            // array's one answer is that error, which [`Spill::element`] repeats across its rectangle
            // below.
            if matches!(value, Value::Error(_)) && owned.is_none() {
                unplaced(ev, cells, anchor, declared, None);
                record(&mut spills, anchor, None, declared);
                continue;
            }
            let (result_rows, result_cols) = match &value {
                Value::Array(array) => (array.rows, array.cols),
                _ => (1, 1),
            };
            // The rectangle the result stands on: the one a legacy array owns — its result truncated
            // to it, and `#N/A` in the surplus — and the result's own shape from the anchor for a
            // dynamic one.
            let (rows, cols) = match owned {
                Some(rectangle) => rectangle_shape(rectangle),
                None => (result_rows, result_cols),
            };
            let first = array_origin(owned, anchor);
            let last_column = first.0.saturating_add(cols).saturating_sub(1);
            let last_row = first.1.saturating_add(rows).saturating_sub(1);
            let filled = (first.0, first.1, last_column, last_row);
            if last_column > crate::support::GRID_COLUMNS || last_row > crate::support::GRID_ROWS {
                block_spill(ev, cells, refused, &mut spills, index, anchor, declared);
                continue;
            }
            // The rectangle's shape is the array's, and the walk probes every cell it covers: both
            // bounds are answered before the walk's list is allocated, so a `ref` no result could
            // fill is named rather than held.
            if let Err(uncomputed) = ev.check_array(rows, cols) {
                refuse(ev, index, cells, &mut spills, anchor, declared, &uncomputed);
                continue;
            }
            let total = u64::from(rows).saturating_mul(u64::from(cols));
            let mut targets = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
            let mut blocked = false;
            for row in 0..rows {
                for column in 0..cols {
                    let target = (first.0.saturating_add(column), first.1.saturating_add(row));
                    if target == anchor {
                        continue;
                    }
                    // A cell of the rectangle the file declares is the array's own output, not
                    // something in the array's way; one outside it that states a value or a formula
                    // is.
                    let in_declaration = declared.is_some_and(|rectangle| {
                        covers(rectangle, (target.0, target.1, target.0, target.1))
                    });
                    if let Some(cell) = cells.get(&target)
                        && (cell.formula.is_some()
                            || (!in_declaration && (cell.value.is_some() || cell.stated.is_some())))
                    {
                        blocked = true;
                        break;
                    }
                    targets.push((target, row.saturating_add(1), column.saturating_add(1)));
                }
                if blocked {
                    break;
                }
            }
            if blocked {
                block_spill(ev, cells, refused, &mut spills, index, anchor, declared);
                continue;
            }
            // The cells this placement adds to the model: those the file states none of and the
            // array's own result does not account for, which are counted where the value is kept.
            let added = targets
                .iter()
                .filter(|(target, row, column)| {
                    !sheet.cells.contains_key(target)
                        && (*row > result_rows || *column > result_cols)
                })
                .count();
            let added = u64::try_from(added).unwrap_or(u64::MAX);
            if !ev.fits_model(added) {
                refuse(
                    ev,
                    index,
                    cells,
                    &mut spills,
                    anchor,
                    declared,
                    &Uncomputed::Model,
                );
                continue;
            }
            // A result that fills nothing but the anchor's own cell spills nowhere, so no fill is
            // built for it.
            if targets.is_empty() {
                record(&mut spills, anchor, Some(filled), declared);
                continue;
            }
            // The cells the result fills, built through the one home that holds a shape to the array
            // bound, charges a step per cell and charges the bytes of the text it holds: a one-value
            // text repeated across a rectangle costs its bytes in every cell. Each cell holds what
            // [`Spill::element`] says a cell of the array holds — a scalar result is the one-cell
            // array that repeats — so the fill states no rule of its own.
            let result = match value {
                Value::Array(array) => array,
                value => Array::single(value),
            };
            let fill = match build_cells(ev, (rows, cols), |_, row, column| {
                let at = (
                    first.0.saturating_add(column).saturating_sub(1),
                    first.1.saturating_add(row).saturating_sub(1),
                );
                Ok(Spill::element(&result, first, at).clone())
            }) {
                Ok(fill) => fill,
                Err(uncomputed) => {
                    refuse(ev, index, cells, &mut spills, anchor, declared, &uncomputed);
                    continue;
                }
            };
            ev.model_cells = ev.model_cells.saturating_add(added);
            for (target, row, column) in targets {
                let stated = cells.get(&target).and_then(|cell| cell.stated.clone());
                cells.insert(
                    target,
                    CellComputed {
                        formula: None,
                        value: Some(fill.get(row, column).clone()),
                        stated,
                        uncomputed: None,
                        spill: true,
                        data_table: false,
                    },
                );
            }
            record(&mut spills, anchor, Some(filled), declared);
        }
        placed.push(spills);
    }
    placed
}

/// A placement a bound refused ([`Spill::filled`]): it names the reason at the anchor and holds the
/// declaration as the file states it — the rectangle's cells keep the values the file gives them,
/// named as the file's beside the reason, so no reading shows a bare `(=)` and no writer moves the
/// `ref`.
fn refuse(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    cells: &mut HashMap<(u32, u32), CellComputed>,
    spills: &mut Vec<Spill>,
    anchor: (u32, u32),
    declared: Option<(u32, u32, u32, u32)>,
    reason: &Uncomputed,
) {
    fail_cell(ev, sheet, cells, anchor, reason);
    unplaced(ev, cells, anchor, declared, Some(reason));
    record(spills, anchor, None, declared);
}

/// Mark the rectangle an array filled nothing over: every other cell of its declaration that the
/// model holds and that states no formula of its own is one of its cells, so a reading names the
/// value it keeps as the file's and, where the placement has one, the reason the engine has none.
/// The walk is the smaller of the rectangle the file states and the cells the model holds — a `ref`
/// covering the sheet costs the model, a small rectangle its own area — and is charged as the work
/// it is, so an array that computes is never refused on a refused one's behalf. A walk the pass
/// cannot afford leaves the cells as they stand, and the anchor's own line still names the reason
/// where the placement has one.
fn unplaced(
    ev: &mut Evaluator<'_>,
    cells: &mut HashMap<(u32, u32), CellComputed>,
    anchor: (u32, u32),
    declared: Option<(u32, u32, u32, u32)>,
    reason: Option<&Uncomputed>,
) {
    let Some(rectangle) = declared else {
        return;
    };
    let (first_column, first_row, last_column, last_row) = rectangle;
    let model = u64::try_from(cells.len()).unwrap_or(u64::MAX);
    let stated = area(rectangle);
    if ev.charge(stated.min(model)).is_err() {
        return;
    }
    // The anchor's own cell is not one of them — it holds the array — and neither is a cell of the
    // rectangle that states a formula of its own.
    let mark = |at: (u32, u32), cell: &mut CellComputed| {
        if at != anchor && cell.formula.is_none() {
            cell.spill = true;
            cell.uncomputed = reason.cloned();
        }
    };
    if stated <= model {
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                if let Some(cell) = cells.get_mut(&(column, row)) {
                    mark((column, row), cell);
                }
            }
        }
    } else {
        for (&at, cell) in cells.iter_mut() {
            if covers(rectangle, (at.0, at.1, at.0, at.1)) {
                mark(at, cell);
            }
        }
    }
}

/// Record an array's result and the rectangle the file declares for it, when the two are not the
/// same: the cells the file claims that the engine did not fill, which a reading names beside the
/// anchor and a writer's `ref` is held to. An array that filled nothing is recorded for the
/// declaration it keeps, so a reading names the claim that stands; one that neither fills beyond
/// its anchor nor claims anything is no array at all.
fn record(
    spills: &mut Vec<Spill>,
    anchor: (u32, u32),
    filled: Option<(u32, u32, u32, u32)>,
    declared: Option<(u32, u32, u32, u32)>,
) {
    // The rectangle the result stands on: the cells it filled, and the anchor's own cell for an
    // array that filled nothing.
    let standing = filled.unwrap_or(Spill::own_cell(anchor));
    let spill = Spill {
        anchor,
        filled,
        declared: declared.filter(|declared| *declared != standing),
    };
    // An array that fills nothing but its anchor's own cell and claims nothing is no array at all.
    if spill.declared.is_none() && !spill.spills_beyond_the_anchor() {
        return;
    }
    spills.push(spill);
}

/// The anchor of a spill that cannot be placed answers `#SPILL!`, and the cells that read it answer
/// that error too: the refusal is carried in the overlay the next pass reads. The array the anchor
/// computed is dropped, so the cells it held are given back to the model bound.
fn block_spill(
    ev: &mut Evaluator<'_>,
    cells: &mut HashMap<(u32, u32), CellComputed>,
    refused: &mut HashMap<Key, Value>,
    spills: &mut Vec<Spill>,
    sheet: usize,
    anchor: (u32, u32),
    declared: Option<(u32, u32, u32, u32)>,
) {
    ev.release((sheet, anchor.0, anchor.1));
    if let Some(cell) = cells.get_mut(&anchor) {
        cell.value = Some(Value::Error(Error::Spill));
    }
    refused.insert((sheet, anchor.0, anchor.1), Value::Error(Error::Spill));
    // The array filled nothing ([`Spill::filled`]), so its declaration stands and the cells of it
    // keep the values the file states.
    unplaced(ev, cells, anchor, declared, None);
    record(spills, anchor, None, declared);
}

/// Compute every what-if data table and fill its body cells: the cells the file states as the
/// table's own — `<f t="dataTable"/>` on each of them — whose cached values the computation
/// replaces, and any cell the file states none of, which the model bound counts as it is added.
fn apply_data_tables(
    book: &Book,
    ev: &mut Evaluator<'_>,
    sheets: &mut [HashMap<(u32, u32), CellComputed>],
) {
    if book.too_large {
        return;
    }
    for (index, sheet) in book.sheets.iter().enumerate() {
        if sheet.macro_sheet {
            continue;
        }
        let Some(cells) = sheets.get_mut(index) else {
            continue;
        };
        // A table states its `<f>` on every cell it covers, so one area can be named several times
        // and a cell's own area can sit inside its table's. The largest area is the table, and a
        // smaller one inside it is the same table's cell, so each table is computed once, from the
        // anchor its own corner holds.
        let mut stated: Vec<TableEntry<'_>> = sheet
            .cells
            .iter()
            .filter_map(|(position, cell)| {
                let table = cell.formula.as_ref()?.data_table.as_ref()?;
                Some((rectangle(table)?, *position, table))
            })
            .collect();
        stated.sort_unstable_by_key(|(rectangle, position, _)| {
            (std::cmp::Reverse(area(*rectangle)), *position, *rectangle)
        });
        let mut tables: Vec<TableEntry<'_>> = Vec::new();
        ev.reset_cell();
        for entry in stated {
            // A stated area an accepted table already covers is that table's own cell, so the scan
            // keeps one table from being computed once per cell it covers. It costs one step per
            // accepted table, so a crafted sheet of many tables is named rather than quadratic.
            if !ev.spend(u64::try_from(tables.len()).unwrap_or(u64::MAX)) {
                fail_cell(ev, index, cells, entry.1, &Uncomputed::Work);
                continue;
            }
            if tables
                .iter()
                .any(|(rectangle, _, _)| covers(*rectangle, entry.0))
            {
                continue;
            }
            tables.push(entry);
        }
        for (rectangle, anchor, table) in tables {
            let corner = (rectangle.0, rectangle.1);
            let anchor = if sheet.cells.contains_key(&corner) {
                corner
            } else {
                anchor
            };
            compute_table(book, ev, index, anchor, table, cells);
        }
    }
}

/// The cells a data table's rectangle covers, which is none when its corners are inverted: a
/// degenerate two-variable table states a body with no cells.
fn area((first_column, first_row, last_column, last_row): (u32, u32, u32, u32)) -> u64 {
    if last_column < first_column || last_row < first_row {
        return 0;
    }
    u64::from(last_column.saturating_sub(first_column).saturating_add(1)).saturating_mul(u64::from(
        last_row.saturating_sub(first_row).saturating_add(1),
    ))
}

/// Whether `outer` covers every cell of `inner`.
fn covers(
    (outer_column, outer_row, outer_last_column, outer_last_row): (u32, u32, u32, u32),
    (inner_column, inner_row, inner_last_column, inner_last_row): (u32, u32, u32, u32),
) -> bool {
    outer_column <= inner_column
        && outer_row <= inner_row
        && outer_last_column >= inner_last_column
        && outer_last_row >= inner_last_row
}

/// One what-if data table: locate its result formula, evaluate it for every input value, and write
/// the answers into the body cells.
#[expect(
    clippy::too_many_lines,
    reason = "one table's steps are its shape: its rectangle, its inputs, its body and the answers"
)]
fn compute_table(
    book: &Book,
    ev: &mut Evaluator<'_>,
    sheet: usize,
    anchor: (u32, u32),
    table: &DataTable,
    cells: &mut HashMap<(u32, u32), CellComputed>,
) {
    let Some(rectangle) = rectangle(table) else {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
        return;
    };
    let (first_column, first_row, ..) = rectangle;
    // The body's size is the rectangle's, which is known before a cell of it is built: a table
    // covering more cells than an array may hold is named at its anchor rather than walked.
    if !Evaluator::fits_cells(area(rectangle)) {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Array);
        return;
    }
    // A one-variable table needs the column or row its input values stand in, and the cell its
    // formula stands in, so neither can be the first of the sheet.
    if !table.two_d && (first_column <= 1 || first_row <= 1) {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
        return;
    }
    // The result formula sits in the table's top-left corner for a two-variable table, above the
    // first result column for input values down one, and to the left of the first result row for
    // input values across one.
    let formula_cell = result_cell(table, first_column, first_row);
    let text = result_text(book, sheet, formula_cell);
    if text.is_empty() {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
        return;
    }
    let Ok(expression) = parser::parse(&text) else {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
        return;
    };
    let Some(first_input) = table.r1.as_deref().and_then(|text| input_cell(text, ev)) else {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
        return;
    };
    let second_input = if table.two_d {
        let Some(cell) = table.r2.as_deref().and_then(|text| input_cell(text, ev)) else {
            fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Structured);
            return;
        };
        Some(cell)
    } else {
        None
    };
    // One table is one unit of work, as one cell is, so its body's walk is charged to the call's
    // bound: the array bound has already held the rectangle to a million cells, which is far inside
    // one cell's own bound, so the call's budget is the bound this walk can pass.
    ev.reset_cell();
    // A table's body is the file's own cells — Excel writes `<f t="dataTable"/>` on every one of
    // them — so the cells it adds to the model are only the ones the file does not state, and the
    // walk that counts them is charged before it starts: one whose cells the file states none of is
    // named before a cell of it is built when the model has no room for them.
    let body_area = body_rectangle(rectangle, table);
    let added = match ev.unstated(sheet, body_area) {
        Ok(added) => added,
        Err(uncomputed) => {
            fail_table(ev, sheet, anchor, table, cells, &uncomputed);
            return;
        }
    };
    // The body's cells are the file's own cells or the cells this computation adds, and the pass's
    // accounting is reset before every placement, so each placement charges them once.
    if !ev.fits_model(added) {
        fail_table(ev, sheet, anchor, table, cells, &Uncomputed::Model);
        return;
    }
    ev.model_cells = ev.model_cells.saturating_add(added);
    let body = table_body(table, body_area);
    let saved_position = ev.position;
    let saved_overrides = std::mem::take(&mut ev.overrides);
    // The kept accounting is the pass's own, so a body cell that re-reads an array the pass kept
    // finds its charge and gives it back before charging again. What a body cell's formula builds
    // itself is dropped with the memo before the next cell, so the table records what its cells
    // changed of that accounting and puts it back when it is done.
    let saved_model = ev.model_cells;
    ev.scratch = Some(Vec::new());
    ev.position = (sheet, formula_cell.0, formula_cell.1);
    let mut answers = Vec::with_capacity(body.len());
    for (cell, first_header, second_header) in body {
        // The cell's own bound starts here: its input values are part of what it costs, so a header
        // read is charged to this cell rather than to the one before it.
        ev.reset_cell();
        ev.overrides.clear();
        ev.memo.clear();
        let first_value = ev.value_at(sheet, first_header.0, first_header.1);
        let second_value = second_header.map(|header| ev.value_at(sheet, header.0, header.1));
        ev.overrides
            .insert((first_input.0, first_input.1, first_input.2), first_value);
        if let (Some(second_input), Some(second_value)) = (second_input, second_value) {
            ev.overrides.insert(
                (second_input.0, second_input.1, second_input.2),
                second_value,
            );
        }
        // A body cell the formula cannot answer is uncomputed with its own reason, exactly as a
        // cell the file states would be: a fabricated `#VALUE!` would be a number nobody computed.
        // An input value the engine could not compute is the cell's reason too — it read it — so a
        // reason a header read raised is the answer rather than a bare `#VALUE!`.
        let answer = match ev.eval(&expression).map(|outcome| ev.scalar(outcome)) {
            Ok(value) => match ev.reason.take() {
                Some(reason) => Err(reason),
                None => Ok(value),
            },
            Err(reason) => Err(reason),
        };
        answers.push((cell, answer));
    }
    ev.overrides = saved_overrides;
    ev.position = saved_position;
    ev.memo.clear();
    for (key, held) in ev.scratch.take().unwrap_or_default().into_iter().rev() {
        match held {
            Some(charge) => ev.kept.insert(key, charge),
            None => ev.kept.remove(&key),
        };
    }
    ev.model_cells = saved_model;
    for (cell, answer) in answers {
        let existing = cells.get(&cell);
        let stated = existing.and_then(|cell| cell.stated.clone());
        let formula = if cell == anchor {
            existing.and_then(|cell| cell.formula.clone())
        } else {
            None
        };
        let (value, uncomputed) = match answer {
            Ok(value) => (Some(value.sanitized()), None),
            Err(reason) => (None, Some(reason)),
        };
        cells.insert(
            cell,
            CellComputed {
                formula,
                value,
                stated,
                uncomputed,
                spill: cell != anchor,
                data_table: true,
            },
        );
    }
}

/// The text of the result formula a data table varies, which is empty when the cell states none.
fn result_text(book: &Book, sheet: usize, cell: (u32, u32)) -> String {
    book.cell(sheet, cell.0, cell.1)
        .and_then(|cell| cell.formula.as_ref())
        .map(|formula| formula.text.trim().to_owned())
        .unwrap_or_default()
}

/// The cell a data table's result formula stands in: its top-left corner for a two-variable table,
/// above the first result column for input values down one, and to the left of the first result row
/// for input values across one.
fn result_cell(table: &DataTable, first_column: u32, first_row: u32) -> (u32, u32) {
    if table.two_d {
        (first_column, first_row)
    } else if table.row_input {
        (first_column.saturating_sub(1), first_row)
    } else {
        (first_column, first_row.saturating_sub(1))
    }
}

/// The first cell of the rectangle an array formula's result stands on: where the `ref` a legacy
/// array states starts — which may be before the cell that states the formula — and the anchor
/// itself for a dynamic one, whose result fills from where it stands.
fn array_origin(owned: Option<(u32, u32, u32, u32)>, anchor: (u32, u32)) -> (u32, u32) {
    owned.map_or(anchor, |(first_column, first_row, ..)| {
        (first_column, first_row)
    })
}

/// The rectangle a legacy array formula was entered over: the `ref` it states, its corners in order
/// however the file spells them. `None` for a dynamic array — whose result fills from where it
/// stands — and for an area that states no complete rectangle.
fn owned_rectangle(formula: &FormulaCell) -> Option<(u32, u32, u32, u32)> {
    formula
        .array
        .as_ref()
        .filter(|_| !formula.dynamic)
        .and_then(rectangle_of)
}

/// The rectangle an area states, its corners in reading order however the file spells them, or
/// `None` for an area that states no column or no row — a whole-column or whole-row reference.
fn rectangle_of(area: &Area) -> Option<(u32, u32, u32, u32)> {
    let area = area.normalized();
    let (first_column, first_row) = area.first.column.zip(area.first.row)?;
    let (last_column, last_row) = area.last.column.zip(area.last.row)?;
    Some((first_column, first_row, last_column, last_row))
}

/// The rectangle a data table's `ref` states, when it states one.
fn rectangle(table: &DataTable) -> Option<(u32, u32, u32, u32)> {
    rectangle_of(&table.area)
}

/// The rows and columns a rectangle covers.
fn rectangle_shape(
    (first_column, first_row, last_column, last_row): (u32, u32, u32, u32),
) -> (u32, u32) {
    (
        last_row.saturating_sub(first_row).saturating_add(1),
        last_column.saturating_sub(first_column).saturating_add(1),
    )
}

/// One body cell, the header feeding its first input and the header feeding its second.
type TableBody = Vec<((u32, u32), (u32, u32), Option<(u32, u32)>)>;

/// One data table as a sheet states it: the rectangle it covers, the cell that states it and its
/// settings.
type TableEntry<'a> = ((u32, u32, u32, u32), (u32, u32), &'a DataTable);

/// Every body cell of a data table, with the header cells whose values feed its two inputs.
fn table_body(
    table: &DataTable,
    (first_column, first_row, last_column, last_row): (u32, u32, u32, u32),
) -> TableBody {
    let mut body = Vec::new();
    if table.two_d {
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                body.push((
                    (column, row),
                    (column, first_row.saturating_sub(1)),
                    Some((first_column.saturating_sub(1), row)),
                ));
            }
        }
    } else if table.row_input {
        for column in first_column..=last_column {
            body.push((
                (column, first_row),
                (column, first_row.saturating_sub(1)),
                None,
            ));
        }
    } else {
        for row in first_row..=last_row {
            body.push((
                (first_column, row),
                (first_column.saturating_sub(1), row),
                None,
            ));
        }
    }
    body
}

/// The cell an `r1` or `r2` reference names, by sheet, column and row.
fn input_cell(text: &str, ev: &mut Evaluator<'_>) -> Option<(usize, u32, u32)> {
    let Ok(Expr::Ref(reference)) = parser::parse(text) else {
        return None;
    };
    let range = ev.range_of(&reference)?;
    range.single()
}

/// Mark a data table's cells with the reason it could not be computed: its body and its anchor.
fn fail_table(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    anchor: (u32, u32),
    table: &DataTable,
    cells: &mut HashMap<(u32, u32), CellComputed>,
    reason: &Uncomputed,
) {
    // The cells are found in the sheet's own map rather than by walking the body: a `ref` covering
    // more cells than an array may hold is named without walking them, the cells it covers are the
    // ones the file states and the ones the engine built, and the scan is charged as the walk it
    // replaces.
    if !ev.spend(u64::try_from(cells.len()).unwrap_or(u64::MAX)) {
        fail_cell(ev, sheet, cells, anchor, reason);
        return;
    }
    let body = rectangle(table).map(|rectangle| body_rectangle(rectangle, table));
    let keys: Vec<(u32, u32)> = cells
        .keys()
        .copied()
        .filter(|&key| {
            key == anchor || body.is_some_and(|body| covers(body, (key.0, key.1, key.0, key.1)))
        })
        .collect();
    for key in keys {
        fail_cell(ev, sheet, cells, key, reason);
    }
}

/// The rectangle a data table's body covers: the part of its own rectangle its answers stand in.
/// The header row and column the table's inputs are read from are outside it, and are cells the
/// file states as values.
fn body_rectangle(
    (first_column, first_row, last_column, last_row): (u32, u32, u32, u32),
    table: &DataTable,
) -> (u32, u32, u32, u32) {
    if table.two_d {
        (
            first_column.saturating_add(1),
            first_row.saturating_add(1),
            last_column,
            last_row,
        )
    } else if table.row_input {
        (first_column, first_row, last_column, first_row)
    } else {
        (first_column, first_row, first_column, last_row)
    }
}

/// Name one cell of the model with the reason it could not be computed: its value is dropped, so
/// nothing guesses one, the cells it held are given back to the model bound, and the reason stands
/// where the reading and the page print it.
fn fail_cell(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    cells: &mut HashMap<(u32, u32), CellComputed>,
    key: (u32, u32),
    reason: &Uncomputed,
) {
    ev.release((sheet, key.0, key.1));
    if let Some(cell) = cells.get_mut(&key) {
        cell.value = None;
        cell.uncomputed = Some(reason.clone());
    }
}

/// The bounding rectangle of two ranges, which is what the `:` operator makes of them.
fn bounding(left: &Range, right: &Range) -> Range {
    let mut sheets = left.sheets.clone();
    for sheet in &right.sheets {
        if !sheets.contains(sheet) {
            sheets.push(*sheet);
        }
    }
    sheets.sort_unstable();
    Range {
        sheets,
        first_column: left.first_column.min(right.first_column),
        first_row: left.first_row.min(right.first_row),
        last_column: left.last_column.max(right.last_column),
        last_row: left.last_row.max(right.last_row),
    }
}

/// The area a structured reference names, or `None` when the table cannot answer it.
fn table_area(table: &Table, spec: &StructuredSpec, row: u32) -> Option<Area> {
    let first_column = table.area.first.column?;
    let last_column = table.area.last.column?;
    let first_row = table.area.first.row?;
    let last_row = table.area.last.row?;
    let totals = table.totals.unwrap_or(0);
    let data_first = first_row.saturating_add(1);
    let data_last = last_row.saturating_sub(totals);
    let columns: Vec<u32> = if spec.columns.is_empty() {
        (first_column..=last_column).collect()
    } else {
        // A table's column names are folded once for the whole reference: a structured reference
        // names a few columns and a table may state many, so the fold is not repeated per pair.
        let folded: Vec<String> = table
            .columns
            .iter()
            .map(|column| column.to_lowercase())
            .collect();
        spec.columns
            .iter()
            .filter_map(|name| {
                let wanted = name.to_lowercase();
                folded
                    .iter()
                    .position(|column| *column == wanted)
                    .and_then(|index| u32::try_from(index).ok())
                    .map(|index| first_column.saturating_add(index))
            })
            .collect()
    };
    if columns.is_empty() {
        return None;
    }
    let column_first = columns.iter().copied().min()?;
    let column_last = columns.iter().copied().max()?.min(last_column);
    let (row_first, row_last) = match spec.item {
        StructuredItem::All => (first_row, last_row),
        StructuredItem::Headers => (first_row, first_row),
        StructuredItem::Totals if totals > 0 => (last_row, last_row),
        StructuredItem::Totals => return None,
        StructuredItem::ThisRow => {
            if row < data_first || row > data_last {
                return None;
            }
            (row, row)
        }
        StructuredItem::Data => (data_first, data_last.max(data_first)),
    };
    Some(Area {
        first: CellRef {
            column: Some(column_first),
            row: Some(row_first),
            column_absolute: false,
            row_absolute: false,
        },
        last: CellRef {
            column: Some(column_last),
            row: Some(row_last),
            column_absolute: false,
            row_absolute: false,
        },
    })
}

/// A value as a scalar: a one-cell array is its cell, and a larger one is `#VALUE!`.
fn scalar_of(value: Value) -> Value {
    match value {
        Value::Array(array) => match (array.rows, array.cols) {
            (1, 1) => array.cells.first().cloned().unwrap_or(Value::Empty),
            _ => Value::Error(Error::Value),
        },
        value => value,
    }
}

/// One step of a chain of signs and percentages, applied to the value beneath it.
#[derive(Clone, Copy, Debug)]
enum UnaryStep {
    /// A unary sign.
    Sign(UnaryOp),
    /// The percent operator.
    Percent,
}

impl UnaryStep {
    /// The step applied to `value`, elementwise when it is an array, so the sign of a range is one
    /// elementwise answer like any other: bounded and charged by [`build_array`].
    fn apply(self, value: &Value, ev: &mut Evaluator<'_>) -> Result<Value, Uncomputed> {
        match value {
            Value::Array(array) => build_array(ev, (array.rows, array.cols), |_, row, column| {
                Ok(self.apply_one(array.get(row, column)))
            }),
            value => Ok(self.apply_one(value)),
        }
    }

    /// The step applied to one value.
    fn apply_one(self, value: &Value) -> Value {
        match self {
            Self::Sign(UnaryOp::Plus) => numeric(value, |number| number),
            Self::Sign(UnaryOp::Minus) => numeric(value, |number| -number),
            Self::Percent => numeric(value, |number| number * 0.01),
        }
    }
}

/// Whether an operator is one of the reference operators, which read their operands as references
/// rather than as values.
fn is_reference_operator(operator: BinaryOp) -> bool {
    matches!(
        operator,
        BinaryOp::Range | BinaryOp::Union | BinaryOp::Intersect
    )
}

/// The one home of building an array: `cell` once per cell of `shape`, the whole held to the
/// engine's array bound and charged to its work bound before the first cell is built, and the bytes
/// of every text a cell answers with charged as it is made.
///
/// An operator's broadcast, a function's lift over an array, a pad copied across a rectangle, a
/// spill's placement and a split all come through here, so none of them states the bound, the step
/// or the text charge on its own — and none can forget one of them. A block stack is the one builder
/// beside it: its shape is not known until every block is built, so it holds its own bound and
/// charges each block it takes, cells and texts alike, where it takes it.
pub(crate) fn build_cells(
    ev: &mut Evaluator<'_>,
    shape: (u32, u32),
    mut cell: impl FnMut(&mut Evaluator<'_>, u32, u32) -> Result<Value, Uncomputed>,
) -> Result<Array, Uncomputed> {
    ev.check_array(shape.0, shape.1)?;
    let mut cells = Vec::with_capacity(
        usize::try_from(u64::from(shape.0).saturating_mul(u64::from(shape.1))).unwrap_or(0),
    );
    for row in 1..=shape.0 {
        for column in 1..=shape.1 {
            let value = cell(ev, row, column)?;
            ev.charge_text(&value)?;
            cells.push(value);
        }
    }
    Ok(Array {
        rows: shape.0,
        cols: shape.1,
        cells,
    })
}

/// [`build_cells`] as the value a caller answers with.
pub(crate) fn build_array(
    ev: &mut Evaluator<'_>,
    shape: (u32, u32),
    cell: impl FnMut(&mut Evaluator<'_>, u32, u32) -> Result<Value, Uncomputed>,
) -> Result<Value, Uncomputed> {
    Ok(Value::Array(build_cells(ev, shape, cell)?))
}

/// The shape two arrays broadcast to, when they can share one.
pub(crate) fn shape(left: (u32, u32), right: (u32, u32)) -> Option<(u32, u32)> {
    let rows = if left.0 == right.0 {
        left.0
    } else if left.0 == 1 {
        right.0
    } else if right.0 == 1 {
        left.0
    } else {
        return None;
    };
    let cols = if left.1 == right.1 {
        left.1
    } else if left.1 == 1 {
        right.1
    } else if right.1 == 1 {
        left.1
    } else {
        return None;
    };
    Some((rows, cols))
}

/// The element an array contributes to a broadcast cell.
pub(crate) fn element(array: &Array, row: u32, column: u32, rows: u32, cols: u32) -> &Value {
    if array.rows == rows && array.cols == cols {
        array.get(row, column)
    } else if array.rows == 1 && array.cols == 1 {
        array.get(1, 1)
    } else if array.rows == 1 {
        array.get(1, column)
    } else if array.cols == 1 {
        array.get(row, 1)
    } else {
        array.get(row, column)
    }
}

/// Whether `text` has grown past the length one cell may hold.
///
/// The byte length is the cheap test and the character count decides, so multi-byte text is
/// measured in characters and the scan happens only once the bytes alone exceed the bound.
pub(crate) fn too_long(text: &str) -> bool {
    let max = vocabulary().engine.formula_text_output_max;
    text.len() > max && text.chars().count() > max
}

/// A text answer, held to the length one cell may hold: past it the answer is `#VALUE!`, as it is
/// in Excel. Every path that builds text ends here, so a chain of doublings answers an error rather
/// than allocating past the cell's own limit.
pub(crate) fn bounded_text(text: String) -> Value {
    if too_long(&text) {
        return Value::Error(Error::Value);
    }
    Value::Text(text)
}

/// One operator over two scalar values, with Excel's coercions.
fn scalar_operate(operator: BinaryOp, left: &Value, right: &Value) -> Value {
    if let Some(error) = left.error().or_else(|| right.error()) {
        return Value::Error(error);
    }
    match operator {
        BinaryOp::Concat => match (text_of(left), text_of(right)) {
            (Ok(left), Ok(right)) => bounded_text(left + &right),
            (Err(error), _) | (_, Err(error)) => Value::Error(error),
        },
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            let Some(ordering) = compare_values(left, right) else {
                return Value::Error(Error::Value);
            };
            let answer = match operator {
                BinaryOp::Eq => ordering == Ordering::Equal,
                BinaryOp::Ne => ordering != Ordering::Equal,
                BinaryOp::Lt => ordering == Ordering::Less,
                BinaryOp::Le => ordering != Ordering::Greater,
                BinaryOp::Gt => ordering == Ordering::Greater,
                _ => ordering != Ordering::Less,
            };
            Value::Bool(answer)
        }
        _ => arithmetic(operator, left, right),
    }
}

/// One arithmetic operator over two values.
///
/// The result is the double the operation makes, carried at its own precision: fifteen significant
/// digits is the rule a comparison and a display round to ([`number::round_significant`]), never
/// what an intermediate result is stored or carried as, so `100/3*3` is 100 and `SQRT(2)^2` is
/// 2.0000000000000004, which a display shows as 2.
fn arithmetic(operator: BinaryOp, left: &Value, right: &Value) -> Value {
    let (Ok(left), Ok(right)) = (numeric_value(left), numeric_value(right)) else {
        return Value::Error(Error::Value);
    };
    let result = match operator {
        BinaryOp::Add => left + right,
        BinaryOp::Sub => left - right,
        BinaryOp::Mul => left * right,
        BinaryOp::Div => {
            if right == 0.0 {
                return Value::Error(Error::Div0);
            }
            left / right
        }
        BinaryOp::Pow => {
            if left == 0.0 && right == 0.0 {
                return Value::Error(Error::Num);
            }
            left.powf(right)
        }
        _ => return Value::Error(Error::Value),
    };
    if !result.is_finite() {
        return Value::Error(Error::Num);
    }
    Value::Number(result)
}

/// A value as a number, with Excel's coercions.
pub(crate) fn numeric_value(value: &Value) -> Result<f64, Error> {
    match value {
        Value::Number(number) => Ok(*number),
        Value::Empty => Ok(0.0),
        Value::Bool(value) => Ok(if *value { 1.0 } else { 0.0 }),
        Value::Text(text) => parse_number(text).ok_or(Error::Value),
        Value::Error(error) => Err(*error),
        Value::Array(array) => numeric_value(array.get(1, 1)),
    }
}

/// A text as a number, when the whole of it is one.
#[must_use]
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let text = text.strip_prefix('+').unwrap_or(text);
    if let Some(percent) = text.strip_suffix('%') {
        return percent
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| value * 0.01);
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// A value as text, with Excel's coercions.
pub(crate) fn text_of(value: &Value) -> Result<String, Error> {
    match value {
        Value::Text(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number::general(*number)),
        // A logical value's text is the word a reading prints for one, which the vocabulary owns.
        Value::Bool(value) => Ok(crate::support::mark(if *value {
            "xlsx_boolean_true"
        } else {
            "xlsx_boolean_false"
        })
        .to_owned()),
        Value::Empty => Ok(String::new()),
        Value::Error(error) => Err(*error),
        Value::Array(array) => text_of(array.get(1, 1)),
    }
}

/// A value as a logical value, with Excel's coercions.
pub(crate) fn logical_of(value: &Value) -> Result<bool, Error> {
    match value {
        Value::Bool(value) => Ok(*value),
        Value::Number(number) => Ok(*number != 0.0),
        Value::Empty => Ok(false),
        Value::Text(text) => match text.to_ascii_uppercase().as_str() {
            "TRUE" => Ok(true),
            "FALSE" => Ok(false),
            _ => Err(Error::Value),
        },
        Value::Error(error) => Err(*error),
        Value::Array(array) => logical_of(array.get(1, 1)),
    }
}

/// Two values compared as Excel compares them: numbers below text, text below logical values,
/// text case-insensitively and numbers at fifteen significant digits.
pub(crate) fn compare_values(left: &Value, right: &Value) -> Option<Ordering> {
    match (left, right) {
        // An error is not ordered against anything: it is the answer, and a caller that compares
        // one has already propagated it. Ordering it would make `COUNTIF(range,">2")` count an
        // error cell, because every error would sort above every number.
        (Value::Error(_), _) | (_, Value::Error(_)) => None,
        (Value::Empty, Value::Empty) => Some(Ordering::Equal),
        (Value::Empty, other) => compare_values(&blank_like(other), other),
        (other, Value::Empty) => compare_values(other, &blank_like(other)),
        (Value::Number(left), Value::Number(right)) => Some(if number::same(*left, *right) {
            Ordering::Equal
        } else {
            left.partial_cmp(right)?
        }),
        (Value::Number(_), _) => Some(Ordering::Less),
        (_, Value::Number(_)) => Some(Ordering::Greater),
        (Value::Text(left), Value::Text(right)) => {
            Some(left.to_lowercase().cmp(&right.to_lowercase()))
        }
        (Value::Text(_), _) => Some(Ordering::Less),
        (_, Value::Text(_)) => Some(Ordering::Greater),
        (Value::Bool(left), Value::Bool(right)) => Some(left.cmp(right)),
        _ => None,
    }
}

/// The value an empty cell stands for beside `other`.
fn blank_like(other: &Value) -> Value {
    match other {
        Value::Text(_) => Value::Text(String::new()),
        Value::Bool(_) => Value::Bool(false),
        _ => Value::Number(0.0),
    }
}

/// A number through one numeric function, as an array does it elementwise, at the double's own
/// precision: a sign or a percentage rounds nothing.
fn numeric(value: &Value, apply: impl Fn(f64) -> f64) -> Value {
    match value {
        Value::Number(number) => Value::Number(apply(*number)),
        other => match numeric_value(other) {
            Ok(number) => Value::Number(apply(number)),
            Err(error) => Value::Error(error),
        },
    }
}

/// The seed a workbook's random functions start from: a digest of the shape of its formulas — its
/// sheets and the cells that state one, in address order.
///
/// What the workbook states as a *value* is deliberately not in the digest, and neither is a
/// formula's text: a refresh rewrites every cache, and an edit that writes a caller's formula
/// translates a future function's name on the way out, so a digest that moved with either would give
/// the written workbook's random functions a different seed from the one the answer stated. The
/// cells that hold a formula are the same before and after any write the engine makes, so the seed
/// is too.
fn derive_seed(book: &Book) -> u64 {
    let mut hasher = Sha256::new();
    for sheet in &book.sheets {
        hasher.update(sheet.name.as_bytes());
        hasher.update([0u8]);
        let mut keys: Vec<(u32, u32)> = sheet
            .cells
            .iter()
            .filter(|(_, cell)| cell.formula.is_some())
            .map(|(key, _)| *key)
            .collect();
        keys.sort_unstable();
        for key in keys {
            hasher.update(key.0.to_le_bytes());
            hasher.update(key.1.to_le_bytes());
        }
    }
    let digest = hasher.finalize();
    let mut seed = [0u8; std::mem::size_of::<u64>()];
    seed.copy_from_slice(&digest[..std::mem::size_of::<u64>()]);
    u64::from_le_bytes(seed)
}

/// Compute every formula the package holds.
pub(crate) fn compute(package: &mut dyn Package, input: &crate::FormulaInput) -> Computed {
    crate::contained::contain_panics(|| {
        let book = super::book::read(package);
        evaluate(&book, input)
    })
    .unwrap_or_else(|_| Computed::failed())
}

#[cfg(test)]
mod tests {
    use super::{CellComputed, Computed, Evaluator, Key, Spill, evaluate, place_spills};
    use crate::FormulaInput;
    use crate::formula::book::{Book, Cell, DefinedName, FormulaCell, Iteration, Sheet, Table};
    use crate::formula::{Error, Uncomputed, Value};
    use crate::vocabulary::vocabulary;
    use std::collections::HashMap;

    /// A cell holding `text` as its formula.
    fn formula(text: &str) -> Cell {
        Cell {
            stated: None,
            formula: Some(FormulaCell {
                text: text.to_owned(),
                shared: None,
                array: None,
                dynamic: false,
                data_table: None,
                table: false,
            }),
        }
    }

    /// A cell holding a value.
    fn value(value: Value) -> Cell {
        Cell {
            stated: Some(value),
            formula: None,
        }
    }

    /// A sheet holding the cells it is given.
    fn sheet(name: &str, cells: &[((u32, u32), Cell)]) -> Sheet {
        Sheet {
            name: name.to_owned(),
            part: String::new(),
            macro_sheet: false,
            cells: cells
                .iter()
                .map(|(position, cell)| (*position, cell.clone()))
                .collect(),
        }
    }

    /// A workbook of the sheets it is given.
    fn book(sheets: Vec<Sheet>) -> Book {
        let mut book = Book::default();
        for sheet in sheets {
            book.by_name
                .insert(sheet.name.to_lowercase(), book.sheets.len());
            book.sheets.push(sheet);
        }
        book
    }

    /// The computed workbook.
    fn computed(book: &Book) -> Computed {
        evaluate(book, &FormulaInput::default())
    }

    /// The value the computation holds at `column` and `row`, both 1-based, of `sheet`, whose index
    /// is counted from zero.
    fn value_at(computed: &Computed, sheet: usize, column: u32, row: u32) -> Option<Value> {
        computed.sheets[sheet]
            .cell(column, row)
            .and_then(|cell| cell.value.clone())
    }

    /// A workbook's arrays placed: the evaluator, the computed sheets, the spills recorded for each
    /// sheet, and the cells a blocked spill refused.
    struct Placed<'a> {
        ev: Evaluator<'a>,
        sheets: Vec<HashMap<(u32, u32), CellComputed>>,
        spills: Vec<Vec<Spill>>,
        refused: HashMap<Key, Value>,
    }

    /// Place `book`'s arrays, with `tune` run on the evaluator between the evaluation and the
    /// placement so a test can stand at a bound.
    fn placed<'a>(
        book: &'a Book,
        input: &'a FormulaInput,
        tune: impl FnOnce(&mut Evaluator<'a>),
    ) -> Placed<'a> {
        let mut ev = Evaluator::new(book, input, 0);
        let mut sheets = ev.evaluate_all();
        tune(&mut ev);
        let mut refused = HashMap::new();
        let spills = place_spills(book, &mut ev, &mut sheets, &mut refused);
        Placed {
            ev,
            sheets,
            spills,
            refused,
        }
    }

    #[test]
    fn an_operator_broadcasts_over_the_shape_both_sides_can_take() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("{1,2}+{11;21}"))])]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the anchor");
        let Some(Value::Array(array)) = &cell.value else {
            panic!("the sum of two arrays is an array: {:?}", cell.value);
        };
        assert_eq!((array.rows, array.cols), (2, 2));
        assert_eq!(
            array.cells,
            vec![
                Value::Number(12.0),
                Value::Number(13.0),
                Value::Number(22.0),
                Value::Number(23.0),
            ]
        );
    }

    #[test]
    fn a_circular_reference_is_named_when_the_workbook_does_not_iterate() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("A1+1")), ((1, 2), formula("A1"))],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.uncomputed, Some(Uncomputed::Circular));
        assert_eq!(cell.value, None);
        // A cell that reads the circular one is circular too, through it.
        let reader = computed.sheets[0].cell(1, 2).expect("the reader");
        assert_eq!(reader.uncomputed, Some(Uncomputed::Circular));
    }

    /// A cell a dynamic range reads while another cell is being computed is not the circular one:
    /// the reason a reference met belongs to the formula that read it, so an unrelated cell that
    /// merely stands in the range keeps its own answer.
    #[test]
    fn a_reason_a_dynamic_range_meets_belongs_to_the_cell_that_read_it() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("SUM(INDIRECT(\"A1:A3\"))")),
                ((1, 3), formula("1+1")),
            ],
        )]);
        let computed = computed(&book);
        let reading = computed.sheets[0].cell(1, 1).expect("the reader");
        assert_eq!(reading.uncomputed, Some(Uncomputed::Circular));
        let unrelated = computed.sheets[0].cell(1, 3).expect("the unrelated cell");
        assert_eq!(unrelated.uncomputed, None);
        assert_eq!(unrelated.value, Some(Value::Number(2.0)));
    }

    #[test]
    fn a_circular_reference_settles_when_the_workbook_iterates() {
        let mut book = book(vec![sheet("Sheet1", &[((1, 1), formula("A1/2+1"))])]);
        book.iterate = Some(Iteration {
            enabled: true,
            count: vocabulary().engine.formula_iterations_max,
            delta: 0.0,
        });
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.uncomputed, None);
        // The pass stops when two of its values agree at fifteen digits, so the value it settles on
        // is within a hair of the fixed point rather than the fixed point itself.
        assert!(
            matches!(cell.value, Some(Value::Number(number)) if (number - 2.0).abs() < 1e-12),
            "the fixed point of `x/2+1` is two: {:?}",
            cell.value
        );
    }

    #[test]
    fn a_circular_reference_that_does_not_settle_keeps_the_last_pass() {
        let mut book = book(vec![sheet("Sheet1", &[((1, 1), formula("A1+1"))])]);
        book.iterate = Some(Iteration {
            enabled: true,
            count: 7,
            delta: 0.0,
        });
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        // Excel stops after the workbook's own count of passes and keeps the value the last one
        // computed, so a cycle that never settles is a number rather than an error.
        assert_eq!(cell.uncomputed, None);
        assert_eq!(cell.value, Some(Value::Number(7.0)));
    }

    #[test]
    fn an_array_formula_spills_into_the_cells_beside_it() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("{1;2}"))])]);
        let computed = computed(&book);
        assert_eq!(computed.sheets[0].spills.len(), 1);
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.anchor, (1, 1));
        assert_eq!(spill.filled, Some((1, 1, 1, 2)));
        let target = computed.sheets[0].cell(1, 2).expect("the spilled cell");
        assert!(target.spill);
        assert_eq!(target.value, Some(Value::Number(2.0)));
    }

    #[test]
    fn a_spill_with_no_room_is_the_spill_error() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("{1;2}")),
                ((1, 2), value(Value::Number(7.0))),
            ],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the anchor");
        assert_eq!(cell.value, Some(Value::Error(Error::Spill)));
        assert_eq!(computed.sheets[0].spills.len(), 0);
    }

    #[test]
    fn a_spill_that_would_leave_the_grid_is_the_spill_error() {
        // 20 000 cells is inside the array bound but past column XFD: the sheet has no room for it.
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SEQUENCE(1,20000)"))],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the anchor");
        assert_eq!(cell.value, Some(Value::Error(Error::Spill)));
        assert_eq!(cell.uncomputed, None);
        assert_eq!(computed.sheets[0].spills.len(), 0);
    }

    /// A cell that reads a blocked spill's anchor answers the error the anchor answers, and so does
    /// the spill operator over it.
    #[test]
    fn a_blocked_spill_is_what_the_cells_that_read_it_answer() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("{1;2}")),
                ((1, 2), value(Value::Number(7.0))),
                ((2, 1), formula("A1")),
                ((3, 1), formula("SUM(A1)")),
                ((4, 1), formula("A1#")),
            ],
        )]);
        let computed = computed(&book);
        for column in 1..=4 {
            let cell = computed.sheets[0].cell(column, 1).expect("the cell");
            assert_eq!(
                cell.value,
                Some(Value::Error(Error::Spill)),
                "column {column}"
            );
        }
    }

    /// A spill blocked on one pass is decided again on the next: the cell that stood in its way was
    /// a cell another formula derived, and once that formula's answer moved, the room is there. The
    /// refusal is the pass's own, so no cell that reads the anchor afterwards answers a stale
    /// `#SPILL!`: `D1` reads the anchor that was blocked and answers its value.
    #[test]
    fn a_spill_whose_way_is_cleared_is_placed_on_a_later_pass() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                // A1 wants the two-by-two block A1:B2, and B2 is where `B1` spilled on the first
                // pass; on the second `C2` is derived, `B1` shrinks to one row and B2 is free.
                ((1, 1), formula("SEQUENCE(2,2)")),
                ((2, 1), formula("SEQUENCE(IF(ISBLANK(C2),2,1))")),
                ((3, 1), formula("SEQUENCE(2)")),
                ((4, 1), formula("B1*10")),
            ],
        )]);
        let computed = computed(&book);
        let anchor = computed.sheets[0].cell(2, 1).expect("the second anchor");
        assert_ne!(anchor.value, Some(Value::Error(Error::Spill)));
        assert!(anchor.value.is_some());
        let spilled = computed.sheets[0]
            .spills
            .iter()
            .any(|spill| spill.anchor == (2, 1));
        assert!(!spilled);
        let reader = computed.sheets[0]
            .cell(4, 1)
            .expect("the cell that reads it");
        assert_eq!(reader.value, Some(Value::Number(10.0)));
    }

    /// An array is charged to the model bound as it is kept, before anything holds it: a workbook
    /// of a few cells whose formulas each answer a million cells is named rather than allowed to
    /// hold them all at once. What an array adds is the cells of its rectangle the file does not
    /// state, so on a sheet of no cells each one costs its own million.
    #[test]
    fn an_array_is_held_to_the_model_bound_when_it_is_kept() {
        use crate::formula::Array;

        let book = book(vec![sheet("Sheet1", &[])]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let array = Value::Array(Array {
            rows: 1_000_000,
            cols: 1,
            cells: Vec::new(),
        });
        // Two arrays of a million cells fill the two-million bound exactly, and a third is past it.
        assert!(ev.keep((0, 1, 1), array.clone()).is_ok());
        assert!(ev.keep((0, 1, 2), array.clone()).is_ok());
        assert_eq!(ev.keep((0, 1, 3), array).unwrap_err(), Uncomputed::Model);
    }

    /// A spill's rectangle is walked only after its cost is charged: a package of many wide anchors
    /// is named with the bound's reason rather than walked, and it is not blocked either — nothing
    /// was looked for in its way.
    #[test]
    fn a_spill_past_the_work_bound_is_named_rather_than_walked() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SEQUENCE(1000000)"))],
        )]);
        let input = FormulaInput::default();
        // The call is ten steps short of its own bound, so the walk cannot be paid for.
        let short = vocabulary()
            .engine
            .formula_total_work_max
            .saturating_sub(10);
        let placed = placed(&book, &input, |ev| ev.total_work = short);
        assert_eq!(placed.ev.total_work, short + 1_000_000);
        let cell = placed.sheets[0].get(&(1, 1)).expect("the anchor");
        assert_eq!(cell.uncomputed, Some(Uncomputed::Budget));
        assert!(cell.value.is_none());
        assert!(placed.spills.iter().all(Vec::is_empty));
        assert!(placed.refused.is_empty());
    }

    /// A cell's charge follows its value: keeping a second array for the same cell gives back the
    /// cells the first one held, so the counter is what the model holds now, not what it has held.
    #[test]
    fn a_cell_that_keeps_a_new_value_gives_back_the_cells_its_last_one_held() {
        use crate::formula::Array;

        let book = book(vec![sheet("Sheet1", &[])]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let array = || {
            Value::Array(Array {
                rows: 1_500_000,
                cols: 1,
                cells: Vec::new(),
            })
        };
        // One cell keeps a million and a half cells twice over: the model holds one array, not two.
        assert!(ev.keep((0, 1, 1), array()).is_ok());
        assert!(ev.keep((0, 1, 1), array()).is_ok());
        assert_eq!(ev.model_cells, 1_500_000);
        // A scalar gives the cells back.
        assert!(ev.keep((0, 1, 1), Value::Number(1.0)).is_ok());
        assert_eq!(ev.model_cells, 0);
    }

    /// A refused array is dropped where it was made: the cell is remembered as uncomputed with the
    /// bound's reason, never as holding the array, so a workbook of many such cells cannot keep them.
    #[test]
    fn a_refused_array_is_not_memoised() {
        use super::State;

        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SEQUENCE(1000,1000)"))],
        )]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        ev.model_cells = u64::MAX;
        assert_eq!(ev.stated_value(0, 1, 1), Err(Uncomputed::Model));
        assert!(matches!(
            ev.memo.get(&(0, 1, 1)),
            Some(State::Failed(Uncomputed::Model))
        ));
    }

    /// A workbook of a few cells whose formulas each answer a million cells is answered with the
    /// model's reason, not allowed to hold them all at once: every array is charged as it is kept,
    /// and the stated cells an array covers are not counted a second time. The charge is where the
    /// array is kept, so a refused anchor has nothing to place: it is named, never probed for room
    /// and blocked.
    #[test]
    fn a_workbook_of_large_arrays_is_named_rather_than_held() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("SEQUENCE(1000,1000)")),
                ((1, 2), formula("SEQUENCE(1000,1000)")),
                ((1, 3), formula("SEQUENCE(1000,1000)")),
            ],
        )]);
        let computed = computed(&book);
        // The three anchors the sheet states lie inside the first two arrays' rectangles, so those
        // two add 999 997 and 999 998 cells to the three stated ones: 1 999 998, two cells short of
        // the bound, and the third array is the one past it.
        for row in 1..=2 {
            let cell = computed.sheets[0].cell(1, row).expect("the anchor");
            assert_eq!(cell.uncomputed, None, "row {row}");
        }
        let third = computed.sheets[0].cell(1, 3).expect("the third anchor");
        assert_eq!(third.uncomputed, Some(Uncomputed::Model));
        assert!(third.value.is_none());
        // Nothing is placed: the arrays that were kept have the cells below them in their way, and a
        // refused anchor has no array to place.
        assert_eq!(computed.sheets[0].spills, []);
    }

    /// The text an array builds is charged to the work bound in the bytes it costs: a million cells
    /// of thirty kilobytes each is named, inside the array bound and the model bound alike, rather
    /// than held.
    #[test]
    fn an_arrays_text_is_charged_to_the_work_bound_as_it_is_built() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SEQUENCE(1048576)&REPT(\"x\",30000)"))],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Work));
    }

    /// A block stack copies one text into every cell it fills, so the copy is charged in bytes: a
    /// million cells of a thirty-kilobyte text is named rather than held.
    #[test]
    fn a_block_stacks_text_is_charged_to_the_work_bound_as_it_is_copied() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Text("x".repeat(30_000)))),
                ((1, 2), formula("CHOOSE(SEQUENCE(1048576,1,1,0),A1)")),
            ],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 2).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Work));
    }

    /// A criteria walk is charged what a pattern costs — the cell's text once per part of the
    /// pattern — so a crafted pattern over a range of long texts is uncomputed rather than run for
    /// hours.
    #[test]
    fn a_criteria_walk_past_the_cells_work_is_uncomputed() {
        let mut cells = vec![((2, 1), value(Value::Text(format!("{}*", "a".repeat(8000)))))];
        for row in 1..=10 {
            cells.push(((1, row), value(Value::Text("a".repeat(1000)))));
        }
        cells.push(((3, 1), formula("COUNTIF(A1:A10,B1)")));
        let book = book(vec![sheet("Sheet1", &cells)]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(3, 1).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Work));
    }

    /// A wildcard `MATCH` reads its value as a pattern, so the walk is charged the pattern's parts
    /// per text: a crafted pattern over a column is uncomputed rather than walked to the end.
    #[test]
    fn a_wildcard_match_past_the_cells_work_is_uncomputed() {
        let mut cells = vec![((2, 1), value(Value::Text(format!("{}*", "a".repeat(8000)))))];
        for row in 1..=10 {
            cells.push(((1, row), value(Value::Text("a".repeat(1000)))));
        }
        cells.push(((3, 1), formula("MATCH(B1,A1:A10,0)")));
        let book = book(vec![sheet("Sheet1", &cells)]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(3, 1).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Work));
    }

    /// A pad is one value copied into every cell it fills, and every builder copies through the one
    /// home: an expansion, a wrap and a split are charged the same way, and a split's grid is held to
    /// the array bound it states.
    #[test]
    fn a_pads_text_is_charged_to_the_work_bound_as_it_is_copied() {
        for text in [
            "EXPAND(A1,1048576,1,REPT(\"x\",30000))",
            "WRAPROWS(A1,1048576,REPT(\"x\",30000))",
            "TEXTSPLIT(REPT(\"a;b,c;\",2000),\",\",\";\",FALSE,0,REPT(\"x\",30000))",
        ] {
            let book = book(vec![sheet(
                "Sheet1",
                &[((1, 1), value(Value::Number(1.0))), ((1, 2), formula(text))],
            )]);
            let computed = computed(&book);
            let cell = computed.sheets[0].cell(1, 2).expect("the cell");
            assert_eq!(cell.value, None, "{text}");
            assert_eq!(cell.uncomputed, Some(Uncomputed::Work), "{text}");
        }
    }

    /// A split's grid is its lines by its widest line, and a text can state more of them than an
    /// array may hold: the shape is held to the array bound before a cell of it is built.
    #[test]
    fn a_split_past_the_array_bound_is_uncomputed() {
        let book = book(vec![sheet(
            "Sheet1",
            &[(
                (1, 1),
                formula("TEXTSPLIT(REPT(\"a;\",10000)&REPT(\"a,\",1000),\",\",\";\")"),
            )],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Array));
    }

    /// A data table's body cell that reads an array-producing cell charges that array once: the cells
    /// the pass kept are the cells the body cell re-reads, so a table that reaches the model bound
    /// legitimately is not refused every later cell.
    #[test]
    fn a_data_table_reading_an_array_charges_it_once() {
        use super::apply_data_tables;

        let book = book(vec![sheet(
            "Sheet1",
            &[
                // The input the table varies, the formula it varies, and the array that formula
                // reads: a three-row result with the cells below it free to spill into.
                ((1, 1), value(Value::Number(1.0))),
                ((3, 2), formula("E1*2")),
                (
                    (3, 3),
                    data_table("", Some(area(3, 3, 3, 4)), false, false, Some("$A$1"), None),
                ),
                (
                    (3, 4),
                    data_table("", None, false, false, Some("$A$1"), None),
                ),
                ((5, 1), formula("SEQUENCE(3)")),
            ],
        )]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let mut sheets = ev.evaluate_all();
        // The model is full, and the array the table's formula reads is the one the pass kept.
        ev.model_cells =
            u64::try_from(vocabulary().engine.formula_model_cells_max).unwrap_or(u64::MAX);
        apply_data_tables(&book, &mut ev, &mut sheets);
        for row in 3..=4 {
            let cell = sheets[0].get(&(3, row)).expect("the body cell");
            assert_eq!(cell.uncomputed, None, "row {row}");
            assert!(cell.value.is_some(), "row {row}");
        }
    }

    /// A data table's body is charged on its own, never by giving back the cells its anchor's value
    /// holds: a crafted corner that answers an array keeps that array counted while the body is
    /// added, so the model cannot hold cells the counter does not know about.
    #[test]
    fn a_data_tables_body_charge_does_not_release_the_corners_array() {
        use super::apply_data_tables;

        let book = book(vec![sheet(
            "Sheet1",
            &[
                // The two cells the table's formula reads.
                ((3, 1), value(Value::Number(2.0))),
                ((4, 1), value(Value::Number(3.0))),
                // A crafted corner: the table's own cell states a formula that answers a whole array.
                (
                    (1, 1),
                    data_table(
                        "SEQUENCE(1000,1000)",
                        Some(area(1, 1, 2, 3)),
                        true,
                        false,
                        Some("$C$1"),
                        Some("$D$1"),
                    ),
                ),
                ((2, 1), value(Value::Number(10.0))),
                ((1, 2), value(Value::Number(20.0))),
                // One follower the file states and one it does not, so the body adds a cell.
                (
                    (2, 2),
                    data_table("", None, true, false, Some("$C$1"), Some("$D$1")),
                ),
            ],
        )]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let mut sheets = ev.evaluate_all();
        let held = ev.model_cells;
        assert!(
            held >= 1_000_000,
            "the corner's array is the model's: {held}"
        );
        apply_data_tables(&book, &mut ev, &mut sheets);
        assert_eq!(ev.model_cells, held + 1, "the body adds its one cell");
    }

    /// A stack of blocks is held to the array bound by the cells it would hold, not by its longest
    /// side: a million blocks of a wide array is refused before the second block is built.
    #[test]
    fn a_stack_of_wide_blocks_is_held_to_the_array_bound() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("INDEX(SEQUENCE(40,40),SEQUENCE(1024)*0)"))],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Array));
    }

    #[test]
    fn a_name_the_workbook_does_not_define_is_the_name_error() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("NOTANAME+1"))])]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.value, Some(Value::Error(Error::Name)));
        assert_eq!(cell.uncomputed, None);
    }

    /// A name may be written in any script: a defined name `Résumé` is the name `RÉSUMÉ`, and a
    /// table's column is matched the same way, as a workbook's sheet names are.
    #[test]
    fn a_name_is_matched_without_case_in_any_script() {
        let mut book = table_book(&[(1, "SUM(RÉSUMÉ)"), (2, "SUM(Table1[VALUE])")]);
        book.names = vec![DefinedName {
            name: "Résumé".to_owned(),
            scope: None,
            text: "Table1[Value]".to_owned(),
        }];
        let computed = computed(&book);
        let answer = |row| {
            computed.sheets[0]
                .cell(4, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(answer(1), Some(Value::Number(60.0)));
        assert_eq!(answer(2), Some(Value::Number(60.0)));
    }

    /// A workbook of one sheet whose `Table1` stands over `A1:B4` — a header row over three data
    /// rows — and whose `D` column holds the formulas the caller states.
    fn table_book(formulas: &[(u32, &str)]) -> Book {
        let mut cells = vec![
            ((1, 1), value(Value::Number(100.0))),
            ((2, 1), value(Value::Text("Value".to_owned()))),
            ((1, 2), value(Value::Number(1.0))),
            ((2, 2), value(Value::Number(10.0))),
            ((1, 3), value(Value::Number(2.0))),
            ((2, 3), value(Value::Number(20.0))),
            ((1, 4), value(Value::Number(3.0))),
            ((2, 4), value(Value::Number(30.0))),
        ];
        for (row, text) in formulas {
            cells.push(((4, *row), formula(text)));
        }
        let mut book = book(vec![sheet("Sheet1", &cells)]);
        book.tables = vec![Table {
            name: "Table1".to_owned(),
            sheet: 0,
            area: area(1, 1, 2, 4),
            columns: vec!["Name".to_owned(), "Value".to_owned()],
            totals: None,
        }];
        book
    }

    #[test]
    fn a_bare_table_name_is_the_tables_data_body() {
        let book = table_book(&[
            (1, "SUM(Table1)"),
            (2, "SUM(Table1[#Data])"),
            (3, "ROWS(Table1)"),
            (4, "SUM(Table1[#All])"),
            (5, "COUNT(Table1[#Data])"),
        ]);
        let computed = computed(&book);
        let answer = |row| {
            computed.sheets[0]
                .cell(4, row)
                .and_then(|cell| cell.value.clone())
        };
        // The data body is every column of the three rows under the headers: 1 + 2 + 3 + 10 + 20
        // + 30.
        assert_eq!(answer(1), Some(Value::Number(66.0)));
        assert_eq!(answer(2), Some(Value::Number(66.0)));
        assert_eq!(answer(3), Some(Value::Number(3.0)));
        // `#All` covers the header row as well, whose numeric cell is summed and whose text cell
        // `SUM` ignores.
        assert_eq!(answer(4), Some(Value::Number(166.0)));
        assert_eq!(answer(5), Some(Value::Number(6.0)));
    }

    #[test]
    fn a_function_the_format_defines_and_the_engine_does_not_is_named() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("CONVERT(1,\"in\",\"cm\")"))],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(
            cell.uncomputed,
            Some(Uncomputed::Function("CONVERT".to_owned()))
        );
        assert_eq!(cell.value, None);
    }

    #[test]
    fn a_cell_starved_by_the_whole_calls_work_is_the_budget_reason() {
        let book = Book::default();
        let input = FormulaInput::default();
        let engine = &vocabulary().engine;
        // The cell's own work is inside its own bound and the call's is spent: the cell was starved
        // by the work every other formula did, which is the budget reason rather than its own.
        let mut ev = Evaluator::new(&book, &input, 0);
        ev.total_work = engine.formula_total_work_max;
        assert_eq!(ev.charge(1), Err(Uncomputed::Budget));
        // A cell past its own bound is past its own work, whatever the call has spent.
        let mut ev = Evaluator::new(&book, &input, 0);
        ev.work = engine.formula_work_max;
        assert_eq!(ev.charge(1), Err(Uncomputed::Work));
    }

    #[test]
    fn a_workbook_with_a_macro_project_answers_an_unknown_name_as_a_macro() {
        let mut book = book(vec![sheet("Sheet1", &[((1, 1), formula("MYMACRO(1)"))])]);
        book.has_macros = true;
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the cell");
        assert_eq!(cell.uncomputed, Some(Uncomputed::Vba));
    }

    #[test]
    fn a_sheet_scoped_name_shadows_the_workbooks_own() {
        let mut book = book(vec![
            sheet("First", &[((1, 1), formula("Tax"))]),
            sheet("Second", &[((1, 1), formula("Tax"))]),
        ]);
        book.names = vec![
            DefinedName {
                name: "Tax".to_owned(),
                scope: None,
                text: "1".to_owned(),
            },
            DefinedName {
                name: "Tax".to_owned(),
                scope: Some(0),
                text: "2".to_owned(),
            },
        ];
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(2.0))
        );
        assert_eq!(
            computed.sheets[1]
                .cell(1, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(1.0))
        );
    }

    #[test]
    fn a_reference_to_a_macro_sheet_is_the_macro_reason() {
        let mut macro_sheet = sheet("Macro1", &[((1, 1), formula("1+1"))]);
        macro_sheet.macro_sheet = true;
        let book = book(vec![
            sheet("Sheet1", &[((1, 1), formula("Macro1!A1"))]),
            macro_sheet,
        ]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Xlm)
        );
        assert_eq!(
            computed.sheets[1]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Xlm)
        );
    }

    #[test]
    fn a_volatile_function_with_no_moment_is_uncomputed() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("TODAY()"))])]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Volatile)
        );
    }

    /// The value the formula in `C1` answers over a small sheet: `A1` is two, `A2` five, `B1` text
    /// and `B2` true.
    fn answer(text: &str) -> Option<Value> {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(2.0))),
                ((1, 2), value(Value::Number(5.0))),
                ((2, 1), value(Value::Text("text".to_owned()))),
                ((2, 2), value(Value::Bool(true))),
                ((3, 1), formula(text)),
            ],
        )]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(3, 1)?;
        assert_eq!(cell.uncomputed, None, "{text} is uncomputed");
        match cell.value.clone() {
            // A one-cell array is the value the cell holds.
            Some(Value::Array(array)) if array.cells.len() == 1 => array.cells.first().cloned(),
            value => value,
        }
    }

    /// The number `text` answers, which the test expects to be one.
    fn number(text: &str) -> f64 {
        match answer(text) {
            Some(Value::Number(number)) => number,
            other => panic!("{text} answers {other:?}"),
        }
    }

    #[test]
    fn the_stage_one_functions_answer_their_ordinary_cases() {
        assert_eq!(number("SUM(A1:A2)"), 7.0);
        assert_eq!(number("AVERAGE(A1:A2)"), 3.5);
        assert_eq!(number("MIN(A1:A2)"), 2.0);
        assert_eq!(number("MAX(A1:A2)"), 5.0);
        assert_eq!(number("COUNT(A1:A2)"), 2.0);
        assert_eq!(number("COUNTA(A1:B2)"), 4.0);
        assert_eq!(number("ROUND(11.5,0)"), 12.0);
        assert_eq!(number("INT(7.9)"), 7.0);
        assert_eq!(number("MOD(7,2)"), 1.0);
        assert_eq!(number("POWER(11,2)"), 121.0);
        assert_eq!(number("SQRT(121)"), 11.0);
        assert_eq!(number("LEN(\"abcdefg\")"), 7.0);
        assert_eq!(number("VALUE(\"12\")"), 12.0);
        assert_eq!(number("ROW(A2)"), 2.0);
        assert_eq!(number("COLUMN(A2)"), 1.0);
        assert_eq!(number("ROWS(A1:A2)"), 2.0);
        assert_eq!(number("COLUMNS(A1:B1)"), 2.0);
        assert_eq!(number("INDEX(A1:A2,2)"), 5.0);
        assert_eq!(number("MATCH(5,A1:A2,0)"), 2.0);
        assert_eq!(number("CHOOSE(2,11,12)"), 12.0);
        assert_eq!(number("SUMIF(A1:A2,\">2\")"), 5.0);
        assert_eq!(number("COUNTIF(A1:A2,\">2\")"), 1.0);
        assert_eq!(number("SUMPRODUCT(A1:A2,A1:A2)"), 29.0);
        assert_eq!(number("DATE(2024,1,1)"), 45292.0);
        assert_eq!(number("YEAR(45292)"), 2024.0);
        assert_eq!(number("CODE(\"A\")"), 65.0);
        assert_eq!(number("OFFSET(A1,1,0)"), 5.0);
        assert_eq!(number("INDIRECT(\"A2\")"), 5.0);
        assert_eq!(number("LOOKUP(5,A1:A2)"), 5.0);
        assert_eq!(number("XMATCH(5,A1:A2)"), 2.0);
        assert_eq!(number("ERROR.TYPE(1/0)"), 2.0);
        assert_eq!(number("TYPE(A1)"), 1.0);
        assert_eq!(number("N(TRUE)"), 1.0);
        assert_eq!(
            answer("IF(A1>1,\"big\",\"small\")"),
            Some(Value::Text("big".to_owned()))
        );
        assert_eq!(answer("IFERROR(1/0,7)"), Some(Value::Number(7.0)));
        assert_eq!(answer("AND(TRUE,TRUE)"), Some(Value::Bool(true)));
        assert_eq!(answer("OR(FALSE,TRUE)"), Some(Value::Bool(true)));
        assert_eq!(answer("NOT(FALSE)"), Some(Value::Bool(true)));
        assert_eq!(answer("ISBLANK(A1)"), Some(Value::Bool(false)));
        assert_eq!(answer("ISNUMBER(A1)"), Some(Value::Bool(true)));
        assert_eq!(answer("ISTEXT(B1)"), Some(Value::Bool(true)));
        assert_eq!(answer("ISEVEN(12)"), Some(Value::Bool(true)));
        assert_eq!(answer("EXACT(\"a\",\"A\")"), Some(Value::Bool(false)));
        assert_eq!(answer("VLOOKUP(5,A1:B2,2,FALSE)"), Some(Value::Bool(true)));
        assert_eq!(answer("XLOOKUP(5,A1:A2,A1:A2)"), Some(Value::Number(5.0)));
        assert_eq!(
            answer("LEFT(\"abcdefg\",2)"),
            Some(Value::Text("ab".to_owned()))
        );
        assert_eq!(answer("UPPER(\"ab\")"), Some(Value::Text("AB".to_owned())));
        assert_eq!(
            answer("TRIM(\"  a  b  \")"),
            Some(Value::Text("a b".to_owned()))
        );
        assert_eq!(
            answer("CONCAT(\"a\",\"b\")"),
            Some(Value::Text("ab".to_owned()))
        );
        assert_eq!(
            answer("TEXT(12.5,\"0.00\")"),
            Some(Value::Text("12.50".to_owned()))
        );
        assert_eq!(
            answer("TEXTJOIN(\"-\",TRUE,\"a\",\"b\")"),
            Some(Value::Text("a-b".to_owned()))
        );
        assert_eq!(
            answer("SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)"),
            Some(Value::Text("a-b+c".to_owned()))
        );
        assert_eq!(answer("ADDRESS(2,3)"), Some(Value::Text("$C$2".to_owned())));
        assert_eq!(answer("CHAR(65)"), Some(Value::Text("A".to_owned())));
        assert_eq!(answer("LET(x,2,x*5)"), Some(Value::Number(10.0)));
        assert_eq!(answer("IFS(A1>7,11,A1>1,12)"), Some(Value::Number(12.0)));
        assert_eq!(answer("SWITCH(A1,2,11,12)"), Some(Value::Number(11.0)));
    }

    #[test]
    fn a_package_is_read_and_computed_in_one_call() {
        let parts: Vec<(&str, &str)> = vec![
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>2</v></c></row><row r="2"><c r="A2"><v>5</v></c></row><row r="3"><c r="A3"><f>SUM(A1:A2)</f><v>0</v></c></row></sheetData></worksheet>"#,
            ),
        ];
        let mut package = Parts(parts);
        let computed = super::compute(&mut package, &FormulaInput::default());
        let sheet = computed.sheet("data").expect("the sheet, matched by name");
        let cell = sheet.cell(1, 3).expect("the formula cell");
        assert_eq!(cell.formula.as_deref(), Some("SUM(A1:A2)"));
        assert_eq!(cell.value, Some(Value::Number(7.0)));
        // The file's own cached value is kept beside what the engine made of it.
        assert_eq!(cell.stated, Some(Value::Number(0.0)));
        assert_eq!(computed.uncomputed, 0);
    }

    /// A package of the parts a test states.
    struct Parts(Vec<(&'static str, &'static str)>);

    impl super::Package for Parts {
        fn part(&mut self, name: &str) -> Option<Vec<u8>> {
            self.0
                .iter()
                .find(|(part, _)| *part == name)
                .map(|(_, xml)| xml.as_bytes().to_vec())
        }

        fn names(&mut self) -> Vec<String> {
            self.0.iter().map(|(name, _)| (*name).to_owned()).collect()
        }
    }

    #[test]
    fn a_random_number_is_derived_from_the_workbook_when_no_seed_is_stated() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("RAND()"))])]);
        let computed = computed(&book);
        assert!(computed.seed_derived.is_some());
        // One workbook always answers the same way.
        assert_eq!(computed, self::computed(&book));
    }

    /// A cell holding a what-if data table's formula.
    fn data_table(
        text: &str,
        area: Option<crate::formula::ast::Area>,
        two_d: bool,
        row_input: bool,
        r1: Option<&str>,
        r2: Option<&str>,
    ) -> Cell {
        Cell {
            stated: None,
            formula: Some(FormulaCell {
                text: text.to_owned(),
                shared: None,
                array: None,
                dynamic: false,
                data_table: area.map(|area| crate::formula::book::DataTable {
                    area,
                    two_d,
                    row_input,
                    r1: r1.map(str::to_owned),
                    r2: r2.map(str::to_owned),
                }),
                table: true,
            }),
        }
    }

    /// The area a rectangle states.
    fn area(
        first_column: u32,
        first_row: u32,
        last_column: u32,
        last_row: u32,
    ) -> crate::formula::ast::Area {
        use crate::formula::ast::{Area, CellRef};
        let cell = |column, row| CellRef {
            column: Some(column),
            row: Some(row),
            column_absolute: false,
            row_absolute: false,
        };
        Area {
            first: cell(first_column, first_row),
            last: cell(last_column, last_row),
        }
    }

    #[test]
    fn a_one_variable_data_table_substitutes_the_input_values_it_states() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                // The input cell and the formula the table varies.
                ((1, 1), value(Value::Number(1.0))),
                ((2, 1), formula("A1*2")),
                // The input values down the column left of the results.
                ((1, 2), value(Value::Number(2.0))),
                ((1, 3), value(Value::Number(3.0))),
                // The results: the first states the table's area and input cell.
                (
                    (2, 2),
                    data_table("", Some(area(2, 2, 2, 3)), false, false, Some("$A$1"), None),
                ),
                // A follower the file writes without its own area.
                (
                    (2, 3),
                    data_table("", None, false, false, Some("$A$1"), None),
                ),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(value_at(&computed, 0, 2, 2), Some(Value::Number(4.0)));
        assert_eq!(value_at(&computed, 0, 2, 3), Some(Value::Number(6.0)));
        let follower = computed.sheets[0].cell(2, 3).expect("the follower");
        assert!(follower.spill);
    }

    #[test]
    fn a_two_variable_data_table_substitutes_both_input_cells() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                // The two cells the formula reads.
                ((3, 1), value(Value::Number(2.0))),
                ((4, 1), value(Value::Number(3.0))),
                // The table: the formula in the top-left corner, a row header across the top and a
                // column header down the left.
                (
                    (1, 1),
                    data_table(
                        "C1+D1",
                        Some(area(1, 1, 2, 2)),
                        true,
                        false,
                        Some("$C$1"),
                        Some("$D$1"),
                    ),
                ),
                ((2, 1), value(Value::Number(10.0))),
                ((1, 2), value(Value::Number(20.0))),
                (
                    (2, 2),
                    data_table("", None, true, false, Some("$C$1"), Some("$D$1")),
                ),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(2, 2)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(30.0))
        );
        // The formula cell is the table's own corner and is computed as a formula.
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(5.0))
        );
    }

    #[test]
    fn a_one_variable_data_table_across_a_row_substitutes_its_input_values() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                // The input cell and the formula the table varies, to the left of the results.
                ((1, 1), value(Value::Number(1.0))),
                ((1, 2), formula("A1*2")),
                // The input values across the row above the results.
                ((2, 1), value(Value::Number(2.0))),
                ((3, 1), value(Value::Number(3.0))),
                (
                    (2, 2),
                    data_table("", Some(area(2, 2, 3, 2)), false, true, Some("$A$1"), None),
                ),
                (
                    (3, 2),
                    data_table("", None, false, true, Some("$A$1"), None),
                ),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(value_at(&computed, 0, 2, 2), Some(Value::Number(4.0)));
        assert_eq!(value_at(&computed, 0, 3, 2), Some(Value::Number(6.0)));
    }

    #[test]
    fn a_data_table_without_a_formula_is_named_rather_than_guessed() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                (
                    (2, 2),
                    data_table("", Some(area(2, 2, 2, 3)), false, false, Some("$A$1"), None),
                ),
                (
                    (2, 3),
                    data_table("", None, false, false, Some("$A$1"), None),
                ),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(2, 2)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Structured)
        );
        assert_eq!(
            computed.sheets[0]
                .cell(2, 3)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Structured)
        );
    }

    /// A table refused at its rectangle names the cells the file states in its body, not just its
    /// anchor: a cached body value is printed with the reason it was not computed.
    #[test]
    fn a_data_table_refused_at_its_rectangle_names_the_body_cells_the_file_states() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                // A table whose rectangle is past the array bound, with a cached body value in it.
                (
                    (2, 2),
                    data_table(
                        "",
                        Some(area(2, 2, 3, 600_000)),
                        false,
                        false,
                        Some("$A$1"),
                        None,
                    ),
                ),
                ((2, 3), value(Value::Number(5.0))),
            ],
        )]);
        let computed = computed(&book);
        for (column, row) in [(2, 2), (2, 3)] {
            assert_eq!(
                computed.sheets[0]
                    .cell(column, row)
                    .and_then(|cell| cell.uncomputed.clone()),
                Some(Uncomputed::Array),
                "({column}, {row})"
            );
        }
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            None
        );
    }

    /// A data table's body is walked before it is filled, and the walk is charged: a table covering a
    /// million cells is named at its anchor with the bound's reason rather than walked. This sheet
    /// states no body cell, so the anchor is the only cell there is to name.
    #[test]
    fn a_data_table_whose_body_is_past_the_work_bound_is_named_rather_than_walked() {
        use super::apply_data_tables;

        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                ((3, 1), formula("A1*2")),
                (
                    (3, 2),
                    data_table(
                        "",
                        Some(area(3, 2, 3, 1_000_000)),
                        false,
                        false,
                        Some("$A$1"),
                        None,
                    ),
                ),
            ],
        )]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let mut sheets = ev.evaluate_all();
        // The call is ten steps short of its own bound, so the body's walk cannot be paid for.
        ev.total_work = vocabulary()
            .engine
            .formula_total_work_max
            .saturating_sub(10);
        let before = ev.total_work;
        apply_data_tables(&book, &mut ev, &mut sheets);
        // The body's own area is charged before a cell of it is built, then the scan that names the
        // cells it covers: a table covering a million cells is named rather than walked. The sheet
        // states three cells, and the scan costs one step each.
        assert_eq!(ev.total_work, before + 999_999 + 3);
        let cell = sheets[0].get(&(3, 2)).expect("the table's anchor");
        assert_eq!(cell.uncomputed, Some(Uncomputed::Budget));
        assert!(cell.value.is_none());
    }

    /// The body cells a file declares and does not state are cells the model gains, held to the model
    /// bound before one of them is built: a table declaring a million cells and stating none of them
    /// is named at its anchor, and not one body cell is added.
    #[test]
    fn a_data_table_whose_body_the_file_does_not_state_is_held_to_the_model_bound() {
        use super::apply_data_tables;

        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                ((3, 1), formula("A1*2")),
                (
                    (3, 2),
                    data_table(
                        "",
                        Some(area(3, 2, 3, 1_000_000)),
                        false,
                        false,
                        Some("$A$1"),
                        None,
                    ),
                ),
            ],
        )]);
        let input = FormulaInput::default();
        let mut ev = Evaluator::new(&book, &input, 0);
        let mut sheets = ev.evaluate_all();
        // The model is one cell short of its bound, and the body is a million cells the file states
        // none of.
        ev.model_cells =
            u64::try_from(vocabulary().engine.formula_model_cells_max).map_or(0, |max| max - 1);
        apply_data_tables(&book, &mut ev, &mut sheets);
        let cell = sheets[0].get(&(3, 2)).expect("the table's anchor");
        assert_eq!(cell.uncomputed, Some(Uncomputed::Model));
        assert!(cell.value.is_none());
        // Not one body cell was built.
        assert_eq!(sheets[0].len(), 3);
    }

    /// A legacy array formula covering `area`: the rectangle it was entered over, with no cell
    /// metadata marking it as a dynamic one.
    fn array_formula(text: &str, area: crate::formula::ast::Area) -> Cell {
        let mut cell = formula(text);
        if let Some(formula) = &mut cell.formula {
            formula.array = Some(area);
        }
        cell
    }

    /// A dynamic array formula covering `area`: the cell metadata record marks the kind, so its
    /// `ref` states only where the result last stood.
    fn dynamic_array_formula(text: &str, area: crate::formula::ast::Area) -> Cell {
        let mut cell = array_formula(text, area);
        if let Some(formula) = &mut cell.formula {
            formula.dynamic = true;
        }
        cell
    }

    /// A data table's cell that states the table's area and a cached value.
    fn stated_data_table(area: crate::formula::ast::Area, stated: f64) -> Cell {
        let mut cell = data_table("", Some(area), false, false, Some("$A$1"), None);
        cell.stated = Some(Value::Number(stated));
        cell
    }

    #[test]
    fn a_function_lifts_over_the_array_its_argument_makes() {
        // Each formula gets its own sheet, so a spilled result has the room it needs.
        let lifted = |text: &str| {
            let book = book(vec![sheet(
                "Sheet1",
                &[
                    ((1, 1), value(Value::Number(1.0))),
                    ((1, 2), value(Value::Number(2.0))),
                    ((1, 3), value(Value::Number(3.0))),
                    ((3, 1), formula(text)),
                ],
            )]);
            computed(&book).sheets[0]
                .cell(3, 1)
                .and_then(|cell| cell.value.clone())
                .map(|value| value.scalar().clone())
        };
        let number = |text: &str| match lifted(text) {
            Some(Value::Number(number)) => number,
            other => panic!("{text}: {other:?}"),
        };
        // `ABS(A1:A3-2)` is the array 1, 0, 1; the cell shows its top-left element.
        assert!(crate::number::same(number("ABS(A1:A3-2)"), 1.0));
        assert!(crate::number::same(number("SUM(IF(A1:A3>1,1,0))"), 2.0));
        assert!(crate::number::same(number("MAX(IF(A1:A3>1,A1:A3))"), 3.0));
        assert!(crate::number::same(number("ROUND(A1:A3/3,2)"), 0.33));
        assert!(crate::number::same(number("IFERROR(A1:A3/0,1)"), 1.0));
        // A logical inside an array is coerced; the same logical inside a reference is not.
        assert!(crate::number::same(number("SUM({TRUE,FALSE,TRUE})"), 2.0));
        assert!(crate::number::same(number("SUM(A1:A3>1)"), 2.0));
        assert!(crate::number::same(
            number("LOOKUP(2,{1,2,3},{10,20,30})"),
            20.0
        ));
        assert!(crate::number::same(number("LOOKUP(2,{1,2,3})"), 2.0));
        // Excel rounds the decimal a person sees, not the double's binary product.
        assert!(crate::number::same(number("ROUND(1.005,2)"), 1.01));
        assert!(crate::number::same(number("MROUND(1.005,0.01)"), 1.01));
    }

    #[test]
    fn an_aggregate_that_overflows_answers_num_rather_than_an_infinity() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0e308))),
                ((1, 2), value(Value::Number(1.0e308))),
                ((2, 1), formula("SUM(A1:A2)")),
                ((2, 2), formula("A1*10")),
            ],
        )]);
        let computed = computed(&book);
        for column in [1, 2] {
            assert_eq!(
                computed.sheets[0]
                    .cell(2, column)
                    .and_then(|cell| cell.value.clone()),
                Some(Value::Error(Error::Num)),
                "cell {column}"
            );
        }
    }

    #[test]
    fn a_formula_that_reads_a_spilled_target_reads_the_spilled_value() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("SEQUENCE(3)")),
                ((2, 1), formula("SUM(A1:A3)")),
                ((3, 1), formula("A2+0")),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(value_at(&computed, 0, 2, 1), Some(Value::Number(6.0)));
        assert_eq!(value_at(&computed, 0, 3, 1), Some(Value::Number(2.0)));
    }

    #[test]
    fn an_array_whose_rectangle_states_only_values_is_not_blocked() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{1;2;3}", area(1, 1, 1, 3))),
                ((1, 2), value(Value::Number(9.0))),
                ((1, 3), value(Value::Number(9.0))),
            ],
        )]);
        let computed = computed(&book);
        let cell = |row| computed.sheets[0].cell(1, row).expect("the target");
        assert_eq!(cell(2).value, Some(Value::Number(2.0)));
        assert_eq!(cell(3).value, Some(Value::Number(3.0)));
        // The file's own cache is kept beside the value the engine computed.
        assert_eq!(cell(2).stated, Some(Value::Number(9.0)));
    }

    /// A dynamic array fills the cells its result reaches, never the wider range its `ref` states:
    /// the range a reading names is the range the engine filled, the file's own claim is recorded
    /// beside it, and a cell the claim covers beyond the result keeps what the file states there.
    #[test]
    fn a_dynamic_array_fills_its_own_shape_not_a_wider_declared_range() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), dynamic_array_formula("{1;2}", area(1, 1, 1, 5))),
                ((1, 2), value(Value::Number(9.0))),
                ((1, 3), value(Value::Number(7.0))),
                ((1, 5), value(Value::Number(8.0))),
            ],
        )]);
        let computed = computed(&book);
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.filled, Some((1, 1, 1, 2)));
        assert_eq!(spill.range().as_deref(), Some("A1:A2"));
        assert_eq!(spill.declared().as_deref(), Some("A1:A5"));
        assert_eq!(
            computed.sheets[0]
                .cell(1, 2)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(2.0))
        );
        // The cells the declared range covers and the array does not keep the file's own values.
        for (row, stated) in [(3, 7.0), (5, 8.0)] {
            let cell = computed.sheets[0].cell(1, row).expect("the surplus cell");
            assert_eq!(cell.value, None, "row {row}");
            assert_eq!(cell.stated, Some(Value::Number(stated)), "row {row}");
        }
    }

    /// A dynamic result that fills one cell still records the rectangle the file declares for it: a
    /// reading names the file's claim on cells the engine did not compute, and a writer holds the
    /// `ref` to the one cell the result fills.
    #[test]
    fn a_single_cell_array_names_the_wider_rectangle_the_file_declares() {
        let book = book(vec![sheet(
            "Sheet1",
            &[(
                (1, 1),
                dynamic_array_formula("SUM(B1:B2)", area(1, 1, 1, 3)),
            )],
        )]);
        let computed = computed(&book);
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.filled, Some((1, 1, 1, 1)));
        assert_eq!(spill.range().as_deref(), Some("A1"));
        assert_eq!(spill.declared().as_deref(), Some("A1:A3"));
    }

    /// A legacy array formula owns the rectangle it was entered over: the anchor computes, the cells
    /// of the rectangle that state only a value hold the array's cells, and none of them is a formula
    /// the engine cannot read or a cell in the array's way.
    #[test]
    fn a_legacy_arrays_rectangle_holds_the_anchors_cells() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{1;2;3}", area(1, 1, 1, 3))),
                ((1, 2), value(Value::Number(9.0))),
                ((1, 3), value(Value::Number(9.0))),
            ],
        )]);
        let computed = computed(&book);
        let cell = |row| computed.sheets[0].cell(1, row);
        for (row, want) in [(2, 2.0), (3, 3.0)] {
            let cell = cell(row).expect("a cell of the rectangle");
            assert_eq!(cell.value, Some(Value::Number(want)), "row {row}");
            assert_eq!(cell.uncomputed, None, "row {row}");
            assert_eq!(cell.formula, None, "row {row}");
        }
        // The rectangle is the array's own range, so the file declares nothing the engine did not
        // fill.
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.range().as_deref(), Some("A1:A3"));
        assert_eq!(spill.declared(), None);
    }

    /// A legacy array formula's result of one value repeats across the whole rectangle it was
    /// entered over — a number, a one-cell array, a text and an error each fill it — the anchor's own
    /// cell included, and the rectangle is the range the result fills.
    #[test]
    fn a_legacy_arrays_one_answer_repeats_across_its_rectangle() {
        let one_cell_array = |text: &str| {
            let book = book(vec![sheet(
                "Sheet1",
                &[
                    ((1, 1), value(Value::Number(1.0))),
                    ((1, 2), value(Value::Number(2.0))),
                    ((2, 1), array_formula(text, area(2, 1, 2, 3))),
                    ((2, 2), value(Value::Number(0.0))),
                    ((2, 3), value(Value::Number(0.0))),
                ],
            )]);
            computed(&book)
        };
        for (text, want) in [
            ("SUM(A1:A2)", Value::Number(3.0)),
            ("{3}", Value::Number(3.0)),
            ("A1&\"x\"", Value::Text("1x".to_owned())),
            ("1/0", Value::Error(Error::Div0)),
        ] {
            let computed = one_cell_array(text);
            let anchor = computed.sheets[0].cell(2, 1).expect("the anchor");
            assert_eq!(anchor.formula.as_deref(), Some(text), "{text}");
            for row in 1..=3 {
                let cell = computed.sheets[0]
                    .cell(2, row)
                    .expect("a cell of the range");
                let value = cell.value.as_ref().map(Value::scalar).cloned();
                assert_eq!(value, Some(want.clone()), "{text}, row {row}");
                assert_eq!(cell.uncomputed, None, "{text}, row {row}");
            }
            let spill = computed.sheets[0].spills[0];
            assert_eq!(spill.range().as_deref(), Some("B1:B3"), "{text}");
            assert_eq!(spill.declared(), None, "{text}");
        }
        // A rectangle that starts before the cell that states the formula: the anchor is one of the
        // cells the one answer repeats across, so its own cell shows it too, and a formula reading it
        // is answered the same value.
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(0.0))),
                ((2, 1), value(Value::Number(0.0))),
                ((1, 2), value(Value::Number(0.0))),
                ((2, 2), array_formula("{6}", area(1, 1, 2, 2))),
                ((4, 1), formula("B2")),
                ((4, 2), formula("SUM(A1:B2)")),
            ],
        )]);
        let computed = computed(&book);
        for (column, row) in [(1, 1), (2, 1), (1, 2)] {
            assert_eq!(
                value_at(&computed, 0, column, row),
                Some(Value::Number(6.0)),
                "{column}, {row}"
            );
        }
        assert_eq!(value_at(&computed, 0, 4, 1), Some(Value::Number(6.0)));
        assert_eq!(value_at(&computed, 0, 4, 2), Some(Value::Number(24.0)));
        assert_eq!(
            computed.sheets[0].spills[0].range().as_deref(),
            Some("A1:B2")
        );
    }

    /// A legacy array whose result is a multi-cell array fills the rectangle it owns, and the cells
    /// the result does not reach carry `#N/A`: a real error cell, which a formula reading it answers,
    /// rather than the value the file states there.
    #[test]
    fn a_legacy_arrays_surplus_is_na() {
        let mut surplus = value(Value::Number(0.0));
        surplus.stated = Some(Value::Number(0.0));
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{7;8}", area(1, 1, 1, 3))),
                ((1, 2), value(Value::Number(0.0))),
                ((1, 3), surplus),
            ],
        )]);
        let computed = computed(&book);
        // The rectangle the array owns is the range it fills.
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.range().as_deref(), Some("A1:A3"));
        assert_eq!(spill.declared(), None);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 2)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(8.0))
        );
        let cell = computed.sheets[0].cell(1, 3).expect("the surplus cell");
        assert_eq!(cell.value, Some(Value::Error(Error::Na)));
        // The value the file states there is kept beside the computed error, and named as the file's.
        assert_eq!(cell.stated, Some(Value::Number(0.0)));
    }

    /// A legacy array whose result is larger than the rectangle it was entered over is truncated to
    /// it, as Excel truncates it.
    #[test]
    fn a_legacy_arrays_result_is_truncated_to_its_rectangle() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{1;2;3}", area(1, 1, 1, 2))),
                ((1, 2), value(Value::Number(0.0))),
            ],
        )]);
        let computed = computed(&book);
        let spill = computed.sheets[0].spills[0];
        assert_eq!(spill.range().as_deref(), Some("A1:A2"));
        assert_eq!(spill.declared(), None);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 2)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(2.0))
        );
    }

    /// A formula reading a cell the result does not reach answers the `#N/A` the engine put there,
    /// which is what Excel answers.
    #[test]
    fn a_formula_reading_a_surplus_cell_reads_na() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{7;8}", area(1, 1, 1, 3))),
                ((1, 2), value(Value::Number(0.0))),
                ((1, 3), value(Value::Number(0.0))),
                ((2, 1), formula("A3+1")),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(2, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Error(Error::Na))
        );
    }

    /// A legacy array's rectangle is the one the file's `ref` states, not the anchor: a file that
    /// states its formula on a cell inside the rectangle fills the rectangle's own cells in reading
    /// order, the range the result filled is the file's declaration, so a writer has no reason to
    /// move it — and a formula that reads one of the cells is answered the element at that cell's own
    /// position, never the array's top-left. A `ref` may state its corners either way round.
    #[test]
    fn a_legacy_arrays_rectangle_is_the_one_the_file_states() {
        let rectangle = |stated| {
            book(vec![sheet(
                "Sheet1",
                &[
                    ((1, 1), value(Value::Number(0.0))),
                    ((2, 1), value(Value::Number(0.0))),
                    ((1, 2), value(Value::Number(0.0))),
                    ((2, 2), array_formula("{1,2;3,4}", stated)),
                    // A formula reading the anchor, the rectangle and the anchor's own `#`.
                    ((4, 1), formula("B2")),
                    ((4, 2), formula("SUM(A1:B2)")),
                    ((4, 3), formula("SUM(B2#)")),
                ],
            )])
        };
        for stated in [area(1, 1, 2, 2), area(2, 2, 1, 1)] {
            let computed = computed(&rectangle(stated));
            assert_eq!(value_at(&computed, 0, 1, 1), Some(Value::Number(1.0)));
            assert_eq!(value_at(&computed, 0, 2, 1), Some(Value::Number(2.0)));
            assert_eq!(value_at(&computed, 0, 1, 2), Some(Value::Number(3.0)));
            // The anchor holds the array itself, as an array formula's anchor always does.
            assert!(matches!(
                value_at(&computed, 0, 2, 2),
                Some(Value::Array(_))
            ));
            assert_eq!(value_at(&computed, 0, 4, 1), Some(Value::Number(4.0)));
            assert_eq!(value_at(&computed, 0, 4, 2), Some(Value::Number(10.0)));
            assert_eq!(value_at(&computed, 0, 4, 3), Some(Value::Number(10.0)));
            let spill = computed.sheets[0].spills[0];
            assert_eq!(spill.range().as_deref(), Some("A1:B2"));
            assert_eq!(spill.declared(), None);
        }
    }

    /// A dynamic array's `#` answers the cell the array stands on, never the wider range the file's
    /// stale `ref` still states: the cells the result did not reach hold the file's own values, which
    /// are not the array's.
    #[test]
    fn a_dynamic_arrays_operator_answers_its_own_cell_not_the_stale_declaration() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((2, 1), value(Value::Number(1.0))),
                ((2, 2), value(Value::Number(2.0))),
                (
                    (1, 1),
                    dynamic_array_formula("SUM(B1:B2)", area(1, 1, 1, 3)),
                ),
                ((1, 3), value(Value::Number(8.0))),
                ((3, 1), formula("SUM(A1#)")),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(3, 1)
                .and_then(|cell| cell.value.clone()),
            Some(Value::Number(3.0))
        );
    }

    /// An array a bound refuses is named and its declaration stands, exactly as an uncomputed or
    /// errored one: the model bound is reached before the rectangle is filled, and the cells the file
    /// states keep their values with the reason beside them.
    #[test]
    fn an_array_a_bound_refuses_names_the_reason_and_keeps_its_declaration() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), array_formula("{1;2;3}", area(1, 1, 1, 5))),
                ((1, 2), value(Value::Number(5.0))),
            ],
        )]);
        let input = FormulaInput::default();
        // The model is one cell short of its bound, and the placement would add two.
        let placed = placed(&book, &input, |ev| {
            ev.model_cells =
                u64::try_from(vocabulary().engine.formula_model_cells_max).map_or(0, |max| max - 1);
        });
        let anchor = placed.sheets[0].get(&(1, 1)).expect("the anchor");
        assert_eq!(anchor.value, None);
        assert_eq!(anchor.uncomputed, Some(Uncomputed::Model));
        let cell = placed.sheets[0]
            .get(&(1, 2))
            .expect("a cell of the rectangle");
        assert!(cell.spill);
        assert_eq!(cell.value, None);
        assert_eq!(cell.uncomputed, Some(Uncomputed::Model));
        assert_eq!(placed.spills[0].len(), 1);
        assert_eq!(placed.spills[0][0].filled, None);
        assert_eq!(placed.spills[0][0].declared, Some((1, 1, 1, 5)));
    }

    /// A rectangle the file declares past the array bound is named at the anchor and its declaration
    /// stands as the file states it: the placement builds no target list for a rectangle no result
    /// could fill.
    #[test]
    fn an_array_whose_rectangle_is_past_the_array_bound_is_named_rather_than_placed() {
        // Two whole columns of cells: twice the array bound, and a list no result could fill.
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), array_formula("{1;2}", area(1, 1, 2, 1_048_576)))],
        )]);
        let input = FormulaInput::default();
        let placed = placed(&book, &input, |_| {});
        let anchor = placed.sheets[0].get(&(1, 1)).expect("the anchor");
        assert_eq!(anchor.value, None);
        assert_eq!(anchor.uncomputed, Some(Uncomputed::Array));
        assert_eq!(placed.spills[0][0].filled, None);
        assert_eq!(placed.spills[0][0].declared, Some((1, 1, 2, 1_048_576)));
        // The cells a refusal marks are the ones the model holds, not the rectangle the file
        // states: the walk costs this workbook's one cell, not the two million of the `ref`.
        assert_eq!(placed.ev.work, 1);
    }

    /// A legacy array's declaration is charged as the walk it costs, not as the rectangle it states:
    /// a `ref` far wider than the sheet costs the cells the model holds, so a pass with almost no
    /// work left is not refused on the declaration's behalf, and no cell the file does not state is
    /// added.
    #[test]
    fn a_legacy_arrays_declaration_costs_the_model_rather_than_itself() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                (
                    (1, 1),
                    array_formula("CONVERT(1,2,3)", area(1, 1, 1, 100_000)),
                ),
                ((1, 2), value(Value::Number(5.0))),
            ],
        )]);
        let input = FormulaInput::default();
        // The call is ten steps short of its bound: a hundred-thousand-cell walk would be refused.
        let short = vocabulary()
            .engine
            .formula_total_work_max
            .saturating_sub(10);
        let placed = placed(&book, &input, |ev| ev.total_work = short);
        let anchor = placed.sheets[0].get(&(1, 1)).expect("the anchor");
        assert_eq!(
            anchor.uncomputed,
            Some(Uncomputed::Function("CONVERT".to_owned())),
            "the formula's own reason, never the work its declaration would cost"
        );
        // The walk is the smaller of the declaration and the model: the two cells the sheet holds,
        // not the hundred thousand the `ref` states.
        assert_eq!(placed.ev.work, 2);
        assert_eq!(placed.ev.total_work, short + 2);
        // The array filled nothing, so its declaration stands and the model gained no cell.
        assert_eq!(placed.spills[0].len(), 1);
        assert_eq!(placed.spills[0][0].filled, None);
        assert_eq!(placed.spills[0][0].declared, Some((1, 1, 1, 100_000)));
        assert_eq!(placed.sheets[0].len(), 2);
    }

    /// An unplaced array's marking walk is the smaller of its rectangle and the model: a two-cell
    /// rectangle on a sheet of forty-one cells costs its own area, so a sheet full of cells pays
    /// nothing for an array it did not fill — and no array that computes is refused on a refused
    /// one's behalf.
    #[test]
    fn an_unplaced_arrays_marking_walk_is_the_smaller_of_its_rectangle_and_the_model() {
        let mut cells = vec![((1, 1), array_formula("CONVERT(1,2,3)", area(1, 1, 1, 2)))];
        for column in 3..=42 {
            cells.push(((column, 1), value(Value::Number(1.0))));
        }
        let book = book(vec![sheet("Sheet1", &cells)]);
        let input = FormulaInput::default();
        let placed = placed(&book, &input, |_| {});
        assert_eq!(placed.ev.work, 2);
    }

    /// A spill's targets are the array's own cells, counted where the array is kept: placing them
    /// adds nothing to the model a second time.
    #[test]
    fn a_spills_targets_are_counted_once_where_the_array_is_kept() {
        let book = book(vec![sheet("Sheet1", &[((1, 1), formula("{1;2;3}"))])]);
        let input = FormulaInput::default();
        // The anchor is the file's own cell; the two cells it spills into are not.
        let mut evaluated = 0;
        let placed = placed(&book, &input, |ev| evaluated = ev.model_cells);
        assert_eq!(evaluated, 3);
        assert_eq!(placed.spills[0].len(), 1);
        assert_eq!(placed.ev.model_cells, 3);
    }

    #[test]
    fn a_formula_that_reads_a_data_tables_result_reads_its_value() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                ((2, 1), formula("A1*2")),
                ((1, 2), value(Value::Number(2.0))),
                ((1, 3), value(Value::Number(3.0))),
                (
                    (2, 2),
                    data_table("", Some(area(2, 2, 2, 3)), false, false, Some("$A$1"), None),
                ),
                ((1, 5), formula("B2+0")),
                ((1, 6), formula("SUM(B2:B3)")),
            ],
        )]);
        let computed = computed(&book);
        assert_eq!(value_at(&computed, 0, 1, 5), Some(Value::Number(4.0)));
        assert_eq!(value_at(&computed, 0, 1, 6), Some(Value::Number(10.0)));
    }

    /// An input value the engine could not compute is the body cell's reason too — it read it — and
    /// the header read is charged to the cell it belongs to rather than to the one before it.
    #[test]
    fn a_data_tables_body_cell_names_an_input_it_could_not_compute() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                ((2, 1), formula("A1*2")),
                // The first input value's own cell is an array past the engine's bound.
                ((1, 2), formula("SEQUENCE(2000000)")),
                ((1, 3), value(Value::Number(3.0))),
                (
                    (2, 2),
                    data_table("", Some(area(2, 2, 2, 3)), false, false, Some("$A$1"), None),
                ),
            ],
        )]);
        let computed = computed(&book);
        let body = computed.sheets[0].cell(2, 2).expect("the body cell");
        assert_eq!(body.value, None);
        assert_eq!(body.uncomputed, Some(Uncomputed::Array));
    }

    #[test]
    fn a_data_table_whose_every_cell_states_its_area_is_computed_once() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), value(Value::Number(1.0))),
                ((2, 1), formula("A1*10")),
                ((1, 2), value(Value::Number(2.0))),
                ((2, 2), stated_data_table(area(2, 2, 2, 4), 20.0)),
                ((1, 3), value(Value::Number(3.0))),
                ((2, 3), stated_data_table(area(2, 2, 2, 4), 999.0)),
                ((1, 4), value(Value::Number(4.0))),
                ((2, 4), stated_data_table(area(2, 2, 2, 4), 999.0)),
            ],
        )]);
        let computed = computed(&book);
        let value = |row| {
            computed.sheets[0]
                .cell(2, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(value(2), Some(Value::Number(20.0)));
        assert_eq!(value(3), Some(Value::Number(30.0)));
        assert_eq!(value(4), Some(Value::Number(40.0)));
    }

    #[test]
    fn a_broadcast_past_the_array_bound_is_uncomputed_rather_than_allocated() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SEQUENCE(2000)+TRANSPOSE(SEQUENCE(2000))"))],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Array)
        );
    }

    #[test]
    fn a_union_past_the_array_bound_is_uncomputed() {
        let book = book(vec![sheet(
            "Sheet1",
            &[((1, 1), formula("SUM((A1:A1048576,B1:B1048576))"))],
        )]);
        let computed = computed(&book);
        assert_eq!(
            computed.sheets[0]
                .cell(1, 1)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Array)
        );
    }

    #[test]
    fn an_arithmetic_result_is_carried_at_the_doubles_own_precision() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("100/3*3")),
                ((1, 2), formula("1/3+1/3+1/3")),
                ((1, 3), formula("10/3*3")),
                ((1, 4), formula("SQRT(2)^2")),
            ],
        )]);
        let computed = computed(&book);
        let value = |row| {
            computed.sheets[0]
                .cell(1, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(value(1), Some(Value::Number(100.0)));
        assert_eq!(value(2), Some(Value::Number(1.0)));
        assert_eq!(value(3), Some(Value::Number(10.0)));
        // The double a square root and a square make of it, which a display rounds to 2.
        assert_eq!(value(4), Some(Value::Number(2.000_000_000_000_000_4)));
    }

    #[test]
    fn two_numbers_that_agree_at_fifteen_digits_compare_equal() {
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula("SQRT(2)^2")),
                ((1, 2), formula("A1=2")),
                ((1, 3), formula("A1>2")),
                ((1, 4), formula("A1<2")),
            ],
        )]);
        let computed = computed(&book);
        let value = |row| {
            computed.sheets[0]
                .cell(1, row)
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(value(2), Some(Value::Bool(true)));
        assert_eq!(value(3), Some(Value::Bool(false)));
        assert_eq!(value(4), Some(Value::Bool(false)));
    }

    /// Run `work` on the wider stack an unoptimised build needs for the depth bound (see the module
    /// doc), so a recursion that outruns the bound ends the process rather than answering.
    fn on_wide_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(work)
            .expect("a thread")
            .join()
            .expect("the formula answers rather than ending the process")
    }

    /// The cell at the top-left of a workbook of one formula, computed on that thread.
    fn answer_on_wide_stack(text: String) -> Option<crate::formula::CellComputed> {
        on_wide_stack(move || {
            let book = book(vec![sheet("Sheet1", &[((1, 1), formula(&text))])]);
            computed(&book).sheets[0].cell(1, 1).cloned()
        })
    }

    #[test]
    fn thousands_of_signs_answer_a_reason_rather_than_overflowing_the_stack() {
        let cell = answer_on_wide_stack(format!("{}1", "-".repeat(8_000)));
        assert_eq!(
            cell.and_then(|cell| cell.uncomputed),
            Some(Uncomputed::Depth)
        );
    }

    /// A chain of doublings stops at the length a cell may hold: the first cell builds a text half
    /// the bound long, and the second, which doubles it, answers `#VALUE!` rather than growing past
    /// the cell's own limit.
    #[test]
    fn a_chain_of_doublings_answers_value_rather_than_allocating_past_the_cell() {
        // One character past half the bound, so doubling it passes the bound by one.
        let half = vocabulary().engine.formula_text_output_max / 2 + 1;
        let book = book(vec![sheet(
            "Sheet1",
            &[
                ((1, 1), formula(&format!("REPT(\"y\",{half})"))),
                ((1, 2), formula("A1&A1")),
            ],
        )]);
        let computed = computed(&book);
        let cell = |row: u32| {
            computed.sheets[0]
                .cell(1, row)
                .and_then(|cell| cell.value.clone())
        };
        assert!(
            matches!(cell(1), Some(Value::Text(ref text)) if text.chars().count() == half),
            "{:?}",
            cell(1)
        );
        assert_eq!(cell(2), Some(Value::Error(Error::Value)));
    }

    #[test]
    fn a_deep_bracket_nest_answers_a_reason_rather_than_overflowing_the_stack() {
        // Ten thousand brackets are past the formula's text bound, which is the reason a formula
        // this long answers before any parse descends.
        let text = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
        let cell = answer_on_wide_stack(text);
        assert_eq!(
            cell.and_then(|cell| cell.uncomputed),
            Some(Uncomputed::Text)
        );
    }

    #[test]
    fn a_four_thousand_term_chain_is_walked_rather_than_descended() {
        let text = vec!["1"; 4_000].join("+");
        let cell = answer_on_wide_stack(text);
        let cell = cell.expect("the chain is answered");
        assert_eq!(cell.uncomputed, None);
        assert_eq!(cell.value, Some(Value::Number(4_000.0)));
    }

    #[test]
    fn a_two_thousand_term_chain_still_evaluates() {
        let text = vec!["1"; 2_000].join("+");
        let cell = answer_on_wide_stack(text).expect("the chain is answered");
        assert_eq!(cell.uncomputed, None);
        assert_eq!(cell.value, Some(Value::Number(2_000.0)));
    }

    #[test]
    fn a_reason_trapped_outside_a_cell_is_not_taken_by_the_next_cell() {
        let mut macro_sheet = sheet("Macro", &[]);
        macro_sheet.macro_sheet = true;
        let book = book(vec![
            sheet(
                "Sheet1",
                &[
                    ((1, 1), formula("1+1")),
                    // A data table whose input cell is on a macro sheet: the input resolves to
                    // nothing, and the trap the table leaves standing is the reason no cell met.
                    ((2, 1), formula("A1*2")),
                    ((1, 2), value(Value::Number(2.0))),
                    (
                        (2, 2),
                        data_table(
                            "",
                            Some(area(2, 2, 2, 3)),
                            false,
                            false,
                            Some("Macro!$A$1"),
                            None,
                        ),
                    ),
                    (
                        (2, 3),
                        data_table("", None, false, false, Some("Macro!$A$1"), None),
                    ),
                    // A spill, so the computation takes a second pass with the trap standing.
                    ((3, 1), formula("SEQUENCE(2)")),
                ],
            ),
            macro_sheet,
        ]);
        let computed = computed(&book);
        let cell = computed.sheets[0].cell(1, 1).expect("the plain cell");
        assert_eq!(cell.uncomputed, None);
        assert_eq!(cell.value, Some(Value::Number(2.0)));
        // The table itself is uncomputed, for the reason the trap states.
        assert_eq!(
            computed.sheets[0]
                .cell(2, 2)
                .and_then(|cell| cell.uncomputed.clone()),
            Some(Uncomputed::Structured)
        );
    }

    /// A package whose read panics answers a computation that holds no value.
    #[test]
    fn a_package_that_panics_answers_a_computation_that_computed_nothing() {
        struct Panicking;
        impl crate::formula::Package for Panicking {
            fn part(&mut self, _name: &str) -> Option<Vec<u8>> {
                panic!("a defect in the engine");
            }
            fn names(&mut self) -> Vec<String> {
                vec!["xl/workbook.xml".to_owned()]
            }
        }
        let computed = super::compute(&mut Panicking, &FormulaInput::default());
        assert!(computed.failed);
        assert_eq!(computed.sheets.len(), 0);
        assert_eq!(computed.uncomputed, 0);
    }
}
