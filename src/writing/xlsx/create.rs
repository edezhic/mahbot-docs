//! `create`'s spreadsheet family: a new workbook made from one list of sheets and, optionally,
//! its defined names.
//!
//! The package is written by hand — the writer is owned so that a text cell starting with `=`
//! stays a text cell while a formula cell stays a formula — one part for one part:
//! `[Content_Types].xml`, the root relationship list, `xl/workbook.xml` and its relationship
//! list, the minimal styles part every created workbook carries, and one worksheet per sheet —
//! plus the two properties parts: `docProps/app.xml` names the engine as the producer, while the
//! created workbook's description states only what the caller stated — no invented title or
//! author — and the caller's description is applied by [`super::super::description::apply_create`].
//! It reuses the edit path's styles part, sheet-name check and merge reading, and it shares the
//! cell serialiser with `set_cell` through one routine whose `omit_empty` argument is the only
//! difference between them ([`super::value_cell`]'s doc states the rule).
//!
//! A created formula cell states its `<f>` and no value; the value it shows is the one the whole
//! workbook computes, written by [`super::refresh`] before the package is written, exactly as the
//! edit path writes it.
//!
//! # The order the answers come in
//!
//! Every adjacent pair of checks a caller can violate at once is pinned by a recorded case that
//! records the winner. The sequence:
//!
//! 1. The Word-only scan over the content list, which runs before any sheet is read: a header, a
//!    footer, a link, a page-break, a section-break or contents block, or a footnote that is not
//!    null. An absent or null content list is no list at all, a value that is not a list is a
//!    fault, and a null block is a fault before the header is read.
//! 2. The sheet list, one sheet at a time: a sheet that is not an object is refused, then its
//!    `merges` container when that is not a list. A sheet given as a list is an object and states
//!    none of a sheet's fields, so it produces an empty sheet.
//! 3. The names, one sheet at a time: text, length, forbidden characters, then uniqueness ignoring
//!    case.
//! 4. The merge ranges, one sheet at a time and every sheet before any cell is written: every
//!    range's shape and grid first, and only then the overlaps between the converted ranges — so a
//!    malformed later range wins over an overlap an earlier pair makes.
//! 5. The defined names, after the sheets they may be scoped to: each entry's shape, name, reference
//!    and scope, in the order the request states them.
//! 6. The cells, one sheet at a time: a row that is not a list is a fault, and a cell that is null
//!    or a formula-shaped object that is not one is refused.
//!
//! So the content side runs before the sheets, the `merges` container before the sheet names, the
//! sheet names before the ranges, the ranges before the defined names, and the defined names
//! before the cells — which is not the order the crate's other arms run in, and the reason each of
//! those pairs has its own case.
//!
//! # What a fault is
//!
//! A malformed shape — a `sheets` value that is not a list, a row that is not one, a truthy `rows`
//! value that is not a list, a `content` value that is not a list, a null content block — is
//! answered as the engine's own failure, never as a usage refusal ([`crate::operation`]'s class
//! rule). A fault and a contained panic answer the same sentence, so nothing can tell them apart;
//! the recorded comparison asserts the class, not a wording.
//!
//! # Marks
//!
//! This family's own sentences are `create_sheet_object`, `create_merges_list`,
//! `create_sheet_name_unique` and `create_merge_overlap`, plus the `create_word_only` refusal it
//! shares with the other created families. Every other sentence is a mark the edit path already
//! owns, reused by key rather than copied: `edit_sheet_name_text`, `edit_sheet_name_length`,
//! `edit_sheet_name_forbidden`, `edit_range_shape`, `edit_address_shape`, `edit_address_row`,
//! `edit_address_column`, `edit_merge_one_cell`, `edit_formula_shape` and `edit_value_kind`, plus
//! the two value words a sentence can carry — `edit_null_value` for a null sheet name or a null
//! inside a stringified merge entry, and `surface_object_value` for a structure used as a name. A
//! failed write adds no key either: it has no sentence of its own, so the
//! engine's own internal sentence answers it.
//!
//! # Quirks the writer keeps
//!
//! - An empty sheet list produces a workbook whose sheet collection is empty and which carries no
//!   worksheet part at all — a shape the format's schema forbids, since the collection declares at
//!   least one element. Reading such a workbook succeeds and reports that it declares no sheets.
//! - A merge past any cell bound is accepted: the merge path applies none.
//! - A cell past the column bound is written, because a cell's column is named by its position.
//! - The case-insensitive uniqueness check uses Rust's own case mapping, the Unicode default — the
//!   contextual final sigma and the one-to-two character expansion included — and a test pins the
//!   three spellings a locale-aware mapping would part from it on.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use super::super::create as shared;
use super::super::date::now_w3cdtf_millis;
use super::super::description::apply_create;
use super::super::{package, quoted_name, refuse_unknown_properties, stringified};
use super::{
    Rect, Refreshed, STYLES, STYLES_CONTENT_TYPE, STYLES_REL_TYPE, WORKBOOK, WORKBOOK_RELS,
    WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE, check_sheet_name, merge_rect, rect_label,
    rects_overlap, styles::MINIMAL_STYLES, value_cell,
};
use crate::operation::{Failure, Outcome, Request};
use crate::support::{column_letters, escaped_x_string_attribute, rels_part_for};
use crate::vocabulary::{Family, vocabulary};
use crate::writing::PRODUCER;
use crate::writing::opc::{package_rel_ns, rel_ns};

use crate::package::family::{
    APP_PART, APP_PROPERTIES_CONTENT_TYPE as APP_CONTENT_TYPE, CORE_PART,
    CORE_PROPERTIES_CONTENT_TYPE as CORE_CONTENT_TYPE, CORE_PROPERTIES_REL_TYPE as CORE_REL_TYPE,
    REL_BASE, REL_EXTENDED_PROPERTIES, REL_OFFICE_DOCUMENT, RELS_CONTENT_TYPE, ROOT_RELS,
    XLSX_BASE, XLSX_MAIN_CONTENT_TYPE as WORKBOOK_CONTENT_TYPE, XML_CONTENT_TYPE,
};

/// The content-types namespace a package's `[Content_Types].xml` is written in, from the vocabulary.
fn content_types_ns() -> &'static str {
    vocabulary().namespaces.uri("content-types", 0)
}

/// The declaration every part this arm writes opens with.
const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

/// The SpreadsheetML namespace a created workbook and its worksheets are written in, from the
/// vocabulary.
pub(super) fn main_ns() -> &'static str {
    vocabulary().namespaces.uri("spreadsheetml", 0)
}

/// `create`'s spreadsheet family: the workbook the request's sheets make, written to `output`.
/// `formula` is the request's own `formula` value, parsed once by the operation surface through
/// [`crate::writing::formula_input`]: the moment and the seed the created workbook's formulas are
/// computed with.
pub(crate) fn create(request: &Request, output: &Path, formula: &crate::FormulaInput) -> Outcome {
    match run(request, output, formula) {
        Ok((refreshed, notes, losses)) => {
            let mut outcome = Outcome::produced(vec![output.to_path_buf()]);
            outcome.notes = refreshed.notes();
            outcome.notes.extend(notes);
            outcome.losses = losses;
            outcome
        }
        Err(failure) => shared::single_output(output, Err(failure)),
    }
}

/// The body: check the request in this arm's order, build every part, refresh the workbook's
/// formula caches, and write it.
fn run(
    request: &Request,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Result<(Refreshed, Vec<String>, Vec<String>), Failure> {
    // A Word-only shape is refused before the sheet list is read.
    shared::refuse_word_only(request, Family::Xlsx)?;
    refuse_unknown_properties(
        &request.values,
        &["format", "formula", "metadata", "sheets", "names"],
        "the create request",
    )?;
    let sheets = sheets(request)?;
    let sheet_names: Vec<String> = sheets.iter().map(|sheet| sheet.name.clone()).collect();
    let names = super::names::create_names(request, &sheet_names)?;
    let mut parts = fixed_parts(&sheets, &names);
    for (index, sheet) in sheets.iter().enumerate() {
        let part = format!("{XLSX_BASE}{}", worksheet_target(index));
        let (worksheet_xml, links_rels) = worksheet(sheet)?;
        parts.push((part.clone(), worksheet_xml.into_bytes()));
        if let Some(rels) = links_rels {
            parts.push((rels_part_for(&part), rels.into_bytes()));
        }
    }
    // A created formula cell states its `<f>` and nothing else; the value it shows is the one the
    // whole workbook computes.
    apply_create(&mut parts, request.values.get("metadata"))?;
    let mut editor = super::super::Editor::from_parts(parts);
    for sheet in &sheets {
        for chart in sheet.charts {
            super::chart::add_chart(&mut editor, &chart_edit(&sheet.name, chart), formula)?;
        }
    }
    let (_, pending) = editor.take_chart_caches();
    if !pending.is_empty() {
        super::chart::recompute_caches(&mut editor, formula, &pending)?;
    }
    let (notes, losses) = editor.take_notes();
    let mut parts = editor.into_parts();
    let refreshed = super::refresh::refresh_within_budget(&mut parts, formula)?;
    shared::write_parts(output, &parts)?;
    Ok((refreshed, notes, losses))
}

/// One sheet chart as an `add_chart` edit naming the sheet it belongs to.
fn chart_edit(sheet: &str, chart: &Value) -> Value {
    let mut object = match chart {
        Value::Object(object) => object.clone(),
        _ => serde_json::Map::new(),
    };
    object.insert("op".to_string(), Value::String("add_chart".to_string()));
    object.insert("sheet".to_string(), Value::String(sheet.to_string()));
    Value::Object(object)
}

/// One sheet of the workbook being built, each of its three fields checked in the pass that owns
/// it: the name by the name pass, the rows by the write, the ranges by the merge pass.
struct Sheet<'a> {
    /// The name the workbook declares, its own or the one its position derives.
    name: String,
    /// `sheet.rows`, before `|| []`: a falsy value is no rows, a list is its rows, and any other
    /// truthy value is one `.forEach` faults over.
    rows: Option<&'a Value>,
    /// The ranges the sheet merges, each checked and named the way a range is named.
    merges: Vec<Rect>,
    /// The charts the sheet draws, each an `add_chart` request without its sheet.
    charts: &'a [Value],
}

/// The sheets the request states, in the order it states them.
fn sheets(request: &Request) -> Result<Vec<Sheet<'_>>, Failure> {
    let mapped = mapped(request)?;
    let names = checked_names(&mapped)?;
    mapped
        .into_iter()
        .zip(names)
        .map(|(sheet, name)| {
            Ok(Sheet {
                merges: merge_rects(&name, sheet.merges)?,
                name,
                rows: sheet.rows,
                charts: sheet.charts,
            })
        })
        .collect()
}

/// One sheet as the mapping states it, before any of it is checked. Every field but
/// a name the position derives is borrowed from the request: the engine applies no input-size bound,
/// so a sheet's rows are not copied.
struct Mapped<'a> {
    /// The name it carries, or the default its position derives.
    name: Cow<'a, Value>,
    rows: Option<&'a Value>,
    merges: &'a [Value],
    charts: &'a [Value],
}

/// The sheet list, one sheet at a time, in the order it is mapped.
fn mapped(request: &Request) -> Result<Vec<Mapped<'_>>, Failure> {
    let marks = &vocabulary().marks;
    // `req.sheets.map(...)`: an absent, null or non-list value is what `.map` faults over, never a
    // request it refuses.
    let Some(Value::Array(sheets)) = request.values.get("sheets") else {
        return Err(Failure::engine());
    };
    let mut mapped = Vec::with_capacity(sheets.len());
    for (index, sheet) in sheets.iter().enumerate() {
        let number = index + 1;
        // `typeof sheet !== "object" || sheet === null`: a list counts as an object and
        // states none of a sheet's fields, so it passes here and produces an empty sheet.
        let object = match sheet {
            Value::Object(object) => Some(object),
            Value::Array(_) => None,
            _ => {
                return Err(Failure::usage(marks.format(
                    "create_sheet_object",
                    &[
                        ("index", &number.to_string()),
                        ("value", &stringified(Some(sheet))),
                    ],
                )));
            }
        };
        if let Some(object) = object {
            refuse_unknown_properties(
                object,
                &["name", "rows", "merges", "charts"],
                &format!("sheet {number}"),
            )?;
        }
        // `sheet.merges !== undefined && !Array.isArray(sheet.merges)`: a null or any other value
        // that is not a list is refused, and only an absent one is no list at all.
        let merges = match object.and_then(|object| object.get("merges")) {
            None => &[],
            Some(Value::Array(ranges)) => ranges.as_slice(),
            Some(_) => {
                return Err(Failure::usage(
                    marks.format("create_merges_list", &[("index", &number.to_string())]),
                ));
            }
        };
        let charts = match object.and_then(|object| object.get("charts")) {
            None => &[][..],
            Some(Value::Array(charts)) => {
                for (position, chart) in charts.iter().enumerate() {
                    let index = position.saturating_add(1).to_string();
                    let Some(chart_object) = chart.as_object() else {
                        return Err(Failure::usage(marks.format(
                            "edit_chart_object",
                            &[("index", &index), ("value", &stringified(Some(chart)))],
                        )));
                    };
                    let chart_keys: Vec<&str> = super::allowed_keys("add_chart")
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|key| *key != "sheet")
                        .collect();
                    refuse_unknown_properties(
                        chart_object,
                        &chart_keys,
                        &format!("chart {index}"),
                    )?;
                }
                charts.as_slice()
            }
            Some(value) => {
                return Err(Failure::usage(marks.format(
                    "edit_chart_list",
                    &[("value", &stringified(Some(value)))],
                )));
            }
        };
        // `sheet.name === undefined ? \`Sheet${i + 1}\` : sheet.name`: a name of any other kind,
        // null included, is left for the name check rather than defaulted over.
        let name = object.and_then(|object| object.get("name")).map_or_else(
            || Cow::Owned(Value::String(format!("Sheet{number}"))),
            Cow::Borrowed,
        );
        mapped.push(Mapped {
            name,
            rows: object.and_then(|object| object.get("rows")),
            merges,
            charts,
        });
    }
    Ok(mapped)
}

/// The name each sheet is written with, refused when it is not text, outside
/// the rule's length, holding a forbidden character, or already used by an earlier sheet.
fn checked_names(sheets: &[Mapped<'_>]) -> Result<Vec<String>, Failure> {
    let mut seen: HashSet<String> = HashSet::with_capacity(sheets.len());
    let mut names = Vec::with_capacity(sheets.len());
    for (index, sheet) in sheets.iter().enumerate() {
        let number = (index + 1).to_string();
        let name = check_sheet_name(Some(&sheet.name), &format!("sheet {number}"))?;
        // The names are compared in their lower case, and the mapping is Rust's own.
        if !seen.insert(name.to_lowercase()) {
            return Err(Failure::usage(vocabulary().marks.format(
                "create_sheet_name_unique",
                &[("index", &number), ("name", &name)],
            )));
        }
        names.push(name);
    }
    Ok(names)
}

/// The rectangles a sheet's ranges name, each checked the way the edit's `merge_cells` checks one
/// and named by the sheet the vocabulary's own sentence quotes. Every range is converted before an
/// overlap is looked for, so a malformed later range wins over an overlap an earlier pair
/// makes; and every sheet's ranges are read before any cell is written, so a range fault wins over
/// a cell one.
fn merge_rects(name: &str, ranges: &[Value]) -> Result<Vec<Rect>, Failure> {
    // Each range's own refusal is prefixed with the place it was written, so a merge
    // fault names the sheet in quotes where a name fault names it by its position.
    let where_ = format!("sheet {}: ", quoted_name(name));
    let rects: Vec<Rect> = ranges
        .iter()
        .map(|range| merge_rect(Some(range), &where_))
        .collect::<Result<_, _>>()?;
    for (index, rect) in rects.iter().enumerate() {
        let Some(overlap) = rects[..index]
            .iter()
            .find(|other| rects_overlap(other, rect))
        else {
            continue;
        };
        return Err(Failure::usage(vocabulary().marks.format(
            "create_merge_overlap",
            &[
                ("where", &where_),
                ("first", &rect_label(overlap)),
                ("second", &rect_label(rect)),
            ],
        )));
    }
    Ok(rects)
}

/// A worksheet's part name relative to the workbook's own directory, for its zero-based position:
/// the one place the name is spelled, so the part, its content-type override and its relationship
/// target cannot drift apart.
fn worksheet_target(index: usize) -> String {
    format!("worksheets/sheet{}.xml", index + 1)
}

/// The parts every created workbook carries, in the order it writes them: its content types, the
/// root relationship list, the workbook and its relationships, the minimal styles, and the two
/// properties parts the engine adds.
fn fixed_parts(sheets: &[Sheet<'_>], names: &[super::names::NewName]) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            package::CONTENT_TYPES.to_string(),
            content_types(sheets).into_bytes(),
        ),
        (ROOT_RELS.to_string(), root_rels().into_bytes()),
        (WORKBOOK.to_string(), workbook(sheets, names).into_bytes()),
        (
            WORKBOOK_RELS.to_string(),
            workbook_rels(sheets).into_bytes(),
        ),
        (STYLES.to_string(), MINIMAL_STYLES.clone().into_bytes()),
        (APP_PART.to_string(), app().into_bytes()),
        (CORE_PART.to_string(), core().into_bytes()),
    ]
}

/// `[Content_Types].xml`: the two defaults the package's parts are named by, the workbook, one
/// worksheet per sheet, the styles part and the application properties.
fn content_types(sheets: &[Sheet<'_>]) -> String {
    let mut out = format!(
        "{DECLARATION}<Types xmlns=\"{}\">\
         <Default Extension=\"rels\" ContentType=\"{RELS_CONTENT_TYPE}\"/>\
         <Default Extension=\"xml\" ContentType=\"{XML_CONTENT_TYPE}\"/>\
         <Override PartName=\"/{WORKBOOK}\" ContentType=\"{WORKBOOK_CONTENT_TYPE}\"/>",
        content_types_ns()
    );
    for index in 0..sheets.len() {
        write!(
            out,
            "<Override PartName=\"/{XLSX_BASE}{}\" ContentType=\"{WORKSHEET_CONTENT_TYPE}\"/>",
            worksheet_target(index)
        )
        .expect("writing to a string cannot fail");
    }
    write!(
        out,
        "<Override PartName=\"/{STYLES}\" ContentType=\"{STYLES_CONTENT_TYPE}\"/>\
         <Override PartName=\"/{APP_PART}\" ContentType=\"{APP_CONTENT_TYPE}\"/>\
         <Override PartName=\"/{CORE_PART}\" ContentType=\"{CORE_CONTENT_TYPE}\"/></Types>"
    )
    .expect("writing to a string cannot fail");
    out
}

/// `docProps/app.xml`: the application properties, which name the engine as the application that
/// produced the workbook and as its company.
fn app() -> String {
    format!(
        "{DECLARATION}<Properties \
         xmlns=\"{}\" \
         xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">\
         <Application>{PRODUCER}</Application><Company>{PRODUCER}</Company></Properties>",
        vocabulary().namespaces.uri("extended-properties", 0)
    )
}

/// `docProps/core.xml`: the fixed revision and the two moments the workbook was made. The engine
/// invents no title or author; the caller's description overrides or clears any entry.
fn core() -> String {
    let now = now_w3cdtf_millis();
    let xsi = vocabulary().namespaces.uri("xsi", 0);
    format!(
        "{DECLARATION}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" \
         xmlns:xsi=\"{xsi}\">\
         <cp:revision>1</cp:revision>\
         <dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created>\
         <dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified>\
         </cp:coreProperties>"
    )
}

/// `_rels/.rels`: the workbook as the package's main part, and the two properties parts beside it.
fn root_rels() -> String {
    format!(
        "{DECLARATION}<Relationships xmlns=\"{}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_BASE}{REL_OFFICE_DOCUMENT}\" Target=\"{WORKBOOK}\"/>\
         <Relationship Id=\"rId2\" Type=\"{REL_BASE}{REL_EXTENDED_PROPERTIES}\" Target=\"{APP_PART}\"/>\
         <Relationship Id=\"rId3\" Type=\"{CORE_REL_TYPE}\" Target=\"{CORE_PART}\"/>\
         </Relationships>",
        package_rel_ns()
    )
}

/// `xl/workbook.xml`: the sheet list, each entry naming its worksheet's relationship id and its own
/// one-based sheet id, and the workbook's defined names.
fn workbook(sheets: &[Sheet<'_>], names: &[super::names::NewName]) -> String {
    let mut out = format!(
        "{DECLARATION}<workbook xmlns=\"{}\" xmlns:r=\"{}\"><sheets>",
        main_ns(),
        rel_ns()
    );
    for (index, sheet) in sheets.iter().enumerate() {
        write!(
            out,
            "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>",
            escaped_x_string_attribute(&sheet.name),
            index + 1,
            index + 1
        )
        .expect("writing to a string cannot fail");
    }
    out.push_str("</sheets>");
    out.push_str(&super::names::defined_names_xml(names));
    out.push_str("</workbook>");
    out
}

/// `xl/_rels/workbook.xml.rels`: one relationship per worksheet, then the styles part.
fn workbook_rels(sheets: &[Sheet<'_>]) -> String {
    let mut out = format!(
        "{DECLARATION}<Relationships xmlns=\"{}\">",
        package_rel_ns()
    );
    for index in 0..sheets.len() {
        // A relationship's target is relative to the workbook, which sits beside the worksheets.
        write!(
            out,
            "<Relationship Id=\"rId{}\" Type=\"{WORKSHEET_REL_TYPE}\" Target=\"{}\"/>",
            index + 1,
            worksheet_target(index)
        )
        .expect("writing to a string cannot fail");
    }
    write!(
        out,
        "<Relationship Id=\"rId{}\" Type=\"{STYLES_REL_TYPE}\" Target=\"styles.xml\"/></Relationships>",
        sheets.len() + 1
    )
    .expect("writing to a string cannot fail");
    out
}

/// One worksheet: its rows, each holding the cells that carry a value, then the blocks its ranges
/// merge and its hyperlinks name. A created sheet always states a `<sheetData>`, so the blocks are
/// written directly after it.
fn worksheet(sheet: &Sheet<'_>) -> Result<(String, Option<String>), Failure> {
    let rows = shared::rows_of(sheet.rows)?;
    let mut body = String::new();
    let mut links: Vec<(String, super::hyperlink::LinkSpec)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        // A row that is not a list is what `.forEach` faults over.
        let cells = row.as_array().ok_or_else(Failure::engine)?;
        let mut written = String::new();
        for (column, value) in cells.iter().enumerate() {
            let reference = format!("{}{number}", column_letters(column));
            let (cell, link) = created_cell(&reference, value)?;
            written.push_str(&cell);
            if let Some(link) = link {
                links.push((reference, link));
            }
        }
        if !written.is_empty() {
            write!(body, "<row r=\"{number}\">{written}</row>")
                .expect("writing to a string cannot fail");
        }
    }
    let (hyperlinks, rels) = super::hyperlink::created_parts(&links);
    let namespace = if super::hyperlink::needs_relationship_namespace(&links) {
        format!(" xmlns:r=\"{}\"", rel_ns())
    } else {
        String::new()
    };
    let xml = format!(
        "{DECLARATION}<worksheet xmlns=\"{}\"{namespace}><sheetData>{body}</sheetData>{}{hyperlinks}</worksheet>",
        main_ns(),
        merge_block(&sheet.merges)
    );
    Ok((xml, (!rels.is_empty()).then_some(rels)))
}

/// One created cell: a value, a formula object, or either joined with a hyperlink.
fn created_cell(
    reference: &str,
    value: &Value,
) -> Result<(String, Option<super::hyperlink::LinkSpec>), Failure> {
    let Some(object) = value.as_object() else {
        return Ok((
            value_cell(reference, value, None, /* omit_empty: */ true)?,
            None,
        ));
    };
    let link_value = object.get("hyperlink");
    let has_value = object.contains_key("value");
    let has_formula = object.contains_key("formula");
    if link_value.is_none() && !has_value {
        return Ok((
            value_cell(reference, value, None, /* omit_empty: */ true)?,
            None,
        ));
    }
    let marks = &vocabulary().marks;
    for key in object.keys() {
        if !matches!(key.as_str(), "value" | "formula" | "hyperlink") {
            return Err(Failure::usage(marks.format(
                "create_cell_shape",
                &[("value", &stringified(Some(value)))],
            )));
        }
    }
    if has_value && has_formula {
        return Err(Failure::usage(marks.format(
            "create_cell_shape",
            &[("value", &stringified(Some(value)))],
        )));
    }
    let link = match link_value {
        None | Some(Value::Null) => None,
        Some(link) => Some(super::hyperlink::parse(link)?),
    };
    let alone = || Failure::usage(marks.get("edit_hyperlink_alone").to_string());
    if has_formula {
        let formula = object.get("formula").unwrap_or(&Value::Null);
        if formula.is_null() {
            if link.is_some() {
                return Err(alone());
            }
            return Ok((
                value_cell(reference, &Value::Null, None, /* omit_empty: */ true)?,
                None,
            ));
        }
        let mut formula_object = serde_json::Map::new();
        formula_object.insert("formula".to_string(), formula.clone());
        let cell = value_cell(
            reference,
            &Value::Object(formula_object),
            None,
            /* omit_empty: */ true,
        )?;
        return Ok((cell, link));
    }
    let cell_value = object.get("value").unwrap_or(&Value::Null);
    if cell_value.is_null() {
        if link.is_some() {
            return Err(alone());
        }
        return Ok((
            value_cell(reference, &Value::Null, None, /* omit_empty: */ true)?,
            None,
        ));
    }
    let cell = value_cell(reference, cell_value, None, /* omit_empty: */ true)?;
    if cell.is_empty() && link.is_some() {
        return Err(alone());
    }
    Ok((cell, link))
}

/// The `<mergeCells>` block a sheet states for the ranges it names, or nothing when it names none.
fn merge_block(rects: &[Rect]) -> String {
    if rects.is_empty() {
        return String::new();
    }
    let mut out = format!("<mergeCells count=\"{}\">", rects.len());
    for rect in rects {
        write!(out, "<mergeCell ref=\"{}\"/>", rect_label(rect))
            .expect("writing to a string cannot fail");
    }
    out.push_str("</mergeCells>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The failure `values` earns, through the arm's own pipeline — so a test that pins an order
    /// pins the order `run` actually takes. The destination is one the write can reach, so a shape
    /// that stops faulting fails here rather than at the write.
    fn failure(values: &Value) -> Failure {
        let directory = crate::testing::scratch();
        run(
            &request(values, directory.path()),
            &directory.path().join("book.xlsx"),
            &crate::FormulaInput::default(),
        )
        .expect_err("a failure")
    }

    /// The request `values` states, written into `directory`.
    fn request(values: &Value, directory: &Path) -> Request {
        Request {
            operation: "create".to_string(),
            values: values.as_object().expect("a request object").clone(),
            destination: crate::operation::Destination {
                directory: directory.to_path_buf(),
                base_name: "book".to_string(),
            },
        }
    }

    /// A workbook the engine builds names the engine as the producing application and invents no
    /// title or author ([`super::app`], [`super::core`]).
    #[test]
    fn a_created_workbook_names_the_engine_as_its_producer() {
        let directory = crate::testing::scratch();
        let values = json!({ "sheets": [{ "name": "Sheet1", "rows": [[1]] }] });
        let path = directory.path().join("book.xlsx");
        run(
            &request(&values, directory.path()),
            &path,
            &crate::FormulaInput::default(),
        )
        .expect("the workbook is created");
        let app = crate::test_support::part(&path, "docProps/app.xml");
        for element in ["Application", "Company"] {
            assert!(
                app.contains(&format!("<{element}>{PRODUCER}</{element}>")),
                "{element}: {app}"
            );
        }
        let core = crate::test_support::part(&path, "docProps/core.xml");
        for element in ["dc:title", "dc:creator", "cp:lastModifiedBy"] {
            assert!(!core.contains(&format!("<{element}>")), "{element}: {core}");
        }
    }

    /// A sheet name the caller states is text the part carries, so a character the format cannot
    /// state as itself — a control character, and a tab, which XML would read back as a space inside
    /// an attribute — goes out with the format's own escape and reads back as itself. A formula
    /// naming such a sheet goes out by the same rule, and the whole flow holds: created, written,
    /// read back, and computed against the sheet it names.
    #[test]
    fn a_created_sheet_name_carries_a_character_the_part_cannot_hold() {
        let directory = crate::testing::scratch();
        let values = json!({ "sheets": [
            { "name": "a\u{1}b", "rows": [[1]] },
            { "name": "a\tb", "rows": [[1]] },
            { "name": "Calc", "rows": [[{ "formula": "='a\u{1}b'!A1+1" }]] },
        ] });
        let path = directory.path().join("book.xlsx");
        run(
            &request(&values, directory.path()),
            &path,
            &crate::FormulaInput::default(),
        )
        .expect("the workbook is created");
        let workbook = crate::test_support::part(&path, "xl/workbook.xml");
        assert!(workbook.contains("name=\"a_x0001_b\""), "{workbook}");
        assert!(workbook.contains("name=\"a_x0009_b\""), "{workbook}");
        assert!(!workbook.contains('\u{1}'), "{workbook}");
        // The formula is carried with the same escape and the value it computes is written beside it.
        let calc = crate::test_support::part(&path, "xl/worksheets/sheet3.xml");
        assert!(calc.contains("<f>&apos;a_x0001_b&apos;!A1+1</f>"), "{calc}");
        assert!(calc.contains("<v>2</v>"), "{calc}");
        // The sheet the file names is the sheet a reading of it names, and the formula reads back as
        // the caller stated it and computed against that sheet.
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "book.xlsx", directory.path())
        else {
            panic!("a created workbook reads as text");
        };
        assert!(text.contains("Sheet \"a\tb\":"), "{text}");
        assert!(text.contains("A1: 2 (='a\u{1}b'!A1+1)"), "{text}");
    }

    #[test]
    fn a_malformed_shape_is_an_internal_fault_not_a_refusal() {
        // These shapes are the arm's own faults rather than refusals, so asserting the class is
        // all a test can do: a fault and a contained panic answer the same sentence.
        for values in [
            json!({}),
            json!({ "sheets": null }),
            json!({ "sheets": "Data" }),
            json!({ "sheets": [{ "name": "R", "rows": [["a"], "b"] }] }),
            json!({ "sheets": [{ "name": "R", "rows": 5 }] }),
            json!({ "sheets": [{ "name": "H" }], "content": [null] }),
            json!({ "sheets": [{ "name": "H" }], "content": "a paragraph" }),
        ] {
            let failure = failure(&values);
            assert_eq!(
                failure.class,
                crate::operation::INTERNAL,
                "{values} must fault rather than refuse: {failure:?}"
            );
        }
    }

    #[test]
    fn a_sheet_name_is_checked_before_its_merges_and_its_merges_before_its_cells() {
        let refusal = failure(&json!({ "sheets": [{ "name": null, "merges": ["A0:B2"] }] }));
        assert!(
            refusal
                .reason
                .starts_with("sheet 1: a sheet name must be text"),
            "{}",
            refusal.reason
        );
        let refusal =
            failure(&json!({ "sheets": [{ "name": "D", "merges": ["A0:B2"], "rows": [[null]] }] }));
        assert!(
            refusal.reason.starts_with("sheet \"D\": range A0:"),
            "{}",
            refusal.reason
        );
    }

    #[test]
    fn an_empty_text_cell_and_an_all_empty_row_are_left_out() {
        let directory = crate::testing::scratch();
        let values = json!({ "sheets": [{ "name": "E", "rows": [[], ["", ""], ["", "a", ""]] }] });
        let request = request(&values, directory.path());
        let built = sheets(&request).expect("three rows");
        assert_eq!(
            worksheet(&built[0]).expect("a worksheet").0,
            format!(
                "{DECLARATION}<worksheet xmlns=\"{}\"><sheetData><row r=\"3\"><c r=\"B3\" t=\"inlineStr\"><is><t xml:space=\"preserve\">a</t></is></c></row></sheetData></worksheet>",
                main_ns()
            )
        );
    }

    #[test]
    fn a_created_formula_cell_carries_the_value_the_workbook_computes() {
        let directory = crate::testing::scratch();
        let values = json!({
            "sheets": [{ "name": "Data", "rows": [[1], [2], [{ "formula": "=SUM(A1:A2)" }]] }]
        });
        let output = directory.path().join("book.xlsx");
        let outcome = create(
            &request(&values, directory.path()),
            &output,
            &crate::FormulaInput::default(),
        );

        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = crate::test_support::part(&output, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains("<c r=\"A3\"><f>SUM(A1:A2)</f><v>3</v></c>"),
            "the cell states its formula and the value the workbook computes: {sheet}"
        );
    }

    #[test]
    fn the_two_cell_serialisers_differ_only_in_an_empty_text_cell() {
        // A created sheet leaves it out; an edit writes it, which is how `set_cell` empties a cell.
        assert_eq!(
            value_cell("A1", &json!(""), None, true).expect("a cell"),
            ""
        );
        assert!(
            value_cell("A1", &json!(""), None, false)
                .expect("a cell")
                .contains("inlineStr")
        );
    }

    #[test]
    fn an_empty_name_is_refused_with_the_vocabularys_own_sentence() {
        // The vocabulary's sentence leaves the space its `got:` ends with, and the crate's is the
        // same character for character.
        let refusal = failure(&json!({ "sheets": [{ "name": "" }] }));
        assert!(refusal.reason.ends_with(' '), "{:?}", refusal.reason);
    }

    #[test]
    fn the_uniqueness_check_uses_the_unicode_default_case_mapping() {
        // Both sides fold with the Unicode default case mapping, so a pair differing only in case
        // collides — including the spellings a simple or locale-aware mapping would not fold
        // together: the contextual final sigma and the expansion to two characters.
        for (first, second) in [
            ("\u{3a3}\u{3a3}", "\u{3c3}\u{3c2}"),
            ("\u{130}", "i\u{307}"),
            ("\u{1e9e}", "\u{df}"),
        ] {
            let refusal = failure(&json!({ "sheets": [{ "name": first }, { "name": second }] }));
            assert!(
                refusal
                    .reason
                    .starts_with("sheet 2: a sheet name must be unique"),
                "{first} and {second} must collide: {}",
                refusal.reason
            );
        }
    }

    #[test]
    fn a_name_holding_a_forbidden_character_is_refused() {
        // The forbidden set holds the slash, so a short name reaches this refusal: it is the recorded comparison
        // that names no such sheet, not a length check that shields the mark.
        let refusal = failure(&json!({ "sheets": [{ "name": "a/b" }] }));
        assert!(
            refusal
                .reason
                .starts_with("sheet 1: a sheet name must not contain any of"),
            "{}",
            refusal.reason
        );
    }

    #[test]
    fn a_default_name_counts_from_one_and_a_used_one_is_refused() {
        let directory = crate::testing::scratch();
        let values = json!({ "sheets": [{}, { "name": "Two" }] });
        let request = request(&values, directory.path());
        let built = sheets(&request).expect("two sheets");
        assert_eq!(built[0].name, "Sheet1");
        assert_eq!(built[1].name, "Two");
        let refusal = failure(&json!({ "sheets": [{ "name": "Sheet2" }, {}] }));
        assert!(
            refusal
                .reason
                .starts_with("sheet 2: a sheet name must be unique"),
            "{}",
            refusal.reason
        );
    }

    #[test]
    fn created_hyperlinks_declare_the_relationship_namespace_and_read_back() {
        let directory = crate::testing::scratch();
        let values = json!({ "sheets": [{
            "name": "Links",
            "rows": [[
                { "value": "Site", "hyperlink": { "kind": "external", "target": "https://example.com" } },
                { "value": "File", "hyperlink": { "kind": "file", "target": "data.csv" } }
            ]]
        }] });
        let path = directory.path().join("book.xlsx");
        run(
            &request(&values, directory.path()),
            &path,
            &crate::FormulaInput::default(),
        )
        .expect("the workbook is created");
        let sheet = crate::test_support::part(&path, "xl/worksheets/sheet1.xml");
        assert!(
            sheet.contains(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#),
            "{sheet}"
        );
        let crate::reading::Reading::Text { text, .. } =
            crate::reading::read(&path, "book.xlsx", directory.path())
        else {
            panic!("a created workbook reads as text");
        };
        assert!(
            text.contains("(link external: https://example.com)"),
            "{text}"
        );
        assert!(text.contains("(link file: /data.csv)"), "{text}");
    }

    #[test]
    fn a_null_value_is_refused_as_a_value_and_a_link_alone_needs_a_value() {
        let refused = failure(&json!({ "sheets": [{ "rows": [[{ "value": null }]] }] }));
        assert!(
            refused.reason.starts_with("cell A1 must be text"),
            "{}",
            refused.reason
        );
        let refused = failure(&json!({ "sheets": [{ "rows": [[{
            "hyperlink": { "kind": "external", "target": "https://example.com" }
        }]] }] }));
        assert!(
            refused.reason.contains("also needs a value or a formula"),
            "{}",
            refused.reason
        );
        let refused = failure(&json!({ "sheets": [{ "rows": [[{
            "value": "",
            "hyperlink": { "kind": "external", "target": "https://example.com" }
        }]] }] }));
        assert!(
            refused.reason.contains("also needs a value or a formula"),
            "{}",
            refused.reason
        );
    }
}
