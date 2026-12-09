//! The reference's exported workbook: every cell's value and formula, as the outside reference
//! computed them.
//!
//! A workbook's formula is not a page: the export draws the value a formula computed, so the page
//! record sees a formatted display and cannot say whether the cell's own answer is right. This
//! module reads a second export of the same document — the reference converts it to `xlsx`, having
//! recalculated it ([`crate::oracle::reference::RECALCULATION`]) — and answers the value of every
//! cell each sheet states, and the formula's own text, which the comparison reads to decide what
//! function family a disagreement belongs to.
//!
//! The reading is deliberately small: one part's `<c>` elements, the shared-string table, and the
//! workbook's own sheet list. It is a reading of the reference's output, not a reader for arbitrary
//! workbooks, and it never writes anything.
//!
//! A cell the sheet does not state is not in the answer at all: an absent cell and one the sheet
//! states with no value are different statements, and the record keeps the difference.
//!
//! # Errors
//!
//! A package that cannot be opened, a part that cannot be read or parsed, or a part the workbook
//! part names that the package does not hold is an `Err` naming the part: the run that produced the
//! export is the one that failed, never a cell quietly missing.

use std::io::Read as _;

use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};

use crate::oracle::record::{CellRecord, CellTable, CellValue, SheetCells};

/// The workbook part, by the OPC convention all three families follow.
const WORKBOOK_PART: &str = "xl/workbook.xml";

/// The shared-string table's conventional part, used when the workbook states no relationship for
/// it.
const SHARED_STRINGS_PART: &str = "xl/sharedStrings.xml";

/// One workbook as the reference exported it.
pub struct Exported {
    /// Its sheets, in the order the workbook states them.
    pub sheets: Vec<ExportedSheet>,
}

/// One sheet of an exported workbook.
pub struct ExportedSheet {
    /// Its name, as the workbook states it.
    pub name: String,
    /// Every cell it states, in the order the part states them.
    pub cells: Vec<ExportedCell>,
}

/// One cell an exported workbook states.
pub struct ExportedCell {
    /// Its address, as a workbook spells it: `B5`.
    pub cell: String,
    /// The value the reference computed or stated.
    pub value: CellValue,
    /// The formula's text, without its leading `=`, when the cell holds one.
    pub formula: Option<String>,
}

impl Exported {
    /// The record's table of every stated cell, with the declared volatile cells marked instead of
    /// valued.
    #[must_use]
    pub fn table(&self, volatile: &[(&str, &str)], recalculation: &str) -> CellTable {
        CellTable {
            recalculation: recalculation.to_string(),
            sheets: self
                .sheets
                .iter()
                .map(|sheet| SheetCells {
                    name: sheet.name.clone(),
                    cells: sheet
                        .cells
                        .iter()
                        .map(|cell| CellRecord {
                            cell: cell.cell.clone(),
                            value: if is_volatile(volatile, &sheet.name, &cell.cell) {
                                CellValue::Volatile
                            } else {
                                cell.value.clone()
                            },
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// The formula the stated cell holds, when it holds one.
    #[must_use]
    pub fn formula(&self, sheet: &str, cell: &str) -> Option<&str> {
        self.sheets
            .iter()
            .find(|stated| stated.name.eq_ignore_ascii_case(sheet))
            .and_then(|stated| {
                stated
                    .cells
                    .iter()
                    .find(|stated| stated.cell.eq_ignore_ascii_case(cell))
            })
            .and_then(|stated| stated.formula.as_deref())
    }
}

/// Whether `(sheet, cell)` is one the corpus declares volatile.
#[must_use]
pub fn is_volatile(volatile: &[(&str, &str)], sheet: &str, cell: &str) -> bool {
    volatile.iter().any(|(declared_sheet, declared_cell)| {
        declared_sheet.eq_ignore_ascii_case(sheet) && declared_cell.eq_ignore_ascii_case(cell)
    })
}

/// Read an exported workbook.
///
/// # Errors
///
/// The package cannot be opened, a part cannot be read or parsed, or a sheet the workbook part names
/// is not in the package.
pub fn read(bytes: &[u8]) -> Result<Exported, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec()))
        .map_err(|error| format!("the exported workbook is not a ZIP package: {error}"))?;
    let workbook = part(&mut archive, WORKBOOK_PART)?
        .ok_or_else(|| format!("the exported workbook holds no {WORKBOOK_PART}"))?;
    let sheets = sheets(&workbook);
    let relationships = part(&mut archive, &rels_part_for(WORKBOOK_PART))?
        .map(|xml| relationships(&xml))
        .unwrap_or_default();
    let shared_part = relationships
        .iter()
        .find(|(_, kind, _)| kind.ends_with("/sharedStrings"))
        .map_or_else(
            || SHARED_STRINGS_PART.to_string(),
            |(_, _, target)| resolve_part("xl/", target),
        );
    let shared = part(&mut archive, &shared_part)?
        .map(|xml| shared_strings(&xml))
        .unwrap_or_default();
    let mut out = Vec::with_capacity(sheets.len());
    for (index, (name, id)) in sheets.iter().enumerate() {
        let path = relationships
            .iter()
            .find(|(stated, _, _)| stated == id)
            .map_or_else(
                || format!("xl/worksheets/sheet{}.xml", index.saturating_add(1)),
                |(_, _, target)| resolve_part("xl/", target),
            );
        let xml = part(&mut archive, &path)?.ok_or_else(|| {
            format!(
                "the export states the sheet {name} at {path}, and the package does not hold it"
            )
        })?;
        out.push(ExportedSheet {
            name: name.clone(),
            cells: cells(&xml, &shared)?,
        });
    }
    Ok(Exported { sheets: out })
}

/// One part's bytes, or `None` when the package does not hold it.
fn part(
    archive: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
    name: &str,
) -> Result<Option<Vec<u8>>, String> {
    let entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(format!("cannot read {name}: {error}")),
    };
    let bound = document_engine::vocabulary::vocabulary()
        .limits
        .zip_entry_max_bytes;
    let mut bytes = Vec::new();
    entry
        .take(bound)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {name}: {error}"))?;
    Ok(Some(bytes))
}

/// The workbook part's sheets: each one's name and its relationship id.
fn sheets(xml: &[u8]) -> Vec<(String, String)> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut out = Vec::new();
    while let Ok(event) = reader.read_event_into(&mut buffer) {
        match &event {
            Event::Start(start) | Event::Empty(start)
                if start.local_name().as_ref() == b"sheet" =>
            {
                out.push((
                    attr(start, b"name").unwrap_or_default(),
                    attr(start, b"r:id").unwrap_or_default(),
                ));
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    out
}

/// The workbook's relationships: each one's id, its kind and its target, as stated.
fn relationships(xml: &[u8]) -> Vec<(String, String, String)> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut out = Vec::new();
    while let Ok(event) = reader.read_event_into(&mut buffer) {
        match &event {
            Event::Start(start) | Event::Empty(start)
                if start.local_name().as_ref() == b"Relationship" =>
            {
                if let (Some(id), Some(target)) = (attr(start, b"Id"), attr(start, b"Target")) {
                    out.push((id, attr(start, b"Type").unwrap_or_default(), target));
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    out
}

/// The shared-string table: one string per `<si>`, the phonetic runs a part states skipped.
fn shared_strings(xml: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut strings = Vec::new();
    let mut current: Option<String> = None;
    let mut phonetic = 0usize;
    let mut in_text = false;
    while let Ok(event) = reader.read_event_into(&mut buffer) {
        match event {
            Event::Start(event) => match event.local_name().as_ref() {
                b"si" => current = Some(String::new()),
                b"rPh" => phonetic += 1,
                b"t" => in_text = true,
                _ => {}
            },
            Event::Empty(event) => {
                if event.local_name().as_ref() == b"si" {
                    strings.push(String::new());
                }
            }
            Event::End(event) => match event.local_name().as_ref() {
                b"si" => strings.push(current.take().unwrap_or_default()),
                b"rPh" => phonetic = phonetic.saturating_sub(1),
                b"t" => in_text = false,
                _ => {}
            },
            Event::Text(event) => {
                if in_text
                    && phonetic == 0
                    && let Some(current) = &mut current
                    && let Ok(chunk) = event.xml10_content()
                {
                    current.push_str(&chunk);
                }
            }
            Event::CData(event) => {
                if in_text
                    && phonetic == 0
                    && let Some(current) = &mut current
                    && let Ok(chunk) = event.xml10_content()
                {
                    current.push_str(&chunk);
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
        buffer.clear();
    }
    strings
}

/// One sheet's cells, with every value read through the shared-string table.
fn cells(xml: &[u8], shared: &[String]) -> Result<Vec<ExportedCell>, String> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut out = Vec::new();
    let mut current: Option<RawCell> = None;
    let mut phonetic = 0usize;
    let mut in_value = false;
    let mut in_formula = false;
    let mut in_text = false;
    while let Ok(event) = reader.read_event_into(&mut buffer) {
        match event {
            Event::Start(event) => match event.local_name().as_ref() {
                b"c" => current = Some(RawCell::new(&event)),
                b"v" if current.is_some() => {
                    in_value = true;
                    if let Some(cell) = &mut current {
                        cell.has_value = true;
                    }
                }
                b"f" if current.is_some() => {
                    in_formula = true;
                    if let Some(cell) = &mut current {
                        cell.formula.get_or_insert_with(String::new);
                    }
                }
                b"rPh" => phonetic += 1,
                b"t" if current.is_some() => in_text = true,
                _ => {}
            },
            Event::Empty(event) => match event.local_name().as_ref() {
                b"c" => out.push(RawCell::new(&event).finish(shared)),
                b"v" if current.is_some() => {
                    if let Some(cell) = &mut current {
                        cell.has_value = true;
                    }
                }
                b"f" if current.is_some() => {
                    if let Some(cell) = &mut current {
                        cell.formula.get_or_insert_with(String::new);
                    }
                }
                _ => {}
            },
            Event::End(event) => match event.local_name().as_ref() {
                b"c" => {
                    if let Some(cell) = current.take() {
                        out.push(cell.finish(shared));
                    }
                }
                b"v" => in_value = false,
                b"f" => in_formula = false,
                b"rPh" => phonetic = phonetic.saturating_sub(1),
                b"t" => in_text = false,
                _ => {}
            },
            Event::Text(event) => {
                if let Ok(chunk) = event.xml10_content() {
                    append(
                        &mut current,
                        in_value,
                        in_formula,
                        in_text && phonetic == 0,
                        &chunk,
                    );
                }
            }
            Event::CData(event) => {
                if let Ok(chunk) = event.xml10_content() {
                    append(
                        &mut current,
                        in_value,
                        in_formula,
                        in_text && phonetic == 0,
                        &chunk,
                    );
                }
            }
            Event::GeneralRef(event) => {
                let mut chunk = String::new();
                append_entity(&mut chunk, &event);
                append(
                    &mut current,
                    in_value,
                    in_formula,
                    in_text && phonetic == 0,
                    &chunk,
                );
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(out)
}

/// Append one chunk of text to whichever part of the cell it belongs to.
fn append(
    current: &mut Option<RawCell>,
    in_value: bool,
    in_formula: bool,
    in_text: bool,
    chunk: &str,
) {
    let Some(cell) = current else {
        return;
    };
    if in_value {
        cell.value.push_str(chunk);
    } else if in_formula {
        if let Some(formula) = &mut cell.formula {
            formula.push_str(chunk);
        }
    } else if in_text {
        cell.inline.push_str(chunk);
    }
}

/// One `<c>` element as it is being read.
struct RawCell {
    cell: String,
    kind: Option<String>,
    value: String,
    has_value: bool,
    inline: String,
    formula: Option<String>,
}

impl RawCell {
    /// A cell from its element's attributes.
    fn new(event: &BytesStart<'_>) -> Self {
        Self {
            cell: attr(event, b"r").unwrap_or_default(),
            kind: attr(event, b"t"),
            value: String::new(),
            has_value: false,
            inline: String::new(),
            formula: None,
        }
    }

    /// The cell as the export states it.
    fn finish(self, shared: &[String]) -> ExportedCell {
        let value = self.value(shared);
        ExportedCell {
            cell: self.cell,
            value,
            formula: self.formula,
        }
    }

    /// The value the cell's type and text state.
    fn value(&self, shared: &[String]) -> CellValue {
        match self.kind.as_deref() {
            Some("inlineStr") => return CellValue::Text(self.inline.clone()),
            Some("s") => {
                let index = self.value.trim().parse::<usize>().ok();
                return index
                    .and_then(|index| shared.get(index))
                    .map_or(CellValue::Empty, |text| CellValue::Text(text.clone()));
            }
            _ => {}
        }
        if !self.has_value {
            return CellValue::Empty;
        }
        let text = self.value.trim();
        match self.kind.as_deref() {
            Some("str" | "d") => CellValue::Text(self.value.clone()),
            Some("b") => CellValue::Bool(text != "0"),
            Some("e") => CellValue::Error(text.to_string()),
            _ => text
                .parse::<f64>()
                .map_or_else(|_| CellValue::Text(text.to_string()), CellValue::Number),
        }
    }
}

/// One attribute's value, by its full name, or by its local name when `name` states no prefix.
fn attr(event: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    let attributes: Vec<_> = event.attributes().with_checks(false).flatten().collect();
    let exact = attributes
        .iter()
        .find(|attribute| attribute.key.as_ref() == name);
    let found = if name.contains(&b':') {
        exact
    } else {
        exact.or_else(|| {
            attributes.iter().find(|attribute| {
                attribute.key.as_ref().rsplit(|byte| *byte == b':').next() == Some(name)
            })
        })
    }?;
    found.unescape_value().ok().map(|value| value.into_owned())
}

/// A part's target, resolved against the directory its relationship states.
fn resolve_part(base: &str, target: &str) -> String {
    let path = target
        .strip_prefix('/')
        .map_or_else(|| format!("{base}{target}"), str::to_string);
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The `.rels` part that belongs to `part`.
fn rels_part_for(part: &str) -> String {
    part.rfind('/').map_or_else(
        || format!("_rels/{part}.rels"),
        |cut| {
            format!(
                "{}/_rels/{}.rels",
                &part[..cut],
                &part[cut.saturating_add(1)..]
            )
        },
    )
}

/// One entity a text event states, resolved.
fn append_entity(text: &mut String, reference: &BytesRef<'_>) {
    if let Ok(name) = reference.decode()
        && let Some(resolved) = quick_xml::escape::resolve_predefined_entity(&name)
    {
        text.push_str(resolved);
        return;
    }
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        text.push(character);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workbook_is_read_cell_by_cell_with_its_values_and_its_formulas() {
        let bytes = document_engine::test_support::build::xlsx_formulas();
        let exported = read(&bytes).unwrap();
        assert_eq!(exported.sheets.len(), 3);
        assert_eq!(exported.sheets[0].name, "Calc");
        let cell = |sheet: &str, address: &str| {
            exported
                .sheets
                .iter()
                .find(|stated| stated.name == sheet)
                .and_then(|stated| stated.cells.iter().find(|cell| cell.cell == address))
        };
        assert_eq!(cell("Calc", "A1").unwrap().value, CellValue::Number(1.0));
        assert_eq!(cell("Lookup", "A1").unwrap().value, CellValue::Number(41.0));
        assert_eq!(
            cell("Calc", "B3").unwrap().formula.as_deref(),
            Some("\"a\"&\"b\"")
        );
    }

    #[test]
    fn a_declared_volatile_cell_is_a_marker_and_its_neighbours_keep_their_values() {
        let bytes = document_engine::test_support::build::xlsx_formulas_volatile();
        let exported = read(&bytes).unwrap();
        let table = exported.table(
            &[("Volatile", "A1"), ("Volatile", "B1"), ("Volatile", "C1")],
            "always",
        );
        assert_eq!(table.recalculation, "always");
        let value = |sheet: &str, address: &str| {
            table
                .sheets
                .iter()
                .find(|stated| stated.name == sheet)
                .and_then(|stated| stated.cells.iter().find(|cell| cell.cell == address))
                .map(|cell| cell.value.clone())
        };
        assert_eq!(value("Volatile", "A1"), Some(CellValue::Volatile));
        assert_eq!(value("Volatile", "B1"), Some(CellValue::Volatile));
        assert_eq!(value("Volatile", "C1"), Some(CellValue::Volatile));
        assert_eq!(value("Values", "D1"), Some(CellValue::Number(2.0)));
        assert_eq!(value("Values", "F1"), Some(CellValue::Number(99.0)));
    }

    #[test]
    fn a_cell_the_sheet_does_not_state_is_not_in_the_table() {
        let bytes = document_engine::test_support::build::xlsx_formulas_volatile();
        let exported = read(&bytes).unwrap();
        assert!(
            exported
                .sheets
                .iter()
                .flat_map(|sheet| &sheet.cells)
                .all(|cell| cell.cell != "A2"),
            "an absent cell is not an empty one"
        );
        assert_eq!(exported.formula("Values", "E1"), Some("D1*3"));
    }
}
