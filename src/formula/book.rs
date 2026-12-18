//! The workbook a formula is evaluated in: its sheets and cells, the names it defines, the tables
//! it states, its date system and its iteration settings, read from a package part by part.
//!
//! The reader is best effort in the one direction that matters: a part the package does not hold,
//! or one that is not the document it is read as, leaves that piece empty — a workbook whose
//! shared-string table is missing reads its strings as absent and never panics. The one thing it
//! refuses whole is size: past the engine's model bound the read stops and the book says so, and
//! every formula of it is uncomputed for that reason rather than computed from half a workbook.
//! That bound is the cells the file states; the cells the evaluation adds — a spill's targets and
//! a data table's body — are held to the same bound by the evaluator, so a few cells whose formulas
//! spill cannot grow the model past it either.
//!
//! A workbook whose every sheet states no formula is read as its sheets' names and parts and no
//! cells at all: a first pass over the parts asks each whether it holds a `<f>` element, and when
//! none does, no cell is parsed, the shared-string table is not read and no table is read, so a
//! formula-free workbook costs one scan per part rather than a second cell map. A workbook that
//! holds a formula anywhere is read whole, because a formula may read the values of a sheet that
//! states none.
//!
//! What a cell keeps is what the format states: its kind, the value the file caches, and its
//! formula with the shared or array area that formula belongs to. A
//! shared formula's follower is translated here ([`shift_formula`](super::refs::shift_formula)),
//! so the evaluator only ever sees text it can read as the follower's own. An array formula's kind
//! is a fact the package states too: the cell metadata record its anchor names is the mark of a
//! dynamic array, and a rectangle with no such record is the range a legacy array formula was
//! entered over — never a guess from how many cells of the rectangle state the formula.

use super::ast::Area;
use super::refs;
use super::{Package, Value};
use crate::package::family::{
    REL_SHARED_STRINGS, REL_SHEET_METADATA, REL_TABLE, REL_XL_MACROSHEET, SHARED_STRINGS_PART,
    WORKBOOK_PART, XLSX_MACROSHEETS_PREFIX, XLSX_METADATA_PART as METADATA_PART,
};
use crate::package::rels::Relationship;
use crate::package::{Entry, PackageError};

/// How a part's walk ended: cut short, missing a chunk, or stopped on a fault.
#[derive(Default)]
struct Ending {
    cut: bool,
    lost_chunk: bool,
    fault: Option<crate::names::Fault>,
}

impl Ending {
    /// Fold the walk's open scopes into the cut it states, as [`crate::support::cut_short`] does.
    fn finish(mut self, scopes: &Scopes) -> Self {
        self.cut = crate::support::cut_short(self.cut, scopes, self.lost_chunk);
        self
    }

    /// Note what the walk lost, or the fault that stopped it, naming `part`; answers whether a
    /// fault stopped it.
    fn report(&self, notes: &mut Vec<String>, part: &str) -> bool {
        if let Some(fault) = &self.fault {
            notes.push(part_note(part, fault));
            true
        } else {
            note_ending(notes, part, self.cut, self.lost_chunk);
            false
        }
    }
}

/// Whether an XML boolean attribute states true, as the format spells it.
fn is_true(value: &str) -> bool {
    matches!(value, "1" | "true" | "on")
}

use crate::names::Scopes;
use crate::support::{
    attr, fault_text, next_event, note_ending, part_directory, part_note, part_unreadable_note,
    rel_id, rels_part_for, resolve_part, unescaped_x_string, xml_cut_short,
};
use crate::vocabulary::vocabulary;
use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use std::collections::HashMap;

/// One workbook, as its parts state it.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the workbook's own flags are facts the file states, not states of one machine"
)]
pub(crate) struct Book {
    /// The sheets, in workbook order.
    pub(crate) sheets: Vec<Sheet>,
    /// Each sheet's index by its name in lower case, because a workbook's names are not
    /// case-sensitive.
    pub(crate) by_name: HashMap<String, usize>,
    /// The names the workbook defines, workbook-wide and sheet-scoped alike.
    pub(crate) names: Vec<DefinedName>,
    /// Whether the workbook counts its dates from 1904 rather than 1900.
    pub(crate) date1904: bool,
    /// The workbook's circular-reference iteration settings, when it states any.
    pub(crate) iterate: Option<Iteration>,
    /// Whether the package carries a macro project.
    pub(crate) has_macros: bool,
    /// The tables the workbook's sheets state.
    pub(crate) tables: Vec<Table>,
    /// Whether the workbook holds more cells than the engine's model bound, which leaves every
    /// formula of it uncomputed.
    pub(crate) too_large: bool,
    /// The parts the reader could not read, as the vocabulary names them.
    pub(crate) notes: Vec<String>,
    /// Whether an archive bound stopped the read.
    pub(crate) failed: bool,
}

/// One sheet: its name, the part it is read from, and its cells.
#[expect(
    clippy::struct_field_names,
    reason = "the part is what a refresh writes the sheet's caches back into; the evaluator reads the rest"
)]
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    /// The sheet's name, with the part's escape undone.
    pub(crate) name: String,
    /// The part the sheet is read from.
    pub(crate) part: String,
    /// Whether the sheet is an XLM macro sheet.
    pub(crate) macro_sheet: bool,
    /// The sheet's cells, by `(column, row)`, both 1-based.
    pub(crate) cells: HashMap<(u32, u32), Cell>,
}

/// One cell of a sheet.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    /// The value the file caches for the cell, parsed.
    pub(crate) stated: Option<Value>,
    /// The formula the cell holds, when it holds one.
    pub(crate) formula: Option<FormulaCell>,
}

impl Sheet {
    /// The cell at `column` and `row`, when the sheet holds one.
    #[must_use]
    pub(crate) fn cell(&self, column: u32, row: u32) -> Option<&Cell> {
        self.cells.get(&(column, row))
    }
}

impl Book {
    /// The cell at `column` and `row` of the sheet at `index`, when the book holds one: the one read
    /// of a cell another part of the model names, so a caller that does not already hold the sheet
    /// comes through here.
    #[must_use]
    pub(crate) fn cell(&self, index: usize, column: u32, row: u32) -> Option<&Cell> {
        self.sheets.get(index)?.cell(column, row)
    }
}

/// The kind of value a cell states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CellKind {
    /// `t` absent or `n`: a number.
    #[default]
    Number,
    /// `t="s"`: an index into the shared-string table.
    SharedString,
    /// `t="str"` or `t="inlineStr"`: text.
    Text,
    /// `t="b"`: a logical value.
    Bool,
    /// `t="e"`: an error value.
    Error,
    /// `t="d"`: an ISO 8601 date, which is kept as the text it states.
    Date,
}

/// One formula cell.
#[derive(Clone, Debug)]
pub(crate) struct FormulaCell {
    /// The formula's text, without its leading `=`, with the part's escapes undone and a shared
    /// follower's text translated to the follower's own
    /// ([`shift_formula`](super::refs::shift_formula)).
    pub(crate) text: String,
    /// The shared formula the cell belongs to, when it belongs to one.
    pub(crate) shared: Option<Shared>,
    /// The area an array formula covers, as its `ref` states it.
    pub(crate) array: Option<Area>,
    /// Whether the cell's metadata marks the array as a dynamic one, whose result spills into the
    /// cells it reaches and whose `ref` states only where that result last stood. A cell metadata
    /// record naming a dynamic-array reference is the one mark of the kind; an array formula over a
    /// rectangle without it is a legacy one, entered over that rectangle, which owns every cell of it.
    pub(crate) dynamic: bool,
    /// A what-if data table's settings, when the cell states the table's area.
    pub(crate) data_table: Option<DataTable>,
    /// Whether the cell is part of a what-if data table at all. A table states its `<f>` on every
    /// cell it covers, and a cell that states no area of its own is a follower of the one beside it.
    pub(crate) table: bool,
}

impl FormulaCell {
    /// Whether the cell states a formula of its own. A data table's cells state the table's area and
    /// a text-less `<f t="array">` states its array's rectangle — shapes a producer may write on
    /// every cell of the range — and neither is a formula this cell computes.
    pub(crate) fn states_formula(&self) -> bool {
        !(self.text.trim().is_empty() && (self.table || self.array.is_some()))
    }
}

/// One shared formula: the group it belongs to and, for a follower, the cell that states the text.
#[derive(Clone, Debug)]
pub(crate) struct Shared {
    /// The group's index as the part states it.
    pub(crate) si: String,
    /// The master cell's position, for a follower.
    pub(crate) master: Option<(u32, u32)>,
}

/// A what-if data table's settings, stored as the part states them.
#[derive(Clone, Debug)]
pub(crate) struct DataTable {
    /// The area the table covers.
    pub(crate) area: Area,
    /// Whether the table states two input cells.
    pub(crate) two_d: bool,
    /// Whether the input values run along a row.
    pub(crate) row_input: bool,
    /// The cell the first input replaces.
    pub(crate) r1: Option<String>,
    /// The cell the second input replaces.
    pub(crate) r2: Option<String>,
}

/// One name the workbook defines.
#[derive(Clone, Debug)]
pub(crate) struct DefinedName {
    /// The name, with the part's escapes undone, so a formula's own reference to it matches.
    pub(crate) name: String,
    /// The sheet the name is scoped to, or `None` for a workbook-wide name.
    pub(crate) scope: Option<usize>,
    /// What the name stands for, with the part's escapes undone.
    pub(crate) text: String,
}

/// One table a sheet states.
#[derive(Clone, Debug)]
pub(crate) struct Table {
    /// The table's name, which is what a structured reference names it by.
    pub(crate) name: String,
    /// The sheet it stands on.
    pub(crate) sheet: usize,
    /// The area it covers, header and totals rows included.
    pub(crate) area: Area,
    /// Its columns' names, in order.
    pub(crate) columns: Vec<String>,
    /// The number of totals rows it states.
    pub(crate) totals: Option<u32>,
}

/// A workbook's circular-reference iteration settings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Iteration {
    /// Whether the workbook iterates circular references at all.
    pub(crate) enabled: bool,
    /// The most passes it asks for.
    pub(crate) count: usize,
    /// The largest change a pass may leave and still count as settled.
    pub(crate) delta: f64,
}

/// Read the workbook `package` holds. Every piece the package does not state is left empty.
#[expect(
    clippy::too_many_lines,
    reason = "one workbook's whole read: the workbook, its relationships, sheets, shared strings, metadata and tables"
)]
pub(crate) fn read(package: &mut dyn Package) -> Book {
    let names = package.names();
    let mut book = Book {
        has_macros: names
            .iter()
            .any(|name| name.eq_ignore_ascii_case("xl/vbaProject.bin")),
        ..Book::default()
    };
    let Some(xml) = read_part(package, WORKBOOK_PART, &mut book) else {
        return book;
    };
    if book.failed {
        return book;
    }
    let (workbook, ending) = workbook(&xml);
    let faulted = ending.report(&mut book.notes, WORKBOOK_PART);
    if faulted && matches!(ending.fault, Some(crate::names::Fault::Malformed(_))) {
        return book;
    }
    let rels_part = rels_part_for(WORKBOOK_PART);
    let rels = match read_part(package, &rels_part, &mut book) {
        Some(xml) => match crate::package::rels::parse(&xml) {
            Ok(declared) => {
                crate::support::note_ending(
                    &mut book.notes,
                    &rels_part,
                    declared.cut,
                    declared.lost_chunk,
                );
                declared.entries.unwrap_or_default()
            }
            Err(fault) => {
                book.notes.push(part_note(&rels_part, &fault));
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    if book.failed {
        return book;
    }
    book.date1904 = workbook.date1904;
    book.names = workbook.names;
    book.iterate = workbook.iterate;

    // Each sheet's part, in workbook order, resolved before anything is parsed.
    let entries: Vec<(String, String, bool)> = workbook
        .sheets
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let relationship = rels.iter().find(|rel| rel.id == entry.id);
            let sheet_part = relationship.map_or_else(
                || format!("xl/worksheets/sheet{}.xml", index.saturating_add(1)),
                |rel| resolve_part("xl/", &rel.target),
            );
            let macro_sheet = sheet_part
                .to_ascii_lowercase()
                .starts_with(XLSX_MACROSHEETS_PREFIX)
                || relationship.is_some_and(|rel| rel.kind.ends_with(REL_XL_MACROSHEET));
            (entry.name.clone(), sheet_part, macro_sheet)
        })
        .collect();

    // A workbook whose every sheet states no formula costs one walk per part and no cell parse:
    // no cell is read into the model, the shared-string table is not opened and no table is read,
    // because no formula can read any of them. The scan reads each part once and drops it rather
    // than holding the package's sheets in memory; a workbook that does state a formula pays that
    // second read of each sheet part, which is one decompression rather than a second cell map.
    let mut formula = false;
    let mut pending = Vec::new();
    for (_, sheet_part, _) in &entries {
        if formula {
            break;
        }
        let xml = match package.part(sheet_part) {
            Ok(Entry::Bytes(xml)) => xml,
            Ok(Entry::Missing) => {
                pending.push((sheet_part.clone(), PendingSheet::Missing));
                continue;
            }
            Ok(Entry::Unreadable) => {
                pending.push((sheet_part.clone(), PendingSheet::Unreadable));
                continue;
            }
            Err(error) => {
                book.failed = true;
                if let Some(note) = error.bound_note() {
                    book.notes.push(note);
                }
                return book;
            }
        };
        match scan_sheet(&xml) {
            SheetScan::Formula => {
                formula = true;
                pending.clear();
            }
            SheetScan::NoFormula(ending) => {
                pending.push((sheet_part.clone(), PendingSheet::Ending(ending)));
            }
        }
    }
    if !formula {
        for (part, outcome) in pending {
            match outcome {
                PendingSheet::Missing => {}
                PendingSheet::Unreadable => book.notes.push(part_unreadable_note(&part)),
                PendingSheet::Ending(ending) => {
                    ending.report(&mut book.notes, &part);
                }
            }
        }
    }
    let shared = if formula {
        let shared_part = related_part(&rels, REL_SHARED_STRINGS)
            .unwrap_or_else(|| SHARED_STRINGS_PART.to_owned());
        match read_part(package, &shared_part, &mut book) {
            Some(xml) if !book.failed => {
                let (strings, ending) = shared_strings(&xml);
                if ending.report(&mut book.notes, &shared_part) {
                    Vec::new()
                } else {
                    strings
                }
            }
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    // A dynamic array is marked by the cell metadata record its anchor names, so the part is read
    // once for the whole workbook. A workbook with no formula reads none: an array formula is the
    // only thing the marker qualifies.
    let metadata = if formula {
        let metadata_part =
            related_part(&rels, REL_SHEET_METADATA).unwrap_or_else(|| METADATA_PART.to_owned());
        match read_part(package, &metadata_part, &mut book) {
            Some(xml) if !book.failed => {
                let (metadata, ending) = cell_metadata(&xml);
                if ending.report(&mut book.notes, &metadata_part) {
                    Metadata::default()
                } else {
                    metadata
                }
            }
            _ => Metadata::default(),
        }
    } else {
        Metadata::default()
    };
    if book.failed {
        return book;
    }

    let model_max = vocabulary().engine.formula_model_cells_max;
    let mut held = 0usize;
    for (index, (name, sheet_part, macro_sheet)) in entries.into_iter().enumerate() {
        let mut sheet = Sheet {
            name,
            part: sheet_part.clone(),
            macro_sheet,
            cells: HashMap::new(),
        };
        let mut too_large = false;
        if formula && let Some(xml) = read_part(package, &sheet_part, &mut book) {
            if book.failed {
                return book;
            }
            let held_before = held;
            let (bound, ending) =
                read_sheet(&xml, &shared, &metadata, &mut sheet, &mut held, model_max);
            too_large = bound;
            if ending.report(&mut book.notes, &sheet_part) {
                sheet.cells.clear();
                held = held_before;
                too_large = false;
            }
        }
        // A workbook with no formula reads no table either: a table is only ever what a formula
        // reads.
        if formula {
            match read_tables(package, index, &sheet_part, &mut book.notes) {
                Ok(tables) => book.tables.extend(tables),
                Err(error) => {
                    book.failed = true;
                    if let Some(note) = error.bound_note() {
                        book.notes.push(note);
                    }
                    return book;
                }
            }
        }
        book.by_name
            .insert(sheet.name.to_lowercase(), book.sheets.len());
        book.sheets.push(sheet);
        if too_large {
            book.too_large = true;
            break;
        }
    }
    book
}

/// One part's bytes, or `None` when the package does not hold it, cannot read it, or a bound
/// stopped the read.
fn read_part(package: &mut dyn Package, name: &str, book: &mut Book) -> Option<Vec<u8>> {
    match part_bytes(package, name, &mut book.notes) {
        Ok(bytes) => bytes,
        Err(error) => {
            book.failed = true;
            if let Some(note) = error.bound_note() {
                book.notes.push(note);
            }
            None
        }
    }
}

/// One part's bytes, noting the part when the archive cannot read it; a bound is the caller's to
/// refuse whole.
fn part_bytes(
    package: &mut dyn Package,
    name: &str,
    notes: &mut Vec<String>,
) -> Result<Option<Vec<u8>>, PackageError> {
    match package.part(name)? {
        Entry::Bytes(bytes) => Ok(Some(bytes)),
        Entry::Missing => Ok(None),
        Entry::Unreadable => {
            notes.push(part_unreadable_note(name));
            Ok(None)
        }
    }
}

/// What the pre-scan of a sheet part found when no formula was met.
enum PendingSheet {
    /// The package does not hold the sheet part.
    Missing,
    /// The package holds the sheet part but cannot read its entry.
    Unreadable,
    /// The sheet part states no formula, and its walk ended as `Ending` says.
    Ending(Ending),
}

/// One walk of a sheet part: it holds a formula, or it does not and its walk ended as stated.
enum SheetScan {
    Formula,
    NoFormula(Ending),
}

/// Scan `xml` once for a formula and, when none is met, for how the walk ended.
fn scan_sheet(xml: &[u8]) -> SheetScan {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        if let Event::Start(event) | Event::Empty(event) = &event
            && scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
            && event.local_name().as_ref() == "f"
        {
            return SheetScan::Formula;
        }
        if closes {
            scopes.close();
        }
        if matches!(event, Event::Eof) {
            break;
        }
        buffer.clear();
    }
    SheetScan::NoFormula(ending.finish(&scopes))
}

/// The one spelling of "does this part hold a formula": [`scan_sheet`] finds a formula element in
/// the spreadsheetml namespace, whatever prefix is in scope where the element stands.
pub(crate) fn holds_formula(xml: &[u8]) -> bool {
    matches!(scan_sheet(xml), SheetScan::Formula)
}

/// The workbook part, as the sheets, the names, the date system and the iteration settings it
/// states.
fn workbook(xml: &[u8]) -> (Workbook, Ending) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut workbook = Workbook::default();
    let mut current: Option<DefinedName> = None;
    let mut text = String::new();
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        match event {
            Event::Start(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "sheet" => workbook.sheets.push(sheet_entry(&scopes, &event)),
                        "workbookPr" => {
                            workbook.date1904 = attr(&scopes, &event, "date1904")
                                .as_deref()
                                .is_some_and(is_true);
                        }
                        "definedName" => {
                            text.clear();
                            current = defined_name(&scopes, &event);
                        }
                        "calcPr" => workbook.iterate = Some(iteration(&scopes, &event)),
                        _ => {}
                    }
                }
            }
            Event::Empty(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "sheet" => workbook.sheets.push(sheet_entry(&scopes, &event)),
                        "workbookPr" => {
                            workbook.date1904 = attr(&scopes, &event, "date1904")
                                .as_deref()
                                .is_some_and(is_true);
                        }
                        "definedName" => {
                            if let Some(name) = defined_name(&scopes, &event) {
                                workbook.names.push(name);
                            }
                        }
                        "calcPr" => workbook.iterate = Some(iteration(&scopes, &event)),
                        _ => {}
                    }
                }
            }
            Event::Text(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::CData(event) if current.is_some() => {
                text.push_str(&event.xml10_content());
            }
            Event::GeneralRef(event) if current.is_some() => append_entity(&mut text, &event),
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                    && event.local_name().as_ref() == "definedName"
                    && let Some(mut name) = current.take()
                {
                    name.text = unescaped_x_string(text.trim()).into_owned();
                    workbook.names.push(name);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if closes {
            scopes.close();
        }
        buffer.clear();
    }
    (workbook, ending.finish(&scopes))
}

/// What the workbook part states.
#[derive(Default)]
struct Workbook {
    sheets: Vec<SheetEntry>,
    names: Vec<DefinedName>,
    date1904: bool,
    iterate: Option<Iteration>,
}

/// One `<sheet>` element.
struct SheetEntry {
    name: String,
    id: String,
}

/// One `<sheet .../>` element's attributes.
fn sheet_entry(scopes: &Scopes, event: &BytesStart<'_>) -> SheetEntry {
    SheetEntry {
        name: unescaped_x_string(&attr(scopes, event, "name").unwrap_or_default()).into_owned(),
        id: rel_id(scopes, event).unwrap_or_default(),
    }
}

/// One `<definedName .../>` element, or `None` when it is a service name the format writes for
/// itself (`_xlnm.…`) or one longer than the engine reads.
fn defined_name(scopes: &Scopes, event: &BytesStart<'_>) -> Option<DefinedName> {
    let name = unescaped_x_string(&attr(scopes, event, "name")?).into_owned();
    if name.is_empty() || name.starts_with("_xlnm.") {
        return None;
    }
    if name.chars().count() > vocabulary().engine.formula_name_length_max {
        return None;
    }
    Some(DefinedName {
        name,
        scope: attr(scopes, event, "localSheetId").and_then(|id| id.trim().parse().ok()),
        text: String::new(),
    })
}

/// Excel's own iteration defaults, which a workbook that turns iteration on states only when it
/// wants something else: a hundred passes, and a thousandth of a unit as the largest change a pass
/// may leave and still count as settled.
const DEFAULT_ITERATION_COUNT: usize = 100;
const DEFAULT_ITERATION_DELTA: f64 = 0.001;

/// The iteration settings a `<calcPr>` states.
fn iteration(scopes: &Scopes, event: &BytesStart<'_>) -> Iteration {
    let enabled = attr(scopes, event, "iterate")
        .as_deref()
        .is_some_and(is_true);
    let count = attr(scopes, event, "iterateCount")
        .and_then(|count| count.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_ITERATION_COUNT);
    let delta = attr(scopes, event, "iterateDelta")
        .and_then(|delta| delta.trim().parse::<f64>().ok())
        .filter(|delta| delta.is_finite())
        .unwrap_or(DEFAULT_ITERATION_DELTA);
    Iteration {
        enabled,
        count,
        delta,
    }
}

/// The part a relationship whose type ends with `suffix` names, resolved against `xl/`.
fn related_part(rels: &[Relationship], suffix: &str) -> Option<String> {
    crate::package::rels::target_where(rels, "xl/", |kind| kind.ends_with(suffix))
}

/// The shared-string table: one string per `<si>`, the phonetic runs a part states skipped.
fn shared_strings(xml: &[u8]) -> (Vec<String>, Ending) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut strings = Vec::new();
    let mut current: Option<String> = None;
    let mut phonetic = 0usize;
    let mut in_text = false;
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        match event {
            Event::Start(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "si" => current = Some(String::new()),
                        "rPh" => phonetic += 1,
                        "t" => in_text = true,
                        _ => {}
                    }
                }
            }
            Event::Empty(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                    && event.local_name().as_ref() == "si"
                {
                    strings.push(String::new());
                }
            }
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "si" => strings.push(current.take().unwrap_or_default()),
                        "rPh" => phonetic = phonetic.saturating_sub(1),
                        "t" => in_text = false,
                        _ => {}
                    }
                }
            }
            Event::Text(event) => {
                if in_text
                    && phonetic == 0
                    && let Some(current) = &mut current
                {
                    current.push_str(&event.xml10_content());
                }
            }
            Event::CData(event) => {
                if in_text
                    && phonetic == 0
                    && let Some(current) = &mut current
                {
                    current.push_str(&event.xml10_content());
                }
            }
            Event::GeneralRef(event) => {
                if in_text
                    && phonetic == 0
                    && let Some(current) = &mut current
                {
                    append_entity(current, &event);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if closes {
            scopes.close();
        }
        buffer.clear();
    }
    (strings, ending.finish(&scopes))
}

/// The workbook's cell metadata: which cells' metadata records name a dynamic array.
///
/// A cell's `cm` attribute names a record of the part's `cellMetadata` list, whose `rc` entries name
/// a metadata type and one of that type's `futureMetadata` entries. A record of type `XLDAPR` — or
/// one whose future metadata carries the dynamic-array properties — is the marker that makes the
/// array formula on that cell a dynamic one. A package that states no metadata part, or whose `cm`
/// names no such record, states a legacy array formula.
#[derive(Debug, Default)]
struct Metadata {
    /// The type names `metadataTypes` states, in order.
    types: Vec<String>,
    /// For each type index, whether each of its future-metadata entries states dynamic-array
    /// properties.
    dynamic: Vec<Vec<bool>>,
    /// Each cell-metadata record's `(type, future)` pairs, in the order the part states them.
    records: Vec<Vec<(usize, usize)>>,
}

impl Metadata {
    /// Whether the cell-metadata record `cm` names — a one-based index, as Office writes it — marks
    /// a dynamic array.
    fn dynamic(&self, cm: u32) -> bool {
        let index = usize::try_from(cm).ok().and_then(|cm| cm.checked_sub(1));
        index
            .and_then(|index| self.records.get(index))
            .is_some_and(|records| {
                records.iter().any(|&(kind, future)| {
                    self.types
                        .get(kind)
                        .is_some_and(|name| name.eq_ignore_ascii_case("XLDAPR"))
                        || self
                            .dynamic
                            .get(kind)
                            .and_then(|entries| entries.get(future))
                            .copied()
                            .unwrap_or(false)
                })
            })
    }
}

/// The cell metadata part: the metadata types it states, the dynamic-array properties among their
/// future metadata, and each cell-metadata record's references.
#[expect(
    clippy::too_many_lines,
    reason = "one part's three lists are read in one pass, and splitting it would keep a second \
              copy of the section a record belongs to"
)]
fn cell_metadata(xml: &[u8]) -> (Metadata, Ending) {
    /// Which list of `bk` entries the walk is inside.
    enum Section {
        Future(usize),
        Cells,
    }
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut metadata = Metadata::default();
    let mut section: Option<Section> = None;
    let mut entry = false;
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(event) | Event::Empty(event) => {
                // `dynamicArrayProperties` is the one element whose local name alone decides: Office
                // spells its namespace with `xlrd` or `xda`, and only the first is the vocabulary's
                // conventional prefix, so a part may write the other. It stands in the cell-metadata
                // registry, which the page view never draws, so the reading and the page cannot
                // disagree about it.
                let recognised = scopes.namespace(event.name().as_ref()) == Some("spreadsheetml")
                    || event.local_name().as_ref() == "dynamicArrayProperties";
                if recognised {
                    match event.local_name().as_ref() {
                        "metadataType" => metadata
                            .types
                            .push(attr(&scopes, &event, "name").unwrap_or_default()),
                        "futureMetadata" => {
                            let name = attr(&scopes, &event, "name").unwrap_or_default();
                            let kind = metadata
                                .types
                                .iter()
                                .position(|type_name| type_name.eq_ignore_ascii_case(&name));
                            if let Some(kind) = kind
                                && metadata.dynamic.len() <= kind
                            {
                                metadata.dynamic.resize(kind.saturating_add(1), Vec::new());
                            }
                            // A self-closing element holds no entries, so its section ends where it
                            // stands.
                            section = if empty {
                                None
                            } else {
                                kind.map(Section::Future)
                            };
                        }
                        "cellMetadata" => {
                            section = (!empty).then_some(Section::Cells);
                        }
                        // The value-metadata list is not the cell-metadata one: a record there names
                        // no cell, so none of it may stand where a `cm` looks.
                        "valueMetadata" => section = None,
                        "bk" => match section {
                            Some(Section::Cells) => metadata.records.push(Vec::new()),
                            Some(Section::Future(kind)) => {
                                if empty {
                                    if let Some(entries) = metadata.dynamic.get_mut(kind) {
                                        entries.push(false);
                                    }
                                } else {
                                    entry = false;
                                }
                            }
                            None => {}
                        },
                        "rc" => {
                            // `t` names the type one-based, as Office writes it; `v` names the entry
                            // of that type's future metadata zero-based.
                            let kind = attr(&scopes, &event, "t")
                                .and_then(|t| t.trim().parse::<usize>().ok());
                            let future = attr(&scopes, &event, "v")
                                .and_then(|v| v.trim().parse::<usize>().ok());
                            if let (Some(Section::Cells), Some(record), Some(kind), Some(future)) =
                                (&section, metadata.records.last_mut(), kind, future)
                            {
                                record.push((kind.saturating_sub(1), future));
                            }
                        }
                        "dynamicArrayProperties" => {
                            if matches!(section, Some(Section::Future(_))) {
                                entry = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "bk" => {
                            if let Some(Section::Future(kind)) = section
                                && let Some(entries) = metadata.dynamic.get_mut(kind)
                            {
                                entries.push(entry);
                                entry = false;
                            }
                        }
                        "futureMetadata" | "cellMetadata" => section = None,
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if closes {
            scopes.close();
        }
        buffer.clear();
    }
    (metadata, ending.finish(&scopes))
}

/// Read one sheet's cells into `sheet`, holding the workbook to `max` cells across every sheet
/// read so far: the walk stops the moment `held` passes it, so a part stating millions of cells
/// costs the cells the bound allows and no more. Answers whether the bound was passed and how the
/// walk ended.
#[expect(
    clippy::too_many_lines,
    reason = "one walk over one part; splitting it would thread a dozen pieces of walk state through a struct that exists only for this function"
)]
fn read_sheet(
    xml: &[u8],
    shared: &[String],
    metadata: &Metadata,
    sheet: &mut Sheet,
    held: &mut usize,
    max: usize,
) -> (bool, Ending) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut state: Option<CellState> = None;
    let mut row = 0u32;
    let mut next_column = 0u32;
    let mut in_value = false;
    let mut in_text = false;
    let mut in_formula = false;
    let mut masters: HashMap<String, (u32, u32)> = HashMap::new();
    let mut too_large = false;
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        match event {
            Event::Start(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "row" => {
                            row = attr(&scopes, &event, "r")
                                .and_then(|number| number.trim().parse().ok())
                                .unwrap_or_else(|| row.saturating_add(1));
                            next_column = 0;
                        }
                        "c" => {
                            state = Some(CellState::start(&scopes, &event, row, &mut next_column));
                        }
                        "v" => in_value = true,
                        "f" => {
                            in_formula = true;
                            if let Some(state) = &mut state {
                                state.start_formula(&scopes, &event);
                            }
                        }
                        "t" => in_text = true,
                        _ => {}
                    }
                }
            }
            Event::Empty(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "row" => {
                            row = attr(&scopes, &event, "r")
                                .and_then(|number| number.trim().parse().ok())
                                .unwrap_or_else(|| row.saturating_add(1));
                            next_column = 0;
                        }
                        "c" => {
                            let empty = CellState::start(&scopes, &event, row, &mut next_column);
                            if let Some((position, cell)) = empty.finish(shared, metadata) {
                                sheet.cells.insert(position, cell);
                                *held = held.saturating_add(1);
                                if *held > max {
                                    too_large = true;
                                    break;
                                }
                            }
                        }
                        "f" => {
                            if let Some(state) = &mut state {
                                state.start_formula(&scopes, &event);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::Text(event) => {
                if let Some(state) = &mut state {
                    state.append(&event.xml10_content(), in_formula, in_value || in_text);
                }
            }
            Event::CData(event) => {
                if let Some(state) = &mut state {
                    state.append(&event.xml10_content(), in_formula, in_value || in_text);
                }
            }
            Event::GeneralRef(event) => {
                if let Some(state) = &mut state {
                    if in_formula {
                        append_entity(&mut state.formula, &event);
                    } else if in_value || in_text {
                        append_entity(&mut state.value, &event);
                    }
                }
            }
            Event::End(event) => {
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") {
                    match event.local_name().as_ref() {
                        "v" => in_value = false,
                        "t" => in_text = false,
                        "f" => in_formula = false,
                        "c" => {
                            if let Some(state) = state.take() {
                                // The cell that states the group's area is its master; a follower
                                // states the group's index and nothing else.
                                let master = (state.formula_kind.as_deref() == Some("shared")
                                    && state.reference.is_some())
                                .then(|| (state.si.clone(), state.position));
                                if let Some((position, cell)) = state.finish(shared, metadata) {
                                    if let Some((Some(si), master)) = master {
                                        masters.insert(si, master);
                                    }
                                    sheet.cells.insert(position, cell);
                                    *held = held.saturating_add(1);
                                    if *held > max {
                                        too_large = true;
                                        break;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if closes {
            scopes.close();
        }
        buffer.clear();
    }
    if too_large {
        return (true, ending);
    }
    // A shared formula's followers are translated from the master's text, which the part may state
    // after them.
    let texts: HashMap<(u32, u32), String> = sheet
        .cells
        .iter()
        .filter_map(|(position, cell)| {
            let formula = cell.formula.as_ref()?;
            Some((*position, formula.text.clone()))
        })
        .collect();
    for (position, cell) in &mut sheet.cells {
        let Some(formula) = &mut cell.formula else {
            continue;
        };
        let Some(shared) = &formula.shared else {
            continue;
        };
        if shared.master.is_some() {
            continue;
        }
        let Some(master) = masters.get(&shared.si).copied() else {
            // A follower naming a group the part never states reads as text this engine cannot
            // parse, which is the syntax reason rather than a silently empty cell.
            formula.text.clear();
            continue;
        };
        if master == *position {
            continue;
        }
        let text = texts.get(&master).cloned().unwrap_or_default();
        let rows = i64::from(position.1) - i64::from(master.1);
        let cols = i64::from(position.0) - i64::from(master.0);
        formula.text = refs::shift_formula(&text, rows, cols);
        formula.shared = Some(Shared {
            master: Some(master),
            ..shared.clone()
        });
    }
    (false, ending.finish(&scopes))
}

/// One cell as the walk reads it.
struct CellState {
    position: (u32, u32),
    kind: Option<String>,
    value: String,
    formula: String,
    formula_kind: Option<String>,
    si: Option<String>,
    reference: Option<String>,
    two_d: bool,
    row_input: bool,
    r1: Option<String>,
    r2: Option<String>,
    has_formula: bool,
    /// The cell metadata record the `cm` attribute names, which is where a dynamic array's marker
    /// lives.
    metadata: Option<u32>,
}

impl CellState {
    /// A cell the walk has just opened.
    fn start(scopes: &Scopes, event: &BytesStart<'_>, row: u32, next_column: &mut u32) -> Self {
        let (column, row) = attr(scopes, event, "r")
            .as_deref()
            .and_then(refs::parse_cell_ref)
            .and_then(|cell| cell.column.zip(cell.row))
            .unwrap_or_else(|| {
                *next_column = next_column.saturating_add(1);
                (*next_column, row)
            });
        *next_column = column;
        Self {
            position: (column, row),
            kind: attr(scopes, event, "t"),
            value: String::new(),
            formula: String::new(),
            formula_kind: None,
            si: None,
            reference: None,
            two_d: false,
            row_input: false,
            r1: None,
            r2: None,
            has_formula: false,
            metadata: attr(scopes, event, "cm").and_then(|index| index.trim().parse().ok()),
        }
    }

    /// Add a text run the walk found, to the formula or to the value it belongs to.
    fn append(&mut self, chunk: &str, in_formula: bool, in_value: bool) {
        if in_formula {
            self.formula.push_str(chunk);
        } else if in_value {
            self.value.push_str(chunk);
        }
    }

    /// The `<f>` element the cell states.
    fn start_formula(&mut self, scopes: &Scopes, event: &BytesStart<'_>) {
        self.has_formula = true;
        self.formula_kind = attr(scopes, event, "t");
        self.si = attr(scopes, event, "si");
        self.reference = attr(scopes, event, "ref");
        self.two_d = attr(scopes, event, "dt2D").as_deref().is_some_and(is_true);
        self.row_input = attr(scopes, event, "dtr").as_deref().is_some_and(is_true);
        self.r1 = attr(scopes, event, "r1");
        self.r2 = attr(scopes, event, "r2");
    }

    /// The cell the walk has closed, or `None` when it states neither a value nor a formula.
    fn finish(self, shared: &[String], metadata: &Metadata) -> Option<((u32, u32), Cell)> {
        let kind = CellKind::of(self.kind.as_deref());
        let stated = parse_value(kind, &self.value, shared);
        let formula = self.has_formula.then(|| {
            let array = self
                .reference
                .as_deref()
                .and_then(refs::parse_area)
                .filter(|_| self.formula_kind.as_deref() == Some("array"));
            let data_table = self
                .reference
                .as_deref()
                .and_then(refs::parse_area)
                .filter(|_| self.formula_kind.as_deref() == Some("dataTable"))
                .map(|area| DataTable {
                    area,
                    two_d: self.two_d,
                    row_input: self.row_input,
                    r1: self.r1.clone(),
                    r2: self.r2.clone(),
                });
            let shared_formula = (self.formula_kind.as_deref() == Some("shared")).then(|| Shared {
                si: self.si.clone().unwrap_or_default(),
                master: None,
            });
            FormulaCell {
                text: unescaped_x_string(self.formula.trim()).into_owned(),
                shared: shared_formula,
                dynamic: array.is_some()
                    && self.metadata.is_some_and(|record| metadata.dynamic(record)),
                array,
                data_table,
                table: self.formula_kind.as_deref() == Some("dataTable"),
            }
        });
        if stated.is_none() && formula.is_none() {
            return None;
        }
        Some((self.position, Cell { stated, formula }))
    }
}

impl CellKind {
    /// The kind a `t` attribute states.
    fn of(kind: Option<&str>) -> Self {
        match kind {
            Some("s") => Self::SharedString,
            Some("str" | "inlineStr") => Self::Text,
            Some("b") => Self::Bool,
            Some("e") => Self::Error,
            Some("d") => Self::Date,
            _ => Self::Number,
        }
    }
}

/// The value a cell's text states under its kind. The text is read with the format's `_xHHHH_`
/// escape undone before anything is parsed, so the computation reads what the page and the reading
/// show.
fn parse_value(kind: CellKind, text: &str, shared: &[String]) -> Option<Value> {
    let text = unescaped_x_string(text);
    let text = text.as_ref();
    match kind {
        CellKind::SharedString => {
            let index = text.trim().parse::<usize>().ok()?;
            Some(shared.get(index).map_or(Value::Empty, |string| {
                Value::Text(unescaped_x_string(string).into_owned())
            }))
        }
        CellKind::Text | CellKind::Date => Some(Value::Text(text.to_owned())),
        CellKind::Bool => {
            let text = text.trim();
            (!text.is_empty()).then(|| Value::Bool(is_true(text)))
        }
        CellKind::Error => Some(Value::Error(
            super::Error::from_literal(text.trim()).unwrap_or(super::Error::Value),
        )),
        CellKind::Number => {
            let text = text.trim();
            if text.is_empty() {
                return None;
            }
            text.parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(Value::Number)
        }
    }
}

/// Read the tables a sheet's relationships name.
fn read_tables(
    package: &mut dyn Package,
    index: usize,
    sheet_part: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<Table>, PackageError> {
    let rels_part = rels_part_for(sheet_part);
    let Some(xml) = part_bytes(package, &rels_part, notes)? else {
        return Ok(Vec::new());
    };
    let rels = match crate::package::rels::parse(&xml) {
        Ok(declared) => {
            crate::support::note_ending(notes, &rels_part, declared.cut, declared.lost_chunk);
            declared.entries.unwrap_or_default()
        }
        Err(fault) => {
            notes.push(part_note(&rels_part, &fault));
            return Ok(Vec::new());
        }
    };
    let mut tables = Vec::new();
    for relationship in rels {
        if !relationship.kind.ends_with(REL_TABLE) {
            continue;
        }
        let target = resolve_part(part_directory(sheet_part), &relationship.target);
        let Some(xml) = part_bytes(package, &target, notes)? else {
            continue;
        };
        let (value, ending) = table(&xml, index);
        if ending.report(notes, &target) {
            continue;
        }
        if let Some(table) = value {
            tables.push(table);
        }
    }
    Ok(tables)
}

/// One `<table>` element and its columns.
fn table(xml: &[u8], index: usize) -> (Option<Table>, Ending) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = Scopes::new();
    let mut name = None;
    let mut area = None;
    let mut totals = None;
    let mut columns = Vec::new();
    let mut ending = Ending::default();
    loop {
        let event = match next_event(&mut reader, &mut buffer) {
            Ok(Some(event)) => event,
            Ok(None) => {
                ending.lost_chunk = true;
                continue;
            }
            Err(error) if xml_cut_short(&error) => {
                ending.cut = true;
                break;
            }
            Err(error) => {
                ending.fault = Some(crate::names::Fault::Malformed(fault_text(&error)));
                break;
            }
        };
        let closes = match scopes.note(&event) {
            Ok(closes) => closes,
            Err(fault) => {
                ending.fault = Some(fault);
                break;
            }
        };
        match event {
            Event::Start(event) | Event::Empty(event)
                if scopes.namespace(event.name().as_ref()) == Some("spreadsheetml") =>
            {
                match event.local_name().as_ref() {
                    "table" => {
                        name = attr(&scopes, &event, "displayName")
                            .or_else(|| attr(&scopes, &event, "name"))
                            .map(|name| unescaped_x_string(&name).into_owned());
                        area = attr(&scopes, &event, "ref")
                            .as_deref()
                            .and_then(refs::parse_area);
                        totals = attr(&scopes, &event, "totalsRowCount")
                            .and_then(|count| count.trim().parse::<u32>().ok());
                    }
                    "tableColumn" => {
                        if let Some(column) = attr(&scopes, &event, "name") {
                            columns.push(unescaped_x_string(&column).into_owned());
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if closes {
            scopes.close();
        }
        buffer.clear();
    }
    let ending = ending.finish(&scopes);
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return (None, ending);
    };
    let Some(area) = area else {
        return (None, ending);
    };
    (
        Some(Table {
            name,
            sheet: index,
            area,
            columns,
            totals,
        }),
        ending,
    )
}

/// Resolve one XML entity reference (`&amp;`, `&#x41;`) in text. An unresolvable reference is
/// dropped rather than aborting the whole part.
fn append_entity(text: &mut String, reference: &BytesRef<'_>) {
    if let Some(resolved) = quick_xml::escape::resolve_predefined_entity(reference.as_ref()) {
        text.push_str(resolved);
        return;
    }
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        text.push(character);
    }
}

#[cfg(test)]
mod tests {
    use super::{Book, Package};
    use crate::formula::Value;
    use crate::package::Entry;
    use std::collections::HashMap;

    /// A package built in memory: the parts it holds, by name.
    struct Map(HashMap<String, Vec<u8>>);

    impl Map {
        /// A package of the parts it is given.
        fn new(parts: &[(&str, &str)]) -> Self {
            Self(
                parts
                    .iter()
                    .map(|(name, xml)| ((*name).to_owned(), xml.as_bytes().to_vec()))
                    .collect(),
            )
        }
    }

    impl Package for Map {
        fn part(&mut self, name: &str) -> Result<Entry, crate::package::PackageError> {
            Ok(self
                .0
                .get(name)
                .cloned()
                .map_or(Entry::Missing, Entry::Bytes))
        }

        fn names(&mut self) -> Vec<String> {
            let mut names: Vec<String> = self.0.keys().cloned().collect();
            names.sort();
            names
        }
    }

    /// The workbook the parts describe.
    fn read(parts: &[(&str, &str)]) -> Book {
        super::read(&mut Map::new(parts))
    }

    /// A workbook of one sheet, its cells written as the part states them.
    fn one_sheet(cells: &str) -> Vec<(&'static str, String)> {
        vec![
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets><calcPr iterate="1" iterateCount="7" iterateDelta="0.25"/></workbook>"#.to_owned(),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.to_owned(),
            ),
            (
                "xl/worksheets/sheet1.xml",
                format!(
                    r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>{cells}</sheetData></worksheet>"#
                ),
            ),
        ]
    }

    /// The same parts as slices, for [`read`].
    fn borrowed<'a>(parts: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
        parts
            .iter()
            .map(|(name, xml)| (*name, xml.as_str()))
            .collect()
    }

    #[test]
    fn a_workbook_reads_its_sheets_its_names_and_its_iteration_settings() {
        let parts = vec![
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr date1904="1"/><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="Rate">0.2</definedName><definedName name="_xlnm.Print_Area">Data!$A$1:$B$2</definedName><definedName name="Local" localSheetId="0">7</definedName><definedName name="_x0047_reeting">"a_x0001_b"</definedName></definedNames><calcPr iterate="1" iterateCount="7" iterateDelta="0.25"/></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>2</v></c><c r="B1"><f>A1*2</f><v>4</v></c></row></sheetData></worksheet>"#,
            ),
        ];
        let book = read(&parts);
        assert_eq!(book.sheets.len(), 1);
        assert_eq!(book.sheets[0].name, "Data");
        assert!(book.date1904);
        assert_eq!(book.names.len(), 3);
        assert_eq!(book.names[0].name, "Rate");
        assert_eq!(book.names[1].scope, Some(0));
        // A name and its body are read with the part's escapes undone, so a formula that refers to
        // the name and the text the name stands for are both the text the file states.
        assert_eq!(book.names[2].name, "Greeting");
        assert_eq!(book.names[2].text, "\"a\u{1}b\"");
        let iteration = book.iterate.expect("calcPr states iteration");
        assert!(iteration.enabled);
        assert_eq!(iteration.count, 7);
        assert_eq!(
            book.sheets[0]
                .cells
                .get(&(1, 1))
                .and_then(|cell| cell.stated.clone()),
            Some(Value::Number(2.0))
        );
    }

    #[test]
    fn a_shared_formula_is_translated_for_its_followers() {
        let parts = one_sheet(
            r#"<row r="1"><c r="A1"><f t="shared" si="0" ref="A1:A2">B1+$C$1</f><v>1</v></c></row><row r="2"><c r="A2"><f t="shared" si="0"/><v>2</v></c></row>"#,
        );
        let book = read(&borrowed(&parts));
        let follower = book.sheets[0]
            .cells
            .get(&(1, 2))
            .and_then(|cell| cell.formula.as_ref())
            .expect("the follower");
        assert_eq!(follower.text, "B2+$C$1");
        assert_eq!(
            follower.shared.as_ref().and_then(|shared| shared.master),
            Some((1, 1))
        );
    }

    #[test]
    fn a_shared_formula_with_no_master_is_left_unreadable() {
        let parts = one_sheet(r#"<row r="1"><c r="A1"><f t="shared" si="9"/><v>1</v></c></row>"#);
        let book = read(&borrowed(&parts));
        let follower = book.sheets[0]
            .cells
            .get(&(1, 1))
            .and_then(|cell| cell.formula.as_ref())
            .expect("the cell");
        assert_eq!(follower.text, "");
    }

    #[test]
    fn a_shared_string_cell_reads_the_table() {
        let mut parts = one_sheet(
            r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><f>A1</f><v>0</v></c></row>"#,
        );
        parts.push((
            "xl/sharedStrings.xml",
            r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>hello</t></si><si><r><t>wor</t></r><r><t>ld</t></r><rPh><t>ignored</t></rPh></si></sst>"#.to_owned(),
        ));
        let book = read(&borrowed(&parts));
        assert_eq!(
            book.sheets[0]
                .cells
                .get(&(1, 1))
                .and_then(|cell| cell.stated.clone()),
            Some(Value::Text("hello".to_owned()))
        );
    }

    /// A value a part carries as `_xHHHH_` is read with the escape undone before it is parsed: a
    /// text reads as the character itself, a number as the number, a boolean as the boolean — and a
    /// text that spells the escape reads as the text it is.
    #[test]
    fn a_text_stating_an_escaped_character_reads_as_the_character() {
        let mut parts = one_sheet(
            r#"<row r="1"><c r="A1" t="str"><v>a_x0001_b</v></c><c r="B1" t="s"><v>0</v></c><c r="C1"><f>A1&amp;"x"</f></c><c r="D1"><f>"a_x0001_b"</f></c><c r="E1"><v>_x0031_</v></c><c r="F1" t="b"><v>_x0031_</v></c><c r="G1"><f>"a_x000A_b"</f></c></row>"#,
        );
        parts.push((
            "xl/sharedStrings.xml",
            r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>_x005F_x0001_</t></si></sst>"#.to_owned(),
        ));
        let book = read(&borrowed(&parts));
        let stated = |column| {
            book.sheets[0]
                .cells
                .get(&(column, 1))
                .and_then(|cell| cell.stated.clone())
        };
        assert_eq!(stated(1), Some(Value::Text("a\u{1}b".to_owned())));
        assert_eq!(stated(2), Some(Value::Text("_x0001_".to_owned())));
        // A number and a boolean are parsed from the text with the escape undone, so the
        // computation reads the value the page and the reading show.
        assert_eq!(stated(5), Some(Value::Number(1.0)));
        assert_eq!(stated(6), Some(Value::Bool(true)));
        // A formula's text is read with the same escape undone, so the formula that spells a
        // character states that character — a line break included, which the engine keeps and only
        // a printed line folds.
        let formula = book.sheets[0]
            .cells
            .get(&(4, 1))
            .and_then(|cell| cell.formula.as_ref());
        assert_eq!(
            formula.map(|formula| formula.text.as_str()),
            Some("\"a\u{1}b\"")
        );
        // A line break the escape names is a line break in the text the engine works with.
        let folded = book.sheets[0]
            .cells
            .get(&(7, 1))
            .and_then(|cell| cell.formula.as_ref());
        assert_eq!(
            folded.map(|formula| formula.text.as_str()),
            Some("\"a\nb\"")
        );
    }

    #[test]
    fn a_macro_sheet_and_a_macro_project_are_recognized() {
        let parts = vec![
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Macro1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/xlMacrosheet" Target="macrosheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/macrosheets/sheet1.xml",
                r#"<?xml version="1.0"?><macrosheet><sheetData/></macrosheet>"#,
            ),
            ("xl/vbaProject.bin", ""),
            ("xl/externalLinks/externalLink1.xml", "<externalLink/>"),
        ];
        let book = read(&parts);
        assert!(book.has_macros);
        assert!(book.sheets[0].macro_sheet);
    }

    #[test]
    fn a_table_is_read_from_the_sheets_relationships() {
        // The sheet states a formula, because a workbook with no formula reads no table.
        let mut parts = one_sheet(r#"<row r="1"><c r="A1"><f>1</f><v>1</v></c></row>"#);
        parts.push((
            "xl/worksheets/_rels/sheet1.xml.rels",
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#.to_owned(),
        ));
        parts.push((
            "xl/tables/table1.xml",
            r#"<?xml version="1.0"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" name="Table1" displayName="Table_x0031_" ref="A1:B2" totalsRowCount="1"><tableColumns count="2"><tableColumn name="Name"/><tableColumn name="_x0041_"/></tableColumns></table>"#.to_owned(),
        ));
        let book = read(&borrowed(&parts));
        assert_eq!(book.tables.len(), 1);
        assert_eq!(book.tables[0].name, "Table1");
        // A table's own name and its columns are read with the part's escapes undone, which is
        // what a structured reference in a formula is matched against.
        assert_eq!(
            book.tables[0].columns,
            vec!["Name".to_owned(), "A".to_owned()]
        );
        assert_eq!(book.tables[0].totals, Some(1));
    }

    #[test]
    fn a_workbook_with_no_formula_is_read_as_its_sheets_and_no_cells() {
        let parts =
            one_sheet(r#"<row r="1"><c r="A1"><v>2</v></c><c r="B1" t="s"><v>0</v></c></row>"#);
        let book = read(&borrowed(&parts));
        assert_eq!(book.sheets.len(), 1);
        assert_eq!(book.sheets[0].name, "Data");
        assert_eq!(book.sheets[0].part, "xl/worksheets/sheet1.xml");
        assert!(book.sheets[0].cells.is_empty());
        assert!(!book.too_large);
    }

    /// An array formula's rectangle is read from the `ref` it states, and the kind from the cell
    /// metadata record its anchor names: a record of the dynamic-array type makes it a dynamic one,
    /// and a rectangle with no such record is the range a legacy array formula was entered over.
    #[test]
    fn an_array_formulas_kind_is_read_from_its_cells_metadata() {
        let mut parts = one_sheet(concat!(
            "<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A2\">B1:B2*2</f><v>2</v></c></row>",
            "<row r=\"2\"><c r=\"A2\"><v>4</v></c></row>",
            "<row r=\"3\"><c r=\"A3\" cm=\"1\"><f t=\"array\" ref=\"A3:A4\">SEQUENCE(2)</f><v>1</v></c></row>",
            "<row r=\"4\"><c r=\"A4\"><v>2</v></c></row>",
        ));
        parts.push((
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata" Target="metadata.xml"/></Relationships>"#.to_owned(),
        ));
        parts.push((
            "xl/metadata.xml",
            r#"<?xml version="1.0"?><metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><metadataTypes count="1"><metadataType name="XLDAPR"/></metadataTypes><futureMetadata name="XLDAPR" count="1"><bk><extLst><ext uri="{x}"><xlrd:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata><cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata></metadata>"#.to_owned(),
        ));
        let book = read(&borrowed(&parts));
        let formula = |row| {
            book.sheets[0]
                .cells
                .get(&(1, row))
                .and_then(|cell| cell.formula.as_ref())
                .expect("the cell states a formula")
        };
        assert_eq!(formula(1).text, "B1:B2*2");
        assert!(
            !formula(1).dynamic,
            "a rectangle without the marker is legacy"
        );
        assert!(formula(3).dynamic, "the marker makes it a dynamic array");
        // The cells the rectangle covers state a value and no formula of their own.
        for row in [2, 4] {
            let cell = book.sheets[0].cells.get(&(1, row)).expect("a cell");
            assert!(cell.formula.is_none(), "row {row}");
        }
    }

    /// Only the dynamic-array record marks a dynamic array: a cell metadata record of another type
    /// leaves the array a legacy one, as does a `cm` the part states no record for.
    #[test]
    fn a_cell_metadata_record_of_another_type_marks_no_dynamic_array() {
        let (metadata, _) = super::cell_metadata(
            br#"<?xml version="1.0"?><metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
                <metadataTypes count="2"><metadataType name="XLRICHVALUE"/><metadataType name="XLDAPR"/></metadataTypes>
                <futureMetadata name="XLDAPR" count="1"><bk><extLst><ext uri="{x}"><xlrd:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata>
                <cellMetadata count="2"><bk><rc t="1" v="0"/></bk><bk><rc t="2" v="0"/></bk></cellMetadata>
            </metadata>"#,
        );
        assert!(!metadata.dynamic(1), "a rich value is not a dynamic array");
        assert!(metadata.dynamic(2), "the XLDAPR record is");
        assert!(!metadata.dynamic(0), "a record no cell states is nobody's");
        assert!(
            !metadata.dynamic(3),
            "a record past the part's own is nobody's"
        );
    }

    /// A `bk` of the value-metadata list is no cell-metadata record: a `cm` that reaches past the
    /// part's cell records resolves to nothing rather than to a value record, which would turn an
    /// array the file did not mark into a dynamic one.
    #[test]
    fn a_value_metadata_record_is_no_cell_metadata_record() {
        let (metadata, _) = super::cell_metadata(
            br#"<?xml version="1.0"?><metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
                <metadataTypes count="1"><metadataType name="XLDAPR"/></metadataTypes>
                <futureMetadata name="XLDAPR" count="1"><bk><extLst><ext uri="{x}"><xlrd:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata>
                <cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata>
                <valueMetadata count="1"><bk><rc t="1" v="0"/></bk></valueMetadata>
            </metadata>"#,
        );
        assert!(metadata.dynamic(1), "the cell record is a dynamic array's");
        assert!(!metadata.dynamic(2), "the value record is nobody's cell");
        // An empty list of cell records and a value-metadata list state no record either.
        let (metadata, _) = super::cell_metadata(
            br#"<?xml version="1.0"?><metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
                <metadataTypes count="1"><metadataType name="XLDAPR"/></metadataTypes>
                <cellMetadata count="0"/>
                <valueMetadata count="1"><bk><rc t="1" v="0"/></bk></valueMetadata>
            </metadata>"#,
        );
        assert!(!metadata.dynamic(1), "a value record names no cell");
    }

    #[test]
    fn a_workbook_holding_one_formula_is_read_whole() {
        let parts = one_sheet(
            r#"<row r="1"><c r="A1"><v>2</v></c><c r="B1"><f>A1*2</f><v>4</v></c></row>"#,
        );
        let book = read(&borrowed(&parts));
        assert_eq!(book.sheets[0].cells.len(), 2);
        assert_eq!(
            book.sheets[0]
                .cells
                .get(&(2, 1))
                .and_then(|cell| cell.formula.as_ref())
                .map(|formula| formula.text.as_str()),
            Some("A1*2")
        );
    }

    #[test]
    fn a_package_with_no_workbook_reads_as_an_empty_one() {
        let book = read(&[]);
        assert!(book.sheets.is_empty());
        assert!(!book.has_macros);
    }

    #[test]
    fn a_formula_is_found_by_its_namespace_whatever_prefix_the_sheet_spells() {
        // A sheet stating the spreadsheetml namespace under another prefix holds its formulas as
        // much as one spelling the conventional default does.
        assert!(super::holds_formula(
            br#"<s:worksheet xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:sheetData><s:row><s:c><s:f>SUM(A1:A2)</s:f></s:c></s:row></s:sheetData></s:worksheet>"#
        ));
        assert!(super::holds_formula(
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row><c><f>SUM(A1:A2)</f></c></row></sheetData></worksheet>"#
        ));
        // A root may bind the namespace to more than one prefix: a formula spelled with the last of
        // them is one too, whatever the count of declarations above it.
        assert!(super::holds_formula(
            br#"<worksheet xmlns="urn:foreign" xmlns:a="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:b="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><b:sheetData><b:row><b:c><b:f>SUM(A1:A2)</b:f></b:c></b:row></b:sheetData></worksheet>"#
        ));
        // A styles part's `<fill>` and `<font>` are not formulas, whatever letters they begin with,
        // and a sheet in a namespace the engine does not state states none this engine computes.
        assert!(!super::holds_formula(
            br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fills><fill><patternFill/></fill></fills><fonts><font/></fonts></styleSheet>"#
        ));
        assert!(!super::holds_formula(
            br#"<worksheet xmlns="urn:foreign"><sheetData><row><c><f>1+1</f></c></row></sheetData></worksheet>"#
        ));
        // A prefix bound below the root is in scope for the formula under it.
        assert!(super::holds_formula(
            br#"<worksheet xmlns:s="urn:foreign"><s:sheetData xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:row><s:c><s:f>1+1</s:f></s:c></s:row></s:sheetData></worksheet>"#
        ));
    }

    #[test]
    fn the_model_bound_stops_the_walk_at_the_cell_it_allows() {
        // Five cells against a bound of two: the walk stops at the third, so a part stating
        // millions costs the bound and no more.
        let xml = br#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c><c r="C1"><v>3</v></c><c r="D1"><v>4</v></c><c r="E1"><v>5</v></c></row></sheetData></worksheet>"#;
        let mut sheet = super::Sheet::default();
        let mut held = 0usize;
        let (too_large, _) = super::read_sheet(
            xml,
            &[],
            &super::Metadata::default(),
            &mut sheet,
            &mut held,
            2,
        );
        assert!(too_large);
        assert_eq!(held, 3);
        assert_eq!(sheet.cells.len(), 3);
    }

    #[test]
    fn a_malformed_sheet_in_a_formula_less_workbook_is_named() {
        let mut parts = one_sheet("");
        parts[2].1 = r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row></worksheet>"#.to_owned();
        let book = read(&borrowed(&parts));
        assert!(
            book.notes
                .iter()
                .any(|note| note.contains("xl/worksheets/sheet1.xml")
                    && note.contains("not readable XML")),
            "{:?}",
            book.notes
        );
    }

    #[test]
    fn an_unreadable_part_is_named() {
        struct Unreadable(Map);
        impl Package for Unreadable {
            fn part(&mut self, name: &str) -> Result<Entry, crate::package::PackageError> {
                if name == "xl/sharedStrings.xml" {
                    return Ok(Entry::Unreadable);
                }
                self.0.part(name)
            }
            fn names(&mut self) -> Vec<String> {
                self.0.names()
            }
        }
        let parts = one_sheet(r#"<row r="1"><c r="A1"><f>1</f><v>1</v></c></row>"#);
        let mut package = Unreadable(Map::new(&borrowed(&parts)));
        let book = super::read(&mut package);
        let expected = crate::vocabulary::vocabulary()
            .marks
            .format("part_unreadable", &[("name", "xl/sharedStrings.xml")]);
        assert_eq!(
            book.notes.iter().filter(|note| **note == expected).count(),
            1,
            "{:?}",
            book.notes
        );
    }

    #[test]
    fn an_unreadable_sheet_before_a_formula_sheet_is_named_once() {
        struct UnreadableSheet(Map);
        impl Package for UnreadableSheet {
            fn part(&mut self, name: &str) -> Result<Entry, crate::package::PackageError> {
                if name == "xl/worksheets/sheet1.xml" {
                    return Ok(Entry::Unreadable);
                }
                self.0.part(name)
            }
            fn names(&mut self) -> Vec<String> {
                self.0.names()
            }
        }
        let parts = vec![
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="First" sheetId="1" r:id="rId1"/><sheet name="Second" sheetId="2" r:id="rId2"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", ""),
            (
                "xl/worksheets/sheet2.xml",
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><f>1</f><v>1</v></c></row></sheetData></worksheet>"#,
            ),
        ];
        let mut package = UnreadableSheet(Map::new(&parts));
        let book = super::read(&mut package);
        let expected = crate::vocabulary::vocabulary()
            .marks
            .format("part_unreadable", &[("name", "xl/worksheets/sheet1.xml")]);
        assert_eq!(
            book.notes.iter().filter(|note| **note == expected).count(),
            1,
            "{:?}",
            book.notes
        );
    }

    #[test]
    fn a_cut_metadata_or_table_part_is_named_and_still_delivers_what_it_reached() {
        let mut parts = one_sheet(r#"<row r="1"><c r="A1"><f>1</f><v>1</v></c></row>"#);
        parts.push((
            "xl/metadata.xml",
            r#"<?xml version="1.0"?><metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><metadataTypes count="1"><metadataType name="XLDAPR"/></metadataTypes><cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata>"#.to_owned(),
        ));
        parts.push((
            "xl/worksheets/_rels/sheet1.xml.rels",
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/></Relationships>"#.to_owned(),
        ));
        parts.push((
            "xl/tables/table1.xml",
            r#"<?xml version="1.0"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" name="Table1" displayName="Table1" ref="A1:B2"><tableColumns count="1"><tableColumn name="Name"/>"#.to_owned(),
        ));
        let book = read(&borrowed(&parts));
        assert_eq!(
            book.tables.len(),
            1,
            "the cut table still delivers what it reached"
        );
        for part in ["xl/metadata.xml", "xl/tables/table1.xml"] {
            assert!(
                book.notes
                    .iter()
                    .any(|note| note.contains(part) && note.contains("cut short")),
                "{part} is named with its cut: {:?}",
                book.notes
            );
        }
    }
}
