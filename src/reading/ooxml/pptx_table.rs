//! A slide's DrawingML tables: the cells a part states, each one's paragraphs, and where its text
//! body sits.
//!
//! [`tables`] reads one slide part (or any part holding `a:tbl` elements) as XML and answers every
//! table in document order, row-major over the cells the part states. It is the reading half's
//! table model and the writing half's cell address: the [`Span`] offsets are byte offsets into the
//! same `&str`, so a paragraph can be inserted at a cell's `</a:txBody>` without finding the cell
//! again.
//!
//! The grid is the part's own. A [`Table`] keeps one [`Cell`] per `a:tc` and none for a slot the
//! part states no cell for, so a part that names a huge grid costs what it writes rather than what
//! the grid would hold. `a:gridCol` states a column's width and no cell, so a table's width is the
//! wider of the grid columns and the widest row's stated cells and spans, clamped to the
//! vocabulary's `pptx_table_columns_max`; a cell stated past that is dropped, and
//! [`Table::stated_columns`] keeps the width the part stated so the reading can name what it left
//! out.
//!
//! Merges are DrawingML's own: the origin carries `a:tc/@gridSpan` / `@rowSpan`, and every grid cell
//! it covers is still present as an `a:tc` carrying `@hMerge` / `@vMerge`. The origin owns the
//! merge; an absorbed cell names it in [`Cell::owner`]. A count is clamped to at least one and to
//! the column bound, so a crafted span cannot loop.
//!
//! The module reads XML bytes alone: it resolves no relationships, does not know which part it was
//! given, and does not depend on the writing half. Names are resolved by [`crate::names`], so a
//! foreign `a:tc` is not a cell. A chunk that is not valid UTF-8 costs itself alone
//! ([`crate::support::step`]), so the tables around it are still read.

use quick_xml::Reader;
use quick_xml::events::Event;

use super::TextRuns;
use crate::names::Scopes;
use crate::support::{Step, attr, step};

/// Where one cell's `a:txBody` sits in the part: `start` is the `<` of its start tag, `end` is one
/// past its close tag, and `close_at` is the `<` of `</a:txBody>` — the place a paragraph added at
/// the end of the body goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) close_at: usize,
}

/// One cell the part states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The 0-based grid row the cell sits in.
    pub(crate) row: usize,
    /// The 0-based grid column the cell sits in.
    pub(crate) column: usize,
    /// The merge's width, at its owner; 1 otherwise.
    pub(crate) columns: usize,
    /// The cell that owns this cell's merge — itself when unmerged.
    pub(crate) owner: (usize, usize),
    /// The cell's paragraphs, one entry each, in part order.
    pub(crate) lines: Vec<String>,
    /// Where the cell's `a:txBody` content sits in the part, when it has one.
    pub(crate) body: Option<Span>,
}

/// One `a:tbl`: the cells the part states, row-major, and the grid's height and width.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    /// The cells the part states, one per `a:tc`, row-major and in document order.
    pub(crate) cells: Vec<Cell>,
    /// The number of `a:tr` rows.
    pub(crate) rows: usize,
    /// The wider of the grid columns and the widest row's stated cells and spans, clamped to
    /// `pptx_table_columns_max`.
    pub(crate) columns: usize,
    /// The wider of the grid columns and the widest row's stated cells and spans, before the clamp:
    /// more than [`Table::columns`] when the part states more columns than this reader reads, so the
    /// reading can say what it left out.
    pub(crate) stated_columns: usize,
}

impl Table {
    /// The cell the part states at `row` and `column`, when it states one. A slot the part states
    /// no cell for is empty and is not addressable.
    #[must_use]
    pub(crate) fn cell(&self, row: usize, column: usize) -> Option<&Cell> {
        self.cells
            .binary_search_by(|cell| (cell.row, cell.column).cmp(&(row, column)))
            .ok()
            .map(|index| &self.cells[index])
    }
}

/// One cell's address: its table's stack index, its row and its cell.
type CellAddress = (usize, usize, usize);

/// One open `a:txBody`: the cell it belongs to and where its start tag begins.
type BodyOpen = (Option<CellAddress>, usize);

/// Every `a:tbl` the part holds, in document order. A table nested in a cell is a table of its own,
/// listed after the table holding it; the outer cell's paragraphs stop at the nested table.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one arm per table element, in a single streaming pass whose offsets must stay together"
)]
pub(crate) fn tables(xml: &[u8]) -> Vec<Table> {
    let columns_max = crate::vocabulary::vocabulary()
        .engine
        .pptx_table_columns_max;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut out: Vec<Option<Table>> = Vec::new();
    let mut open: Vec<(usize, Open)> = Vec::new();
    // The innermost open `a:tc`, as (stack index of its table, row, cell).
    let mut cells: Vec<CellAddress> = Vec::new();
    let mut bodies: Vec<BodyOpen> = Vec::new();
    let mut runs = TextRuns::default();
    let mut scopes = Scopes::new();
    loop {
        let before = consumed(xml, &reader);
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            // A hole is skipped and the scan goes on past it: the slide walk names the part for the
            // same bytes, so the table walk needs no note of its own.
            Step::LostChunk => continue,
            Step::Cut | Step::Malformed(_) => break,
        };
        let after = consumed(xml, &reader);
        // The scopes advance before the name is resolved: a table's own declarations apply to its own
        // name as well as to everything below it. A part whose scope cannot be resolved stops the
        // walk here; the slide walk that owns the part names it.
        if scopes.advance(&event).is_err() {
            break;
        }
        if super::slide_equation(&mut reader, &event, &mut runs, &scopes).is_some() {
            scopes.consumed();
            continue;
        }
        let ended = runs.note(&event, &scopes, false);
        match event {
            Event::Start(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("a"), "tbl") => {
                    out.push(None);
                    open.push((out.len() - 1, Open::default()));
                }
                (Some("a"), "gridCol") => {
                    if let Some((_, open)) = open.last_mut() {
                        open.grid = open.grid.saturating_add(1);
                    }
                }
                (Some("a"), "tr") => {
                    if let Some((_, open)) = open.last_mut() {
                        open.rows.push(Vec::new());
                    }
                }
                (Some("a"), "tc") => {
                    if let Some(owner) = push_cell(&mut open, &scopes, &event) {
                        cells.push(owner);
                    }
                }
                (Some("a"), "txBody") => {
                    bodies.push((cells.last().copied(), tag_start(xml, before, after)));
                }
                _ => {}
            },
            Event::Empty(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("a"), "tbl") => out.push(Some(Table {
                    cells: Vec::new(),
                    rows: 0,
                    columns: 0,
                    stated_columns: 0,
                })),
                (Some("a"), "gridCol") => {
                    if let Some((_, open)) = open.last_mut() {
                        open.grid = open.grid.saturating_add(1);
                    }
                }
                (Some("a"), "tr") => {
                    if let Some((_, open)) = open.last_mut() {
                        open.rows.push(Vec::new());
                    }
                }
                (Some("a"), "tc") => {
                    push_cell(&mut open, &scopes, &event);
                }
                _ => {}
            },
            Event::End(event) => match (
                scopes.namespace(event.name().as_ref()),
                event.local_name().as_ref(),
            ) {
                (Some("a"), "tbl") => {
                    if let Some((index, open)) = open.pop() {
                        out[index] = Some(open.finish(columns_max));
                    }
                }
                (Some("a"), "tc") => {
                    cells.pop();
                }
                (Some("a"), "txBody") => {
                    if let Some((owner, start)) = bodies.pop()
                        && let Some(cell) = owner.and_then(|owner| cell_mut(&mut open, owner))
                    {
                        cell.body = Some(Span {
                            start,
                            end: after,
                            close_at: tag_start(xml, before, after),
                        });
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        if ended {
            let owner = bodies.last().and_then(|(owner, _)| *owner);
            match owner.and_then(|owner| cell_mut(&mut open, owner)) {
                Some(cell) => {
                    let mut parts = Vec::new();
                    runs.lines(&mut parts);
                    if !parts.is_empty() {
                        cell.lines.push(parts.join("\n"));
                    }
                }
                None => runs.discard(),
            }
        }
    }
    // A part cut short still answers the tables it opened, with what it read before the cut.
    while let Some((index, open)) = open.pop() {
        out[index] = Some(open.finish(columns_max));
    }
    out.into_iter().flatten().collect()
}

/// Note one `a:tc` as a cell of the innermost open table's last row, answering where it sits so an
/// open start tag can own the text body it holds. The address names the table's position on the open
/// stack, which is the index [`cell_mut`] reads it back through.
fn push_cell(
    open: &mut [(usize, Open)],
    scopes: &Scopes,
    event: &quick_xml::events::BytesStart<'_>,
) -> Option<CellAddress> {
    let stack = open.len().checked_sub(1)?;
    let (_, open) = open.last_mut()?;
    if open.rows.is_empty() {
        open.rows.push(Vec::new());
    }
    let row = open.rows.len() - 1;
    open.rows[row].push(RawCell {
        grid_span: count(scopes, event, "gridSpan"),
        row_span: count(scopes, event, "rowSpan"),
        lines: Vec::new(),
        body: None,
    });
    Some((stack, row, open.rows[row].len() - 1))
}

/// A merge count: an attribute's number, at least one, and one when it is absent or not a number.
fn count(scopes: &Scopes, event: &quick_xml::events::BytesStart<'_>, name: &str) -> usize {
    attr(scopes, event, name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .max(1)
}

/// The byte offset of the `<` that opens the event spanning `[before, after)`.
/// How many bytes of `xml` the reader has consumed. A reader resumed past a hole counts its own
/// offsets from where it resumed, so a position in the part is taken from the part's own length.
fn consumed(xml: &[u8], reader: &Reader<&[u8]>) -> usize {
    xml.len().saturating_sub(reader.get_ref().len())
}

fn tag_start(xml: &[u8], before: usize, after: usize) -> usize {
    let end = after.min(xml.len());
    let start = before.min(end);
    xml.get(start..end)
        .and_then(|slice| slice.iter().position(|byte| *byte == b'<'))
        .map_or(start, |offset| start + offset)
}

/// The cell an open text body's owner names, when its table is still open.
fn cell_mut(open: &mut [(usize, Open)], owner: CellAddress) -> Option<&mut RawCell> {
    let (stack, row, cell) = owner;
    open.get_mut(stack)?.1.rows.get_mut(row)?.get_mut(cell)
}

/// A cell as the walk reads it, before the grid places it and resolves its merge.
struct RawCell {
    grid_span: usize,
    row_span: usize,
    lines: Vec<String>,
    body: Option<Span>,
}

/// A table as the walk reads it, before the grid is laid out.
#[derive(Default)]
struct Open {
    /// The `a:tr` rows, each its own `a:tc` cells.
    rows: Vec<Vec<RawCell>>,
    /// The `a:tblGrid/a:gridCol` columns the table states.
    grid: usize,
}

impl Open {
    /// Place the stated cells on the grid and resolve each merge's owner. A slot the part states no
    /// cell for stays empty, and a cell stated past the column bound is dropped.
    fn finish(self, columns_max: usize) -> Table {
        let rows = self.rows.len();
        let stated_columns = self
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(column, raw)| column.saturating_add(raw.grid_span))
                    .fold(row.len(), usize::max)
            })
            .max()
            .unwrap_or(0)
            .max(self.grid);
        let columns = stated_columns.min(columns_max);
        // Per column, the origin that covers it and the last row it reaches. A merge is live for
        // the rows up to and including that one, and the vector is the grid's width wide — never
        // the grid's area.
        let mut covering: Vec<Option<(usize, usize, usize)>> = vec![None; columns];
        let mut cells = Vec::new();
        for (row, cells_of_row) in self.rows.into_iter().enumerate() {
            for (column, raw) in cells_of_row.into_iter().enumerate() {
                if column >= columns {
                    break;
                }
                // A cell a live merge covers is absorbed: it owns no merge of its own, whatever its
                // attributes say.
                if let Some((owner_row, owner_column, _)) =
                    covering[column].filter(|(_, _, last)| *last >= row)
                {
                    cells.push(Cell {
                        row,
                        column,
                        columns: 1,
                        owner: (owner_row, owner_column),
                        lines: raw.lines,
                        body: raw.body,
                    });
                    continue;
                }
                let grid_span = raw.grid_span.clamp(1, columns - column);
                let row_span = raw.row_span.clamp(1, rows - row);
                let last = row + row_span - 1;
                for covered in covering.iter_mut().skip(column).take(grid_span) {
                    if covered.is_none_or(|(_, _, ends)| ends < row) {
                        *covered = Some((row, column, last));
                    }
                }
                cells.push(Cell {
                    row,
                    column,
                    columns: grid_span,
                    owner: (row, column),
                    lines: raw.lines,
                    body: raw.body,
                });
            }
        }
        Table {
            cells,
            rows,
            columns,
            stated_columns,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::tables;

    /// One slide part holding one `a:tbl` whose `a:tblGrid` and `a:tr` rows are the given text.
    fn slide(grid: &str, rows: &str) -> String {
        format!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><p:cSld><p:spTree><p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
             <a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic>\
             </p:graphicFrame></p:spTree></p:cSld></p:sld>"
        )
    }

    /// One `a:tc` holding `text`, with the attributes the merge cases add.
    fn cell(attributes: &str, text: &str) -> String {
        format!(
            "<a:tc{attributes}><a:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p>\
             </a:txBody></a:tc>"
        )
    }

    #[test]
    fn a_grid_col_states_a_width_and_no_cell() {
        let rows = format!(
            "<a:tr>{}{}</a:tr><a:tr>{}{}</a:tr>",
            cell("", "A1"),
            cell("", "B1"),
            cell("", "A2"),
            cell("", "B2")
        );
        let xml = slide("<a:gridCol/><a:gridCol/><a:gridCol/>", &rows);
        let tables = tables(xml.as_bytes());
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (2, 3));
        assert_eq!(table.cells.len(), 4);
        assert_eq!(
            table
                .cells
                .iter()
                .map(|cell| (cell.row, cell.column))
                .collect::<Vec<_>>(),
            vec![(0, 0), (0, 1), (1, 0), (1, 1)]
        );
    }

    #[test]
    fn a_span_past_the_grid_is_clamped_to_the_column_bound() {
        let bound = crate::vocabulary::vocabulary()
            .engine
            .pptx_table_columns_max;
        let rows = format!(
            "<a:tr>{}</a:tr><a:tr>{}{}</a:tr>",
            cell(r#" gridSpan="999999999" rowSpan="999999999""#, "Merged"),
            cell("", "A2"),
            cell("", "B2")
        );
        let xml = slide("<a:gridCol/><a:gridCol/>", &rows);
        let tables = tables(xml.as_bytes());
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (2, bound));
        let origin = table.cell(0, 0).expect("the merge's origin is stated");
        assert_eq!(origin.columns, bound);
        assert_eq!(origin.owner, (0, 0));
        let absorbed = table
            .cell(1, 0)
            .expect("the cell under the merge is stated");
        assert_eq!(absorbed.columns, 1);
        assert_eq!(absorbed.owner, (0, 0));
    }

    #[test]
    fn a_span_wider_than_the_grid_widens_the_table() {
        let rows = format!("<a:tr>{}</a:tr>", cell(r#" gridSpan="2""#, "Wide"));
        let xml = slide("<a:gridCol/>", &rows);
        let tables = tables(xml.as_bytes());
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (1, 2));
        let origin = table.cell(0, 0).expect("the cell is stated");
        assert_eq!(origin.columns, 2);
    }

    #[test]
    fn a_grid_wider_than_the_cells_keeps_the_span_it_states() {
        let rows = format!("<a:tr>{}</a:tr>", cell(r#" gridSpan="2""#, "Wide"));
        let xml = slide("<a:gridCol/><a:gridCol/><a:gridCol/>", &rows);
        let tables = tables(xml.as_bytes());
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (1, 3));
        let origin = table.cell(0, 0).expect("the cell is stated");
        assert_eq!(origin.columns, 2);
    }

    #[test]
    fn a_cell_stated_past_the_column_bound_is_dropped_from_the_grid() {
        let bound = crate::vocabulary::vocabulary()
            .engine
            .pptx_table_columns_max;
        let stated = bound + 44;
        let rows = format!("<a:tr>{}</a:tr>", "<a:tc/>".repeat(stated));
        let xml = slide("", &rows);
        let tables = tables(xml.as_bytes());
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (1, bound));
        assert_eq!(table.cells.len(), bound);
        assert!(table.cell(0, bound - 1).is_some());
        assert!(table.cell(0, bound).is_none());
    }

    #[test]
    fn a_stated_cell_is_found_and_a_slot_with_no_cell_is_not() {
        let rows = format!(
            "<a:tr>{}{}</a:tr><a:tr>{}{}{}</a:tr>",
            cell("", "A1"),
            cell("", "B1"),
            cell("", "A2"),
            cell("", "B2"),
            cell("", "C2")
        );
        let xml = slide("<a:gridCol/><a:gridCol/><a:gridCol/>", &rows);
        let tables = tables(xml.as_bytes());
        let table = &tables[0];
        assert_eq!((table.rows, table.columns), (2, 3));
        let found = table
            .cell(1, 2)
            .expect("the third cell of the second row is stated");
        assert_eq!((found.row, found.column), (1, 2));
        assert_eq!(found.lines, vec!["C2".to_owned()]);
        assert!(table.cell(0, 2).is_none(), "the first row states two cells");
        assert!(table.cell(2, 0).is_none(), "the table states two rows");
    }

    #[test]
    fn an_equation_in_a_cell_prints_what_it_says() {
        // A cell's equation is read by the same walk as a body's: the mark says what it states, and
        // the runs' characters are never glued together as they are in the part.
        let xml = slide(
            "<a:gridCol/>",
            "<a:tr><a:tc><a:txBody><a:bodyPr/><a:p><a14:m><m:oMath><m:f>\
             <m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den>\
             </m:f></m:oMath></a14:m></a:p></a:txBody></a:tc></a:tr>",
        );
        let tables = tables(xml.as_bytes());
        let expected = crate::vocabulary::vocabulary()
            .marks
            .format("equation", &[("equation", "\\frac{a}{b}")]);
        assert_eq!(tables[0].cells[0].lines, vec![expected]);
    }

    #[test]
    fn a_second_table_in_one_part_is_a_table_of_its_own() {
        // Two tables one after the other: the second's cells must own their text and their body,
        // which is the address the writer reads back through the open-table stack.
        let table = |text: &str| {
            format!(
                "<p:graphicFrame><a:graphic><a:graphicData><a:tbl xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:tblGrid><a:gridCol/>\
                 </a:tblGrid><a:tr>{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
                cell("", text)
            )
        };
        let xml = format!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><p:cSld><p:spTree>{}{}</p:spTree></p:cSld></p:sld>",
            table("First"),
            table("Second")
        );
        let tables = tables(xml.as_bytes());
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0].cells[0].lines, vec!["First".to_owned()]);
        assert_eq!(tables[1].cells[0].lines, vec!["Second".to_owned()]);
        assert!(tables[0].cells[0].body.is_some());
        assert!(tables[1].cells[0].body.is_some());
    }
}
