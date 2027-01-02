//! The small workbook a presentation chart carries beside its part, written from the series and
//! categories the request states.

use super::{
    Kind, LiteralValue, NumSource, SeriesData, SeriesRequest, SourceInput, StrSource, TextSource,
};
use crate::number::js_number;
use crate::operation::Failure;
use crate::package::family::{
    CONTENT_TYPES, OFFICE_DOCUMENT_REL_TYPE, RELS_CONTENT_TYPE, ROOT_RELS, SHARED_STRINGS_PART,
    WORKBOOK_PART, WORKBOOK_RELS_PART, XLSX_MAIN_CONTENT_TYPE, XLSX_SHARED_STRINGS_CONTENT_TYPE,
    XLSX_SHARED_STRINGS_REL_TYPE, XLSX_SHEET_CONTENT_TYPE, XLSX_STYLES_CONTENT_TYPE,
    XLSX_STYLES_PART, XLSX_STYLES_REL_TYPE, XLSX_WORKSHEET_REL_TYPE, XLSX_WORKSHEETS_PREFIX,
    XML_CONTENT_TYPE,
};
use crate::support::column_letters;
use crate::support::escaped_x_string;
use crate::vocabulary::vocabulary;
use crate::writing::package::write_package;
use std::collections::HashMap;
use std::fmt::Write as _;

/// A chart's series resolved against the workbook written beside it, and that workbook's bytes.
pub(crate) struct ChartWorkbook {
    pub series: Vec<SeriesData>,
    pub bytes: Vec<u8>,
}

/// One workbook cell.
#[derive(Clone, Debug)]
enum Cell {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
}

impl Cell {
    fn of(value: &LiteralValue) -> Self {
        match value {
            LiteralValue::Number(number) => Self::Number(*number),
            LiteralValue::Text(text) => Self::Text(text.clone()),
            LiteralValue::Bool(flag) => Self::Bool(*flag),
            LiteralValue::Empty => Self::Empty,
        }
    }

    fn number(value: &LiteralValue) -> Option<f64> {
        match value {
            LiteralValue::Number(number) if number.is_finite() => Some(*number),
            _ => None,
        }
    }

    fn label(value: &LiteralValue) -> Option<String> {
        match value {
            LiteralValue::Number(number) => Some(js_number(*number)),
            LiteralValue::Text(text) => Some(text.clone()),
            LiteralValue::Bool(flag) => Some(flag.to_string()),
            LiteralValue::Empty => None,
        }
    }
}

/// The literal values a request source states, refusing a range a slide chart cannot resolve
/// against its own workbook.
fn literal(value: Option<&SourceInput>, what: &str) -> Result<Vec<LiteralValue>, Failure> {
    match value {
        None => Ok(Vec::new()),
        Some(SourceInput::Literal(values)) => Ok(values.clone()),
        Some(SourceInput::Range(range)) => Err(Failure::usage(vocabulary().marks.format(
            "edit_chart_source_list",
            &[("what", what), ("value", &crate::writing::quoted(range))],
        ))),
    }
}

/// The range formula one column holds over rows `2..=2 + count - 1`, in the embedded workbook's
/// sheet.
fn column_formula(sheet: &str, column: usize, count: usize) -> String {
    let letter = column_letters(column);
    let last = count.saturating_add(1).max(2);
    format!("{sheet}!${letter}$2:${letter}${last}")
}

/// Resolve a slide chart's explicit series and categories into series data naming ranges in the
/// workbook written with them, and build that workbook.
pub(crate) fn slide_chart_data(
    kind: Kind,
    categories: Option<&[LiteralValue]>,
    series: &[SeriesRequest],
) -> Result<ChartWorkbook, Failure> {
    let marks = &vocabulary().marks;
    let rows = series
        .iter()
        .map(|series| {
            let mut length = literal(series.values.as_ref(), "values").map_or(0, |v| v.len());
            length = length.max(literal(series.x.as_ref(), "x values").map_or(0, |v| v.len()));
            length = length.max(literal(series.sizes.as_ref(), "sizes").map_or(0, |v| v.len()));
            length
        })
        .max()
        .unwrap_or(0)
        .max(categories.map_or(0, <[LiteralValue]>::len));
    if rows == 0 || series.is_empty() {
        return Err(Failure::usage(
            marks.get("edit_chart_data_missing").to_string(),
        ));
    }
    let mut cells: Vec<Vec<Cell>> = vec![Vec::new(); rows + 1];
    let resolved = if kind.uses_x() {
        xy_series(kind, series, &mut cells, rows)?
    } else {
        category_series(categories.unwrap_or(&[]), series, &mut cells, rows)?
    };
    super::validate_series_data(kind, &resolved)?;
    let bytes = workbook_package(&cells).map_err(|_| Failure::engine())?;
    Ok(ChartWorkbook {
        series: resolved,
        bytes,
    })
}

/// The name of the sheet a presentation chart's embedded workbook holds.
const SHEET: &str = "Sheet1";

/// Write one column into the sheet grid: its header row and its values.
fn put_column(
    cells: &mut [Vec<Cell>],
    column: usize,
    header: Cell,
    values: &[LiteralValue],
    rows: usize,
) {
    let width = column + 1;
    if cells[0].len() < width {
        cells[0].resize(width, Cell::Empty);
    }
    cells[0][column] = header;
    for row in 0..rows {
        if cells[row + 1].len() < width {
            cells[row + 1].resize(width, Cell::Empty);
        }
        cells[row + 1][column] = values.get(row).map_or(Cell::Empty, Cell::of);
    }
}

/// The numbers a literal column holds, as a cache over `rows`.
fn number_cache(values: &[LiteralValue], rows: usize) -> Vec<Option<f64>> {
    (0..rows)
        .map(|row| values.get(row).and_then(Cell::number))
        .collect()
}

/// A series' header label: the requested name or the generated one.
fn series_header(request: &SeriesRequest, index: usize) -> String {
    request
        .name
        .clone()
        .unwrap_or_else(|| format!("Series {}", index + 1))
}

/// Resolve a scatter or bubble chart's series, each with its own x, y and size columns.
fn xy_series(
    kind: Kind,
    series: &[SeriesRequest],
    cells: &mut [Vec<Cell>],
    rows: usize,
) -> Result<Vec<SeriesData>, Failure> {
    let mut resolved = Vec::with_capacity(series.len());
    let mut column = 0usize;
    for (index, request) in series.iter().enumerate() {
        let x = literal(request.x.as_ref(), "x values")?;
        let y = literal(request.values.as_ref(), "y values")?;
        let sizes = if kind.uses_sizes() {
            literal(request.sizes.as_ref(), "sizes")?
        } else {
            Vec::new()
        };
        let x_column = column;
        column += 1;
        let y_column = column;
        column += 1;
        let size_column = kind.uses_sizes().then(|| {
            let at = column;
            column += 1;
            at
        });
        put_column(
            cells,
            x_column,
            Cell::Text(format!("Series {} x", index + 1)),
            &x,
            rows,
        );
        put_column(
            cells,
            y_column,
            Cell::Text(series_header(request, index)),
            &y,
            rows,
        );
        if let Some(at) = size_column {
            put_column(
                cells,
                at,
                Cell::Text(format!("Series {} sizes", index + 1)),
                &sizes,
                rows,
            );
        }
        let mut data = SeriesData {
            name: request.name.clone().map(TextSource::Literal),
            x: Some(NumSource::Ref {
                formula: column_formula(SHEET, x_column, rows.max(1)),
                cache: number_cache(&x, rows),
            }),
            values: Some(NumSource::Ref {
                formula: column_formula(SHEET, y_column, rows.max(1)),
                cache: number_cache(&y, rows),
            }),
            ..SeriesData::default()
        };
        if let Some(at) = size_column {
            data.sizes = Some(NumSource::Ref {
                formula: column_formula(SHEET, at, rows.max(1)),
                cache: number_cache(&sizes, rows),
            });
        }
        resolved.push(data);
    }
    Ok(resolved)
}

/// Resolve a category chart's series: a leading categories column and one column per series.
fn category_series(
    categories: &[LiteralValue],
    series: &[SeriesRequest],
    cells: &mut [Vec<Cell>],
    rows: usize,
) -> Result<Vec<SeriesData>, Failure> {
    let mut resolved = Vec::with_capacity(series.len());
    let category_column = 0usize;
    let category_cache: Vec<Option<String>> = (0..rows)
        .map(|row| categories.get(row).and_then(Cell::label))
        .collect();
    if !categories.is_empty() {
        put_column(
            cells,
            category_column,
            Cell::Text("Categories".to_string()),
            categories,
            rows,
        );
    }
    for (at, (index, request)) in (1usize..).zip(series.iter().enumerate()) {
        let values = literal(request.values.as_ref(), "values")?;
        put_column(
            cells,
            at,
            Cell::Text(series_header(request, index)),
            &values,
            rows,
        );
        resolved.push(SeriesData {
            name: request.name.clone().map(TextSource::Literal),
            categories: Some(StrSource::Ref {
                formula: column_formula(SHEET, category_column, rows.max(1)),
                cache: category_cache.clone(),
            }),
            values: Some(NumSource::Ref {
                formula: column_formula(SHEET, at, rows.max(1)),
                cache: number_cache(&values, rows),
            }),
            ..SeriesData::default()
        });
    }
    Ok(resolved)
}

/// The xlsx package for `cells`, rows from one.
fn workbook_package(cells: &[Vec<Cell>]) -> Result<Vec<u8>, crate::writing::package::WriteFailure> {
    let vocabulary = vocabulary();
    let spreadsheet = vocabulary.namespaces.uri("spreadsheetml", 0);
    let relationships = vocabulary.namespaces.uri("r", 0);
    let mut shared: Vec<String> = Vec::new();
    let mut shared_at: HashMap<String, usize> = HashMap::new();
    let mut string_refs = 0usize;
    let mut sheet = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"{spreadsheet}\" xmlns:r=\"{relationships}\"><sheetData>"
    );
    for (row_index, row) in cells.iter().enumerate() {
        let row_number = row_index + 1;
        let mut row_xml = String::new();
        for (index, cell) in row.iter().enumerate() {
            let address = format!("{}{row_number}", column_letters(index));
            match cell {
                Cell::Empty => {}
                Cell::Number(number) => {
                    let _ = write!(
                        row_xml,
                        "<c r=\"{address}\"><v>{}</v></c>",
                        js_number(*number)
                    );
                }
                Cell::Bool(flag) => {
                    let _ = write!(
                        row_xml,
                        "<c r=\"{address}\" t=\"b\"><v>{}</v></c>",
                        u8::from(*flag)
                    );
                }
                Cell::Text(text) => {
                    string_refs = string_refs.saturating_add(1);
                    let at = if let Some(&at) = shared_at.get(text) {
                        at
                    } else {
                        let at = shared.len();
                        shared.push(text.clone());
                        shared_at.insert(text.clone(), at);
                        at
                    };
                    let _ = write!(row_xml, "<c r=\"{address}\" t=\"s\"><v>{at}</v></c>");
                }
            }
        }
        if row_xml.is_empty() {
            continue;
        }
        let _ = write!(sheet, "<row r=\"{row_number}\">{row_xml}</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let mut shared_items = String::new();
    for text in &shared {
        let _ = write!(shared_items, "<si><t>{}</t></si>", escaped_x_string(text));
    }
    let shared_strings = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><sst xmlns=\"{spreadsheet}\" count=\"{count}\" uniqueCount=\"{unique}\">{shared_items}</sst>",
        count = string_refs,
        unique = shared.len()
    );
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><styleSheet xmlns=\"{spreadsheet}\"><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>"
    );
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><workbook xmlns=\"{spreadsheet}\" xmlns:r=\"{relationships}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    let workbook_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{rels}\"><Relationship Id=\"rId1\" Type=\"{XLSX_WORKSHEET_REL_TYPE}\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{XLSX_STYLES_REL_TYPE}\" Target=\"styles.xml\"/><Relationship Id=\"rId3\" Type=\"{XLSX_SHARED_STRINGS_REL_TYPE}\" Target=\"sharedStrings.xml\"/></Relationships>",
        rels = vocabulary.namespaces.uri("package-relationships", 0)
    );
    let root_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{rels}\"><Relationship Id=\"rId1\" Type=\"{OFFICE_DOCUMENT_REL_TYPE}\" Target=\"{WORKBOOK_PART}\"/></Relationships>",
        rels = vocabulary.namespaces.uri("package-relationships", 0)
    );
    let sheet_part = format!("{XLSX_WORKSHEETS_PREFIX}sheet1.xml");
    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"{types}\"><Default Extension=\"rels\" ContentType=\"{RELS_CONTENT_TYPE}\"/><Default Extension=\"xml\" ContentType=\"{XML_CONTENT_TYPE}\"/><Override PartName=\"/{WORKBOOK_PART}\" ContentType=\"{XLSX_MAIN_CONTENT_TYPE}\"/><Override PartName=\"/{sheet_part}\" ContentType=\"{XLSX_SHEET_CONTENT_TYPE}\"/><Override PartName=\"/{XLSX_STYLES_PART}\" ContentType=\"{XLSX_STYLES_CONTENT_TYPE}\"/><Override PartName=\"/{SHARED_STRINGS_PART}\" ContentType=\"{XLSX_SHARED_STRINGS_CONTENT_TYPE}\"/></Types>",
        types = vocabulary.namespaces.uri("content-types", 0)
    );
    let parts: Vec<(String, Vec<u8>)> = vec![
        (CONTENT_TYPES.to_string(), content_types.into_bytes()),
        (ROOT_RELS.to_string(), root_rels.into_bytes()),
        (WORKBOOK_PART.to_string(), workbook.into_bytes()),
        (WORKBOOK_RELS_PART.to_string(), workbook_rels.into_bytes()),
        (sheet_part, sheet.into_bytes()),
        (XLSX_STYLES_PART.to_string(), styles.into_bytes()),
        (SHARED_STRINGS_PART.to_string(), shared_strings.into_bytes()),
    ];
    write_package(&parts)
}
