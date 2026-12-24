//! The generated corpus documents: one home for every input the crate's tests and the comparison
//! read, and the one helper that reads a produced package's part back.
//!
//! No sample document is committed: each builder returns the bytes of one document, assembled in code
//! at run time, so a test never depends on a document that exists beforehand. The builders are shared
//! rather than copied, so a document is built one way. The one thing read from disk is the data
//! beside the crate — the captured parts [`docx_fixture`] builds its document from and the layout's
//! own tables — which is data the writer produced rather than a fixture a test was written around.
//!
//! This module is test support, not engine behaviour: the mark check in `tests/vocabulary.rs` does
//! not read it, because the names in a generated document are that document's content rather than
//! the engine's printed marks.
//!
//! The layout's own shapes are re-exported rather than mirrored: a test asserts over [`Row`],
//! [`Layout`] and [`Summary`], so there is one spelling of each and nothing to keep in step.

// Generated test data: its builders are written to be read beside the format they synthesize, so
// the engine's pedantic style rules do not apply to them.
#![allow(clippy::pedantic)]

pub mod build;
pub mod coverage;
pub mod documents;
pub mod docx_fixture;
pub mod drawn;
mod fields;
pub mod font;
pub mod formulas;
pub mod layout;
pub mod legacy_formats;
pub mod marks;
pub mod measure;

pub use crate::font::set::{Embedded, Faces};
pub use crate::font::{DEFAULT_FAMILY, FALLBACK_EAST_ASIAN_FAMILY};
pub use crate::math::{forms as equation_forms, words as equation_words};
pub use crate::writing::docx::layout::disposition::{Disposition, Row};
pub use crate::writing::docx::layout::{Estimate, Layout, Summary};
pub use docx_fixture::{arabic_case_heading, arabic_case_text, tall_cell_text};

/// `faces` plus the faces a document carries: what an arm builds for a package, for a test that must
/// state a document's own faces without a document.
#[must_use]
pub fn with_document(faces: &Faces, embedded: Vec<Embedded>) -> Faces {
    faces.with_document(embedded)
}

/// One part of the package at `path`, as text, read the way the engine reads a package.
///
/// A test that asserts over a part the reading or the answer does not surface — a producer's own
/// part, a relationship set — reads it back through here rather than opening the archive itself.
#[must_use]
pub fn part(path: &std::path::Path, name: &str) -> String {
    try_part(path, name).expect("the package holds the part")
}

/// One part of the package at `path`, or `None` when the file is not a package the engine reads or
/// holds no such part.
#[must_use]
pub fn try_part(path: &std::path::Path, name: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let parts = crate::writing::read_package(&bytes).ok()?;
    let (_, content) = parts.iter().find(|(part, _)| part == name)?;
    Some(String::from_utf8_lossy(content).into_owned())
}

/// Each sheet's print areas, by sheet name, as inclusive cell bounds: `(first column, first row,
/// last column, last row)` in the zero-based column and one-based row cell addresses use. The
/// workbook's own parser answers, so a test checks what the renderer draws from.
#[must_use]
pub fn xlsx_print_areas(
    path: &std::path::Path,
) -> std::collections::BTreeMap<String, Vec<(u32, u32, u32, u32)>> {
    let Some(bytes) = std::fs::read(path).ok() else {
        return std::collections::BTreeMap::new();
    };
    let Ok(parts) = crate::writing::read_package(&bytes) else {
        return std::collections::BTreeMap::new();
    };
    crate::render::xlsx_print_areas(&parts)
}

/// Every field's cached result text in an Office package, read independently for comparison.
#[must_use]
pub fn field_results(path: &std::path::Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(parts) = crate::writing::read_package(&bytes) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for (name, content) in parts {
        if crate::support::is_xml(&name) {
            results.extend(fields::results(&content));
        }
    }
    results
}

/// One value a formula cell computed, in the shape a comparison outside the crate reads.
#[derive(Clone, Debug, PartialEq)]
pub enum FormulaValue {
    Number(f64),
    Text(String),
    Bool(bool),
    /// The error's literal, as Excel prints it.
    Error(String),
    Empty,
}

/// One cell the engine's formula evaluation answered, with the reason it could not when it could
/// not. This is the channel the page-layout comparison reads the engine's own values through: the
/// reading and the page state a formatted display, and a comparison of values must not be a
/// comparison of displays.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaCell {
    /// The sheet's name as the workbook states it.
    pub sheet: String,
    /// The cell's 1-based column.
    pub column: u32,
    /// The cell's 1-based row.
    pub row: u32,
    /// The value the engine computed, or `None` when it could not.
    pub value: Option<FormulaValue>,
    /// The vocabulary's sentence for why the engine could not compute a value.
    pub uncomputed: Option<String>,
    /// Whether the computation put this cell's value here rather than the file stating it: a cell an
    /// array's result fills, or a what-if data table's body cell.
    pub spill: bool,
    /// Whether this cell is a what-if data table's own cell — its anchor or one of its body cells —
    /// whose value the table derived rather than the file stating it. A table's body cell is
    /// derived like a spill target but is not one, so the two are stated apart.
    pub data_table: bool,
}

/// Every cell a workbook's formula evaluation answered, in workbook order, by sheet and address.
///
/// A document that is not a readable workbook answers nothing; the caller's own check is what says
/// so. The moment and seed are the ones a volatile formula would read.
#[must_use]
pub fn formula_cells(path: &std::path::Path, input: &crate::FormulaInput) -> Vec<FormulaCell> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(mut archive) = crate::package::Package::open(&bytes) else {
        return Vec::new();
    };
    let computed = crate::formula::compute(&mut crate::formula::ZipPackage(&mut archive), input);
    let mut cells = Vec::new();
    for sheet in &computed.sheets {
        let mut keys: Vec<(u32, u32)> = sheet.cells.keys().copied().collect();
        keys.sort_unstable();
        for key in keys {
            let Some(cell) = sheet.cells.get(&key) else {
                continue;
            };
            // A cell the engine computed answers the element it shows — the anchor of an array its
            // own element, not the array — a cell it holds as no formula answers the value the file
            // states, and a formula it could not compute answers nothing.
            let value = match (&cell.value, cell.formula.is_some()) {
                (Some(value), _) => Some(formula_value(crate::formula::Spill::shown(
                    sheet.spill(key.0, key.1),
                    value,
                ))),
                (None, false) => cell.stated.as_ref().map(formula_value),
                (None, true) => None,
            };
            cells.push(FormulaCell {
                sheet: sheet.name.clone(),
                column: key.0,
                row: key.1,
                value,
                uncomputed: cell.uncomputed.as_ref().map(|reason| reason.sentence()),
                spill: cell.spill,
                data_table: cell.data_table,
            });
        }
    }
    cells
}

/// One computed value in the shape the comparison outside the crate reads. Its caller picks the
/// element the cell shows ([`crate::formula::Spill::shown`]); the array that still reaches here is a
/// single-cell result, whose one element is the one the cell shows.
fn formula_value(value: &crate::formula::Value) -> FormulaValue {
    match value {
        crate::formula::Value::Empty => FormulaValue::Empty,
        crate::formula::Value::Number(number) => FormulaValue::Number(*number),
        crate::formula::Value::Text(text) => FormulaValue::Text(text.clone()),
        crate::formula::Value::Bool(flag) => FormulaValue::Bool(*flag),
        crate::formula::Value::Error(error) => FormulaValue::Error(error.literal().to_owned()),
        crate::formula::Value::Array(_) => formula_value(value.scalar()),
    }
}

/// A column's index, counted from zero, from the letters a cell address spells it with — the
/// crate's own rule ([`crate::package::address::leading_column`]), so a comparison outside the
/// crate reads an address the way the engine does.
#[must_use]
pub fn column_index(letters: &str) -> Option<u32> {
    crate::package::address::leading_column(letters)
}

/// A column's letters from its index, counted from zero — the crate's own rule
/// ([`crate::support::column_letters`]), the other half of [`column_index`].
#[must_use]
pub fn column_letters(index: usize) -> String {
    crate::support::column_letters(index)
}

/// Whether two numbers are the same value to Excel: the engine's own fifteen-significant-digit rule
/// ([`crate::number::same`]), so a comparison outside the crate holds a number to the same rule the
/// engine's arithmetic does.
#[must_use]
pub fn same_number(one: f64, other: f64) -> bool {
    crate::number::same(one, other)
}

/// One generated input document: a name and the code that builds its bytes.
#[derive(Clone, Copy)]
pub struct Document {
    pub name: &'static str,
    pub build: fn() -> Vec<u8>,
}

/// Every document the reading is recorded on, in the order it is recorded.
#[must_use]
pub fn reader_documents() -> Vec<Document> {
    documents::reader_documents()
}

/// The layout's disposition: every module the pinned Word library's bundle carries, what this
/// port does with it, the reason a row is not a full port, and the markers that are not modules.
/// The row's own shape is the crate's ([`Row`]), so the table a test asserts over is the table the
/// crate ships.
///
/// The module list and runtime markers are read from `assets/docx-layout/modules.json`, derived
/// from the pinned npm `docx` package's bundle, rather than restated here or in the table's
/// module.
#[must_use]
pub fn docx_layout_disposition() -> (&'static [Row], Vec<String>, Vec<String>) {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../assets/docx-layout/modules.json"))
            .expect("assets/docx-layout/modules.json states the module list");
    let names = |key: &str| -> Vec<String> {
        data[key]
            .as_array()
            .unwrap_or_else(|| panic!("the module list states `{key}`"))
            .iter()
            .map(|name| name.as_str().expect("a module name").to_string())
            .collect()
    };
    (
        crate::writing::docx::layout::disposition::TABLE,
        names("modules"),
        names("runtime_markers"),
    )
}

/// The parts a created Word document shares, as the crate's own table names them.
#[must_use]
pub fn docx_captured_parts() -> Vec<&'static str> {
    crate::writing::docx::create::parts::CAPTURED
        .iter()
        .map(|captured| captured.part)
        .collect()
}

/// The fixed set of byte-level mutations over the corpus documents.
#[must_use]
pub fn mutations() -> Vec<Document> {
    documents::mutations()
}

/// See [`documents::writer_documents`] for what this list holds.
#[must_use]
pub fn writer_documents() -> Vec<Document> {
    documents::writer_documents()
}

/// Read a created document's parts as the layout's reader reads them.
///
/// # Panics
///
/// A part is not readable XML, which the writer would not have produced.
#[must_use]
pub fn docx_content(parts: &[(String, Vec<u8>)]) -> Summary {
    crate::writing::docx::layout::summary(parts).expect("the fixture parts are readable")
}

/// The width the Word layout tables state for `character` in the weight `bold`, in thousandths of an
/// em, or `None` when no table states one.
#[must_use]
pub fn docx_layout_table_width(character: char, bold: bool) -> Option<f64> {
    crate::writing::docx::layout::text::table_width(character, bold)
}

/// The number the Arabic table states for `character` in the joined `form` (isolated, final, initial
/// or medial, in that order) in the weight `bold`, in thousandths of an em.
#[must_use]
pub fn docx_layout_arabic_width(character: char, form: usize, bold: bool) -> Option<f64> {
    crate::writing::docx::layout::text::arabic_width(character, form, bold)
}

/// Whether the layout states a width for `character` in the weight `bold` — a table's, or one of the
/// rules' — so a character it does not is one that stops the layout.
#[must_use]
pub fn docx_layout_states_width(character: char, bold: bool) -> bool {
    crate::writing::docx::layout::text::states_width(character, bold)
}

/// Whether the layout gives `character` no room by rule rather than by a stated width.
#[must_use]
pub fn docx_layout_takes_no_room(character: char) -> bool {
    crate::font::unicode::takes_no_room(character)
}

/// The code points a `U+XXXX` or `U+XXXX-U+YYYY` range of the layout data's moves record states.
#[must_use]
pub fn docx_layout_moves_codes(range: &str) -> Vec<char> {
    let code = |text: &str| u32::from_str_radix(text.trim_start_matches("U+"), 16).expect("a code");
    let (first, last) = range.split_once('-').unwrap_or((range, range));
    (code(first)..=code(last))
        .filter_map(char::from_u32)
        .collect()
}

/// Lay a created document's parts out, as `create` does.
#[must_use]
pub fn docx_layout(parts: &[(String, Vec<u8>)]) -> Layout {
    crate::writing::docx::layout::estimate(parts)
}

/// The part names a created deck's captured table holds, in the crate's own order.
#[must_use]
pub fn pptx_captured_parts() -> Vec<&'static str> {
    crate::writing::pptx::captured_parts()
}

/// A created package's parts: each part's archive name and its bytes.
pub type DocxParts = Vec<(String, Vec<u8>)>;

/// The parts the writer's own first pack produces, without a layout pass: what the layout's writer-side
/// tests read, beside the parts the independent builder makes. `values` is the create request's own
/// values, as the generated documents state them.
///
/// # Panics
///
/// The request faults or is refused. A fixture is written by a test, so a request that cannot be
/// built is that test's own defect.
#[must_use]
pub fn docx_written_parts(
    values: serde_json::Map<String, serde_json::Value>,
) -> Vec<(String, Vec<u8>)> {
    crate::writing::docx::create::written_parts(&docx_request(values))
        .expect("the fixture request is buildable")
}

/// The document packed once and then written again without a layout estimate: the re-write path a
/// pass that failed takes. The second pack's bookmarks and drawings are numbered from where the first
/// left them, and its fields carry the dirty flag.
///
/// # Panics
///
/// The request faults or is refused, as [`docx_written_parts`] does.
#[must_use]
pub fn docx_rewritten_parts(
    values: serde_json::Map<String, serde_json::Value>,
) -> (DocxParts, DocxParts) {
    crate::writing::docx::create::rewritten_parts(&docx_request(values))
        .expect("the fixture request is buildable")
}

/// A `create` request whose values are exactly `values`, with a destination the fixture never writes
/// to.
fn docx_request(values: serde_json::Map<String, serde_json::Value>) -> crate::operation::Request {
    crate::operation::Request {
        operation: "create".to_string(),
        values,
        destination: crate::operation::Destination {
            directory: std::env::temp_dir(),
            base_name: "fixture".to_string(),
        },
    }
}

/// Whether `text` is a date or time display: a month name or an AM/PM marker beside a digit, such
/// as `Oct-23`, `October 23, 2024` or `10:30 AM`.
pub fn is_date_display(text: &str) -> bool {
    let mut month = false;
    let mut clock = false;
    let mut digit = false;
    for token in text
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
    {
        if token.chars().all(|character| character.is_ascii_digit()) {
            digit = true;
        } else if crate::numfmt::MONTH_NAMES.iter().any(|(short, whole)| {
            token.eq_ignore_ascii_case(short) || token.eq_ignore_ascii_case(whole)
        }) {
            month = true;
        } else if token.eq_ignore_ascii_case("am") || token.eq_ignore_ascii_case("pm") {
            clock = true;
        } else {
            return false;
        }
    }
    digit && (month || clock)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The channel the page-layout comparison reads answers the element a cell shows, as the
    /// reading, the page and the writer do: a cell of an array whose rectangle starts before its
    /// anchor answers its own element, and a formula reading the rectangle sums those same
    /// elements.
    #[test]
    fn a_cell_of_an_array_answers_the_element_it_shows() {
        let directory = tempfile::TempDir::new().expect("a temporary directory");
        let path = directory.path().join("array.xlsx");
        std::fs::write(&path, build::xlsx_array_anchored_inside_its_rectangle())
            .expect("the workbook is written");
        let cells = formula_cells(&path, &crate::FormulaInput::default());
        let value = |column, row| {
            cells
                .iter()
                .find(|cell| (cell.column, cell.row) == (column, row))
                .and_then(|cell| cell.value.clone())
        };
        assert_eq!(value(1, 1), Some(FormulaValue::Number(1.0)));
        assert_eq!(value(2, 1), Some(FormulaValue::Number(2.0)));
        assert_eq!(value(1, 2), Some(FormulaValue::Number(3.0)));
        assert_eq!(value(2, 2), Some(FormulaValue::Number(4.0)));
        assert_eq!(value(4, 1), Some(FormulaValue::Number(10.0)));
    }
}
