//! The parsed formula: what the lexer's tokens mean once the grammar has arranged them.
//!
//! One [`Expr`] is one expression tree, and every node keeps exactly what the text stated — a
//! reference keeps its sheet scope and the absolute and relative parts of each end, so the same
//! tree can be shifted for a shared formula ([`CellRef::shift`]) and spelled again
//! ([`refs::format_area`](super::refs::format_area)). The tree owns no workbook: which sheet a
//! scope names, and whether a name is defined, are the evaluator's questions, not the parser's.
//!
//! Rows and columns are 1-based (column `A` is 1) and a reference with no column or no row is a
//! whole-column or whole-row reference: `A:A` has no row, `1:1` has no column.

use super::Error;

/// One expression.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Expr {
    /// A number literal.
    Number(f64),
    /// A text literal.
    Text(String),
    /// A logical literal.
    Bool(bool),
    /// An error literal.
    Error(Error),
    /// An omitted argument, as `IF(A1,,2)` states one.
    Empty,
    /// A cell, range or 3-D reference.
    Ref(Reference),
    /// A defined name, a table name or a name a `LET` binds.
    Name(String),
    /// A unary operator applied to its operand.
    Unary(UnaryOp, Box<Expr>),
    /// A binary operator applied to its operands.
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// A value stated as a percentage (`50%`).
    Percent(Box<Expr>),
    /// A function call, by the name as the text spells it.
    Call {
        /// The name as written, `_xlfn.` prefix and all.
        name: String,
        /// The arguments, in order; an omitted one is [`Expr::Empty`].
        args: Vec<Expr>,
    },
    /// An array constant, one `Vec` per row.
    Array(Vec<Vec<Expr>>),
    /// The spill operator: `A1#`, the whole array the anchor spilled.
    Spill(Box<Expr>),
    /// The implicit-intersection operator: `@A1`.
    Implicit(Box<Expr>),
    /// A structured reference into a table: `Table1[Col]`.
    Structured {
        /// The table's name as written.
        table: String,
        /// What the brackets ask for.
        spec: StructuredSpec,
    },
    /// A reference into another workbook: `[Book1.xlsx]Sheet1!A1`. The workbook's own name is read
    /// and not kept, because every such reference is uncomputed.
    External,
}

/// A unary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    /// `+x`
    Plus,
    /// `-x`
    Minus,
}

/// A binary operator, in Excel's precedence order from loosest to tightest: comparison, `&`,
/// `+`/`-`, `*`/`/`, `^`, and the reference operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `^`
    Pow,
    /// `&`
    Concat,
    /// `=`
    Eq,
    /// `<>`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `:` — the range operator, when an end is not a reference the parser could fold.
    Range,
    /// `,` — the union of two references.
    Union,
    /// ` ` — the intersection of two references.
    Intersect,
}

/// A reference: the sheets it reads and the area on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    /// The sheets the reference names.
    pub(crate) sheet: SheetScope,
    /// The area on each of them.
    pub(crate) area: Area,
}

/// Which sheets a reference reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SheetScope {
    /// The sheet the formula stands on.
    Current,
    /// One named sheet.
    One(String),
    /// A span of sheets in workbook order, both ends included.
    Span(String, String),
}

/// A rectangle of cells. An end with no column is a whole-row reference and one with no row is a
/// whole-column reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    /// The top-left corner as the text spells it.
    pub(crate) first: CellRef,
    /// The bottom-right corner as the text spells it.
    pub(crate) last: CellRef,
}

/// One end of an [`Area`]: the cell it names and which of its parts are pinned with `$`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellRef {
    /// The 1-based column, or `None` for a whole-row reference.
    pub(crate) column: Option<u32>,
    /// The 1-based row, or `None` for a whole-column reference.
    pub(crate) row: Option<u32>,
    /// Whether the column is written `$A`.
    pub(crate) column_absolute: bool,
    /// Whether the row is written `$1`.
    pub(crate) row_absolute: bool,
}

impl Area {
    /// The area holding one cell.
    #[must_use]
    pub(crate) fn single(cell: CellRef) -> Self {
        Self {
            first: cell,
            last: cell,
        }
    }

    /// Whether the area is one cell. A whole-column or whole-row reference states the same end
    /// twice and is still not one cell.
    #[must_use]
    pub(crate) fn is_single(&self) -> bool {
        self.first == self.last && self.first.column.is_some() && self.first.row.is_some()
    }

    /// The same area with its corners in reading order, so a resolved area always runs from its
    /// top-left cell to its bottom-right one.
    #[must_use]
    pub(crate) fn normalized(&self) -> Self {
        let column = |cell: &CellRef| cell.column;
        let row = |cell: &CellRef| cell.row;
        let lowest = |left: Option<u32>, right: Option<u32>| match (left, right) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (left, right) => left.or(right),
        };
        let highest = |left: Option<u32>, right: Option<u32>| match (left, right) {
            (Some(left), Some(right)) => Some(left.max(right)),
            (left, right) => left.or(right),
        };
        Self {
            first: CellRef {
                column: lowest(column(&self.first), column(&self.last)),
                row: lowest(row(&self.first), row(&self.last)),
                column_absolute: self.first.column_absolute,
                row_absolute: self.first.row_absolute,
            },
            last: CellRef {
                column: highest(column(&self.first), column(&self.last)),
                row: highest(row(&self.first), row(&self.last)),
                column_absolute: self.last.column_absolute,
                row_absolute: self.last.row_absolute,
            },
        }
    }
}

impl CellRef {
    /// The same end with its relative parts moved by `rows` and `cols`. A part the text pins with
    /// `$` stays where it is.
    #[must_use]
    pub(crate) fn shift(&self, rows: i64, cols: i64) -> Self {
        Self {
            column: if self.column_absolute {
                self.column
            } else {
                self.column.map(|column| shift_index(column, cols))
            },
            row: if self.row_absolute {
                self.row
            } else {
                self.row.map(|row| shift_index(row, rows))
            },
            column_absolute: self.column_absolute,
            row_absolute: self.row_absolute,
        }
    }
}

/// One 1-based index moved by `offset` and held at or above 1.
fn shift_index(index: u32, offset: i64) -> u32 {
    if offset == 0 {
        return index;
    }
    if offset > 0 {
        return index.saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
    }
    let moved = i64::from(index) + offset;
    u32::try_from(moved.max(1)).unwrap_or(1)
}

/// What a structured reference's brackets ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StructuredSpec {
    /// The part of the table the reference names.
    pub(crate) item: StructuredItem,
    /// The columns it names, in order.
    pub(crate) columns: Vec<String>,
}

/// The part of a table a structured reference names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StructuredItem {
    /// The data rows, headers and totals excluded: `Table1[Col]`.
    Data,
    /// The header row: `Table1[#Headers]`.
    Headers,
    /// The totals row: `Table1[#Totals]`.
    Totals,
    /// The whole table, header and totals included: `Table1[#All]`.
    All,
    /// The row the formula stands on: `Table1[@Col]`.
    ThisRow,
}
